//! The lorebook routes through the real server, over HTTP: books, import and export, the card's own
//! book, what a chat uses, and what survives a restart.

use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use crate::{start, Config, WebUi};

#[tokio::test]
async fn lorebook_routes_over_http() {
    let dir = std::env::temp_dir().join(format!("rp-app-lorebook-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("web")).unwrap();
    let running = start(Config {
        port: 0,
        lan: false,
        web: WebUi::Dir(dir.join("web")),
        llama_url: "http://127.0.0.1:1".into(),
        data_dir: dir.join("data"),
        engine_note: Arc::new(Mutex::new(None)),
        log: None,
        manage_engine: false,
    })
    .await
    .unwrap();
    let base = format!("http://127.0.0.1:{}/api", running.addr.port());
    let c = reqwest::Client::new();
    let auth = format!("Bearer {}", running.token);
    // Any body: a JSON value as JSON; the answer as (status, JSON or null).
    let call = |method: Method, path: String, body: Option<Value>| {
        let mut req = c.request(method, format!("{base}{path}")).header("authorization", &auth);
        if let Some(body) = body {
            req = req.json(&body);
        }
        async move {
            let res = req.send().await.unwrap();
            let status = res.status();
            (status, serde_json::from_slice::<Value>(&res.bytes().await.unwrap()).unwrap_or(Value::Null))
        }
    };
    let get = |path: String| call(Method::GET, path, None);
    let post = |path: String, body: Value| call(Method::POST, path, Some(body));
    let put = |path: String, body: Value| call(Method::PUT, path, Some(body));
    let code = |(status, body): (StatusCode, Value)| (status.as_u16(), body["error"].as_str().unwrap_or_default().to_string());

    // Two characters, one with a book in the card.
    let draft = |name: &str, lore: Value| json!({ "draft": { "name": name, "description": "Keeps the light.", "first_mes": "Hi.", "lore": lore } });
    let lore = json!([{ "name": "The lamp", "keys": ["lamp"], "content": "Ninety years old.", "constant": false, "enabled": true }]);
    let ilse = post("/builder/save".into(), draft("Ilse", lore)).await.1["id"].as_i64().unwrap();
    let mara = post("/builder/save".into(), draft("Mara", json!([]))).await.1["id"].as_i64().unwrap();
    let chat = post("/chats".into(), json!({ "character_id": ilse })).await.1["chat_id"].as_i64().unwrap();

    // Create, change, try out.
    assert_eq!(code(post("/lorebooks".into(), json!({ "name": "  " })).await), (400, "bad_name".into()));
    let (status, book) = post("/lorebooks".into(), json!({ "name": " Coast ", "entries": [{ "title": "Pier", "keys": ["pier", "/dock(s)?/i"], "content": "Old wood." }] })).await;
    assert_eq!(status, StatusCode::OK);
    let id = book["id"].as_i64().unwrap();
    assert_eq!((book["name"].as_str(), book["scan_depth"].as_u64(), book["budget"].as_u64(), book["regex_keys"].as_u64()), (Some("Coast"), Some(4), Some(800), Some(1)));
    assert_eq!((book["entries"][0]["whole_word"].as_bool(), book["entries"][0]["id"].as_str()), (Some(true), Some("0")));
    assert_eq!(code(put(format!("/lorebooks/{id}"), json!({ "characters": [999] })).await), (404, "character_missing".into()));
    assert_eq!(code(put("/lorebooks/999".into(), json!({})).await), (404, "lorebook_missing".into()));
    let (_, book) = put(format!("/lorebooks/{id}"), json!({ "characters": [mara], "budget": 500, "recursive": true })).await;
    assert_eq!((book["characters"].clone(), book["budget"].as_u64(), book["entries"].as_array().map(Vec::len)), (json!([mara]), Some(500), Some(1)));
    assert_eq!(get(format!("/lorebooks/{id}")).await.1, book);
    let list = get("/lorebooks".into()).await.1;
    assert_eq!((list["books"][0]["entries"].as_u64(), list["books"][0]["global"].as_bool()), (Some(1), Some(false)));
    assert_eq!(post(format!("/lorebooks/{id}/test"), json!({ "text": "on the PIER" })).await.1, json!({ "hits": [{ "id": "0", "title": "Pier", "by": "pier" }] }));
    assert_eq!(post(format!("/lorebooks/{id}/test"), json!({ "text": "piers" })).await.1, json!({ "hits": [] }));

    // Limits.
    let long = json!({ "name": "Big", "entries": [{ "keys": ["a"], "content": "x".repeat(rp_core::lore::MAX_CONTENT_CHARS + 1) }] });
    assert_eq!(code(post("/lorebooks".into(), long).await), (400, "lorebook_too_big".into()));
    let many: Vec<Value> = (0..=rp_core::lore::MAX_ENTRIES).map(|_| json!({ "keys": ["a"], "content": "b" })).collect();
    assert_eq!(code(post("/lorebooks/import".into(), json!({ "entries": many })).await), (400, "lorebook_too_big".into()));

    // Export and import again: the same entries; other files are refused.
    let res = c.get(format!("{base}/lorebooks/{id}/export")).header("authorization", &auth).send().await.unwrap();
    assert!(res.headers()["content-disposition"].to_str().unwrap().contains("Coast.json"));
    let file: Value = res.json().await.unwrap();
    assert_eq!(file["entries"]["0"]["key"], json!(["pier", "/dock(s)?/i"]));
    let again = post("/lorebooks/import".into(), file.clone()).await.1;
    assert_eq!((again["name"].clone(), again["entries"].clone(), again["regex_keys"].as_u64()), (book["name"].clone(), book["entries"].clone(), Some(1)));
    let named = post("/lorebooks/import?name=Harbour".into(), json!({ "entries": file["entries"] })).await.1;
    assert_eq!(named["name"], "Harbour");
    assert_eq!(code(post("/lorebooks/import".into(), json!({ "name": "x" })).await), (400, "not_a_lorebook".into()));
    let raw = c.post(format!("{base}/lorebooks/import")).header("authorization", &auth).body("no json").send().await.unwrap();
    assert_eq!(raw.status(), StatusCode::BAD_REQUEST);
    // A card picture with a book.
    let png = c.get(format!("{base}/characters/{ilse}/export?format=png")).header("authorization", &auth).send().await.unwrap().bytes().await.unwrap();
    let from_card: Value = c.post(format!("{base}/lorebooks/import")).header("authorization", &auth).body(png.to_vec()).send().await.unwrap().json().await.unwrap();
    assert_eq!(from_card["entries"][0]["content"], "Ninety years old.");

    // The card's own book.
    let own = get(format!("/characters/{ilse}/lorebook")).await.1;
    assert_eq!((own["id"].clone(), own["entries"][0]["title"].as_str(), own["characters"].clone()), (Value::Null, Some("The lamp"), json!([ilse])));
    assert_eq!(get(format!("/characters/{mara}/lorebook")).await.1["entries"], json!([]));
    assert_eq!(code(get("/characters/999/lorebook".into()).await), (404, "character_missing".into()));
    assert_eq!(code(call(Method::POST, format!("/characters/{mara}/lorebook/copy"), None).await), (400, "not_a_lorebook".into()));
    let copy = call(Method::POST, format!("/characters/{ilse}/lorebook/copy"), None).await.1;
    assert!(copy["id"].is_i64() && copy["entries"] == own["entries"]);

    // What the chat uses: off, through the character, everywhere, and its own switches.
    let of = |lore: &Value, id: i64| {
        let b = lore["books"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap().clone();
        (b["on"].as_bool().unwrap(), b["why"].as_str().unwrap().to_string())
    };
    let path = format!("/chats/{chat}/lore");
    let lore = get(path.clone()).await.1;
    assert_eq!((lore["card"].clone(), lore["last"].clone(), of(&lore, id)), (json!({ "entries": 1, "on": true }), json!(null), (false, "".into())));
    put(format!("/lorebooks/{id}"), json!({ "characters": [ilse, mara] })).await;
    assert_eq!(of(&get(path.clone()).await.1, id), (true, "character".into()));
    put(format!("/lorebooks/{id}"), json!({ "global": true })).await;
    assert_eq!(of(&get(path.clone()).await.1, id), (true, "global".into()));
    let copy_id = copy["id"].as_i64().unwrap();
    let lore = put(path.clone(), json!({ "card_on": false, "books": { id.to_string(): false, copy_id.to_string(): true } })).await.1;
    assert_eq!((lore["card"]["on"].as_bool(), of(&lore, id), of(&lore, copy_id)), (Some(false), (false, "global".into()), (true, "chat".into())));
    assert_eq!(code(put(path.clone(), json!({ "card_on": true, "books": { "999": true } })).await), (404, "lorebook_missing".into()));
    assert_eq!(get(path.clone()).await.1, lore, "nothing changed");
    assert_eq!(code(get("/chats/999/lore".into()).await), (404, "chat_missing".into()));

    // A fork keeps the switches.
    // (The greeting is the first message of the new database.)
    let fork = post("/messages/1/fork".into(), json!({ "title": "Fork" })).await.1["chat_id"].as_i64().unwrap();
    assert_eq!(get(format!("/chats/{fork}/lore")).await.1, lore);

    // Delete, undo.
    assert_eq!(call(Method::DELETE, format!("/lorebooks/{id}"), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(code(get(format!("/lorebooks/{id}")).await), (404, "lorebook_missing".into()));
    assert_eq!(call(Method::POST, format!("/lorebooks/{id}/restore"), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(of(&get(path).await.1, id), (false, "global".into()), "the chat's switch is still there");
    let _ = std::fs::remove_dir_all(&dir);
}
