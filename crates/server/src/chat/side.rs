//! Work for the model server besides the replies: the card builder, the memory of a chat and
//! suggestions. One job at a time, and never together with a reply or a benchmark. A job somebody
//! waits for keeps those away (`busy`); the automatic summary gives way to all of them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::{Map, Value};
use tokio::sync::Notify;

use super::{exceeds_context, lock, parse_sse_line, read_chunk, Hub, Inner, LineBuf, CONTEXT_FULL, LOAD_WAIT};

/// Longest time for one text of a side job.
const WRITE_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SideKind {
    /// The card builder writes a field.
    Builder,
    /// Suggestions for the user's next message.
    Suggest { chat_id: i64 },
    /// The summary of a chat; `auto`: nobody asked for it.
    Memory { chat_id: i64, auto: bool },
}

struct Job {
    id: u64,
    kind: SideKind,
    cancel: Arc<Notify>,
}

/// The slot for side jobs, part of the hub's state.
#[derive(Default)]
pub(super) struct Side {
    job: Option<Job>,
    next: u64,
    /// Counts the replies that were started: an automatic summary only begins in a pause.
    replies: u64,
}

impl Side {
    /// Any job, the automatic summary too.
    pub(super) fn working(&self) -> bool {
        self.job.is_some()
    }

    /// A job that keeps replies, benchmark and unload away.
    pub(super) fn taken(&self) -> bool {
        self.job.as_ref().is_some_and(|j| !matches!(j.kind, SideKind::Memory { auto: true, .. }))
    }

    /// The summary of this chat is being written.
    pub(super) fn writes_memory(&self, chat_id: i64) -> bool {
        self.job.as_ref().is_some_and(|j| matches!(j.kind, SideKind::Memory { chat_id: id, .. } if id == chat_id))
    }

    pub(super) fn replies(&self) -> u64 {
        self.replies
    }

    /// A reply starts: the automatic summary stops at once.
    pub(super) fn reply_starts(&mut self) {
        self.replies += 1;
        self.displace_auto();
    }

    pub(super) fn displace_auto(&mut self) {
        self.stop(|kind| matches!(kind, SideKind::Memory { auto: true, .. }));
    }

    /// Ends the running job if `which` says so. Its slot is free at once; the job itself notices
    /// at its next step and writes nothing any more ([`SideJob::holds`]).
    pub(super) fn stop(&mut self, which: impl Fn(SideKind) -> bool) {
        if let Some(job) = self.job.take_if(|j| which(j.kind)) {
            job.cancel.notify_one();
        }
    }

    /// The messages or the summary of a chat change (None: every chat): a summary somebody asked
    /// for refuses that, the automatic one gives way.
    pub(super) fn leave_memory(&mut self, chat_id: Option<i64>) -> Result<(), &'static str> {
        let mine = |id: i64| chat_id.is_none_or(|c| c == id);
        if self.job.as_ref().is_some_and(|j| matches!(j.kind, SideKind::Memory { chat_id: id, auto: false } if mine(id))) {
            return Err("busy");
        }
        self.stop(|kind| matches!(kind, SideKind::Memory { chat_id: id, .. } if mine(id)));
        Ok(())
    }
}

/// The hold of a side job on the model server; dropping it frees the model server again.
pub struct SideJob {
    hub: Arc<Hub>,
    id: u64,
    cancel: Arc<Notify>,
}

impl SideJob {
    /// Resolves once the job is to end early.
    pub(super) async fn cancelled(&self) {
        self.cancel.notified().await;
    }

    /// The slot is still this job's. Asked under `inner`, it stays so until that is released.
    pub(super) fn holds(&self) -> bool {
        lock(&self.hub.side).job.as_ref().is_some_and(|j| j.id == self.id)
    }
}

impl Drop for SideJob {
    fn drop(&mut self) {
        lock(&self.hub.side).job.take_if(|j| j.id == self.id);
    }
}

impl Hub {
    /// The card builder takes the model server (one generation slot). Err = error code (`busy`:
    /// a reply or another job is running, `benchmark`).
    pub fn side_begin(self: &Arc<Self>) -> Result<SideJob, &'static str> {
        let g = lock(&self.inner);
        self.side_take(&g, SideKind::Builder)
    }

    /// Takes the slot for a job; an automatic summary in it stops.
    pub(super) fn side_take(self: &Arc<Self>, g: &Inner, kind: SideKind) -> Result<SideJob, &'static str> {
        self.free(g)?;
        let mut side = lock(&self.side);
        side.displace_auto();
        side.next += 1;
        let (id, cancel) = (side.next, Arc::new(Notify::new()));
        side.job = Some(Job { id, kind, cancel: cancel.clone() });
        Ok(SideJob { hub: self.clone(), id, cancel })
    }

    /// Whether a model is there for a job, now or in a moment. An unloaded one is loaded again,
    /// as a message would do it.
    pub(super) async fn model_there(&self) -> bool {
        self.load();
        matches!(self.engine_status().await, "ready" | "loading") || lock(&self.idle).waking
    }

    /// Waits until the model answers.
    pub(super) async fn model_ready(&self) -> bool {
        let deadline = Instant::now() + LOAD_WAIT;
        loop {
            let status = self.engine_status().await;
            if status == "ready" {
                return true;
            }
            let coming = status == "loading" || lock(&self.idle).waking;
            if !coming || Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// One text of the model from a rendered prompt, at most `tokens` long, plus whether it ended
    /// at that limit. Dropping the future ends the model server's work. The error never holds any
    /// text of the chat.
    pub(super) async fn complete(&self, prompt: String, tokens: i64, mut fields: Map<String, Value>) -> Result<(String, bool), String> {
        fields.insert("prompt".into(), prompt.into());
        fields.insert("n_predict".into(), tokens.into());
        fields.insert("stream".into(), true.into());
        fields.insert("cache_prompt".into(), true.into());
        let resp = self
            .http
            .post(format!("{}/completion", self.llama_url()))
            .json(&fields)
            .timeout(WRITE_TIMEOUT)
            .send()
            .await
            .map_err(|e| format!("completion failed: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(if exceeds_context(&body) { CONTEXT_FULL.to_string() } else { format!("completion failed: HTTP {status}") });
        }
        let mut stream = resp.bytes_stream();
        let mut lines = LineBuf::default();
        let mut text = String::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("stream error: {e}"))?;
            for line in lines.push(&chunk) {
                let Some(v) = parse_sse_line(&line) else { continue };
                let c = read_chunk(&v);
                text.push_str(&c.content);
                if c.stop {
                    let cut = v["stop_type"] == "limit" || v["stopped_limit"] == true;
                    return Ok((text, cut));
                }
            }
        }
        Err("the model server ended the answer early".to_string())
    }
}
