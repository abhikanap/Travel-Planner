//! Live local-Codex inference on synthetic worked-case data. Ignored by default:
//!
//!     cargo test -p tp-adapters -- --ignored live_ --nocapture
//!
//! With `TP_RECORD_REPLAY=1` the validated responses are written to
//! `fixtures/model-replay/nyc-v1/` (record mode) so the fixture profile replays them.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tp_adapters::replay::RecordMeta;
use tp_adapters::worked_case::{FLEX_CLAUSE_ID, explain_request, propose_request};
use tp_adapters::{
    LocalCodex, ModelPort, ModelRequest, ModelResponse, record_entry, task_spec,
    validate_against_candidates, validate_clause_ids,
};

fn replay_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/model-replay/nyc-v1")
}

fn show(label: &str, req: &ModelRequest, resp: &ModelResponse) {
    let spec = task_spec(&req.task, &req.schema_version).unwrap();
    println!("--- {label}");
    println!("task:          {}@{}", req.task, req.schema_version);
    println!(
        "input_hash:    {}",
        tp_adapters::input_hash(&req.task, &req.schema_version, &req.input)
    );
    println!("prompt_digest: {}", spec.prompt_digest());
    println!(
        "model_id:      {}",
        resp.model_id.as_deref().unwrap_or("unknown")
    );
    println!("latency_ms:    {}", resp.latency_ms);
    println!(
        "output:\n{}",
        serde_json::to_string_pretty(&resp.output).unwrap()
    );
}

#[tokio::test]
#[ignore = "live local Codex inference; run with --ignored live_"]
async fn live_codex_worked_case() {
    let codex = LocalCodex::from_env();
    let cfg = codex.config();
    println!("codex binary:  {}", cfg.bin.display());
    println!(
        "profile:       {}",
        cfg.profile.as_deref().unwrap_or("<none>")
    );
    println!("fallbacks:     {}", cfg.fallbacks.join(","));

    let info = codex
        .check()
        .await
        .expect("codex CLI present and signed in with ChatGPT");
    println!(
        "codex version: {} (tested pin: {})",
        info.version, info.tested
    );
    println!("sign-in:       {}", info.login);

    let started = Instant::now();
    let model = codex
        .probe(Duration::from_secs(180))
        .await
        .expect("model probe");
    println!(
        "resolved model: {model} (probe {} ms)",
        started.elapsed().as_millis()
    );

    let record = std::env::var("TP_RECORD_REPLAY").is_ok_and(|v| v == "1");
    let meta = || RecordMeta {
        provider: Some("local-codex".into()),
        codex_version: Some(info.version.clone()),
        prompt_digest: None,
    };

    // propose_candidates over the 8 worked-case candidates.
    let req = propose_request(Duration::from_secs(300));
    let allowed = req.evidence_ids.clone();
    let resp = codex
        .call(req.clone())
        .await
        .expect("propose_candidates call");
    show("propose_candidates", &req, &resp);
    validate_against_candidates(&resp.output, &allowed).expect("proposal uses supplied IDs");
    println!("validated:     schema ok, all ranking IDs in the supplied candidate set, distinct");
    let deterministic = [
        ("value", "cand-std-subway-museum"),
        ("balanced", "cand-std-car-museum"),
        ("flexible_comfort", "cand-flex-subway-museum"),
        ("interest_led", "cand-std-subway-program"),
    ];
    for (label, expected) in deterministic {
        let got = resp.output["ranking"][label].as_str().unwrap_or("null");
        let mark = if got == expected { "agrees" } else { "differs" };
        println!("  {label:<17} model={got:<26} deterministic={expected:<26} {mark}");
    }
    if record {
        let mut m = meta();
        m.prompt_digest = Some(
            task_spec(&req.task, &req.schema_version)
                .unwrap()
                .prompt_digest(),
        );
        let path = record_entry(replay_dir(), &req, &resp, m).expect("record replay");
        println!(
            "recorded:      {}",
            path.file_name().unwrap().to_string_lossy()
        );
    }

    // explain_clause for the refundable-room clause one minute before the cutoff.
    let req = explain_request(Duration::from_secs(300));
    let resp = codex.call(req.clone()).await.expect("explain_clause call");
    show("explain_clause", &req, &resp);
    validate_clause_ids(&resp.output, [FLEX_CLAUSE_ID]).expect("explanation cites only the clause");
    println!("validated:     schema ok, clause_ids subset of [{FLEX_CLAUSE_ID}]");
    println!(
        "status:        {} (expected supported: 17:59 is before the 18:00 cutoff)",
        resp.output["status"]
    );
    if record {
        let mut m = meta();
        m.prompt_digest = Some(
            task_spec(&req.task, &req.schema_version)
                .unwrap()
                .prompt_digest(),
        );
        let path = record_entry(replay_dir(), &req, &resp, m).expect("record replay");
        println!(
            "recorded:      {}",
            path.file_name().unwrap().to_string_lossy()
        );
    }
    println!("resolved model at end: {}", codex.resolved_model());
}
