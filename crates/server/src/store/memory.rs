//! What a chat remembers (migration "package mem"): the running summary of its older messages,
//! pinned facts and the director's note. The summary covers every message up to `upto`. When
//! that message is rewound, the summary counts as empty; the undo of the rewind brings it back.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{now, Res, Store};

pub const NOTE_MAX: usize = 2000;
pub const FACT_MAX: usize = 300;
pub const FACTS_MAX: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fact {
    pub id: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMemory {
    pub summary: String,
    /// Last message the summary covers (None: it covers none, e.g. written by hand at the start).
    pub upto: Option<i64>,
    /// Summarise dropped messages without being asked.
    pub auto: bool,
    /// The user changed the summary since the model last wrote it.
    pub edited: bool,
    pub note: String,
    /// How many messages the last reply had to leave out of its prompt, and the last of them.
    pub dropped: i64,
    pub dropped_upto: Option<i64>,
    pub updated_at: Option<i64>,
    pub facts: Vec<Fact>,
}

impl Default for ChatMemory {
    fn default() -> Self {
        ChatMemory {
            summary: String::new(),
            upto: None,
            auto: true,
            edited: false,
            note: String::new(),
            dropped: 0,
            dropped_upto: None,
            updated_at: None,
            facts: Vec::new(),
        }
    }
}

impl Store {
    pub fn memory(&self, chat_id: i64) -> Res<ChatMemory> {
        let alive = "EXISTS (SELECT 1 FROM messages x WHERE x.chat_id = m.chat_id AND x.deleted_at IS NULL AND x.id =";
        let mut memory = self
            .conn
            .query_row(
                &format!(
                    "SELECT summary, upto, auto, edited, note, dropped, dropped_upto, updated_at,
                            upto IS NULL OR {alive} m.upto), {alive} m.dropped_upto)
                     FROM chat_memory m WHERE chat_id = ?1"
                ),
                params![chat_id],
                |r| {
                    let mut m = ChatMemory {
                        summary: r.get(0)?,
                        upto: r.get(1)?,
                        auto: r.get(2)?,
                        edited: r.get(3)?,
                        note: r.get(4)?,
                        dropped: r.get(5)?,
                        dropped_upto: r.get(6)?,
                        updated_at: r.get(7)?,
                        facts: Vec::new(),
                    };
                    if !r.get::<_, bool>(8)? {
                        (m.summary, m.upto, m.edited) = (String::new(), None, false);
                    }
                    if !r.get::<_, bool>(9)? {
                        (m.dropped, m.dropped_upto) = (0, None);
                    }
                    Ok(m)
                },
            )
            .optional()?
            .unwrap_or_default();
        memory.facts = self
            .conn
            .prepare("SELECT id, text FROM chat_facts WHERE chat_id = ?1 ORDER BY id")?
            .query_map(params![chat_id], |r| Ok(Fact { id: r.get(0)?, text: r.get(1)? }))?
            .collect::<Result<_, _>>()?;
        Ok(memory)
    }

    /// The summary as the user wrote it. An empty one starts over: nothing counts as summarised.
    pub fn edit_summary(&mut self, chat_id: i64, summary: &str) -> Res<()> {
        let upto = if summary.is_empty() { None } else { self.memory(chat_id)?.upto };
        self.write_summary(chat_id, summary, upto, !summary.is_empty())
    }

    /// The summary as the model wrote it, covering everything up to message `upto`.
    pub fn save_summary(&mut self, chat_id: i64, summary: &str, upto: i64) -> Res<()> {
        self.write_summary(chat_id, summary, Some(upto), false)
    }

    fn write_summary(&mut self, chat_id: i64, summary: &str, upto: Option<i64>, edited: bool) -> Res<()> {
        self.conn.execute(
            "INSERT INTO chat_memory (chat_id, summary, upto, edited, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (chat_id) DO UPDATE SET summary = ?2, upto = ?3, edited = ?4, updated_at = ?5",
            params![chat_id, summary, upto, edited, now()],
        )?;
        Ok(())
    }

    pub fn set_memory_auto(&mut self, chat_id: i64, on: bool) -> Res<()> {
        self.conn.execute(
            "INSERT INTO chat_memory (chat_id, auto) VALUES (?1, ?2) ON CONFLICT (chat_id) DO UPDATE SET auto = ?2",
            params![chat_id, on],
        )?;
        Ok(())
    }

    pub fn set_memory_note(&mut self, chat_id: i64, note: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO chat_memory (chat_id, note) VALUES (?1, ?2) ON CONFLICT (chat_id) DO UPDATE SET note = ?2",
            params![chat_id, note],
        )?;
        Ok(())
    }

    /// What the last prompt left out; answers whether that is new.
    pub fn set_dropped(&mut self, chat_id: i64, dropped: i64, upto: Option<i64>) -> Res<bool> {
        let was = self.memory(chat_id)?;
        if (was.dropped, was.dropped_upto) == (dropped, upto) {
            return Ok(false);
        }
        self.conn.execute(
            "INSERT INTO chat_memory (chat_id, dropped, dropped_upto) VALUES (?1, ?2, ?3)
             ON CONFLICT (chat_id) DO UPDATE SET dropped = ?2, dropped_upto = ?3",
            params![chat_id, dropped, upto],
        )?;
        Ok(true)
    }

    pub fn add_fact(&mut self, chat_id: i64, text: &str) -> Res<i64> {
        self.conn.execute("INSERT INTO chat_facts (chat_id, text, created_at) VALUES (?1, ?2, ?3)", params![chat_id, text, now()])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The chat a fact belongs to (None: no such fact, or its chat is gone).
    pub fn fact_chat(&self, id: i64) -> Res<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT f.chat_id FROM chat_facts f JOIN chats ch ON ch.id = f.chat_id WHERE f.id = ?1 AND ch.deleted_at IS NULL",
                params![id],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn edit_fact(&mut self, id: i64, text: &str) -> Res<()> {
        self.conn.execute("UPDATE chat_facts SET text = ?2 WHERE id = ?1", params![id, text])?;
        Ok(())
    }

    pub fn delete_fact(&mut self, id: i64) -> Res<()> {
        self.conn.execute("DELETE FROM chat_facts WHERE id = ?1", params![id])?;
        Ok(())
    }
}

