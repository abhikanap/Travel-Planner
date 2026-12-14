//! Store rows → contract wire objects (`contracts/schemas`). Only allowlisted public fields
//! are serialized: lease columns, owners and request snapshots never leave the server.

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Map, Value, json};
use tp_store::{EventKind, Run, RunEvent, RunResult, Trip, VariantRow};

/// Contract schema version stored with every trip.
pub const TRIP_SCHEMA_VERSION: &str = "trip-brief/1";
/// Suggested polling delay for non-terminal runs.
pub const RETRY_AFTER_MS: u64 = 1000;

/// Placeholder `tool` for tool_finished rows until the store records the tool name.
pub const UNRECORDED_TOOL: &str = "unrecorded";

/// RFC 3339 UTC instant with `Z` (`common.schema.json#/$defs/instant`).
pub fn instant(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn trip(t: &Trip) -> Value {
    json!({
        "trip_id": t.id,
        "revision": t.revision,
        "schema_version": t.schema_version,
        "brief": t.brief,
        "created_at": instant(t.created_at),
        "updated_at": instant(t.updated_at),
    })
}

pub fn run_status(r: &Run) -> Value {
    let terminal = r.state.is_terminal();
    let s = r.status();
    json!({
        "run_id": s.run_id,
        "trip_id": s.trip_id,
        "trip_revision": r.trip_revision,
        "state": s.state,
        "stage": s.stage,
        "attempt": s.attempt,
        "last_event_seq": s.last_event_seq,
        "error_code": s.error_code,
        "result_url": s.result_url,
        "retry_after_ms": if terminal { Value::Null } else { json!(RETRY_AFTER_MS) },
        "created_at": instant(r.created_at),
        "finished_at": r.finished_at.map(instant),
    })
}

pub fn is_terminal_kind(k: EventKind) -> bool {
    matches!(
        k,
        EventKind::RunCompleted | EventKind::RunFailed | EventKind::RunCanceled
    )
}

/// Public RunEvent (`run-event.schema.json`); identical in pages and SSE `data`.
pub fn event(e: &RunEvent) -> Value {
    let mut m = Map::new();
    m.insert("run_id".into(), json!(e.run_id));
    m.insert("seq".into(), json!(e.seq));
    m.insert("version".into(), json!(e.version));
    m.insert("kind".into(), json!(e.kind.as_str()));
    m.insert("stage".into(), json!(e.stage));
    m.insert("attempt".into(), json!(e.attempt));
    m.insert("at".into(), json!(instant(e.at)));
    // run_event has no `tool` column yet: the worker stores `<span>/<tool>` in parent_span
    // (tp_store::jobs::split_tool_span). The contract requires a tool on tool_finished; if a
    // row carries none, an explicit placeholder is sent rather than a guess.
    let (span, tool) = match e.parent_span.as_deref() {
        Some(p) => {
            let (s, t) = tp_store::jobs::split_tool_span(p);
            (Some(s), t)
        }
        None => (None, None),
    };
    if e.kind == EventKind::ToolFinished {
        m.insert("tool".into(), json!(tool.unwrap_or(UNRECORDED_TOOL)));
    }
    if let Some(p) = span {
        m.insert("parent_span".into(), json!(p));
    }
    m.insert("duration_ms".into(), json!(e.duration_ms));
    m.insert("outcome".into(), json!(e.outcome));
    if let Some(c @ Value::Object(_)) = &e.counts {
        m.insert("counts".into(), c.clone());
    }
    m.insert("reason_code".into(), json!(e.reason_code));
    m.insert("evidence_ids".into(), json!(e.evidence_ids));
    Value::Object(m)
}

/// Variant wire object from its row: the stored payload with id, label and rank taken from
/// the row columns (the published, constrained values).
pub fn variant(v: &VariantRow) -> Value {
    let mut p = v.payload.clone();
    if let Value::Object(m) = &mut p {
        m.insert("variant_id".into(), json!(v.id));
        m.insert("label".into(), json!(v.label));
        m.insert("rank".into(), json!(v.rank));
    }
    p
}

/// VariantsResult (`variants-result.schema.json`).
pub fn variants_result(r: &RunResult) -> Value {
    let get = |k: &str, default: Value| r.result.get(k).cloned().unwrap_or(default);
    json!({
        "run_id": r.run_id,
        "variants": r.variants.iter().map(variant).collect::<Vec<_>>(),
        "missing_labels": get("missing_labels", json!([])),
        "warnings": get("warnings", json!([])),
        "model": get("model", json!({"profile": "fixture", "outcome": "not_called", "model_id": null})),
    })
}

/// Offer IDs of a variant whose cost-line quotes expired before `now`.
pub fn expired_offer_ids(variant: &Value, now: DateTime<Utc>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in variant["cost_lines"].as_array().into_iter().flatten() {
        let expired = line["expires_at"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .is_some_and(|t| t.with_timezone(&Utc) < now);
        if expired
            && let Some(id) = line["offer_id"].as_str()
            && !out.iter().any(|o| o == id)
        {
            out.push(id.to_string());
        }
    }
    out
}
