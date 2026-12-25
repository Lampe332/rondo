//! Suggestions for the user's next message.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use rp_core::memory::SuggestKind;
use serde::Deserialize;
use serde_json::json;

use crate::error::{ApiError, ApiResult};
use crate::AppState;

/// Longest hint of what the suggestions should be about (characters).
const HINT_MAX: usize = 300;

#[derive(Deserialize)]
pub(super) struct SuggestBody {
    n: Option<usize>,
    kind: SuggestKind,
    #[serde(default)]
    hint: String,
}

/// Answers when the model is done; a closed connection or `stop` ends the work.
pub(super) async fn post_suggest(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<SuggestBody>) -> ApiResult {
    let n = body.n.unwrap_or(3);
    if !(1..=4).contains(&n) {
        return Err(ApiError::bad_request("bad_count"));
    }
    let hint = body.hint.trim();
    if hint.chars().count() > HINT_MAX {
        return Err(ApiError::bad_request("too_long"));
    }
    let suggestions = st.hub.suggest(id, body.kind, n, hint).await.map_err(ApiError::message)?;
    Ok(Json(json!({ "suggestions": suggestions })).into_response())
}

pub(super) async fn stop(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    st.hub.stop_suggest(id);
    Ok(StatusCode::NO_CONTENT.into_response())
}
