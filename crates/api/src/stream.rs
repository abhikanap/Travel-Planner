//! `GET /api/v1/runs/{run_id}/stream`: same-origin SSE (docs/lifecycle.md).
//!
//! * Cursor = `Last-Event-ID` header when present, else `?after=`, else 0.
//! * Replays committed events with `seq > cursor` (pages of 100), then tails from the same
//!   cursor by re-reading the run row every `poll_interval`; new rows are read only when
//!   `run.last_event_seq` moved past the cursor.
//! * Messages: `id: <seq>`, `event: run_event`, `data: <RunEvent JSON>`.
//! * `: hb` heartbeat comments (no id) every `heartbeat`.
//! * Closes after sending the terminal event, when the run disappears (trip deleted), when the
//!   run is terminal and the cursor is already past its last event, or after `max_stream_age`
//!   (the client reconnects with Last-Event-ID). Pull-based: nothing is buffered for a slow
//!   consumer beyond the page being sent.
//! * At most `max_streams` concurrent streams; beyond that 503 (retryable).

use std::collections::HashMap;
use std::convert::Infallible;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use tokio::time::Instant;

use crate::error::{ApiError, ApiResult};
use crate::handlers::{int_param, parse_id};
use crate::{AppState, wire};

pub async fn stream_events(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let run_id = parse_id(&id)?;
    tp_store::get_run(&st.pool, st.owner, run_id).await?;
    let cursor = match headers.get("last-event-id").and_then(|v| v.to_str().ok()) {
        Some(raw) => raw
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|n| *n >= 0)
            .ok_or_else(|| {
                ApiError::invalid(
                    Some("Last-Event-ID"),
                    "Last-Event-ID must be a non-negative event seq.",
                )
            })?,
        None => int_param(&q, "after", 0, 0, i64::MAX)?,
    };
    let permit = st.streams.clone().try_acquire_owned().map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "pending",
            None,
            "Too many open streams; poll the events page or retry.",
        )
        .retryable(Some(2000))
    })?;

    let cfg = st.cfg.clone();
    let (pool, owner) = (st.pool.clone(), st.owner);
    let events = async_stream::stream! {
        let _permit = permit;
        let deadline = Instant::now() + cfg.max_stream_age;
        let mut cursor = cursor;
        'outer: loop {
            let run = match tp_store::get_run(&pool, owner, run_id).await {
                Ok(r) => r,
                Err(_) => break,
            };
            if run.last_event_seq > cursor {
                let page = match tp_store::list_events(&pool, owner, run_id, cursor, tp_store::MAX_EVENT_PAGE).await {
                    Ok(p) => p,
                    Err(_) => break,
                };
                for ev in &page.events {
                    cursor = ev.seq;
                    let data = wire::event(ev).to_string();
                    yield Ok::<Event, Infallible>(Event::default().id(ev.seq.to_string()).event("run_event").data(data));
                    if wire::is_terminal_kind(ev.kind) {
                        break 'outer;
                    }
                }
                if !page.events.is_empty() {
                    continue;
                }
            } else if run.state.is_terminal() {
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(cfg.poll_interval).await;
        }
    };
    let mut resp = Sse::new(events)
        .keep_alive(KeepAlive::new().interval(st.cfg.heartbeat).text("hb"))
        .into_response();
    resp.headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    Ok(resp)
}
