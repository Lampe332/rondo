//! Group chats: create one, the list of groups, their members and mode, and letting one figure
//! speak. Everything else (messages, variants, export, deleting) works as in every other chat.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rp_core::group::Mode;
use serde::Deserialize;
use serde_json::json;

use super::chats::TITLE_MAX;
use crate::error::{ApiError, ApiResult};
use crate::AppState;

/// An error code of the hub as an answer.
fn refused(code: &'static str) -> ApiError {
    match code {
        "character_missing" => ApiError::not_found(code),
        "benchmark" => ApiError::conflict(code),
        _ => ApiError::message(code),
    }
}

/// `auto`, `order`, `manual`; None if it is left out. Err: `bad_mode`.
fn mode(name: Option<&str>) -> Result<Option<Mode>, ApiError> {
    name.map(|n| Mode::parse(n).ok_or(ApiError::bad_request("bad_mode"))).transpose()
}

pub(super) async fn get_groups(State(st): State<AppState>) -> ApiResult {
    let groups = st.hub.store(|s| s.groups())?;
    Ok(Json(json!({ "groups": groups })).into_response())
}

#[derive(Deserialize)]
pub(super) struct NewGroup {
    /// 2 to 8 characters; the first one is the main figure.
    character_ids: Vec<i64>,
    #[serde(default)]
    title: String,
    mode: Option<String>,
    /// `first` (the main figure opens with its greeting, the default) or `none`.
    greeting: Option<String>,
}

pub(super) async fn post_group(State(st): State<AppState>, Json(body): Json<NewGroup>) -> ApiResult {
    let title = body.title.trim();
    if title.chars().count() > TITLE_MAX {
        return Err(ApiError::bad_request("bad_title"));
    }
    let mode = mode(body.mode.as_deref())?.unwrap_or_default();
    let greeting = match body.greeting.as_deref() {
        None | Some("first") => true,
        Some("none") => false,
        Some(_) => return Err(ApiError::bad_request("bad_greeting")),
    };
    let chat_id = st.hub.create_group(&body.character_ids, title, mode, greeting).map_err(refused)?;
    Ok(Json(json!({ "chat_id": chat_id })).into_response())
}

pub(super) async fn get_group(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    Ok(Json(st.hub.group(id).map_err(refused)?).into_response())
}

#[derive(Deserialize)]
pub(super) struct MemberEdit {
    character_id: i64,
    #[serde(default)]
    muted: bool,
    /// Where it stands; left out: as in the list.
    position: Option<i64>,
}

#[derive(Deserialize)]
pub(super) struct GroupEdit {
    mode: Option<String>,
    members: Vec<MemberEdit>,
}

/// Body = all members after the change (who is left out leaves the group). Answers the group.
pub(super) async fn put_group(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<GroupEdit>) -> ApiResult {
    let mode = mode(body.mode.as_deref())?;
    let mut members = body.members;
    // Positions count only when every member has one, else the order of the list.
    if members.iter().all(|m| m.position.is_some()) {
        members.sort_by_key(|m| m.position);
    }
    let members: Vec<(i64, bool)> = members.iter().map(|m| (m.character_id, m.muted)).collect();
    Ok(Json(st.hub.set_group(id, mode, &members).map_err(refused)?).into_response())
}

#[derive(Deserialize)]
pub(super) struct Speak {
    character_id: i64,
}

