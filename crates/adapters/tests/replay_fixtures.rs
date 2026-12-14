//! The checked-in replays (recorded from a real local Codex run) load, validate and hit for
//! the worked-case requests, and their outputs pass the evidence checks.
use std::path::PathBuf;
use std::time::Duration;

use tp_adapters::worked_case::{FLEX_CLAUSE_ID, explain_request};
use tp_adapters::{
    FixtureReplay, ModelPort, ModelRequest, validate_against_candidates, validate_clause_ids,
};

/// The propose replay is recorded by the worker from the real domain candidates
/// (hash IDs `cand-<12 hex>`), so the request is rebuilt from the stored input.
fn pipeline_propose_request() -> ModelRequest {
    let path = replay_dir().join("propose_candidates-8b946c8987de1e70.json");
    let entry: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let input = entry["input"].clone();
    let evidence_ids = input["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["candidate_id"].as_str().unwrap().to_string())
        .collect();
    ModelRequest {
        task: "propose_candidates".into(),
        schema_version: entry["schema_version"].as_str().unwrap().into(),
        input,
        evidence_ids,
        timeout: Duration::from_secs(1),
    }
}

fn replay_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/model-replay/nyc-v1")
}

#[tokio::test]
async fn checked_in_replays_hit_worked_case() {
    let replay = FixtureReplay::load(replay_dir()).unwrap();
    assert!(
        replay.len() >= 2,
        "expected recorded replays, found {}",
        replay.len()
    );

    let req = pipeline_propose_request();
    let allowed = req.evidence_ids.clone();
    let resp = replay.call(req).await.unwrap();
    assert!(resp.model_id.is_some());
    validate_against_candidates(&resp.output, &allowed).unwrap();

    let resp = replay
        .call(explain_request(Duration::from_secs(1)))
        .await
        .unwrap();
    validate_clause_ids(&resp.output, [FLEX_CLAUSE_ID]).unwrap();
    assert_eq!(resp.output["status"], "supported");
}
