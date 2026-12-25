//! Group chats in the hub: who answers, one figure after the other, and the prompt of each reply
//! (built in `rp_core::group`).
//!
//! The figures that answer a message stand in line in the running generation (`Gen::next`). When
//! one is done, `Hub::finish` starts the next under the same lock, so no other job gets the model
//! in between; each prompt is built when its turn comes, so it holds what the others just wrote.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, MutexGuard};

use rp_core::card::Card;
use rp_core::group::{self, Member, Mode};
use rp_core::lore;
use rp_core::prompt::{self, Role};
use serde_json::json;
use tokio::sync::broadcast;

use super::{lock, storage_err, Hub, Inner, Kind, Prepared, Source};
use crate::logs::{Entry, Level};
use crate::store::{Group, Msg, Res};

impl Prepared {
    /// The message this generation writes into.
    fn into_message(mut self, msg_id: i64) -> Prepared {
        self.msg_id = msg_id;
        self.log["reply_message_id"] = json!(msg_id);
        self
    }
}

impl Inner {
    /// What the next reply of `speaker` is built from (`before`: only the messages before this
    /// one). None: the figure is not in the group (any more).
    pub(super) fn group_source(&self, chat_id: i64, group: &Group, speaker: i64, before: Option<i64>) -> Res<Option<Source>> {
        let mut cards: Vec<Card> = vec![];
        let mut card = None;
        for m in &group.members {
            let Some(character) = self.store.character(m.character_id)? else { continue };
            if m.character_id == speaker {
                card = Some(character.card.clone());
            }
            cards.push(character.card);
        }
        let Some(card) = card else { return Ok(None) };
        let persona = self.store.chat_persona(chat_id)?;
        let mut messages = self.store.messages(chat_id)?;
        messages.retain(|m| before.is_none_or(|id| m.id < id));
        let history = messages.iter().map(|m| {
            if m.role == "user" {
                return (Role::User, persona.name.as_str(), m.content.as_str());
            }
            let name = m.character_id.and_then(|id| group.name_of(id)).or(group.members.first().map(|m| m.name.as_str()));
            (Role::Assistant, name.unwrap_or_default(), m.content.as_str())
        });
        let turns = group::turns(history);
        let mut at = 0;
        let mut given = messages.iter().map(|m| m.id);
        let ids = turns.iter().map(|t| {
            if !group::is_cue(t) {
                at = given.next().unwrap_or(at);
            }
            at
        });
        let ids = ids.collect();
        // `{{char}}` in a book is the figure whose book it is; a book of nobody's means them all.
        let everyone = group::listed(cards.iter().map(|c| c.name.as_str()));
        let texts: Vec<&str> = messages.iter().map(|m| m.content.as_str()).collect();
        let books = self.store.chat_lore_books(chat_id)?;
        let hits = books.iter().flat_map(|(owner, book)| {
            let name = owner.and_then(|id| group.name_of(id)).unwrap_or(&everyone);
            book.select(&texts, |t| prompt::resolve(t, name, &persona.name))
        });
        let lore = lore::merge(hits.collect());
        // One setting for all speakers: the head must not change with who writes.
        let mut figure = persona.figure();
        figure.priority = persona.card_priority;
        Ok(Some(Source {
            lang: self.store.language()?,
            card,
            group: Some(cards),
            user_name: persona.name,
            figure,
            turns,
            ids,
            memory: self.remembered(chat_id)?,
            order: None,
            length: self.store.sampling()?.0.reply_length(),
            lore,
        }))
    }