/// This figure writes next, also without a new message of the user.
pub(super) async fn speak(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<Speak>) -> ApiResult {
    st.hub.speak(id, body.character_id).map_err(refused)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[cfg(test)]
mod tests {
    //! The group routes through the real server.

    use std::sync::{Arc, Mutex};

    use serde_json::{json, Value};

    use crate::store::tests::{sample, temp_store};
    use crate::{start, Config, WebUi};

    #[tokio::test]
    async fn a_group_over_http() {
        let (mut store, dir) = temp_store();
        let mut add = |name: &str| {
            let card = json!({ "name": name, "first_mes": "Hallo {{user}}." }).to_string();
            store.add_character(&sample(&card), None).unwrap().id
        };
        let (mara, jon, ida) = (add("Mara"), add("Jon"), add("Ida"));
        drop(store);
        std::fs::create_dir_all(dir.join("web")).unwrap();
        let running = start(Config {
            port: 0,
            lan: false,
            web: WebUi::Dir(dir.join("web")),
            llama_url: "http://127.0.0.1:1".into(),
            data_dir: dir.clone(),
            engine_note: Arc::new(Mutex::new(None)),
            log: None,
            manage_engine: false,
        })
        .await
        .unwrap();
        let base = format!("http://127.0.0.1:{}/api", running.addr.port());
        let (client, token) = (reqwest::Client::new(), running.token.clone());
        let call = |method: &str, path: String, body: Option<Value>| {
            let mut req = client.request(method.parse().unwrap(), format!("{base}{path}")).bearer_auth(&token);
            if let Some(body) = body {
                req = req.json(&body);
            }
            async move {
                let resp = req.send().await.unwrap();
                let status = resp.status().as_u16();
                (status, serde_json::from_str::<Value>(&resp.text().await.unwrap()).unwrap_or(Value::Null))
            }
        };

        let too_few = call("POST", "/groups".into(), Some(json!({ "character_ids": [mara, mara] }))).await;
        assert_eq!((too_few.0, &too_few.1["error"]), (400, &json!("group_size")));
        assert_eq!(call("POST", "/groups".into(), Some(json!({ "character_ids": [mara, 999] }))).await.0, 404);
        assert_eq!(call("POST", "/groups".into(), Some(json!({ "character_ids": [mara, jon], "mode": "chaos" }))).await.0, 400);

        let (status, made) = call("POST", "/groups".into(), Some(json!({ "character_ids": [mara, jon], "title": "Runde" }))).await;
        assert_eq!(status, 200, "{made}");
        let chat = made["chat_id"].as_i64().unwrap();
        let (_, list) = call("GET", "/groups".into(), None).await;
        assert_eq!(list["groups"][0]["chat_id"], chat);
        assert_eq!(list["groups"][0]["title"], "Runde");
        assert_eq!(list["groups"][0]["messages"], 1);
        assert_eq!(list["groups"][0]["last_character_id"], mara);
        assert_eq!(list["groups"][0]["members"][1], json!({ "character_id": jon, "name": "Jon", "muted": false, "position": 1 }));

        // Positions decide the order; Mara leaves, Ida comes.
        let edit = json!({ "mode": "manual", "members": [
            { "character_id": jon, "name": "Jon", "muted": true, "position": 1 },
            { "character_id": ida, "name": "Ida", "muted": false, "position": 0 },
        ] });
        let (status, group) = call("PUT", format!("/chats/{chat}/group"), Some(edit)).await;
        assert_eq!(status, 200, "{group}");
        assert_eq!(group, call("GET", format!("/chats/{chat}/group"), None).await.1);
        assert_eq!(group["mode"], "manual");
        assert_eq!(group["members"][0], json!({ "character_id": ida, "name": "Ida", "muted": false, "position": 0 }));
        assert_eq!(group["members"][1]["muted"], true);
        assert_eq!(group["former"], json!([{ "character_id": mara, "name": "Mara" }]));

        let speak = call("POST", format!("/chats/{chat}/speak"), Some(json!({ "character_id": mara }))).await;
        assert_eq!((speak.0, &speak.1["error"]), (400, &json!("not_member")));
        assert_eq!(call("POST", format!("/chats/{chat}/speak"), Some(json!({ "character_id": ida }))).await.0, 204);
        assert_eq!(call("GET", "/chats/999/group".into(), None).await.0, 404);

        running.stop();
        let _ = std::fs::remove_dir_all(dir);
    }
}