/// Clears what points at messages that are gone for good. SQLite gives a freed message id to the
/// next message, so a stale `upto` would otherwise seem to cover that one. Runs after every
/// statement that really deletes messages.
pub(super) fn forget_gone(conn: &Connection) -> Res<()> {
    conn.execute(
        "UPDATE chat_memory SET summary = '', upto = NULL, edited = 0
         WHERE upto IS NOT NULL AND NOT EXISTS (SELECT 1 FROM messages x WHERE x.id = upto AND x.chat_id = chat_memory.chat_id)",
        [],
    )?;
    conn.execute(
        "UPDATE chat_memory SET dropped = 0, dropped_upto = NULL
         WHERE dropped_upto IS NOT NULL AND NOT EXISTS (SELECT 1 FROM messages x WHERE x.id = dropped_upto AND x.chat_id = chat_memory.chat_id)",
        [],
    )?;
    Ok(())
}

/// A branch takes over note, facts and the automatic, and the summary if everything it covers
/// is in the branch. The branch's messages are copies in the same order with ids of their own.
pub(super) fn fork(conn: &Connection, from: i64, upto_id: i64, to: i64) -> Res<()> {
    conn.execute(
        "INSERT INTO chat_memory (chat_id, auto, note) SELECT ?2, auto, note FROM chat_memory WHERE chat_id = ?1",
        params![from, to],
    )?;
    conn.execute(
        "INSERT INTO chat_facts (chat_id, text, created_at) SELECT ?2, text, created_at FROM chat_facts WHERE chat_id = ?1 ORDER BY id",
        params![from, to],
    )?;
    // Counted in living messages, the branch's copy of `upto` has the same place as the original.
    let copy: Option<Option<i64>> = conn
        .query_row(
            "SELECT m.upto, (SELECT COUNT(*) FROM messages o WHERE o.chat_id = ?1 AND o.id <= m.upto AND o.deleted_at IS NULL)
             FROM chat_memory m WHERE m.chat_id = ?1 AND (m.upto IS NULL OR (m.upto <= ?2 AND EXISTS (
                 SELECT 1 FROM messages x WHERE x.id = m.upto AND x.chat_id = ?1 AND x.deleted_at IS NULL)))",
            params![from, upto_id],
            |r| r.get::<_, Option<i64>>(0)?.map(|_| r.get(1)).transpose(),
        )
        .optional()?;
    let Some(place) = copy else { return Ok(()) };
    let upto: Option<i64> = match place {
        None => None,
        Some(n) => Some(conn.query_row(
            "SELECT id FROM messages WHERE chat_id = ?1 ORDER BY id LIMIT 1 OFFSET ?2",
            params![to, n - 1],
            |r| r.get(0),
        )?),
    };
    conn.execute(
        "UPDATE chat_memory SET upto = ?3, (summary, edited, updated_at) =
             (SELECT m.summary, m.edited, m.updated_at FROM chat_memory m WHERE m.chat_id = ?1)
         WHERE chat_id = ?2",
        params![from, to, upto],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{sample, temp_store};
    use super::*;

    /// A chat with six messages; answers the store, its folder, the chat and the message ids.
    fn chat() -> (Store, std::path::PathBuf, i64, Vec<i64>) {
        let (mut s, dir) = temp_store();
        let c = s.add_character(&sample(r#"{"name":"Mira"}"#), None).unwrap().id;
        let chat = s.create_chat(c, None).unwrap();
        for i in 0..3 {
            s.add_message(chat, "user", &format!("Frage {i}")).unwrap();
            s.add_message(chat, "assistant", &format!("Antwort {i}")).unwrap();
        }
        let ids = s.messages(chat).unwrap().iter().map(|m| m.id).collect();
        (s, dir, chat, ids)
    }

    #[test]
    fn memory_is_kept_and_edited() {
        let (mut s, dir, chat, ids) = chat();
        assert_eq!(s.memory(chat).unwrap(), ChatMemory::default());
        s.save_summary(chat, "Alt.", ids[1]).unwrap();
        s.set_memory_note(chat, "Leise.").unwrap();
        s.set_memory_auto(chat, false).unwrap();
        let (a, b) = (s.add_fact(chat, "A").unwrap(), s.add_fact(chat, "B").unwrap());
        s.edit_fact(a, "A2").unwrap();
        s.delete_fact(b).unwrap();
        assert_eq!((s.fact_chat(a).unwrap(), s.fact_chat(b).unwrap()), (Some(chat), None));
        assert!(s.set_dropped(chat, 2, Some(ids[1])).unwrap());
        assert!(!s.set_dropped(chat, 2, Some(ids[1])).unwrap(), "nothing new");
        s.edit_summary(chat, "Von Hand.").unwrap();
        let m = s.memory(chat).unwrap();
        assert_eq!((m.summary.as_str(), m.upto, m.auto, m.edited, m.note.as_str()), ("Von Hand.", Some(ids[1]), false, true, "Leise."));
        assert_eq!((m.dropped, m.dropped_upto, m.facts), (2, Some(ids[1]), vec![Fact { id: a, text: "A2".into() }]));
        assert!(m.updated_at.is_some());
        s.edit_summary(chat, "").unwrap();
        let m = s.memory(chat).unwrap();
        assert_eq!((m.summary.as_str(), m.upto, m.edited), ("", None, false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rewinding_before_the_summary_invalidates_it_and_an_id_is_never_mistaken() {
        let (mut s, dir, chat, ids) = chat();
        s.save_summary(chat, "Bis vier.", ids[3]).unwrap();
        s.set_dropped(chat, 4, Some(ids[3])).unwrap();
        s.rewind(chat, ids[4]).unwrap();
        assert_eq!(s.memory(chat).unwrap().summary, "Bis vier.", "a rewind behind it changes nothing");
        s.undo_rewind(chat).unwrap();
        s.rewind(chat, ids[2]).unwrap();
        let m = s.memory(chat).unwrap();
        assert_eq!((m.summary.as_str(), m.upto, m.dropped), ("", None, 0));
        s.undo_rewind(chat).unwrap();
        assert_eq!(s.memory(chat).unwrap().upto, Some(ids[3]), "the undo brings it back");
        // Rewound for good: new messages reuse the freed ids, and none of them is summarised.
        s.rewind(chat, ids[2]).unwrap();
        for _ in 0..4 {
            s.add_message(chat, "user", "neu").unwrap();
        }
        assert!(s.messages(chat).unwrap().iter().any(|m| m.id == ids[3]), "the id is in use again");
        let m = s.memory(chat).unwrap();
        assert_eq!((m.summary.as_str(), m.upto), ("", None));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_branch_takes_the_memory_that_fits_it() {
        let (mut s, dir, chat, ids) = chat();
        s.save_summary(chat, "Bis drei.", ids[2]).unwrap();
        s.set_memory_note(chat, "Leise.").unwrap();
        s.add_fact(chat, "A").unwrap();
        let far = s.fork_chat(chat, ids[4], "weit").unwrap();
        let m = s.memory(far).unwrap();
        let copy = s.messages(far).unwrap()[2].id;
        assert_ne!(copy, ids[2]);
        assert_eq!((m.summary.as_str(), m.upto, m.note.as_str(), m.facts.len()), ("Bis drei.", Some(copy), "Leise.", 1));
        let near = s.fork_chat(chat, ids[1], "nah").unwrap();
        let m = s.memory(near).unwrap();
        assert_eq!((m.summary.as_str(), m.upto, m.note.as_str(), m.facts.len()), ("", None, "Leise.", 1));
        // A chat that remembers nothing has a branch that remembers nothing.
        let character = s.chat_character_card(chat).unwrap().unwrap().0.info.id;
        let plain = s.create_chat(character, None).unwrap();
        let id = s.add_message(plain, "user", "x").unwrap().id;
        let branch = s.fork_chat(plain, id, "leer").unwrap();
        assert_eq!(s.memory(branch).unwrap(), ChatMemory::default());
        let _ = std::fs::remove_dir_all(dir);
    }
}
