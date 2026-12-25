//! Group chats: a chat with several members (`chat_members`). The first one is also the chat's
//! `character_id`, so everything that lists chats by character finds the group there.

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use super::{now, Res, Store};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroupMember {
    pub character_id: i64,
    pub name: String,
    pub muted: bool,
    pub position: i64,
}

/// Someone who has left the group (taken out, or the character was deleted) but whose messages
/// may still stand in it. A negative id: the character is gone for good.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormerMember {
    pub character_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub mode: String,
    pub members: Vec<GroupMember>,
    pub former: Vec<FormerMember>,
}

impl Group {
    pub fn member(&self, character_id: i64) -> Option<&GroupMember> {
        self.members.iter().find(|m| m.character_id == character_id)
    }

    /// The name of a member or former member.
    pub fn name_of(&self, character_id: i64) -> Option<&str> {
        let former = || self.former.iter().find(|m| m.character_id == character_id).map(|m| m.name.as_str());
        self.member(character_id).map(|m| m.name.as_str()).or_else(former)
    }
}

/// A group in the list of groups.
#[derive(Debug, Clone, Serialize)]
pub struct GroupInfo {
    pub chat_id: i64,
    pub title: String,
    pub updated_at: i64,
    pub messages: i64,
    /// Start of the newest reply, and who wrote it (null: no reply yet).
    pub last: String,
    pub last_character_id: Option<i64>,
    pub members: Vec<GroupMember>,
}

