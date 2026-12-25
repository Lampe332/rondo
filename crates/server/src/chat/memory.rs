//! What a chat remembers beyond the context: the summary of the messages that no longer fit
//! (written by the model, by itself in a pause or on request), the facts and the director's note.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use rp_core::group;
use rp_core::memory::{self as remember, SUMMARY_CHARS, SUMMARY_TOKENS};
use rp_core::prompt::{Language, Role};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::side::{SideJob, SideKind};
use super::{lock, storage_err, Fitted, Hub, Inner, CONTEXT_MARGIN};
use crate::logs::{Entry, Level};
use crate::store::{Res, FACTS_MAX, FACT_MAX, NOTE_MAX};

/// Context to plan with when neither the model server nor its profile says one.
const CTX_FALLBACK: usize = 4096;
/// Most tokens of messages read in one step, so that a step stays short on a large context.
const STEP_TOKENS: usize = 6000;
/// First guess of how much text a token holds; every step corrects it.
const CHARS_PER_TOKEN: f64 = 3.0;

/// What the user changes; a missing field stays as it is.
#[derive(Default, Deserialize)]
pub struct MemoryEdit {
    summary: Option<String>,
    auto: Option<bool>,
    note: Option<String>,
}

/// Which messages go into the summary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// What fell out of the context and is not covered yet.
    Dropped,
    /// Everything since the summary.
    New,
    /// The whole chat, starting over.
    Full,
}

/// One summary to write.
struct Work {
    chat_id: i64,
    lang: Language,
    char_name: String,
    user_name: String,
    old: String,
    /// The messages as lines of the passage, each with its message.
    lines: VecDeque<(Option<i64>, String)>,
    messages: usize,
    ctx_hint: Option<u64>,
    /// Keep every step, not only the finished summary.
    keep_steps: bool,
}

impl Inner {
    /// What there is to summarise in this chat; None: nothing, or no such chat.
    fn memory_work(&self, chat_id: i64, scope: Scope) -> Res<Option<Work>> {
        let memory = self.store.memory(chat_id)?;
        let from = if scope == Scope::Full { 0 } else { memory.upto.unwrap_or(0) };
        let upto = match (scope, memory.dropped_upto) {
            (Scope::Dropped, None) => return Ok(None),
            (Scope::Dropped, Some(d)) if !memory.auto || d <= from => return Ok(None),
            (Scope::Dropped, Some(d)) => d,
            _ => i64::MAX,
        };
        let Some(source) = self.source(chat_id, None)? else { return Ok(None) };
        let figures = source.figures();
        let mut turns: Vec<_> = source.ids.iter().copied().zip(source.turns).collect();
        // In a group the turns name their writers already, and a cue is no message.
        let grouped = source.group.is_some();
        if grouped {
            turns.retain(|(_, t)| !group::is_cue(t));
        }
        // The last reply can still be written again or written on.
        if scope != Scope::Dropped && turns.last().is_some_and(|(_, t)| t.role == Role::Assistant) {
            turns.pop();
        }
        let lines: VecDeque<_> = turns
            .iter()
            .filter(|(id, t)| *id > from && *id <= upto && !t.content.trim().is_empty())
            .map(|(id, t)| {
                let name = if t.role == Role::User { &source.user_name } else { &figures };
                (Some(*id), if grouped { t.content.trim().to_string() } else { remember::line(name, &t.content) })
            })
            .collect();
        if lines.is_empty() {
            return Ok(None);
        }
        Ok(Some(Work {
            chat_id,
            lang: source.lang,
            char_name: figures,
            user_name: source.user_name,
            old: if scope == Scope::Full { String::new() } else { memory.summary },
            messages: lines.len(),
            lines,
            ctx_hint: self.ctx_hint()?,
            keep_steps: scope != Scope::Full,
        }))
    }
}

/// Takes the lines for one step off the front, at most about `chars` long. A message longer than
/// that is taken in parts; only its last part carries its id. Answers the passage's lines.
fn take_lines(lines: &mut VecDeque<(Option<i64>, String)>, chars: usize) -> Vec<(Option<i64>, String)> {
    let mut taken = vec![];
    let mut size = 0;
    while let Some((id, line)) = lines.pop_front() {
        let len = line.chars().count() + 1;
        if size + len <= chars {
            size += len;
            taken.push((id, line));
            continue;
        }
        if !taken.is_empty() {
            lines.push_front((id, line));
            break;
        }
        let mut parts = remember::split_text(&line, chars);
        let first = if parts.is_empty() { String::new() } else { parts.remove(0) };
        let last = parts.len();
        if last == 0 {
            taken.push((id, first));
            break;
        }
        for (i, part) in parts.into_iter().enumerate().rev() {
            lines.push_front((id.filter(|_| i + 1 == last), part));
        }
        taken.push((None, first));
        break;
    }
    taken
}

impl Hub {
    /// How long a chat rests before its summary is written, for tests.
    #[cfg(test)]
    pub(super) fn with_memory_quiet(mut self, quiet: std::time::Duration) -> Self {
        self.memory_quiet = quiet;
        self
    }

