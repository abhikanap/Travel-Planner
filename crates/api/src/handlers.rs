//! `/api/v1` handlers. Status codes and bodies follow `contracts/openapi.yaml`.

use std::collections::HashMap;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::contracts::contracts;
use crate::domain_port;
use crate::error::{ApiError, ApiResult, ErrorItem};
use crate::wire;

// ---------------------------------------------------------------- helpers

pub(crate) fn parse_id(raw: &str) -> ApiResult<Uuid> {
    // A malformed ID cannot name an accessible resource.
    Uuid::parse_str(raw).map_err(|_| ApiError::not_found())
}

fn parse_json(body: &Bytes) -> ApiResult<Value> {
    if body.is_empty() {
        return Err(ApiError::bad_json("empty body"));
    }
    serde_json::from_slice(body).map_err(ApiError::bad_json)
}

/// 422 `invalid_request` items for every schema violation (de-duplicated by field).
fn schema_check(name: &str, v: &Value) -> ApiResult<()> {
    let violations = contracts().violations(name, v);
    if violations.is_empty() {
        return Ok(());
    }
    let mut items: Vec<ErrorItem> = Vec::new();
    for viol in violations {
        if items.iter().any(|i| i.field == viol.field) {
            continue;
        }
        items.push(ErrorItem::new(
            "invalid_request",
            viol.field.as_deref(),
            viol.message,
        ));
    }
    Err(ApiError::fields(items))
}

fn header_str<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name).and_then(|v| v.to_str().ok())
}

fn etag(rev: i64) -> HeaderValue {
    HeaderValue::from_str(&format!("\"{rev}\"")).expect("etag is ascii")
}

fn location(path: String) -> HeaderValue {
    HeaderValue::from_str(&path).expect("location is ascii")
}

fn no_store(mut r: Response) -> Response {
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Semantic checks (domain), then the JSON Schema; returns the normalized brief.
fn validated_brief(st: &AppState, brief: &Value) -> ApiResult<Value> {
    if !brief.is_object() {
        return Err(ApiError::invalid(
            None,
            "The trip brief must be a JSON object.",
        ));
    }
    domain_port::validate_brief(brief, st.cfg.today()).map_err(ApiError::fields)?;
    let normalized = normalize_brief(brief);
    schema_check("trip-brief", &normalized)?;
    Ok(normalized)
}

/// Normalized brief: explicit `local_only`, condition lists trimmed and de-duplicated.
fn normalize_brief(brief: &Value) -> Value {
    let mut b = brief.clone();
    let obj = b.as_object_mut().expect("checked object");
    obj.entry("local_only").or_insert(json!(false));
    for key in ["required", "preferred", "interests"] {
        if let Some(Value::Array(items)) = obj.get_mut(key) {
            let mut seen: Vec<Value> = Vec::new();
            for it in items.drain(..) {
                if !seen.contains(&it) {
                    seen.push(it);
                }
            }
            *items = seen;
        }
    }
    b
}

fn trip_response(status: StatusCode, t: &tp_store::Trip, with_location: bool) -> Response {
    let mut r = (status, Json(wire::trip(t))).into_response();
    r.headers_mut().insert(header::ETAG, etag(t.revision));
    if with_location {
        r.headers_mut().insert(
            header::LOCATION,
            location(format!("/api/v1/trips/{}", t.id)),
        );
    }
    no_store(r)
}

fn run_response(status: StatusCode, run: &tp_store::Run, with_location: bool) -> Response {
    let mut r = (status, Json(wire::run_status(run))).into_response();
    if with_location {
        r.headers_mut().insert(
            header::LOCATION,
            location(format!("/api/v1/runs/{}", run.id)),
        );
    }
    if !run.state.is_terminal() {
        r.headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
    }
    no_store(r)
}

// ---------------------------------------------------------------- health

pub async fn healthz() -> Response {
    Json(json!({"status": "ok"})).into_response()
}

/// Ready when the database answers and every embedded migration is applied.
pub async fn readyz(State(st): State<AppState>) -> Response {
    let applied: Result<Vec<i64>, _> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success ORDER BY version")
            .fetch_all(&st.pool)
            .await;
    match applied {
        Ok(applied) => {
            let missing: Vec<i64> = tp_store::MIGRATOR
                .iter()
                .map(|m| m.version)
                .filter(|v| !applied.contains(v))
                .collect();
            if missing.is_empty() {
                Json(json!({"status": "ready", "migrations": applied.len()})).into_response()
            } else {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(json!({"status": "migrations_pending", "missing": missing})),
                )
                    .into_response()
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "readiness check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"status": "database_unavailable"})),
            )
                .into_response()
        }
    }
}

pub async fn api_not_found() -> ApiError {
    ApiError::not_found()
}

// ---------------------------------------------------------------- trips

pub async fn create_trip(State(st): State<AppState>, body: Bytes) -> ApiResult<Response> {
    let brief = parse_json(&body)?;
    let normalized = validated_brief(&st, &brief)?;
    let t =
        tp_store::create_trip(&st.pool, st.owner, &normalized, wire::TRIP_SCHEMA_VERSION).await?;
    Ok(trip_response(StatusCode::CREATED, &t, true))
}

