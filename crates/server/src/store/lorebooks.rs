//! Standalone lorebooks (migration 22) and which of them a chat uses: a book is on by default when
//! it is global or belongs to the chat's character, and each chat can switch single books and its
//! card's own book on or off. The card's book stays in the card (`characters.raw_json`).

use rp_core::lore::{self, Book};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use super::{now, Res, Store};

/// Most lorebooks in the library.
pub const LOREBOOKS_MAX: i64 = 500;

/// A standalone lorebook with its entries.
pub struct Lorebook {
    pub id: i64,
    pub book: Book,
    /// On in every chat by default.
    pub global: bool,
    /// On in the chats of these characters by default.
    pub characters: Vec<i64>,
    pub updated_at: i64,
}

/// A lorebook in the overview.
#[derive(Serialize)]
pub struct LorebookInfo {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub entries: i64,
    pub global: bool,
    pub characters: Vec<i64>,
    pub updated_at: i64,
}

/// A lorebook as one chat sees it.
#[derive(Serialize)]
pub struct ChatBook {
    pub id: i64,
    pub name: String,
    pub entries: i64,
    pub on: bool,
    /// Why it is offered as on: `global`, `character` (also while this chat switched it off),
    /// `chat` (only this chat switched it on), or empty.
    pub why: &'static str,
}

/// What a chat uses.
#[derive(Serialize)]
pub struct ChatLore {
    pub card: CardLore,
    pub books: Vec<ChatBook>,
}

/// The card's own book in a chat.
#[derive(Serialize)]
pub struct CardLore {
    pub entries: usize,
    pub on: bool,
}

