//! What a chat remembers: summary, facts and the director's note. Every change also goes to all
//! devices as a `memory` event over their sockets.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;

use crate::chat::MemoryEdit;
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub(super) async fn get_memory(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    Ok(Json(st.hub.memory(id).map_err(ApiError::message)?).into_response())
}

pub(super) async fn put_memory(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<MemoryEdit>) -> ApiResult {
    Ok(Json(st.hub.edit_memory(id, body).map_err(ApiError::message)?).into_response())
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct WriteBody {
    full: bool,
}

/// Starts writing the summary; the result comes as a `memory` event.
pub(super) async fn write(State(st): State<AppState>, Path(id): Path<i64>, body: Option<Json<WriteBody>>) -> ApiResult {
    let full = body.is_some_and(|Json(b)| b.full);
    st.hub.write_memory(id, full).await.map_err(ApiError::message)?;
    Ok(StatusCode::ACCEPTED.into_response())
}

pub(super) async fn stop(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    st.hub.stop_memory(id);
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
pub(super) struct FactBody {
    text: String,
}

pub(super) async fn post_fact(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<FactBody>) -> ApiResult {
    Ok(Json(st.hub.add_fact(id, &body.text).map_err(ApiError::message)?).into_response())
}

pub(super) async fn put_fact(State(st): State<AppState>, Path(id): Path<i64>, Json(body): Json<FactBody>) -> ApiResult {
    Ok(Json(st.hub.edit_fact(id, &body.text).map_err(ApiError::message)?).into_response())
}

pub(super) async fn delete_fact(State(st): State<AppState>, Path(id): Path<i64>) -> ApiResult {
    Ok(Json(st.hub.delete_fact(id).map_err(ApiError::message)?).into_response())
}