pub async fn get_trip(State(st): State<AppState>, Path(id): Path<String>) -> ApiResult<Response> {
    let t = tp_store::get_trip(&st.pool, st.owner, parse_id(&id)?).await?;
    Ok(trip_response(StatusCode::OK, &t, false))
}

fn stale(current: i64) -> ApiError {
    ApiError::new(
        StatusCode::PRECONDITION_FAILED,
        "stale_revision",
        Some("If-Match"),
        format!("The trip changed; the current ETag is \"{current}\"."),
    )
}

pub async fn patch_trip(
    State(st): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    let trip_id = parse_id(&id)?;
    let Some(raw) = header_str(&headers, "if-match") else {
        return Err(ApiError::new(
            StatusCode::PRECONDITION_REQUIRED,
            "invalid_request",
            Some("If-Match"),
            "Send If-Match with the trip ETag you are editing.",
        ));
    };
    let if_match = tp_store::parse_if_match(raw).ok_or_else(|| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            Some("If-Match"),
            "If-Match must be a trip ETag such as \"1\".",
        )
    })?;
    let patch = parse_json(&body)?;
    schema_check("trip-patch", &patch)?;
    let current = tp_store::get_trip(&st.pool, st.owner, trip_id).await?;
    if current.revision != if_match {
        return Err(stale(current.revision));
    }
    // RFC 7396 merge patch on the top level; nested objects replace wholesale.
    let mut merged = current.brief.clone();
    if let (Some(dst), Some(src)) = (merged.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            if v.is_null() {
                dst.remove(k);
            } else {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
    let normalized = validated_brief(&st, &merged)?;
    let t = tp_store::patch_trip(&st.pool, st.owner, trip_id, if_match, &normalized)
        .await
        .map_err(|e| match e {
            tp_store::StoreError::StaleRevision { current } => stale(current),
            other => other.into(),
        })?;
    Ok(trip_response(StatusCode::OK, &t, false))
}

/// Idempotent: deleting an absent (already purged or never visible) trip is also 204.
pub async fn delete_trip(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let Ok(trip_id) = Uuid::parse_str(&id) else {
        return Ok(StatusCode::NO_CONTENT);
    };
    tp_store::delete_trip(&st.pool, st.owner, trip_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn export_trip(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    tp_store::get_trip(&st.pool, st.owner, parse_id(&id)?).await?;
    Err(ApiError::new(
        StatusCode::NOT_IMPLEMENTED,
        "not_implemented",
        None,
        "Printable export arrives in Phase 2.",
    ))
}

// ---------------------------------------------------------------- runs

fn valid_idempotency_key(k: &str) -> bool {
    (8..=128).contains(&k.len())
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

/// Request hash bound to the Idempotency-Key: sha256 of the canonical JSON body.
pub fn body_hash(body: &Value) -> String {
    hex::encode(Sha256::digest(tp_adapters::canonical_json(body).as_bytes()))
}

pub async fn create_run(
    State(st): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    let trip_id = parse_id(&id)?;
    let key = match header_str(&headers, "idempotency-key") {
        None => {
            return Err(ApiError::invalid(
                Some("Idempotency-Key"),
                "Send an Idempotency-Key header.",
            ));
        }
        Some(k) if !valid_idempotency_key(k) => {
            return Err(ApiError::invalid(
                Some("Idempotency-Key"),
                "Idempotency-Key must be 8-128 characters from A-Z a-z 0-9 . _ : -",
            ));
        }
        Some(k) => k.to_string(),
    };
    let req = parse_json(&body)?;
    schema_check("run-request", &req)?;
    let revision = req["trip_revision"]
        .as_i64()
        .expect("schema-checked integer");
    let out = tp_store::create_run(
        &st.pool,
        st.owner,
        trip_id,
        revision,
        &key,
        &body_hash(&req),
    )
    .await?;
    Ok(run_response(StatusCode::ACCEPTED, &out.run, true))
}

pub async fn get_run(State(st): State<AppState>, Path(id): Path<String>) -> ApiResult<Response> {
    let run = tp_store::get_run(&st.pool, st.owner, parse_id(&id)?).await?;
    Ok(run_response(StatusCode::OK, &run, false))
}

pub async fn cancel_run(State(st): State<AppState>, Path(id): Path<String>) -> ApiResult<Response> {
    let run = tp_store::cancel_run(&st.pool, st.owner, parse_id(&id)?).await?;
    Ok(run_response(StatusCode::OK, &run, false))
}

pub(crate) fn int_param(
    q: &HashMap<String, String>,
    name: &str,
    default: i64,
    min: i64,
    max: i64,
) -> ApiResult<i64> {
    match q.get(name) {
        None => Ok(default),
        Some(s) => match s.parse::<i64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(n),
            _ => Err(ApiError::invalid(
                Some(name),
                format!("{name} must be an integer from {min} to {max}."),
            )),
        },
    }
}

pub async fn list_events(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let run_id = parse_id(&id)?;
    let after = int_param(&q, "after", 0, 0, i64::MAX)?;
    let limit = int_param(
        &q,
        "limit",
        tp_store::MAX_EVENT_PAGE,
        1,
        tp_store::MAX_EVENT_PAGE,
    )?;
    // Read the run first: if it is terminal now, its terminal event is its last seq.
    let run = tp_store::get_run(&st.pool, st.owner, run_id).await?;
    let page = tp_store::list_events(&st.pool, st.owner, run_id, after, limit).await?;
    let terminal = run.state.is_terminal() && page.next_after >= run.last_event_seq
        || page.events.iter().any(|e| wire::is_terminal_kind(e.kind));
    let body = json!({
        "events": page.events.iter().map(wire::event).collect::<Vec<_>>(),
        "next_after": page.next_after,
        "terminal": terminal,
    });
    Ok(no_store(Json(body).into_response()))
}

pub async fn get_variants(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let res = tp_store::get_variants(&st.pool, st.owner, parse_id(&id)?).await?;
    Ok(no_store(Json(wire::variants_result(&res)).into_response()))
}

pub async fn answer_policy(
    State(st): State<AppState>,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Response> {
    tp_store::get_run(&st.pool, st.owner, parse_id(&id)?).await?;
    let q = parse_json(&body)?;
    schema_check("policy-question", &q)?;
    let answer = st.policy.answer(&q);
    debug_assert!(contracts().is_valid("policy-answer", &answer), "{answer}");
    Ok(no_store(Json(answer).into_response()))
}

// ---------------------------------------------------------------- selection

pub async fn put_selection(
    State(st): State<AppState>,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Response> {
    let trip_id = parse_id(&id)?;
    let req = parse_json(&body)?;
    schema_check("selection-request", &req)?;
    let trip = tp_store::get_trip(&st.pool, st.owner, trip_id).await?;
    let run_id = Uuid::parse_str(req["run_id"].as_str().unwrap_or(""))
        .map_err(|_| ApiError::invalid(Some("run_id"), "bad id"))?;
    let variant_id = Uuid::parse_str(req["variant_id"].as_str().unwrap_or(""))
        .map_err(|_| ApiError::invalid(Some("variant_id"), "bad id"))?;
    let expected = req["expected_revision"].as_i64().unwrap_or(0);

    let other_trip = || ApiError::invalid(Some("run_id"), "The run does not belong to this trip.");
    let run = tp_store::get_run(&st.pool, st.owner, run_id)
        .await
        .map_err(|e| match e {
            tp_store::StoreError::NotFound => other_trip(),
            e => e.into(),
        })?;
    if run.trip_id != trip_id {
        return Err(other_trip());
    }
    let res = tp_store::get_variants(&st.pool, st.owner, run_id)
        .await
        .map_err(|e| match e {
            tp_store::StoreError::Pending { state } => ApiError::invalid(
                Some("run_id"),
                format!("The run is {state}; only a completed run's variant can be saved."),
            ),
            e => e.into(),
        })?;
    let row = res
        .variants
        .iter()
        .find(|v| v.id == variant_id)
        .ok_or_else(|| {
            ApiError::invalid(Some("variant_id"), "The variant is not part of this run.")
        })?;
    if let Some(cap) = trip.brief["budget"]["minor"].as_i64()
        && row.cash_total_minor > cap
    {
        return Err(ApiError::invalid(
            Some("variant_id"),
            "The variant is over the trip's cash cap.",
        ));
    }
    let variant = wire::variant(row);
    let expired = wire::expired_offer_ids(&variant, st.cfg.clock.with_timezone(&Utc));
    if !expired.is_empty() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "offer_expired",
            Some("variant_id"),
            format!(
                "Quotes expired for {}; start a new run to refresh prices.",
                expired.join(", ")
            ),
        ));
    }
    let sel =
        tp_store::put_selection(&st.pool, st.owner, trip_id, run_id, variant_id, expected).await?;
    let body = json!({
        "trip_id": sel.trip_id,
        "run_id": sel.run_id,
        "variant_id": sel.variant_id,
        "revision": sel.revision,
        "saved_at": wire::instant(sel.updated_at),
    });
    Ok(no_store(Json(body).into_response()))
}

pub async fn get_selection(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let sel = tp_store::get_selection(&st.pool, st.owner, parse_id(&id)?).await?;
    let mut body = json!({
        "trip_id": sel.trip_id,
        "run_id": sel.run_id,
        "variant_id": sel.variant_id,
        "revision": sel.revision,
        "saved_at": wire::instant(sel.updated_at),
    });
    if let Ok(res) = tp_store::get_variants(&st.pool, st.owner, sel.run_id).await
        && let Some(row) = res.variants.iter().find(|v| v.id == sel.variant_id)
    {
        let variant = wire::variant(row);
        body["expired_offer_ids"] = json!(wire::expired_offer_ids(
            &variant,
            st.cfg.clock.with_timezone(&Utc)
        ));
        body["variant"] = variant;
    }
    Ok(no_store(Json(body).into_response()))
}
