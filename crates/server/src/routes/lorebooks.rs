//! Lorebooks: the standalone books (create, change, import, export, try out), a card's own book,
//! and which books a chat uses. The entries and how they are found are in `rp_core::lore`.

use std::collections::BTreeMap;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rp_core::lore::{self, Book};
use rp_core::{card, prompt};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::chat::MESSAGE_MAX_CHARS;
use crate::error::{ApiError, ApiResult};
use crate::export;
use crate::logs::{Entry, Level};
use crate::store::{Lorebook, Store, LOREBOOKS_MAX};
use crate::AppState;

/// Largest book as JSON when it is created or changed.
pub(super) const MAX_BOOK_BYTES: usize = 8 * 1024 * 1024;

/// A book in full. `regex_keys`: how many keywords are regular expressions, which are only
/// compared as text.
fn book_json(id: Option<i64>, book: &Book, global: bool, characters: &[i64], updated_at: i64) -> Response {
    Json(json!({
        "id": id, "name": book.name, "description": book.description, "global": global, "characters": characters,
        "scan_depth": book.scan_depth, "budget": book.budget, "recursive": book.recursive,
        "entries": book.entries, "regex_keys": book.regex_keys(), "updated_at": updated_at,
    }))
    .into_response()
}

fn full(b: &Lorebook) -> Response {
    book_json(Some(b.id), &b.book, b.global, &b.characters, b.updated_at)
}

fn missing() -> ApiError {
    ApiError::not_found("lorebook_missing")
}

fn load(s: &Store, id: i64) -> Result<Lorebook, ApiError> {
    s.lorebook(id)?.ok_or_else(missing)
}

/// Tidies a book and checks its limits. Err: 400 `bad_name`, `lorebook_too_big`.
fn checked(book: &mut Book) -> Result<(), ApiError> {
    book.tidy();
    if book.name.is_empty() || book.name.chars().count() > lore::MAX_NAME_CHARS {
        return Err(ApiError::bad_request("bad_name"));
    }
    if !book.fits_limits() {
        return Err(ApiError::bad_request("lorebook_too_big"));
    }
    Ok(())
}

/// Stores a new book and answers it. Err: 409 `too_many_lorebooks`.
fn add(st: &AppState, mut book: Book) -> Result<Lorebook, ApiError> {
    checked(&mut book)?;
    let added = st.hub.store(|s| {
        if s.lorebook_count()? >= LOREBOOKS_MAX {
            return Err(ApiError::conflict("too_many_lorebooks"));
        }
        let id = s.save_lorebook(None, &book, false, &[])?;
        load(s, id)
    })?;
    st.hub.lorebooks_changed();
    Ok(added)
}

pub(super) async fn get_lorebooks(State(st): State<AppState>) -> ApiResult {
    let books = st.hub.store(|s| s.lorebooks())?;
    Ok(Json(json!({ "books": books })).into_response())
}

#[derive(Deserialize)]
pub(super) struct NewBook {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    entries: Vec<lore::Entry>,
}

pub(super) async fn post_lorebook(State(st): State<AppState>, Json(body): Json<NewBook>) -> ApiResult {
    let book = Book { name: body.name, description: body.description, entries: body.entries, ..Book::default() };
    Ok(full(&add(&st, book)?))
}

pub(super) async fn get_lorebook(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    Ok(full(&st.hub.store(|s| load(s, id))?))
}

#[derive(Deserialize)]
pub(super) struct BookEdit {
    name: Option<String>,
    description: Option<String>,
    global: Option<bool>,
    characters: Option<Vec<i64>>,
    scan_depth: Option<usize>,
    budget: Option<usize>,
    recursive: Option<bool>,
    entries: Option<Vec<lore::Entry>>,
}

/// Changes the fields that are given. Err: 404 `lorebook_missing`, `character_missing`; 400 as for
/// a new book.
pub(super) async fn put_lorebook(State(st): State<AppState>, Path(id): Path<i64>, Json(edit): Json<BookEdit>) -> ApiResult {
    let saved = st.hub.store(|s| {
        let Lorebook { mut book, global, characters, .. } = load(s, id)?;
        book.name = edit.name.unwrap_or(book.name);
        book.description = edit.description.unwrap_or(book.description);
        book.scan_depth = edit.scan_depth.unwrap_or(book.scan_depth);
        book.budget = edit.budget.unwrap_or(book.budget);
        book.recursive = edit.recursive.unwrap_or(book.recursive);
        book.entries = edit.entries.unwrap_or(book.entries);
        checked(&mut book)?;
        let characters = edit.characters.unwrap_or(characters);
        for c in &characters {
            if s.character(*c)?.is_none() {
                return Err(ApiError::not_found("character_missing"));
            }
        }
        s.save_lorebook(Some(id), &book, edit.global.unwrap_or(global), &characters)?;
        load(s, id)
    })?;
    st.hub.lorebooks_changed();
    Ok(full(&saved))
}

