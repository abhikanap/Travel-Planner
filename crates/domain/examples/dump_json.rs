//! Dump contract-shaped JSON (VariantsResult per cap, PolicyAnswers) for schema checks.
//! Usage: `cargo run -p tp-domain --example dump_json -- <fixture_dir> <out_dir>`.

use std::path::PathBuf;

use serde_json::json;
use tp_domain::{
    Catalog, PlanOptions, PolicyQuestion, answer_policy, plan, testkit, validate_brief,
};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "fixtures/nyc/v1".into()));
    let out = PathBuf::from(args.next().unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&out)?;
    let cat = Catalog::load(&dir)?;
    let now = cat.manifest.as_ref().and_then(|m| m.clock_utc());
    for (cap, req_step_free) in [(120_000i64, false), (100_000, false), (120_000, true)] {
        let mut b = testkit::worked_brief();
        b.budget.minor = cap;
        if req_step_free {
            b.required.push("step_free".into());
        }
        let trip = validate_brief(&b, testkit::today()).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let o = plan(
            &cat,
            &trip,
            &PlanOptions {
                run_seed: "00000000-0000-4000-8000-000000000001".into(),
                now,
                ..Default::default()
            },
        );
        let result = json!({
            "run_id": "00000000-0000-4000-8000-000000000001",
            "variants": o.variants,
            "missing_labels": o.missing_labels,
            "warnings": o.warnings,
            "model": {"profile": "fixture", "outcome": "not_called", "model_id": null},
        });
        let name = format!(
            "variants-result-cap{cap}{}.json",
            if req_step_free { "-stepfree" } else { "" }
        );
        std::fs::write(out.join(name), serde_json::to_string_pretty(&result)?)?;
    }
    for (i, (offer, at)) in [
        (Some("off-hotel-flex"), Some("2027-01-15T17:59")),
        (Some("off-hotel-flex"), Some("2027-01-15T18:00")),
        (Some("off-hotel-std"), Some("2027-01-15T17:59")),
        (Some("off-qn-air-saver"), Some("2027-02-11T07:00")),
        (Some("off-hotel-flex"), None),
    ]
    .into_iter()
    .enumerate()
    {
        let q = PolicyQuestion {
            offer_id: offer.map(Into::into),
            question: "What would it cost to cancel on Friday?".into(),
            scenario_time_local: at.map(Into::into),
            ..Default::default()
        };
        std::fs::write(
            out.join(format!("policy-answer-{i}.json")),
            serde_json::to_string_pretty(&answer_policy(&cat, &q))?,
        )?;
    }
    Ok(())
}