    /// The generation of one reply. `start`: the text it goes on from. The caller sets which
    /// message it writes (`Prepared::into_message`).
    fn group_job(&self, chat_id: i64, group: &Group, speaker: i64, kind: Kind, start: String, source: Source) -> Res<Prepared> {
        let (sampler, reasoning) = self.store.sampling()?;
        let name = source.card.name.clone();
        // The name leads the reply like every contribution in the history. A reasoning model
        // thinks first, so it writes the name itself (and it is taken off).
        let lead = match kind {
            Kind::Continue { .. } => group::line(&name, &start),
            _ if reasoning => String::new(),
            _ => group::label(&name),
        };
        // Former members still speak in the history, so their names end a reply as well.
        let others = group.members.iter().map(|m| m.name.as_str()).chain(group.former.iter().map(|m| m.name.as_str()));
        Ok(Prepared {
            chat_id,
            msg_id: 0,
            kind,
            lead,
            strip: (!matches!(kind, Kind::Continue { .. })).then(|| name.clone()),
            next: VecDeque::new(),
            log: json!({
                "mode": kind.mode(), "start_chars": start.chars().count(),
                "history_turns": source.turns.len(), "members": group.members.len(),
            }),
            start,
            character_id: speaker,
            stop: group::stop_strings(&name, others, &source.user_name),
            source,
            sampler,
            reasoning,
            ctx_hint: self.ctx_hint()?,
            writes: None,
        })
    }

    /// An empty reply of `speaker` and its generation, with `line` waiting behind it. None: not in
    /// the group (any more).
    fn prepare_speaker(&mut self, chat_id: i64, speaker: i64, line: &VecDeque<i64>, tx: &broadcast::Sender<String>) -> Res<Option<Prepared>> {
        let Some(group) = self.store.group(chat_id)? else { return Ok(None) };
        let Some(source) = self.group_source(chat_id, &group, speaker, None)? else { return Ok(None) };
        // The empty reply comes last: a storage error before it leaves nothing behind.
        let prepared = self.group_job(chat_id, &group, speaker, Kind::Reply, String::new(), source)?;
        let reply = self.store.add_reply(chat_id, Some(speaker))?;
        let waiting: Vec<i64> = line.iter().copied().filter(|&id| group.member(id).is_some()).collect();
        let _ = tx.send(json!({ "type": "assistant_start", "chat_id": chat_id, "id": reply.id, "character_id": speaker, "waiting": waiting }).to_string());
        Ok(Some(prepared.into_message(reply.id)))
    }

    /// `prepare_last` for a group: the last reply, whoever wrote it and whatever stands before
    /// it, from the very prompt it was written from. Err = error code.
    pub(super) fn prepare_last_of_group(&self, chat_id: i64, group: &Group, last: &Msg, again: bool) -> Result<Prepared, &'static str> {
        if last.role != "assistant" {
            return Err("not_reply");
        }
        let speaker = last.character_id.ok_or("not_member")?;
        let source = self.group_source(chat_id, group, speaker, Some(last.id)).map_err(storage_err)?.ok_or("not_member")?;
        let (kind, start) = if again { (Kind::Variant, String::new()) } else { (Kind::Continue { base: last.content.len() }, last.content.clone()) };
        self.group_job(chat_id, group, speaker, kind, start, source).map(|p| p.into_message(last.id)).map_err(storage_err)
    }
}

