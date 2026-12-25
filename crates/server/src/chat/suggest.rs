//! Suggestions for the user's next message, written by the chat's own model from the prompt of a
//! reply: same head and history (they are in its cache), only the end asks for something else.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use rp_core::memory::{self as remember, SuggestKind};
use serde_json::{json, Value};

use super::side::SideKind;
use super::{lock, storage_err, Hub, Kind, Prepared, CONTEXT_FULL};
use crate::logs::{Entry, Level};

impl Hub {
    /// `n` suggestions; none if they were stopped. Err = error code.
    pub async fn suggest(self: &Arc<Self>, chat_id: i64, kind: SuggestKind, n: usize, hint: &str) -> Result<Vec<String>, &'static str> {
        let (job, p) = {
            let g = lock(&self.inner);
            let character_id = g.store.chat_character(chat_id).map_err(storage_err)?.ok_or("chat_missing")?;
            let job = self.side_take(&g, SideKind::Suggest { chat_id })?;
            let mut source = g.source(chat_id, None).map_err(storage_err)?.ok_or("chat_missing")?;
            source.order = Some(remember::suggest_order(source.lang, kind, n, hint, &source.figures(), &source.user_name));
            let (sampler, reasoning) = g.store.sampling().map_err(storage_err)?;
            let p = Prepared {
                chat_id,
                msg_id: 0,
                kind: Kind::Reply,
                start: String::new(),
                lead: String::new(),
                strip: None,
                next: VecDeque::new(),
                log: Value::Null,
                character_id,
                source,
                stop: vec![],
                sampler,
                reasoning,
                ctx_hint: g.ctx_hint().map_err(storage_err)?,
                writes: Some(kind.tokens(n)),
            };
            (job, p)
        };
        let started = Instant::now();
        let result = tokio::select! {
            biased;
            _ = job.cancelled() => Ok(vec![]),
            r = self.write_suggestions(&p, kind.tokens(n), n) => r,
        };
        drop(job);
        let (level, text, found) = match &result {
            Ok(list) => (Level::Info, "suggestions written".to_string(), list.len()),
            Err(code) => (Level::Warn, format!("suggestions failed: {code}"), 0),
        };
        self.log.write(
            Entry::new(level, "chat", "suggest", text)
                .chat(chat_id)
                .character(p.character_id)
                .data(json!({ "asked": n, "found": found, "ms": started.elapsed().as_millis() as u64 })),
        );
        result
    }

    async fn write_suggestions(&self, p: &Prepared, tokens: i64, n: usize) -> Result<Vec<String>, &'static str> {
        if !self.model_there().await || !self.model_ready().await {
            return Err("no_model");
        }
        let code = |e: String| if e == CONTEXT_FULL { CONTEXT_FULL } else { "suggest_failed" };
        let prompt = self.fit(p).await.map_err(code)?.rendered;
        let (raw, cut) = self.complete(prompt, tokens, p.sampler.request_fields(false)).await.map_err(code)?;
        let list = remember::parse_suggestions(&raw, n, &p.source.user_name, cut);
        if list.is_empty() {
            return Err("suggest_failed");
        }
        Ok(list)
    }

    pub fn stop_suggest(&self, chat_id: i64) {
        lock(&self.side).stop(|kind| kind == SideKind::Suggest { chat_id });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::chat::memory::tests::setup;
    use crate::chat::tests::{chatml_turns, say, tokens_of};

    /// Suggestions use the prompt of a reply up to the last message of the user, in a short chat
    /// and in one that no longer fits, so the model server has read it already.
    #[tokio::test]
    async fn suggest_keeps_head_and_history_of_a_reply() {
        for turns in [4, 200] {
            let mut s = setup(4096, turns).await;
            s.hub.edit_memory(s.chat, serde_json::from_value(json!({ "auto": false })).unwrap()).unwrap();
            *s.llama.answer.lock().unwrap() = "Gern:\n1. \"Ich gehe mit.\"\n2) Lieber nicht.\n3. Warum fragst du?".into();
            say(&s.hub, &mut s.rx, s.chat, "Erste Frage").await;
            let list = s.hub.suggest(s.chat, SuggestKind::Reply, 3, "mutig").await.unwrap();
            assert_eq!(list, ["Ich gehe mit.", "Lieber nicht.", "Warum fragst du?"]);
            let asked = s.llama.last();
            assert!(asked.contains("mutig") && tokens_of(&asked) as i64 + SuggestKind::Reply.tokens(3) <= 4096);
            say(&s.hub, &mut s.rx, s.chat, "Zweite Frage").await;
            let (a, b) = (chatml_turns(&asked), chatml_turns(&s.llama.last()));
            assert_eq!(a[..a.len() - 2], b[..b.len() - 2], "{turns} turns");
            assert_eq!(s.hub.store(|st| st.messages(s.chat)).unwrap().len(), turns + 5, "nothing is stored");
        }
    }

    #[tokio::test]
    async fn suggest_takes_the_slot_and_can_be_stopped() {
        let mut s = setup(4096, 4).await;
        s.llama.hang.store(true, Ordering::SeqCst);
        let (hub, chat) = (s.hub.clone(), s.chat);
        let job = tokio::spawn(async move { hub.suggest(chat, SuggestKind::Idea, 2, "").await });
        s.llama.busy_with(1).await;
        assert_eq!(s.hub.send(s.chat, "Frage".into()), Err("busy"));
        assert_eq!(s.hub.suggest(s.chat, SuggestKind::Idea, 2, "").await, Err("busy"));
        s.hub.stop_suggest(s.chat);
        assert_eq!(job.await.unwrap(), Ok(vec![]));
        s.llama.busy_with(0).await;

        // A closed connection drops the call and frees the slot as well.
        let hub = s.hub.clone();
        let job = tokio::spawn(async move { hub.suggest(chat, SuggestKind::Idea, 2, "").await });
        s.llama.busy_with(1).await;
        job.abort();
        s.llama.busy_with(0).await;
        s.llama.hang.store(false, Ordering::SeqCst);
        say(&s.hub, &mut s.rx, s.chat, "Frage").await;

        assert_eq!(s.hub.suggest(s.chat, SuggestKind::Idea, 2, "").await, Err("suggest_failed"), "an empty answer");
        assert_eq!(s.hub.suggest(9999, SuggestKind::Idea, 2, "").await, Err("chat_missing"));
        s.hub.set_llama_port(1);
        assert_eq!(s.hub.suggest(s.chat, SuggestKind::Idea, 2, "").await, Err("no_model"));
    }
}