impl Store {
    /// A new group with `members` (at least one, each once, all existing; the first is the main
    /// figure). `greetings` are the variants of the main figure's first message (none: no greeting).
    pub fn create_group(&mut self, members: &[i64], title: &str, mode: &str, greetings: &[String]) -> Res<i64> {
        let main = *members.first().ok_or("a group needs members")?;
        let t = now();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO chats (character_id, created_at, updated_at, title, group_mode, persona_id)
             VALUES (?1, ?2, ?2, ?3, ?4, (SELECT p.id FROM characters c JOIN personas p ON p.id = c.default_persona_id WHERE c.id = ?1))",
            params![main, t, title, mode],
        )?;
        let id = tx.last_insert_rowid();
        for (position, member) in members.iter().enumerate() {
            tx.execute("INSERT INTO chat_members (chat_id, character_id, position) VALUES (?1, ?2, ?3)", params![id, member, position as i64])?;
        }
        if let Some(first) = greetings.first() {
            let swipes = (greetings.len() > 1).then(|| serde_json::to_string(greetings)).transpose()?;
            tx.execute(
                "INSERT INTO messages (chat_id, role, content, created_at, swipes, swipe_id, character_id) VALUES (?1, 'assistant', ?2, ?3, ?4, ?5, ?6)",
                params![id, first, t, swipes, swipes.is_some().then_some(0i64), main],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// The group of a chat. None: no such chat, or a chat with one figure.
    pub fn group(&self, chat_id: i64) -> Res<Option<Group>> {
        let mode: Option<Option<String>> = self
            .conn
            .query_row("SELECT group_mode FROM chats WHERE id = ?1 AND deleted_at IS NULL", params![chat_id], |r| r.get(0))
            .optional()?;
        let Some(mode) = mode.flatten() else { return Ok(None) };
        let mut group = Group { mode, members: vec![], former: vec![] };
        let mut stmt = self.conn.prepare(
            "SELECT g.character_id, COALESCE(c.name, g.name), g.muted, g.position, g.removed = 0 AND c.id IS NOT NULL AND c.deleted_at IS NULL
             FROM chat_members g LEFT JOIN characters c ON c.id = g.character_id
             WHERE g.chat_id = ?1 ORDER BY g.position, g.character_id",
        )?;
        let rows = stmt.query_map(params![chat_id], |r| {
            Ok((GroupMember { character_id: r.get(0)?, name: r.get(1)?, muted: r.get(2)?, position: r.get(3)? }, r.get::<_, bool>(4)?))
        })?;
        for row in rows {
            let (member, live) = row?;
            if live {
                group.members.push(member);
            } else {
                group.former.push(FormerMember { character_id: member.character_id, name: member.name });
            }
        }
        Ok(Some(group))
    }

    /// All groups, the last used one first.
    pub fn groups(&self) -> Res<Vec<GroupInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT ch.id, ch.title, ch.updated_at,
                    (SELECT COUNT(*) FROM messages m WHERE m.chat_id = ch.id AND m.deleted_at IS NULL),
                    COALESCE(substr(l.content, 1, 240), ''), l.character_id
             FROM chats ch JOIN characters c ON c.id = ch.character_id
             LEFT JOIN messages l ON l.id = (SELECT MAX(m.id) FROM messages m WHERE m.chat_id = ch.id AND m.deleted_at IS NULL
                                             AND m.role = 'assistant' AND m.content <> '')
             WHERE ch.group_mode IS NOT NULL AND ch.deleted_at IS NULL AND c.deleted_at IS NULL
             ORDER BY ch.updated_at DESC, ch.id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(GroupInfo {
                chat_id: r.get(0)?,
                title: r.get(1)?,
                updated_at: r.get(2)?,
                messages: r.get(3)?,
                last: r.get(4)?,
                last_character_id: r.get(5)?,
                members: vec![],
            })
        })?;
        let mut groups = rows.collect::<Result<Vec<_>, _>>()?;
        for g in &mut groups {
            g.members = self.group(g.chat_id)?.map(|g| g.members).unwrap_or_default();
        }
        Ok(groups)
    }

    /// Sets who is in the group, in this order, and who is muted. Members that are not in the
    /// list leave it; their messages stay. The first member becomes the chat's main figure.
    pub fn set_group(&mut self, chat_id: i64, mode: &str, members: &[(i64, bool)]) -> Res<()> {
        let main = members.first().ok_or("a group needs members")?.0;
        let tx = self.conn.transaction()?;
        // A deleted character stays a member, so taking the deletion back brings it back here too.
        tx.execute(
            "UPDATE chat_members SET removed = 1
             WHERE chat_id = ?1 AND character_id IN (SELECT id FROM characters WHERE deleted_at IS NULL)",
            params![chat_id],
        )?;
        for (position, (member, muted)) in members.iter().enumerate() {
            tx.execute(
                "INSERT INTO chat_members (chat_id, character_id, position, muted) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (chat_id, character_id) DO UPDATE SET position = excluded.position, muted = excluded.muted, removed = 0",
                params![chat_id, member, position as i64, muted],
            )?;
        }
        tx.execute("UPDATE chats SET group_mode = ?2, character_id = ?3 WHERE id = ?1", params![chat_id, mode, main])?;
        tx.commit()?;
        Ok(())
    }

    /// Before deleted characters go for good: their names stay with the groups they were in, under
    /// a negative id of their own. (SQLite gives a freed id to the next new character, which must
    /// not take over their messages.)
    pub(super) fn keep_names_of_deleted(&mut self) -> Res<()> {
        let tx = self.conn.transaction()?;
        let gone: Vec<(i64, String)> = tx
            .prepare("SELECT id, name FROM characters WHERE deleted_at IS NOT NULL AND id IN (SELECT character_id FROM chat_members)")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, name) in gone {
            let ghost: i64 = tx.query_row("SELECT MIN(0, COALESCE(MIN(character_id), 0)) - 1 FROM chat_members", [], |r| r.get(0))?;
            tx.execute(
                "UPDATE messages SET character_id = ?2 WHERE character_id = ?1 AND chat_id IN (SELECT chat_id FROM chat_members WHERE character_id = ?1)",
                params![id, ghost],
            )?;
            tx.execute("UPDATE chat_members SET character_id = ?2, name = ?3, removed = 1 WHERE character_id = ?1", params![id, ghost, name])?;
        }
        tx.commit()?;
        Ok(())
    }
}