impl Store {
    pub fn lorebooks(&self) -> Res<Vec<LorebookInfo>> {
        let mut books = self
            .conn
            .prepare(
                "SELECT id, name, description, entry_count, is_global, updated_at FROM lorebooks
                 WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE, id",
            )?
            .query_map([], |r| {
                Ok(LorebookInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    entries: r.get(3)?,
                    global: r.get(4)?,
                    characters: vec![],
                    updated_at: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for b in &mut books {
            b.characters = self.lorebook_characters(b.id)?;
        }
        Ok(books)
    }

    /// The characters a book belongs to, without deleted ones.
    fn lorebook_characters(&self, id: i64) -> Res<Vec<i64>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT c.id FROM lorebook_characters l JOIN characters c ON c.id = l.character_id
                 WHERE l.lorebook_id = ?1 AND c.deleted_at IS NULL ORDER BY c.id",
            )?
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    pub fn lorebook(&self, id: i64) -> Res<Option<Lorebook>> {
        let row = self
            .conn
            .query_row(
                "SELECT name, description, scan_depth, budget, recursive, entries, is_global, updated_at FROM lorebooks
                 WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| {
                    let book = Book {
                        name: r.get(0)?,
                        description: r.get(1)?,
                        scan_depth: r.get::<_, u32>(2)? as usize,
                        budget: r.get::<_, u32>(3)? as usize,
                        recursive: r.get(4)?,
                        entries: vec![],
                    };
                    Ok((book, r.get::<_, String>(5)?, r.get(6)?, r.get(7)?))
                },
            )
            .optional()?;
        let Some((mut book, entries, global, updated_at)) = row else { return Ok(None) };
        book.entries = serde_json::from_str(&entries)?;
        Ok(Some(Lorebook { id, book, global, characters: self.lorebook_characters(id)?, updated_at }))
    }

    pub fn lorebook_count(&self) -> Res<i64> {
        Ok(self.conn.query_row("SELECT count(*) FROM lorebooks WHERE deleted_at IS NULL", [], |r| r.get(0))?)
    }

    /// Stores a new book (`id` None) or replaces one, with the characters it belongs to; answers
    /// its id. The caller checked the book and that the characters exist.
    pub fn save_lorebook(&mut self, id: Option<i64>, book: &Book, global: bool, characters: &[i64]) -> Res<i64> {
        let (t, entries, count) = (now(), serde_json::to_string(&book.entries)?, i64::try_from(book.entries.len())?);
        let (depth, budget) = (u32::try_from(book.scan_depth)?, u32::try_from(book.budget)?);
        let tx = self.conn.transaction()?;
        let id = match id {
            Some(id) => {
                tx.execute(
                    "UPDATE lorebooks SET name = ?2, description = ?3, is_global = ?4, scan_depth = ?5, budget = ?6, recursive = ?7,
                            entries = ?8, entry_count = ?9, updated_at = ?10 WHERE id = ?1",
                    params![id, book.name, book.description, global, depth, budget, book.recursive, entries, count, t],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO lorebooks (name, description, is_global, scan_depth, budget, recursive, entries, entry_count, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
                    params![book.name, book.description, global, depth, budget, book.recursive, entries, count, t],
                )?;
                tx.last_insert_rowid()
            }
        };
        tx.execute("DELETE FROM lorebook_characters WHERE lorebook_id = ?1", [id])?;
        for c in characters {
            tx.execute("INSERT OR IGNORE INTO lorebook_characters (lorebook_id, character_id) VALUES (?1, ?2)", [id, *c])?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// Deletes a book (undo: `deleted` false, until the app starts again). False: no such book.
    pub fn set_lorebook_deleted(&mut self, id: i64, deleted: bool) -> Res<bool> {
        let n = self.conn.execute("UPDATE lorebooks SET deleted_at = ?2 WHERE id = ?1", params![id, deleted.then(now)])?;
        Ok(n > 0)
    }

    /// The book inside a character's card, named after the character when it has no name of its
    /// own. None: the card has none.
    pub fn card_lorebook(&self, character_id: i64) -> Res<Option<Book>> {
        let row: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT name, raw_json FROM characters WHERE id = ?1 AND deleted_at IS NULL AND instr(raw_json, 'character_book') > 0",
                [character_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((name, raw)) = row else { return Ok(None) };
        let Some(mut book) = lore::card_book(&serde_json::from_str::<Value>(&raw)?) else { return Ok(None) };
        book.clip();
        if book.name.is_empty() {
            book.name = name.chars().take(lore::MAX_NAME_CHARS).collect();
        }
        Ok(Some(book))
    }

    /// Whether this chat uses its card's own book. None: no such chat.
    fn chat_card_lore_on(&self, chat_id: i64) -> Res<Option<bool>> {
        Ok(self
            .conn
            .query_row("SELECT lore_card FROM chats WHERE id = ?1 AND deleted_at IS NULL", [chat_id], |r| r.get(0))
            .optional()?)
    }

    /// Every book as this chat sees it, and the character it belongs to (in a group the first
    /// member that has it).
    fn chat_books(&self, chat_id: i64) -> Res<Vec<(ChatBook, Option<i64>)>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT b.id, b.name, b.entry_count, b.is_global,
                        COALESCE(
                            (SELECT l.character_id FROM chat_members m JOIN characters c ON c.id = m.character_id AND c.deleted_at IS NULL
                             JOIN lorebook_characters l ON l.character_id = m.character_id AND l.lorebook_id = b.id
                             WHERE m.chat_id = ch.id AND m.removed = 0 ORDER BY m.position, m.character_id LIMIT 1),
                            (SELECT l.character_id FROM lorebook_characters l WHERE l.lorebook_id = b.id AND l.character_id = ch.character_id)),
                        (SELECT is_on FROM chat_lorebooks c WHERE c.chat_id = ch.id AND c.lorebook_id = b.id)
                 FROM chats ch CROSS JOIN lorebooks b
                 WHERE ch.id = ?1 AND ch.deleted_at IS NULL AND b.deleted_at IS NULL ORDER BY b.name COLLATE NOCASE, b.id",
            )?
            .query_map([chat_id], |r| {
                let (global, owner, switched): (bool, Option<i64>, Option<bool>) = (r.get(3)?, r.get(4)?, r.get(5)?);
                let bound = owner.is_some();
                let on = switched.unwrap_or(global || bound);
                let why = match (global, bound) {
                    (true, _) => "global",
                    (_, true) => "character",
                    _ if on => "chat",
                    _ => "",
                };
                Ok((ChatBook { id: r.get(0)?, name: r.get(1)?, entries: r.get(2)?, on, why }, owner))
            })?
            .collect::<Result<_, _>>()?)
    }

    /// What a chat uses. None: no such chat.
    pub fn chat_lore(&self, chat_id: i64) -> Res<Option<ChatLore>> {
        let Some(on) = self.chat_card_lore_on(chat_id)? else { return Ok(None) };
        let players = self.players(chat_id)?;
        if players.is_empty() {
            return Ok(None);
        }
        let mut entries = 0;
        for id in players {
            entries += self.card_lorebook(id)?.map_or(0, |b| b.entries.len());
        }
        let books = self.chat_books(chat_id)?.into_iter().map(|(b, _)| b).collect();
        Ok(Some(ChatLore { card: CardLore { entries, on }, books }))
    }

    /// The books whose entries can go into this chat's prompt, each with the character whose book
    /// it is (None: nobody's): the cards' own in the order of the members, then the others by id.
    pub fn chat_lore_books(&self, chat_id: i64) -> Res<Vec<(Option<i64>, Book)>> {
        let Some(card_on) = self.chat_card_lore_on(chat_id)? else { return Ok(vec![]) };
        let mut books = vec![];
        if card_on {
            for id in self.players(chat_id)? {
                books.extend(self.card_lorebook(id)?.map(|b| (Some(id), b)));
            }
        }
        let mut on: Vec<(i64, Option<i64>)> =
            self.chat_books(chat_id)?.into_iter().filter(|(b, _)| b.on && b.entries > 0).map(|(b, owner)| (b.id, owner)).collect();
        on.sort_unstable();
        for (id, owner) in on {
            books.extend(self.lorebook(id)?.map(|b| (owner, b.book)));
        }
        Ok(books)
    }

    /// The characters that play in a chat: its own, in a group all members in their order.
    fn players(&self, chat_id: i64) -> Res<Vec<i64>> {
        Ok(match self.group(chat_id)? {
            Some(group) => group.members.iter().map(|m| m.character_id).collect(),
            None => self.chat_character(chat_id)?.into_iter().collect(),
        })
    }

    /// Switches the card's book and single books on or off for one chat. A switch that matches the
    /// default is forgotten, so the chat follows the book again. Err: `chat_missing`,
    /// `lorebook_missing` (nothing is changed then).
    pub fn set_chat_lore(&mut self, chat_id: i64, card_on: Option<bool>, books: &[(i64, bool)]) -> Res<Result<(), &'static str>> {
        if self.chat_card_lore_on(chat_id)?.is_none() {
            return Ok(Err("chat_missing"));
        }
        let known = self.chat_books(chat_id)?;
        let mut switches = vec![];
        for &(id, on) in books {
            let Some(book) = known.iter().map(|(b, _)| b).find(|b| b.id == id) else { return Ok(Err("lorebook_missing")) };
            switches.push((id, on, matches!(book.why, "global" | "character")));
        }
        let tx = self.conn.transaction()?;
        if let Some(on) = card_on {
            tx.execute("UPDATE chats SET lore_card = ?2 WHERE id = ?1", params![chat_id, on])?;
        }
        for (id, on, default) in switches {
            if on == default {
                tx.execute("DELETE FROM chat_lorebooks WHERE chat_id = ?1 AND lorebook_id = ?2", [chat_id, id])?;
            } else {
                tx.execute(
                    "INSERT INTO chat_lorebooks (chat_id, lorebook_id, is_on) VALUES (?1, ?2, ?3)
                     ON CONFLICT (chat_id, lorebook_id) DO UPDATE SET is_on = excluded.is_on",
                    params![chat_id, id, on],
                )?;
            }
        }
        tx.commit()?;
        Ok(Ok(()))
    }
}