    /// The memory of a chat as the API shows it.
    pub(super) fn memory_state(&self, g: &Inner, chat_id: i64) -> Res<Value> {
        let m = g.store.memory(chat_id)?;
        Ok(json!({
            "summary": m.summary, "upto_message_id": m.upto, "auto": m.auto, "facts": m.facts, "note": m.note,
            "dropped_turns": m.dropped, "writing": lock(&self.side).writes_memory(chat_id), "edited": m.edited, "updated_at": m.updated_at,
        }))
    }

    /// Tells every device the memory of a chat (`error`: the summary could not be written).
    pub(super) fn send_memory(&self, g: &Inner, chat_id: i64, error: Option<&str>) {
        let Ok(mut state) = self.memory_state(g, chat_id).map_err(storage_err) else { return };
        state["type"] = "memory".into();
        state["chat_id"] = chat_id.into();
        if let Some(code) = error {
            state["error"] = code.into();
        }
        let _ = self.tx.send(state.to_string());
    }

    /// Err = error code (also for the calls below).
    pub fn memory(&self, chat_id: i64) -> Result<Value, &'static str> {
        let g = lock(&self.inner);
        g.has_chat(chat_id)?;
        self.memory_state(&g, chat_id).map_err(storage_err)
    }

    /// Changes one chat's memory in the store and tells it everyone.
    fn change_memory(&self, g: &mut Inner, chat_id: i64, f: impl FnOnce(&mut Inner) -> Res<()>) -> Result<Value, &'static str> {
        f(g).map_err(storage_err)?;
        self.send_memory(g, chat_id, None);
        self.memory_state(g, chat_id).map_err(storage_err)
    }

    pub fn edit_memory(self: &Arc<Self>, chat_id: i64, edit: MemoryEdit) -> Result<Value, &'static str> {
        let summary = edit.summary.as_deref().map(str::trim);
        let note = edit.note.as_deref().map(str::trim);
        if summary.is_some_and(|s| s.chars().count() > SUMMARY_CHARS) || note.is_some_and(|n| n.chars().count() > NOTE_MAX) {
            return Err("too_long");
        }
        let mut g = lock(&self.inner);
        g.has_chat(chat_id)?;
        if summary.is_some() {
            lock(&self.side).leave_memory(Some(chat_id))?;
        }
        if edit.auto == Some(false) {
            lock(&self.side).stop(|kind| kind == SideKind::Memory { chat_id, auto: true });
        }
        let state = self.change_memory(&mut g, chat_id, |g| {
            if let Some(text) = summary {
                g.store.edit_summary(chat_id, text)?;
            }
            if let Some(on) = edit.auto {
                g.store.set_memory_auto(chat_id, on)?;
            }
            if let Some(text) = note {
                g.store.set_memory_note(chat_id, text)?;
            }
            Ok(())
        })?;
        drop(g);
        if edit.auto == Some(true) {
            let this = self.clone();
            tokio::spawn(async move { this.auto_summary(chat_id).await });
        }
        Ok(state)
    }

    pub fn add_fact(&self, chat_id: i64, text: &str) -> Result<Value, &'static str> {
        let text = fact_text(text)?;
        let mut g = lock(&self.inner);
        g.has_chat(chat_id)?;
        if g.store.memory(chat_id).map_err(storage_err)?.facts.len() >= FACTS_MAX {
            return Err("facts_full");
        }
        self.change_memory(&mut g, chat_id, |g| g.store.add_fact(chat_id, &text).map(|_| ()))
    }

    pub fn edit_fact(&self, id: i64, text: &str) -> Result<Value, &'static str> {
        let text = fact_text(text)?;
        let mut g = lock(&self.inner);
        let chat_id = g.store.fact_chat(id).map_err(storage_err)?.ok_or("fact_missing")?;
        self.change_memory(&mut g, chat_id, |g| g.store.edit_fact(id, &text))
    }

    pub fn delete_fact(&self, id: i64) -> Result<Value, &'static str> {
        let mut g = lock(&self.inner);
        let chat_id = g.store.fact_chat(id).map_err(storage_err)?.ok_or("fact_missing")?;
        self.change_memory(&mut g, chat_id, |g| g.store.delete_fact(id))
    }

    /// Writes the summary on request: with what came since the last one, or (`full`) all anew.
    /// Runs in the background and holds the one generation slot until it is done.
    pub async fn write_memory(self: &Arc<Self>, chat_id: i64, full: bool) -> Result<(), &'static str> {
        let (job, work) = {
            let g = lock(&self.inner);
            g.has_chat(chat_id)?;
            self.free(&g)?;
            let scope = if full { Scope::Full } else { Scope::New };
            let work = g.memory_work(chat_id, scope).map_err(storage_err)?.ok_or("nothing_new")?;
            (self.side_take(&g, SideKind::Memory { chat_id, auto: false })?, work)
        };
        if !self.model_there().await {
            return Err("no_model");
        }
        self.send_memory(&lock(&self.inner), chat_id, None);
        let this = self.clone();
        tokio::spawn(async move { this.run_memory(job, work, false).await });
        Ok(())
    }

    pub fn stop_memory(&self, chat_id: i64) {
        let g = lock(&self.inner);
        lock(&self.side).stop(|kind| matches!(kind, SideKind::Memory { chat_id: id, .. } if id == chat_id));
        self.send_memory(&g, chat_id, None);
    }

    /// After a reply: summarises what fell out of the context, once the chat rests and only if
    /// the model is there anyway.
    pub(super) async fn auto_summary(self: &Arc<Self>, chat_id: i64) {
        let replies = lock(&self.side).replies();
        tokio::time::sleep(self.memory_quiet).await;
        let unloaded = lock(&self.idle).unloaded;
        if unloaded || self.engine_status().await != "ready" {
            return;
        }
        let (job, work) = {
            let g = lock(&self.inner);
            let calm = {
                let side = lock(&self.side);
                side.replies() == replies && !side.working()
            };
            if !calm {
                return;
            }
            let Ok(Some(work)) = g.memory_work(chat_id, Scope::Dropped).map_err(storage_err) else { return };
            let Ok(job) = self.side_take(&g, SideKind::Memory { chat_id, auto: true }) else { return };
            self.send_memory(&g, chat_id, None);
            (job, work)
        };
        self.run_memory(job, work, true).await;
    }

    async fn run_memory(self: &Arc<Self>, job: SideJob, work: Work, auto: bool) {
        let started = Instant::now();
        let (chat_id, messages) = (work.chat_id, work.messages);
        let result = tokio::select! {
            biased;
            _ = job.cancelled() => None,
            r = self.summarise(&job, work) => Some(r),
        };
        let g = lock(&self.inner);
        // Whoever took the slot meanwhile ended this job, whatever it answered last.
        let result = result.filter(|_| job.holds());
        drop(job);
        let (level, text, steps, error) = match &result {
            None => (Level::Info, "summary stopped".to_string(), None, None),
            Some(Ok(steps)) => (Level::Info, "summary written".to_string(), Some(*steps), None),
            Some(Err(e)) => (Level::Warn, format!("summary failed: {e}"), None, Some("summary_failed")),
        };
        self.log.write(
            Entry::new(level, "chat", "memory", text)
                .chat(chat_id)
                .data(json!({ "auto": auto, "messages": messages, "steps": steps, "ms": started.elapsed().as_millis() as u64 })),
        );
        self.send_memory(&g, chat_id, error);
    }

    /// Reads the messages step by step, each together with the summary so far, and keeps the
    /// result. Every prompt fits the context. Answers the number of steps.
    async fn summarise(&self, job: &SideJob, mut work: Work) -> Result<usize, String> {
        if !self.model_ready().await {
            return Err("no_model".to_string());
        }
        let ctx = self.props().await.and_then(|p| crate::engine::model::from_props(&p).1).or(work.ctx_hint);
        let n_ctx = ctx.and_then(|n| usize::try_from(n).ok()).filter(|n| *n > 0).unwrap_or(CTX_FALLBACK);
        let reply = SUMMARY_TOKENS.min(n_ctx / 4);
        let budget = n_ctx.saturating_sub(reply + CONTEXT_MARGIN);
        let mut per_token = CHARS_PER_TOKEN;
        let mut steps = 0;
        let mut upto = None;
        while !work.lines.is_empty() {
            let mut exact = true;
            let empty = self.render(&remember::summary_request(work.lang, &work.char_name, &work.user_name, &work.old, ""), false).await?;
            let fixed = self.count(&empty, &mut exact).await;
            let room = budget.saturating_sub(fixed).min(STEP_TOKENS);
            if room == 0 {
                return Err("the context is too small for the summary".to_string());
            }
            let mut chars = ((room as f64 * per_token) as usize).max(1);
            let (taken, prompt) = loop {
                let taken = take_lines(&mut work.lines, chars);
                let passage = taken.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n");
                let prompt = self
                    .render(&remember::summary_request(work.lang, &work.char_name, &work.user_name, &work.old, &passage), false)
                    .await?;
                let total = self.count(&prompt, &mut exact).await;
                let size = passage.chars().count();
                let used = total.saturating_sub(fixed).max(1);
                // A little below what was measured: the next lines may hold less per token.
                per_token = (size as f64 / used as f64 * 0.95).clamp(0.2, 6.0);
                if total <= budget {
                    break (taken, prompt);
                }
                if size <= 1 {
                    return Err("the context is too small for the summary".to_string());
                }
                chars = ((room as f64 * per_token) as usize).clamp(1, size - 1);
                for part in taken.into_iter().rev() {
                    work.lines.push_front(part);
                }
            };
            let fields = Map::from_iter([("temperature".to_string(), json!(0.3))]);
            let (raw, cut) = self.complete(prompt, reply as i64, fields).await?;
            work.old = remember::clean_summary(&raw, cut).ok_or("the model wrote no summary")?;
            upto = taken.iter().rev().find_map(|(id, _)| *id).or(upto);
            steps += 1;
            let Some(id) = upto.filter(|_| work.keep_steps || work.lines.is_empty()) else { continue };
            let mut g = lock(&self.inner);
            if !job.holds() {
                return Ok(steps);
            }
            // In parts of one long message, the summary already knows more than `upto` says.
            if taken.iter().any(|(id, _)| id.is_some()) {
                g.has_chat(work.chat_id)?;
                g.store.save_summary(work.chat_id, &work.old, id).map_err(storage_err)?;
                self.send_memory(&g, work.chat_id, None);
            }
        }
        Ok(steps)
    }

    /// Notes what the prompt of a reply left out, for the summary and for the display.
    pub(super) fn remember_dropped(&self, chat_id: i64, fitted: &Fitted) {
        let mut g = lock(&self.inner);
        let dropped = i64::try_from(fitted.dropped).unwrap_or(i64::MAX);
        if let Ok(true) = g.store.set_dropped(chat_id, dropped, fitted.dropped_upto).map_err(storage_err) {
            self.send_memory(&g, chat_id, None);
        }
    }
}