impl Hub {
    /// Stores the user's message and lets the figures answer that the group's mode picks.
    pub(super) fn send_to_group(self: &Arc<Self>, mut g: MutexGuard<'_, Inner>, chat_id: i64, group: &Group, text: &str) -> Result<(), &'static str> {
        let members: Vec<Member> = group.members.iter().map(|m| Member { id: m.character_id, name: m.name.clone(), muted: m.muted }).collect();
        let spoken: Vec<i64> = g.store.messages(chat_id).map_err(storage_err)?.iter().filter_map(|m| m.character_id).collect();
        let line = group::speakers(Mode::parse(&group.mode).unwrap_or_default(), &members, text, &spoken);
        let persona = g.store.chat_persona(chat_id).map_err(storage_err)?;
        let message = g.store.add_user_message(chat_id, text, persona.id).map_err(storage_err)?;
        let _ = self.tx.send(json!({ "type": "message", "chat_id": chat_id, "message": message }).to_string());
        self.log.write(Entry::new(Level::Info, "chat", "generate", "message to a group").chat(chat_id).data(json!({
            "user_message_id": message.id, "user_chars": text.chars().count(), "mode": group.mode, "speakers": line.len(),
        })));
        if line.is_empty() {
            // Nobody answers by itself: the chat waits for the user to pick a figure, and the
            // model for them.
            lock(&self.side).displace_auto();
            self.show(&g, chat_id);
            return Ok(());
        }
        self.speak_next(g, chat_id, line.into());
        Ok(())
    }

    /// Starts the first of `line` that is still in the group; the others wait in its generation.
    /// The model is free (checked under the lock that is handed over). Answers whether one started.
    pub(super) fn speak_next(self: &Arc<Self>, mut g: MutexGuard<'_, Inner>, chat_id: i64, mut line: VecDeque<i64>) -> bool {
        while let Some(speaker) = line.pop_front() {
            match g.prepare_speaker(chat_id, speaker, &line, &self.tx) {
                Ok(Some(mut prepared)) => {
                    prepared.next = line;
                    self.start(g, chat_id, prepared);
                    return true;
                }
                Ok(None) => {}
                Err(e) => {
                    self.log.write(Entry::new(Level::Error, "chat", "generate", format!("next figure not started: {e}")).chat(chat_id).character(speaker));
                    break;
                }
            }
        }
        // Nobody left to write: every device shows the chat as it is.
        self.show(&g, chat_id);
        false
    }

    fn show(&self, g: &Inner, chat_id: i64) {
        match g.snapshot(chat_id) {
            Ok(Some(snapshot)) => drop(self.tx.send(snapshot)),
            Ok(None) => {}
            Err(e) => eprintln!("storage error: {e}"),
        }
        let _ = self.tx.send(json!({ "type": "library" }).to_string());
    }

    /// Lets one member write next, with or without a new message of the user; a muted one too.
    /// Err = error code: `chat_missing`, `not_group`, `not_member`, `busy`, `benchmark`, `storage`.
    pub fn speak(self: &Arc<Self>, chat_id: i64, character_id: i64) -> Result<(), &'static str> {
        let r = self.speak_inner(chat_id, character_id);
        if let Err(code) = r {
            self.log.write(Entry::new(Level::Warn, "chat", "generate", format!("speak refused: {code}")).chat(chat_id));
        }
        r
    }

    fn speak_inner(self: &Arc<Self>, chat_id: i64, character_id: i64) -> Result<(), &'static str> {
        let g = lock(&self.inner);
        let group = group_in(&g, chat_id)?;
        if group.member(character_id).is_none() {
            return Err("not_member");
        }
        self.free(&g)?;
        self.speak_next(g, chat_id, VecDeque::from([character_id]));
        Ok(())
    }

    /// The group of a chat. Err: `chat_missing`, `not_group`, `storage`.
    pub fn group(&self, chat_id: i64) -> Result<Group, &'static str> {
        group_in(&lock(&self.inner), chat_id)
    }

    /// A new group of these characters (the first one opens it with its greetings, if asked).
    /// Err: `group_size`, `character_missing`, `storage`.
    pub fn create_group(&self, character_ids: &[i64], title: &str, mode: Mode, greeting: bool) -> Result<i64, &'static str> {
        let ids = members_of(character_ids.iter().copied())?;
        let mut g = lock(&self.inner);
        all_there(&g, &ids)?;
        // The greetings speak to the persona the chat will play with, which is known once it is there.
        let greetings = if greeting {
            let main = g.store.character(ids[0]).map_err(storage_err)?.ok_or("character_missing")?;
            let persona = g.store.persona_for_new_chat(ids[0]).map_err(storage_err)?;
            prompt::greetings(&main.card, &persona.name)
        } else {
            vec![]
        };
        let chat_id = g.store.create_group(&ids, title, mode.as_str(), &greetings).map_err(storage_err)?;
        let _ = self.tx.send(json!({ "type": "library" }).to_string());
        self.log.write(Entry::new(Level::Info, "chat", "group", "group created").chat(chat_id).data(json!({ "members": ids.len(), "mode": mode.as_str() })));
        Ok(chat_id)
    }

    /// Sets the members (id, muted) in this order, and the mode (None: as it was). Err: `busy`
    /// while the model writes in the group, `chat_missing`, `not_group`, `group_size`,
    /// `character_missing`, `storage`.
    pub fn set_group(&self, chat_id: i64, mode: Option<Mode>, members: &[(i64, bool)]) -> Result<Group, &'static str> {
        let ids = members_of(members.iter().map(|m| m.0))?;
        let mut g = lock(&self.inner);
        let group = group_in(&g, chat_id)?;
        all_there(&g, &ids)?;
        let mode = mode.map_or(group.mode, |m| m.as_str().to_string());
        let muted = |id: i64| members.contains(&(id, true));
        let members: Vec<(i64, bool)> = ids.iter().map(|&id| (id, muted(id))).collect();
        self.change_chat(&mut g, chat_id, |store| store.set_group(chat_id, &mode, &members))?;
        self.log.write(Entry::new(Level::Info, "chat", "group", "group changed").chat(chat_id).data(json!({ "members": members.len(), "mode": mode })));
        group_in(&g, chat_id)
    }
}

