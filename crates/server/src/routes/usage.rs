//! `GET /stats`: the figures of the statistics page.

use axum::extract::{Query, State};
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;

use crate::error::{ApiError, ApiResult};
use crate::store;
use crate::AppState;

#[derive(Deserialize)]
pub(super) struct UsageQuery {
    days: Option<u32>,
}

/// `days`: 7, 30 (default) or 90 local days up to today, 0 = everything.
pub(super) async fn get_usage(State(st): State<AppState>, Query(q): Query<UsageQuery>) -> ApiResult {
    let days = q.days.unwrap_or(30);
    if ![0, 7, 30, 90].contains(&days) {
        return Err(ApiError::bad_request("bad_days"));
    }
    // Reads every message of the range: on a connection of its own, off the async threads, so a
    // running chat does not wait for it.
    let dir = st.data_dir.clone();
    let usage = match tokio::task::spawn_blocking(move || store::Store::reader(&dir).and_then(|s| s.usage(days))).await {
        Ok(Ok(usage)) => usage,
        _ => st.hub.store(|s| s.usage(days))?,
    };
    Ok(Json(usage).into_response())
}