impl Inner {
    pub(super) fn has_chat(&self, chat_id: i64) -> Result<(), &'static str> {
        self.store.chat_character(chat_id).map_err(storage_err)?.map(|_| ()).ok_or("chat_missing")
    }
}

/// A fact is one line.
fn fact_text(text: &str) -> Result<String, &'static str> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.chars().count() {
        0 => Err("empty"),
        n if n > FACT_MAX => Err("too_long"),
        _ => Ok(text),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use rp_core::lore::{Book, Entry};
    use tokio::sync::broadcast;

    use super::*;
    use crate::chat::tests::{chatml_turns, render, say, tokens_of};
    use crate::logs::Logger;
    use crate::store::tests::{sample, temp_store};

    /// What the model writes as a summary; must reach the prompt, never the log.
    const SUMMARY: &str = "Mara hat Nick den Schlüssel zum Bootshaus versprochen.";

    /// A real local HTTP server in llama-server's place. A reply is "Hallo", a summary
    /// [`SUMMARY`], suggestions `answer`. With `hang`, side jobs never get their answer.
    #[derive(Default)]
    pub(in crate::chat) struct Llama {
        pub(in crate::chat) prompts: Mutex<Vec<String>>,
        pub(in crate::chat) hang: AtomicBool,
        /// Side jobs the server works on right now; a dropped connection ends one.
        pub(in crate::chat) active: AtomicUsize,
        pub(in crate::chat) answer: Mutex<String>,
    }

    struct Active(Arc<Llama>);

    impl Drop for Active {
        fn drop(&mut self) {
            self.0.active.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn is_summary(prompt: &str) -> bool {
        !prompt.contains("# Figur: Mara")
    }

    fn is_suggest(prompt: &str) -> bool {
        prompt.contains("nummerierte Liste")
    }

    impl Llama {
        async fn complete(self: Arc<Self>, prompt: String) -> String {
            self.prompts.lock().unwrap().push(prompt.clone());
            let side = is_summary(&prompt) || is_suggest(&prompt);
            if side {
                self.active.fetch_add(1, Ordering::SeqCst);
                let _active = Active(self.clone());
                while self.hang.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            let text = match () {
                _ if is_summary(&prompt) => SUMMARY.to_string(),
                _ if is_suggest(&prompt) => self.answer.lock().unwrap().clone(),
                _ => "Hallo".to_string(),
            };
            format!("data: {}\n\ndata: {}\n\n", json!({ "content": text, "stop": false }), json!({ "content": "", "stop": true, "stop_type": "eos" }))
        }

        pub(in crate::chat) async fn busy_with(&self, n: usize) {
            for _ in 0..1000 {
                if self.active.load(Ordering::SeqCst) == n {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            panic!("never {n} side jobs on the model server");
        }

        pub(in crate::chat) fn last(&self) -> String {
            self.prompts.lock().unwrap().last().unwrap().clone()
        }
    }

    pub(in crate::chat) struct Setup {
        pub(in crate::chat) llama: Arc<Llama>,
        pub(in crate::chat) hub: Arc<Hub>,
        pub(in crate::chat) rx: broadcast::Receiver<String>,
        pub(in crate::chat) chat: i64,
        dir: std::path::PathBuf,
    }

    /// A chat of `turns` old messages with a model of `n_ctx` tokens.
    pub(in crate::chat) async fn setup(n_ctx: u64, turns: usize) -> Setup {
        use axum::routing::{get, post};
        use axum::Json;
        let llama: Arc<Llama> = Arc::default();
        let l = llama.clone();
        let app = axum::Router::new()
            .route("/health", get(|| async { "ok" }))
            .route("/props", get(move || async move { Json(json!({ "model_path": "C:\\m\\small.gguf", "default_generation_settings": { "n_ctx": n_ctx } })) }))
            .route("/apply-template", post(|Json(v): Json<Value>| async move { Json(json!({ "prompt": render(&v, true) })) }))
            .route("/tokenize", post(|Json(v): Json<Value>| async move { Json(json!({ "tokens": vec![1; tokens_of(v["content"].as_str().unwrap())] })) }))
            .route("/completion", post(move |Json(v): Json<Value>| l.clone().complete(v["prompt"].as_str().unwrap().to_string())))
            .layer(axum::extract::DefaultBodyLimit::disable());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let (mut store, dir) = temp_store();
        let id = store.add_character(&sample(r#"{"name":"Mara","first_mes":"Willkommen im Leuchtturm."}"#), None).unwrap().id;
        let hub = Arc::new(Hub::new(store, url, Logger::start(&dir)).with_memory_quiet(Duration::from_millis(30)));
        let chat = hub.open_chat(id, false).unwrap().unwrap();
        hub.store(|s| {
            for i in 0..turns {
                let role = if i % 2 == 0 { "user" } else { "assistant" };
                s.add_message(chat, role, &format!("Runde {i}: {}", "Wellen schlagen an die Mauer. ".repeat(6))).unwrap();
            }
        });
        let (_, rx) = hub.open_view(chat).unwrap().unwrap();
        Setup { llama, hub, rx, chat, dir }
    }

    /// The next `memory` event that `ok` accepts.
    async fn event(rx: &mut broadcast::Receiver<String>, ok: impl Fn(&Value) -> bool) -> Value {
        let wait = async {
            loop {
                match rx.recv().await {
                    Ok(text) => {
                        let ev: Value = serde_json::from_str(&text).unwrap();
                        if ev["type"] == "memory" && ok(&ev) {
                            return ev;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(e) => panic!("{e}"),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(60), wait).await.expect("the memory event")
    }

    fn written(ev: &Value) -> bool {
        ev["writing"] == false && ev["summary"] == SUMMARY
    }

    /// The raw bytes of the logger's database and its journal.
    fn log_text(dir: &Path) -> String {
        let files = std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("log"));
        files.map(|e| String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default()).into_owned()).collect()
    }

    /// A freshly imported chat of 500 messages, one of them longer than the whole context, on a
    /// small model: the summary is written in steps that all fit, covers all that was left out,
    /// stands in the next prompt, and none of it is in the log.
    #[tokio::test]
    async fn a_long_import_is_summarised_in_steps_that_fit() {
        let mut s = setup(4096, 500).await;
        let long = "Die Flut steigt und steigt. ".repeat(900);
        let ids = s.hub.store(|st| st.messages(s.chat)).unwrap();
        s.hub.edit_message(ids[41].id, &long).unwrap();
        say(&s.hub, &mut s.rx, s.chat, "Neue Frage").await;
        assert!(!s.llama.prompts.lock().unwrap()[0].contains(SUMMARY));
        let ev = event(&mut s.rx, written).await;
        let state = s.hub.memory(s.chat).unwrap();
        assert!(state["dropped_turns"].as_i64().unwrap() > 400, "{}", state["dropped_turns"]);
        assert_eq!((&ev["edited"], &ev["auto"], ev["chat_id"].as_i64()), (&json!(false), &json!(true), Some(s.chat)));
        let dropped_upto = s.hub.store(|st| st.memory(s.chat)).unwrap().dropped_upto;
        assert_eq!(state["upto_message_id"].as_i64(), dropped_upto);

        let prompts = s.llama.prompts.lock().unwrap().clone();
        let steps: Vec<&String> = prompts.iter().filter(|p| is_summary(p)).collect();
        assert!(steps.len() > 5, "{} steps", steps.len());
        for p in &steps {
            assert!(tokens_of(p) <= 4096 - SUMMARY_TOKENS - CONTEXT_MARGIN, "{} tokens", tokens_of(p));
        }
        assert!(steps[1..].iter().all(|p| p.contains(SUMMARY)), "each step goes on from the summary so far");
        let read: String = steps.iter().map(|p| p.as_str()).collect();
        for i in (0..400).filter(|i| *i != 40) {
            assert!(read.contains(&format!("Runde {i}:")), "message {i} was read");
        }
        assert!(read.matches("Die Flut steigt").count() >= 890, "the long message was read in parts");

        say(&s.hub, &mut s.rx, s.chat, "Und weiter?").await;
        let turns = chatml_turns(&s.llama.last());
        let with: Vec<usize> = (0..turns.len()).filter(|i| turns[*i].1.contains(SUMMARY)).collect();
        assert_eq!(with, [turns.len() - 2], "the summary stands only in the last message of the user");
        assert!(tokens_of(&s.llama.last()) <= 4096);

        s.hub.log.flush(Duration::from_secs(10));
        let log = log_text(&s.dir);
        assert!(log.contains("summary written"), "the log was written");
        assert!(!log.contains("Bootshaus") && !log.contains("Die Flut"), "no text in the log");
    }

    /// The `done` event of the last figure in line.
    async fn line_done(rx: &mut broadcast::Receiver<String>) -> Value {
        let wait = async {
            loop {
                match rx.recv().await {
                    Ok(text) => {
                        let ev: Value = serde_json::from_str(&text).unwrap();
                        if ev["type"] == "done" && ev["queued"] == 0 {
                            return ev;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(e) => panic!("{e}"),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(60), wait).await.expect("the end of the line")
    }

    fn lore_book(name: &str, content: &str) -> Book {
        let entry = Entry { id: name.into(), title: name.into(), keys: vec!["lampe".into()], content: content.into(), ..Entry::default() };
        Book { name: name.into(), scan_depth: 4, entries: vec![entry], ..Book::default() }
    }

    /// A group with everything. The summary starts after the last figure in line and gives way
    /// to the user. Summary, facts, lorebook entries and the note stand in the prompt of every
    /// figure, each once and in this order, and suggestions know them too.
    #[tokio::test]
    async fn a_group_has_lorebooks_and_memory_and_its_summary_waits_for_the_line() {
        let s = setup(4096, 0).await;
        let mara = s.hub.store(|st| st.chat_character(s.chat)).unwrap().unwrap();
        let jon = s.hub.store(|st| st.add_character(&sample(r#"{"name":"Jon"}"#), None)).unwrap().id;
        let chat = s.hub.create_group(&[mara, jon], "Runde", group::Mode::Order, false).unwrap();
        s.hub.store(|st| {
            st.save_lorebook(None, &lore_book("Turm", "{{char}} hütet das Licht."), false, &[jon]).unwrap();
            st.save_lorebook(None, &lore_book("Haus", "{{char}} wohnt am Hafen."), false, &[jon, mara]).unwrap();
            for i in 0..120 {
                let role = if i % 2 == 0 { "user" } else { "assistant" };
                st.add_message(chat, role, &format!("Runde {i}: {}", "Wellen schlagen an die Mauer. ".repeat(6))).unwrap();
            }
        });
        s.hub.add_fact(chat, "Nick mag Tee.").unwrap();
        s.hub.edit_memory(chat, MemoryEdit { note: Some("Es regnet.".into()), ..MemoryEdit::default() }).unwrap();
        let (_, mut rx) = s.hub.open_view(chat).unwrap().unwrap();

        s.llama.hang.store(true, Ordering::SeqCst);
        s.hub.send(chat, "Wer hat die Lampe?".into()).unwrap();
        s.llama.busy_with(1).await;
        let prompts = std::mem::take(&mut *s.llama.prompts.lock().unwrap());
        assert_eq!(prompts.len(), 3);
        assert!(prompts[0].ends_with("Mara:") && prompts[1].ends_with("Jon:"), "both answer first");
        assert!(is_summary(&prompts[2]) && !s.hub.generating());
        assert_eq!(s.hub.memory(chat).unwrap()["writing"], true);

        assert_eq!(s.hub.send(chat, "Und wer die Lampe davor?".into()), Ok(()));
        assert_eq!(s.hub.memory(chat).unwrap()["writing"], false);
        s.llama.hang.store(false, Ordering::SeqCst);
        event(&mut rx, written).await;

        s.llama.prompts.lock().unwrap().clear();
        s.hub.send(chat, "Wo ist die Lampe jetzt?".into()).unwrap();
        line_done(&mut rx).await;
        *s.llama.answer.lock().unwrap() = "1. Ich suche sie.\n2. Lass sie.".into();
        let list = s.hub.suggest(chat, remember::SuggestKind::Reply, 2, "").await.unwrap();
        assert_eq!(list, ["Ich suche sie.", "Lass sie."]);
        let prompts = s.llama.prompts.lock().unwrap().clone();
        let suggest = prompts.iter().rfind(|p| is_suggest(p)).unwrap();
        assert!(suggest.contains(&group::listed(["Mara", "Jon"])));
        let past = format!("[Was bisher geschah: {SUMMARY}]");
        for prompt in [&prompts[0], &prompts[1], suggest] {
            let turns = chatml_turns(prompt);
            let tail = &turns.iter().rfind(|t| t.0 == "user").unwrap().1;
            let parts = [past.as_str(), "[Gemerkte Fakten:\n- Nick mag Tee.]", "[Weltwissen", "[Regie-Notiz: Es regnet.]", "[Anweisung für diese Antwort:"];
            let at: Vec<usize> = parts.iter().map(|p| tail.find(p).unwrap_or_else(|| panic!("{p} is missing: {tail}"))).collect();
            assert!(at.windows(2).all(|w| w[0] < w[1]), "{tail}");
            // `{{char}}` is the figure whose book it is; a shared book stands there once.
            for text in parts.iter().chain(&["Jon hütet das Licht.", "Mara wohnt am Hafen."]) {
                assert_eq!(prompt.matches(text).count(), 1, "{text}: {tail}");
            }
            assert!(!prompt.contains("Jon wohnt am Hafen."));
            assert!(tokens_of(prompt) < 4096);
        }
    }

    /// Eight figures, a big lorebook and a full memory in 4096 tokens: every prompt leaves room
    /// for its reply, or the line ends with `context_full`.
    #[tokio::test]
    async fn a_full_group_fits_a_small_context_or_says_so() {
        let mut fits = vec![];
        for (size, facts) in [(5, 3), (20, 3), (5, FACTS_MAX), (150, 3)] {
            let s = setup(4096, 0).await;
            let ids: Vec<i64> = s.hub.store(|st| {
                let mut add = |i: usize| {
                    let card = json!({ "name": format!("Figur{i}"), "description": "Ist erwachsen und hellwach. ".repeat(size) });
                    st.add_character(&sample(&card.to_string()), None).unwrap().id
                };
                (0..8).map(&mut add).collect()
            });
            let chat = s.hub.create_group(&ids, "Runde", group::Mode::Order, false).unwrap();
            s.hub.store(|st| {
                let entry = |i: usize| Entry { id: i.to_string(), title: i.to_string(), constant: true, content: "Der Hafen liegt still. ".repeat(10), ..Entry::default() };
                let book = Book { name: "Hafen".into(), budget: 16_000, entries: (0..40).map(entry).collect(), ..Book::default() };
                st.save_lorebook(None, &book, true, &[]).unwrap();
                for i in 0..60 {
                    let role = if i % 2 == 0 { "user" } else { "assistant" };
                    st.add_message(chat, role, &"Wellen schlagen an die Mauer. ".repeat(6)).unwrap();
                }
                for _ in 0..facts {
                    st.add_fact(chat, &"f".repeat(FACT_MAX)).unwrap();
                }
            });
            let text = |max: usize| Some("Es regnet. ".repeat(max / 11));
            s.hub.edit_memory(chat, MemoryEdit { summary: text(SUMMARY_CHARS), auto: Some(false), note: text(NOTE_MAX) }).unwrap();
            let (_, mut rx) = s.hub.open_view(chat).unwrap().unwrap();
            s.hub.send(chat, "Hallo ihr.".into()).unwrap();
            let done = line_done(&mut rx).await;
            let prompts = s.llama.prompts.lock().unwrap().clone();
            assert!(prompts.iter().all(|p| tokens_of(p) + CONTEXT_MARGIN < 4096));
            if done["error"].is_null() {
                assert_eq!(prompts.len(), 8, "everyone answered");
            } else {
                assert_eq!(done["error"], "context_full");
            }
            fits.push(done["error"].is_null());
        }
        assert!(fits[0] && !fits[3], "{fits:?}");
    }

    /// The user comes first: while the automatic summary runs, a message starts its reply at
    /// once, the model server drops the summary, nothing of it is kept, and it is written in the
    /// next pause.
    #[tokio::test]
    async fn the_automatic_summary_gives_way_to_the_user() {
        let mut s = setup(4096, 120).await;
        s.llama.hang.store(true, Ordering::SeqCst);
        say(&s.hub, &mut s.rx, s.chat, "Erste Frage").await;
        s.llama.busy_with(1).await;
        assert_eq!(s.hub.memory(s.chat).unwrap()["writing"], true);
        assert!(!s.hub.generating(), "nobody waits for it");

        assert_eq!(s.hub.send(s.chat, "Zweite Frage".into()), Ok(()));
        s.llama.hang.store(false, Ordering::SeqCst);
        assert_eq!(s.hub.memory(s.chat).unwrap()["writing"], false);
        assert_eq!(s.hub.memory(s.chat).unwrap()["summary"], "");
        assert_eq!(s.hub.send(s.chat, "Dritte Frage".into()), Err("busy"), "still one reply at a time");
        event(&mut s.rx, written).await;
        s.llama.busy_with(0).await;

        // Regenerating the last reply works just the same.
        s.llama.hang.store(true, Ordering::SeqCst);
        s.hub.edit_memory(s.chat, MemoryEdit { summary: Some(String::new()), ..MemoryEdit::default() }).unwrap();
        s.hub.edit_memory(s.chat, MemoryEdit { auto: Some(true), ..MemoryEdit::default() }).unwrap();
        s.llama.busy_with(1).await;
        let last = s.hub.store(|st| st.messages(s.chat)).unwrap().pop().unwrap();
        s.hub.regenerate(last.id).unwrap();
        s.llama.busy_with(0).await;
    }

    /// Unloading and the benchmark do not wait for the automatic summary either.
    #[tokio::test]
    async fn the_automatic_summary_gives_way_to_unload_and_benchmark() {
        for unload in [true, false] {
            let mut s = setup(4096, 120).await;
            s.llama.hang.store(true, Ordering::SeqCst);
            say(&s.hub, &mut s.rx, s.chat, "Frage").await;
            s.llama.busy_with(1).await;
            assert_eq!(if unload { s.hub.unload() } else { s.hub.bench_begin(1) }, Ok(()));
            s.llama.busy_with(0).await;
            assert_eq!(s.hub.memory(s.chat).unwrap()["writing"], false);
            if !unload {
                assert_eq!(s.hub.write_memory(s.chat, false).await, Err("benchmark"));
            }
        }
    }

    /// A summary somebody asked for holds the slot like the card builder, until it is stopped.
    #[tokio::test]
    async fn a_requested_summary_is_busy_until_stopped() {
        let mut s = setup(4096, 11).await;
        s.llama.hang.store(true, Ordering::SeqCst);
        assert_eq!(s.hub.write_memory(s.chat, false).await, Ok(()));
        s.llama.busy_with(1).await;
        assert_eq!(s.hub.send(s.chat, "Frage".into()), Err("busy"));
        assert_eq!(s.hub.write_memory(s.chat, true).await, Err("busy"));
        assert_eq!(s.hub.unload(), Err("busy"));
        let edit = |text: &str| MemoryEdit { summary: Some(text.into()), ..MemoryEdit::default() };
        assert_eq!(s.hub.edit_memory(s.chat, edit("Neu")), Err("busy"));
        s.hub.stop_memory(s.chat);
        s.llama.busy_with(0).await;
        assert_eq!(s.hub.memory(s.chat).unwrap()["summary"], "");

        s.llama.hang.store(false, Ordering::SeqCst);
        assert_eq!(s.hub.write_memory(s.chat, false).await, Ok(()));
        let ev = event(&mut s.rx, written).await;
        assert_eq!(ev["upto_message_id"].as_i64(), s.hub.store(|st| st.messages(s.chat)).unwrap().last().map(|m| m.id));
        assert_eq!(s.hub.write_memory(s.chat, false).await, Err("nothing_new"));
        assert_eq!(s.hub.write_memory(9999, false).await, Err("chat_missing"));

        // Nothing is left out of the prompt yet: the summary stays out of it.
        say(&s.hub, &mut s.rx, s.chat, "Frage").await;
        assert!(!s.llama.last().contains(SUMMARY));

        // Going back before its end takes the summary away, the undo brings it back.
        let ids = s.hub.store(|st| st.messages(s.chat)).unwrap();
        s.hub.rewind(ids[4].id).unwrap();
        event(&mut s.rx, |ev| ev["summary"] == "" && ev["upto_message_id"].is_null()).await;
        s.hub.undo_rewind(s.chat).unwrap();
        event(&mut s.rx, written).await;
    }

    #[tokio::test]
    async fn facts_and_note_are_checked_and_reach_the_prompt() {
        let mut s = setup(4096, 0).await;
        assert_eq!(s.hub.write_memory(s.chat, false).await, Err("nothing_new"));
        let state = s.hub.add_fact(s.chat, "  Nick hat\n einen Hund. ").unwrap();
        assert_eq!(state["facts"][0]["text"], "Nick hat einen Hund.");
        let id = state["facts"][0]["id"].as_i64().unwrap();
        assert_eq!(s.hub.add_fact(s.chat, " \n "), Err("empty"));
        assert_eq!(s.hub.add_fact(s.chat, &"x".repeat(FACT_MAX + 1)), Err("too_long"));
        assert_eq!(s.hub.edit_fact(id + 1, "x"), Err("fact_missing"));
        s.hub.edit_fact(id, "Nick hat eine Katze.").unwrap();
        let note = MemoryEdit { note: Some("Es regnet seit Tagen.".into()), ..MemoryEdit::default() };
        assert_eq!(s.hub.edit_memory(s.chat, note).unwrap()["note"], "Es regnet seit Tagen.");
        say(&s.hub, &mut s.rx, s.chat, "Hallo Mara").await;
        let turns = chatml_turns(&s.llama.last());
        let newest = &turns[turns.len() - 2].1;
        assert!(newest.contains("Nick hat eine Katze.") && newest.contains("Es regnet seit Tagen."), "{newest}");
        assert_eq!(s.hub.delete_fact(id).unwrap()["facts"], json!([]));
        for i in 0..FACTS_MAX {
            s.hub.add_fact(s.chat, &format!("Fakt {i}")).unwrap();
        }
        assert_eq!(s.hub.add_fact(s.chat, "zu viel"), Err("facts_full"));
    }

    #[test]
    fn a_long_message_is_taken_in_parts_and_counts_with_its_last() {
        let mut lines: VecDeque<_> = [(Some(1), "kurz".to_string()), (Some(2), "Wort ".repeat(50)), (Some(3), "Ende".to_string())].into();
        let mut ids = vec![];
        while !lines.is_empty() {
            let taken = take_lines(&mut lines, 60);
            assert!(!taken.is_empty() && taken.iter().map(|(_, l)| l.chars().count()).sum::<usize>() <= 60);
            ids.extend(taken.into_iter().map(|(id, _)| id));
        }
        let known: Vec<i64> = ids.iter().flatten().copied().collect();
        assert_eq!(known, [1, 2, 3]);
        assert!(ids.len() > 6);
    }
}