fn group_in(g: &Inner, chat_id: i64) -> Result<Group, &'static str> {
    if g.store.chat_character(chat_id).map_err(storage_err)?.is_none() {
        return Err("chat_missing");
    }
    g.store.group(chat_id).map_err(storage_err)?.ok_or("not_group")
}

/// The ids, each once, in their order. Err(`group_size`): too few or too many.
fn members_of(ids: impl Iterator<Item = i64>) -> Result<Vec<i64>, &'static str> {
    let mut seen = HashSet::new();
    let ids: Vec<i64> = ids.filter(|id| seen.insert(*id)).collect();
    if !(group::MIN_MEMBERS..=group::MAX_MEMBERS).contains(&ids.len()) {
        return Err("group_size");
    }
    Ok(ids)
}

fn all_there(g: &Inner, ids: &[i64]) -> Result<(), &'static str> {
    for id in ids {
        if g.store.character(*id).map_err(storage_err)?.is_none() {
            return Err("character_missing");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::tests::{chatml_turns, render};
    use crate::logs::Logger;
    use crate::store::tests::{sample, temp_store};
    use serde_json::Value;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::Duration;

    type Got = Arc<Mutex<Vec<Value>>>;

    /// A llama-server that answers its completions with `script`, one text each (the last one
    /// again and again). `HANG` never answers, `FAIL` answers 500. Returns the completion bodies.
    async fn llama(script: &'static [&'static str]) -> (String, Got) {
        use axum::http::StatusCode;
        use axum::routing::post;
        let got: Got = Arc::default();
        let seen = got.clone();
        let app = axum::Router::new()
            .route("/apply-template", post(|axum::Json(v): axum::Json<Value>| async move { axum::Json(json!({ "prompt": render(&v, true) })) }))
            .route(
                "/completion",
                post(move |axum::Json(v): axum::Json<Value>| async move {
                    let n = {
                        let mut all = seen.lock().unwrap();
                        all.push(v);
                        all.len()
                    };
                    match script[(n - 1).min(script.len() - 1)] {
                        "HANG" => std::future::pending().await,
                        "FAIL" => (StatusCode::INTERNAL_SERVER_ERROR, String::new()),
                        // In small pieces, as a model writes: the name arrives in parts.
                        text => {
                            let chars: Vec<char> = text.chars().collect();
                            let mut body: String = chars
                                .chunks(3)
                                .map(|c| format!("data: {}\n\n", json!({ "content": c.iter().collect::<String>(), "stop": false })))
                                .collect();
                            body.push_str("data: {\"content\":\"\",\"stop\":true,\"timings\":{\"prompt_n\":2,\"cache_n\":40,\"predicted_n\":3,\"predicted_per_second\":10.0}}\n\n");
                            (StatusCode::OK, body)
                        }
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, got)
    }

    struct Fixture {
        hub: Arc<Hub>,
        dir: PathBuf,
        got: Got,
        chat: i64,
        /// Mara, Jon, Ida.
        ids: [i64; 3],
        rx: broadcast::Receiver<String>,
    }

    impl Fixture {
        async fn new(mode: Mode, script: &'static [&'static str]) -> Fixture {
            let (url, got) = llama(script).await;
            let (mut store, dir) = temp_store();
            let mut add = |name: &str| {
                let card = json!({ "name": name, "description": format!("{name} ist erwachsen. {{{{char}}}} trinkt Tee."), "first_mes": format!("{name} winkt.") });
                store.add_character(&sample(&card.to_string()), None).unwrap().id
            };
            let ids = [add("Mara"), add("Jon"), add("Ida")];
            let hub = Arc::new(Hub::new(store, url, Logger::start(&dir)));
            let chat = hub.create_group(&ids, "Runde", mode, false).unwrap();
            let (_, rx) = hub.open_view(chat).unwrap().unwrap();
            Fixture { hub, dir, got, chat, ids, rx }
        }

        async fn event(&mut self) -> Value {
            let text = tokio::time::timeout(Duration::from_secs(20), self.rx.recv()).await.expect("an event").unwrap();
            serde_json::from_str(&text).unwrap()
        }

        /// The events up to the first of this type.
        async fn until(&mut self, kind: &str) -> Vec<Value> {
            let mut all = vec![];
            loop {
                all.push(self.event().await);
                if all.last().unwrap()["type"] == kind {
                    return all;
                }
            }
        }

        /// The events until the last figure in line is done.
        async fn round(&mut self) -> Vec<Value> {
            let mut all = vec![];
            loop {
                all.extend(self.until("done").await);
                if all.last().unwrap()["queued"] == 0 {
                    return all;
                }
            }
        }

        /// (writer, text) of the whole chat.
        fn messages(&self) -> Vec<(Option<i64>, String)> {
            self.hub.store(|s| s.messages(self.chat)).unwrap().into_iter().map(|m| (m.character_id, m.content.trim().to_string())).collect()
        }

        fn last_id(&self) -> i64 {
            self.hub.store(|s| s.messages(self.chat)).unwrap().last().unwrap().id
        }

        fn prompts(&self) -> Vec<String> {
            self.got.lock().unwrap().iter().map(|v| v["prompt"].as_str().unwrap().to_string()).collect()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn all(ids: [i64; 3]) -> Vec<(i64, bool)> {
        ids.iter().map(|&id| (id, false)).collect()
    }

    #[tokio::test]
    async fn everyone_answers_in_order_and_reads_the_others() {
        let mut f = Fixture::new(Mode::Order, &[" Mara: Guten Tag.", " Servus."]).await;
        let [mara, jon, ida] = f.ids;
        f.hub.set_group(f.chat, None, &[(mara, false), (jon, false), (ida, true)]).unwrap();
        f.hub.send(f.chat, "Hallo ihr.".into()).unwrap();
        let events = f.round().await;
        let starts: Vec<i64> = events.iter().filter(|e| e["type"] == "assistant_start").map(|e| e["character_id"].as_i64().unwrap()).collect();
        assert_eq!(starts, [mara, jon]);
        let waiting: Vec<&Value> = events.iter().filter(|e| e["type"] == "assistant_start").map(|e| &e["waiting"]).collect();
        assert_eq!(waiting, [&json!([jon]), &json!([])]);
        // The next figure starts right after the one before: nothing in between but the events.
        let queued: Vec<i64> = events.iter().filter(|e| e["type"] == "done").map(|e| e["queued"].as_i64().unwrap()).collect();
        assert_eq!(queued, [1, 0]);
        // The repeated name is gone, on screen as well.
        assert_eq!(f.messages(), [(None, "Hallo ihr.".into()), (Some(mara), "Guten Tag.".into()), (Some(jon), "Servus.".into())]);
        assert!(events.iter().filter(|e| e["type"] == "token").all(|e| !e["text"].as_str().unwrap().contains("Mara")));

        let prompts = f.prompts();
        assert!(prompts[0].ends_with("Mara:"), "{}", prompts[0]);
        assert!(prompts[1].ends_with("Jon:"), "{}", prompts[1]);
        let (first, second) = (chatml_turns(&prompts[0]), chatml_turns(&prompts[1]));
        assert_eq!(first[0], second[0], "the head does not depend on who writes");
        for name in ["Mara", "Jon", "Ida"] {
            assert!(first[0].1.contains(&format!("{name} trinkt Tee.")), "{}", first[0].1);
        }
        let roles: Vec<&str> = second.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user", "assistant"]);
        assert_eq!(second[2].1, "Mara: Guten Tag.");
        let stop: Vec<String> = serde_json::from_value(f.got.lock().unwrap()[0]["stop"].clone()).unwrap();
        assert!(stop.contains(&"\nJon:".into()) && stop.contains(&"\nIda:".into()) && !stop.contains(&"\nMara:".into()), "{stop:?}");
    }

    #[tokio::test]
    async fn stop_ends_the_whole_line_and_nothing_gets_in_between() {
        let mut f = Fixture::new(Mode::Order, &["HANG"]).await;
        f.hub.send(f.chat, "Hallo.".into()).unwrap();
        f.until("assistant_start").await;
        assert_eq!(f.hub.send(f.chat, "Noch was.".into()), Err("busy"));
        assert_eq!(f.hub.speak(f.chat, f.ids[1]), Err("busy"));
        assert_eq!(f.hub.set_group(f.chat, None, &all(f.ids)).err(), Some("busy"));
        f.hub.stop();
        let done = f.round().await.pop().unwrap();
        assert_eq!(done["queued"], 0);
        assert!(!f.hub.generating());
        assert_eq!(f.messages(), [(None, "Hallo.".into())]);
        assert!(f.got.lock().unwrap().len() <= 1);
    }

    #[tokio::test]
    async fn an_error_ends_the_line_and_an_empty_reply_does_not() {
        let mut f = Fixture::new(Mode::Order, &["FAIL", "", " Da.", " Auch."]).await;
        let [_, jon, ida] = f.ids;
        f.hub.send(f.chat, "Hallo.".into()).unwrap();
        f.round().await;
        assert!(!f.hub.generating());
        assert_eq!(f.messages(), [(None, "Hallo.".into())]);
        assert_eq!(f.got.lock().unwrap().len(), 1);

        // Mara says nothing: no empty message stays, the others still answer.
        f.hub.send(f.chat, "Und jetzt?".into()).unwrap();
        f.round().await;
        assert_eq!(f.messages()[1..], [(None, "Und jetzt?".into()), (Some(jon), "Da.".into()), (Some(ida), "Auch.".into())]);
    }

    #[tokio::test]
    async fn the_last_figure_is_written_again_from_its_own_prompt() {
        let mut f = Fixture::new(Mode::Order, &[" Eins.", " Zwei.", " Drei.", " Jon: Vier.", " Weiter."]).await;
        let [mara, jon, ida] = f.ids;
        f.hub.set_group(f.chat, None, &[(mara, false), (jon, false), (ida, true)]).unwrap();
        f.hub.send(f.chat, "Hallo.".into()).unwrap();
        f.round().await;
        let last = f.last_id();
        f.hub.regenerate(last).unwrap();
        f.round().await;
        f.hub.regenerate(last).unwrap();
        f.round().await;
        f.hub.continue_reply(last).unwrap();
        f.round().await;
        let prompts = f.prompts();
        assert_eq!(prompts[2], prompts[1]);
        assert_eq!(prompts[3], prompts[1]);
        assert_eq!(prompts[4], format!("{} Vier.", prompts[1]));
        let messages = f.messages();
        assert_eq!(messages[1], (Some(mara), "Eins.".into()));
        assert_eq!(messages[2], (Some(jon), "Vier. Weiter.".into()));
        let swipes = f.hub.store(|s| s.message_swipes(last)).unwrap().unwrap().0;
        assert_eq!(swipes.len(), 3, "{swipes:?}");
        // Only the last reply of the chat, and only a reply.
        let first = f.hub.store(|s| s.messages(f.chat)).unwrap()[0].id;
        assert_eq!(f.hub.regenerate(first), Err("not_last"));
    }

    #[tokio::test]
    async fn manual_waits_for_the_user_to_pick_a_figure() {
        let mut f = Fixture::new(Mode::Manual, &[" Ja.", " Nein."]).await;
        let [_, jon, ida] = f.ids;
        f.hub.send(f.chat, "Jon, bist du da?".into()).unwrap();
        let history = f.until("history").await.pop().unwrap();
        assert_eq!(history["chat"]["title"], "Runde");
        assert_eq!(history["group"]["mode"], "manual");
        assert_eq!(history["group"]["members"].as_array().unwrap().len(), 3);
        assert!(!f.hub.generating());
        // One after the other without a new message, a muted one as well.
        f.hub.set_group(f.chat, None, &[(f.ids[0], false), (jon, false), (ida, true)]).unwrap();
        f.hub.speak(f.chat, jon).unwrap();
        f.round().await;
        f.hub.speak(f.chat, ida).unwrap();
        f.round().await;
        assert_eq!(f.messages()[1..], [(Some(jon), "Ja.".into()), (Some(ida), "Nein.".into())]);
        let turns = chatml_turns(&f.prompts()[1]);
        assert_eq!(turns[turns.len() - 3].1, "Jon: Ja.");
        assert!(turns[turns.len() - 2].1.starts_with(group::CUE), "{turns:?}");
        assert_eq!(f.hub.speak(f.chat, 999), Err("not_member"));
        assert_eq!(f.hub.speak(999, jon), Err("chat_missing"));
        let single = f.hub.open_chat(jon, true).unwrap().unwrap();
        assert_eq!(f.hub.speak(single, jon), Err("not_group"));
    }

    #[tokio::test]
    async fn auto_lets_the_named_ones_answer_else_the_quietest() {
        let mut f = Fixture::new(Mode::Auto, &[" Ja."]).await;
        let [mara, jon, ida] = f.ids;
        f.hub.send(f.chat, "Ida und Jon, was meint ihr?".into()).unwrap();
        f.round().await;
        f.hub.send(f.chat, "Hm.".into()).unwrap();
        f.round().await;
        f.hub.send(f.chat, "Hm!".into()).unwrap();
        f.round().await;
        let writers: Vec<i64> = f.messages().into_iter().filter_map(|m| m.0).collect();
        assert_eq!(writers, [ida, jon, mara, ida]);
    }

    #[tokio::test]
    async fn who_left_stays_readable_and_the_chat_goes_on() {
        let mut f = Fixture::new(Mode::Order, &[" Eins.", " Zwei.", " Drei.", " Vier."]).await;
        let [mara, jon, ida] = f.ids;
        f.hub.send(f.chat, "Hallo.".into()).unwrap();
        f.round().await;
        // Ida leaves, her reply stays hers; nobody writes it again.
        let group = f.hub.set_group(f.chat, None, &[(jon, false), (mara, false)]).unwrap();
        assert_eq!(group.members.iter().map(|m| m.character_id).collect::<Vec<_>>(), [jon, mara]);
        assert_eq!(group.name_of(ida), Some("Ida"));
        assert_eq!(f.hub.regenerate(f.last_id()), Err("not_member"));
        assert_eq!(f.hub.speak(f.chat, ida), Err("not_member"));
        // Mara's character is deleted: the chat goes on with Jon.
        f.hub.store(|s| s.set_deleted(mara, true)).unwrap();
        f.hub.send(f.chat, "Und?".into()).unwrap();
        f.round().await;
        let messages = f.messages();
        assert_eq!(messages[1..4].iter().map(|m| m.0.unwrap()).collect::<Vec<_>>(), [mara, jon, ida]);
        assert_eq!(messages[5].0, Some(jon));
        assert_eq!(messages.len(), 6);
        let prompt = f.prompts().pop().unwrap();
        for line in ["Mara: Eins.", "Jon: Zwei.", "Ida: Drei."] {
            assert!(prompt.contains(line), "{line}: {prompt}");
        }
        assert!(!prompt.contains("Mara trinkt Tee."));
        // Too few, too many of the same, an unknown one.
        assert_eq!(f.hub.set_group(f.chat, None, &[(jon, false), (jon, false)]).err(), Some("group_size"));
        assert_eq!(f.hub.set_group(f.chat, None, &[(jon, false), (999, false)]).err(), Some("character_missing"));
        assert_eq!(f.hub.create_group(&(1..=9).collect::<Vec<_>>(), "", Mode::Auto, true), Err("group_size"));
    }

    #[tokio::test]
    async fn fork_rewind_edit_and_export_keep_the_writers() {
        let mut f = Fixture::new(Mode::Order, &[" Eins.", " Zwei.", " Drei."]).await;
        let [mara, jon, ida] = f.ids;
        f.hub.send(f.chat, "Hallo.".into()).unwrap();
        f.round().await;
        let ids: Vec<i64> = f.hub.store(|s| s.messages(f.chat)).unwrap().iter().map(|m| m.id).collect();
        f.hub.edit_message(ids[1], "Eins, geändert.").unwrap();

        let fork = f.hub.fork(ids[2], "Zweig").unwrap();
        let copy: Vec<_> = f.hub.store(|s| s.messages(fork)).unwrap().into_iter().map(|m| m.character_id).collect();
        assert_eq!(copy, [None, Some(mara), Some(jon)]);
        let group = f.hub.group(fork).unwrap();
        assert_eq!(group.mode, "order");
        assert_eq!(group.members.iter().map(|m| m.character_id).collect::<Vec<_>>(), [mara, jon, ida]);

        let names: Vec<Value> = f.hub.store(|s| s.export_lines(f.chat)).unwrap().iter().map(|l| json!(l.name)).collect();
        assert_eq!(names[1..], [json!("Mara"), json!("Jon"), json!("Ida")]);

        f.hub.rewind(ids[2]).unwrap();
        assert_eq!(f.messages().into_iter().map(|m| m.0).collect::<Vec<_>>(), [None, Some(mara)]);
        f.hub.undo_rewind(f.chat).unwrap();
        assert_eq!(f.messages()[1..].iter().map(|m| m.0.unwrap()).collect::<Vec<_>>(), [mara, jon, ida]);
        // A figure opens its own chat, not the group it is in.
        let single = f.hub.open_chat(mara, false).unwrap().unwrap();
        assert!(single != f.chat && single != fork);
    }

    /// A chat with one figure sends exactly the prompt it sent before there were groups.
    #[tokio::test]
    async fn a_single_chat_keeps_its_prompt_byte_for_byte() {
        let mut f = Fixture::new(Mode::Order, &[" Ja."]).await;
        f.chat = f.hub.open_chat(f.ids[0], true).unwrap().unwrap();
        f.hub.send(f.chat, "Hallo Mara.".into()).unwrap();
        let events = f.round().await;
        assert_eq!(events.iter().find(|e| e["type"] == "assistant_start").unwrap()["character_id"], f.ids[0]);
        let body = f.got.lock().unwrap()[0].clone();
        assert_eq!(body["prompt"], SINGLE_PROMPT);
        assert_eq!(f.messages().into_iter().map(|m| m.0).collect::<Vec<_>>(), [None, None, None]);
        let (view, _) = f.hub.open_view(f.chat).unwrap().unwrap();
        assert!(serde_json::from_str::<Value>(&view).unwrap()["group"].is_null());
    }

    const SINGLE_PROMPT: &str = "<|im_start|>system
Du schreibst ein fiktives Rollenspiel. Du spielst Mara sowie alle Nebenfiguren und erzählst die Welt. Der Nutzer spielt User.

Regeln:
- Bleib in der Figur. Schreibe nie Handlungen, Gedanken oder wörtliche Rede für User.
- Zeigen statt erzählen: Handlung, Sinneseindrücke und wörtliche Rede statt Zusammenfassung.
- Treibe die Szene voran und wiederhole dich nicht. Kein Kommentar außerhalb der Geschichte.
- Wörtliche Rede in Anführungszeichen, Gedanken *kursiv*, Erzählung als Fließtext.
- Schreibe in der Sprache, in der der Nutzer schreibt (Standard: Deutsch).


# Figur: Mara

Mara ist erwachsen. Mara trinkt Tee.<|im_end|>
<|im_start|>user
(Die Szene beginnt.)<|im_end|>
<|im_start|>assistant
Mara winkt.<|im_end|>
<|im_start|>user
Hallo Mara.

[Anweisung für diese Antwort: Länge: etwa 410 Wörter, höchstens 480. Hör mit einem vollständigen Satz auf, nicht mitten im Gedanken.]<|im_end|>
<|im_start|>assistant
";
}