fn set_deleted(st: &AppState, id: i64, deleted: bool) -> ApiResult {
    if !st.hub.store(|s| s.set_lorebook_deleted(id, deleted))? {
        return Err(missing());
    }
    st.hub.lorebooks_changed();
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn delete_lorebook(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    set_deleted(&st, id, true)
}

pub(super) async fn restore_lorebook(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    set_deleted(&st, id, false)
}

/// The book in a file: World Info, a `character_book`, or a card (JSON or PNG) with one.
fn read_file(bytes: &[u8]) -> Option<Book> {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let v = match serde_json::from_slice::<Value>(text) {
        Ok(v) => v,
        Err(_) => card::parse(bytes).ok()?.raw,
    };
    let mut book = lore::read(&v)?;
    if book.name.is_empty() {
        // A card's book without a name is called like the character.
        let name = v.pointer("/data/name").or_else(|| v.get("name")).and_then(Value::as_str).unwrap_or_default();
        book.name = name.trim().chars().take(lore::MAX_NAME_CHARS).collect();
    }
    Some(book)
}

#[derive(Deserialize)]
pub(super) struct ImportQuery {
    /// What the book is called when the file does not say it (World Info has no name; the app
    /// passes the file's name).
    #[serde(default)]
    name: String,
}

pub(super) async fn post_import(State(st): State<AppState>, Query(q): Query<ImportQuery>, body: Bytes) -> ApiResult {
    let size = body.len();
    let book = tokio::task::spawn_blocking(move || read_file(&body)).await?;
    let mut book = book.ok_or(ApiError::bad_request("not_a_lorebook"))?;
    if book.name.trim().is_empty() {
        book.name = q.name.trim().chars().take(lore::MAX_NAME_CHARS).collect();
    }
    if book.name.is_empty() {
        book.name = "Lorebook".into();
    }
    let added = add(&st, book)?;
    st.log().write(Entry::new(Level::Info, "server", "import", "lorebook imported").data(json!({
        "lorebook_id": added.id, "bytes": size, "entries": added.book.entries.len(), "regex_keys": added.book.regex_keys(),
    })));
    Ok(full(&added))
}

pub(super) async fn get_export(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let b = st.hub.store(|s| load(s, id))?;
    let body = serde_json::to_vec_pretty(&b.book.to_world_info()).map_err(ApiError::storage)?;
    let name = format!("{}.json", export::safe_name(&b.book.name));
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (header::CONTENT_DISPOSITION, export::disposition(&name)),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        body,
    )
        .into_response())
}

#[derive(Deserialize)]
pub(super) struct TestText {
    text: String,
}

/// What a message with this text would bring in from the book, as the active persona.
pub(super) async fn post_test(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<TestText>) -> ApiResult {
    if body.text.chars().count() > MESSAGE_MAX_CHARS {
        return Err(ApiError::bad_request("too_long"));
    }
    let (b, user) = st.hub.store(|s| Ok::<_, ApiError>((load(s, id)?, s.active_persona()?.name)))?;
    // No chat, no character: `{{char}}` stays as it is written.
    let hits = tokio::task::spawn_blocking(move || b.book.select(&[&body.text], |t| prompt::resolve(t, "{{char}}", &user))).await?;
    let hits: Vec<Value> = hits.iter().map(|h| json!({ "id": h.id, "title": h.title, "by": h.by })).collect();
    Ok(Json(json!({ "hits": hits })).into_response())
}

/// The card's own book; without one an empty book named after the character.
pub(super) async fn get_card_lorebook(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let book = st.hub.store(|s| {
        let c = s.character(id)?.ok_or(ApiError::not_found("character_missing"))?;
        Ok::<_, ApiError>(s.card_lorebook(id)?.unwrap_or_else(|| Book { name: c.info.name, ..Book::default() }))
    })?;
    Ok(book_json(None, &book, false, &[id], 0))
}

/// A standalone copy of the card's book. It belongs to no character: the card's own book is
/// still on in its chats. Err: 400 `not_a_lorebook` (the card has none).
pub(super) async fn post_card_copy(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    let book = st.hub.store(|s| {
        s.character(id)?.ok_or(ApiError::not_found("character_missing"))?;
        s.card_lorebook(id)?.ok_or(ApiError::bad_request("not_a_lorebook"))
    })?;
    Ok(full(&add(&st, book)?))
}

fn chat_lore(st: &AppState, id: i64) -> ApiResult {
    let lore = st.hub.store(|s| s.chat_lore(id))?.ok_or(ApiError::not_found("chat_missing"))?;
    Ok(Json(json!({ "card": lore.card, "books": lore.books, "last": st.hub.lore_last(id) })).into_response())
}

pub(super) async fn get_chat_lore(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    chat_lore(&st, id)
}

#[derive(Deserialize)]
pub(super) struct ChatLoreEdit {
    card_on: Option<bool>,
    #[serde(default)]
    books: BTreeMap<i64, bool>,
}

pub(super) async fn put_chat_lore(State(st): State<AppState>, Path(id): Path<i64>, Json(edit): Json<ChatLoreEdit>) -> ApiResult {
    let books: Vec<(i64, bool)> = edit.books.into_iter().collect();
    st.hub.store(|s| s.set_chat_lore(id, edit.card_on, &books))?.map_err(ApiError::not_found)?;
    st.hub.lorebooks_changed();
    chat_lore(&st, id)
}
