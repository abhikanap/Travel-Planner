//! Worker tests. The DB tests need DATABASE_URL (each migrates a fresh schema) and skip
//! without it (TP_REQUIRE_DB=1 makes that a failure).

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::sync::watch;
use tp_adapters::{FixtureReplay, ModelPort, input_hash};
use tp_store::{LOCAL_OWNER, RunState};
use tp_worker::model::{build_input, party_from_brief};
use tp_worker::planner::Planner;
use tp_worker::{Ctx, DomainPlanner, Iteration, RunEnd, WorkerConfig, run_once};
use uuid::Uuid;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixtures() -> PathBuf {
    repo().join("fixtures/nyc/v1")
}

fn replays() -> PathBuf {
    repo().join(tp_adapters::DEFAULT_REPLAY_DIR)
}

fn brief(cap: i64) -> Value {
    json!({"destination":"nyc","origin":"BOS","local_only":false,
           "dates":{"start":"2027-01-16","end":"2027-01-17"},
           "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
           "budget":{"currency":"USD","minor":cap},
           "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]})
}

async fn db() -> Option<PgPool> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        assert!(
            std::env::var("TP_REQUIRE_DB").is_err(),
            "TP_REQUIRE_DB is set but DATABASE_URL is not"
        );
        eprintln!("skipping: DATABASE_URL not set");
        return None;
    };
    let schema = format!("w_{}", Uuid::new_v4().simple());
    let admin = tp_store::connect(&url).await.expect("connect");
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    let opts = PgConnectOptions::from_str(&url)
        .unwrap()
        .options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await
        .unwrap();
    tp_store::migrate(&pool).await.unwrap();
    tp_store::seed_fixtures(&pool, &fixtures())
        .await
        .expect("seed");
    Some(pool)
}

fn planner() -> Arc<DomainPlanner> {
    Arc::new(DomainPlanner::load(&fixtures()).expect("catalog"))
}

fn ctx(pool: &PgPool, worker: &str, model: Arc<dyn ModelPort>) -> Ctx<DomainPlanner> {
    Ctx {
        pool: pool.clone(),
        planner: planner(),
        model,
        cfg: WorkerConfig::for_tests(worker, fixtures()),
    }
}

fn fixture_model() -> Arc<dyn ModelPort> {
    Arc::new(FixtureReplay::load(replays()).expect("replays"))
}

fn empty_model() -> Arc<dyn ModelPort> {
    let dir = std::env::temp_dir().join(format!("tp-empty-replay-{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    Arc::new(FixtureReplay::load(dir).expect("empty replay dir"))
}

async fn queue(pool: &PgPool, cap: i64) -> Uuid {
    let trip = tp_store::create_trip(pool, LOCAL_OWNER, &brief(cap), "1")
        .await
        .unwrap();
    tp_store::create_run(
        pool,
        LOCAL_OWNER,
        trip.id,
        1,
        &Uuid::new_v4().to_string(),
        "h",
    )
    .await
    .unwrap()
    .run
    .id
}

fn never() -> watch::Receiver<bool> {
    let (tx, rx) = watch::channel(false);
    std::mem::forget(tx);
    rx
}

async fn events(pool: &PgPool, run_id: Uuid) -> Vec<tp_store::RunEvent> {
    tp_store::list_events(pool, LOCAL_OWNER, run_id, 0, 100)
        .await
        .unwrap()
        .events
}

fn assert_gapless(evs: &[tp_store::RunEvent]) {
    let seqs: Vec<i64> = evs.iter().map(|e| e.seq).collect();
    assert_eq!(
        seqs,
        (1..=evs.len() as i64).collect::<Vec<_>>(),
        "gapless seq"
    );
}

// ------------------------------------------------------------------ no database

#[test]
fn propose_input_hash_is_stable_across_plans() {
    let p = planner();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-13T15:00:00-05:00")
        .unwrap()
        .to_utc();
    let trip = p.check_brief(&brief(120_000), today).expect("brief");
    let hash = |seed: &str| {
        let plan = p.plan(&trip, None, seed, now);
        let input = build_input(
            party_from_brief(&brief(120_000)).unwrap(),
            &plan.candidates,
            |id| p.offer(id),
        );
        let req = input.request(Duration::from_secs(1));
        (
            input_hash(&req.task, &req.schema_version, &req.input),
            plan.candidates.len(),
        )
    };
    let (a, n) = hash("seed-1");
    let (b, _) = hash("seed-1");
    let (c, _) = hash("another-run");
    assert_eq!(a, b, "same seed → same input hash");
    assert_eq!(a, c, "candidate IDs do not depend on the run seed");
    assert!(n >= 4, "worked case has candidates: {n}");
    eprintln!("propose_candidates input hash: {a} ({n} candidates)");
}

#[test]
fn deterministic_plan_passes_validation() {
    let p = planner();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-13T15:00:00-05:00")
        .unwrap()
        .to_utc();
    for cap in [120_000, 100_000, 50_000] {
        let trip = p.check_brief(&brief(cap), today).unwrap();
        let plan = p.plan(&trip, None, "s", now);
        tp_worker::validate_result(&plan).unwrap_or_else(|e| panic!("cap {cap}: {e}"));
    }
}

// ------------------------------------------------------------------ database

#[tokio::test]
async fn worked_case_publishes_four_variants_with_model_replay_hit() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 120_000).await;
    let c = ctx(&pool, "w-test", fixture_model());
    let it = run_once(&c, never()).await.unwrap();
    assert_eq!(
        it,
        Iteration::Ran {
            run_id,
            attempt: 1,
            end: RunEnd::Completed { variants: 4 }
        }
    );

    let res = tp_store::get_variants(&pool, LOCAL_OWNER, run_id)
        .await
        .unwrap();
    let totals: Vec<i64> = res.variants.iter().map(|v| v.cash_total_minor).collect();
    assert_eq!(totals, [99_500, 102_500, 105_500, 111_500]);
    let labels: Vec<&str> = res.variants.iter().map(|v| v.label.as_str()).collect();
    assert_eq!(
        labels,
        ["value", "balanced", "flexible_comfort", "interest_led"]
    );
    assert_eq!(
        res.result["model"]["outcome"], "ok",
        "replay hit: {}",
        res.result
    );
    assert_eq!(res.result["model"]["profile"], "fixture");
    assert!(res.variants.iter().all(|v| v.payload["fallback"] == false));
    assert!(
        res.variants
            .iter()
            .all(|v| v.payload["variant_id"] == json!(v.id))
    );
    assert_eq!(res.result["missing_labels"], json!([]));

    let evs = events(&pool, run_id).await;
    assert_gapless(&evs);
    assert_eq!(evs.first().unwrap().kind.as_str(), "run_queued");
    assert_eq!(evs.last().unwrap().kind.as_str(), "run_completed");
    let stages: Vec<&str> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "stage_finished")
        .map(|e| e.stage.as_deref().unwrap())
        .collect();
    assert_eq!(
        stages,
        [
            "brief",
            "research",
            "eligibility",
            "scheduling",
            "model_proposal",
            "validation",
            "publication"
        ]
    );
    let tools: Vec<&str> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "tool_finished")
        .map(|e| {
            tp_store::jobs::split_tool_span(e.parent_span.as_deref().unwrap())
                .1
                .unwrap()
        })
        .collect();
    assert_eq!(
        tools,
        [
            "offers.search",
            "places.lookup",
            "routes.lookup",
            "policies.lookup"
        ]
    );
    let validation = evs
        .iter()
        .find(|e| e.kind.as_str() == "stage_finished" && e.stage.as_deref() == Some("validation"))
        .unwrap();
    assert_eq!(validation.counts.as_ref().unwrap()["feasible_variants"], 4);
    let run = tp_store::get_run(&pool, LOCAL_OWNER, run_id).await.unwrap();
    assert_eq!(run.state, RunState::Completed);
    assert_eq!(run.lease_token, None);
    let evidence: i64 = sqlx::query_scalar("SELECT count(*) FROM run_evidence WHERE run_id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(evidence >= 9, "evidence rows: {evidence}");
}

#[tokio::test]
async fn cap_100000_publishes_value_only_with_three_over_cap() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 100_000).await;
    let c = ctx(&pool, "w-test", fixture_model());
    let it = run_once(&c, never()).await.unwrap();
    assert!(
        matches!(
            it,
            Iteration::Ran {
                end: RunEnd::Completed { variants: 1 },
                ..
            }
        ),
        "{it:?}"
    );
    let res = tp_store::get_variants(&pool, LOCAL_OWNER, run_id)
        .await
        .unwrap();
    assert_eq!(res.variants.len(), 1);
    assert_eq!(
        (
            res.variants[0].label.as_str(),
            res.variants[0].cash_total_minor
        ),
        ("value", 99_500)
    );
    let missing = res.result["missing_labels"].as_array().unwrap();
    assert_eq!(missing.len(), 3);
    assert!(
        missing.iter().all(|m| m["reason_code"] == "over_cap"),
        "{missing:?}"
    );
    assert_eq!(
        events(&pool, run_id).await.last().unwrap().kind.as_str(),
        "run_completed"
    );
}

#[tokio::test]
async fn zero_feasible_variants_still_completes_with_reasons() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 50_000).await;
    let c = ctx(&pool, "w-test", fixture_model());
    let it = run_once(&c, never()).await.unwrap();
    assert!(
        matches!(
            it,
            Iteration::Ran {
                end: RunEnd::Completed { variants: 0 },
                ..
            }
        ),
        "{it:?}"
    );
    let res = tp_store::get_variants(&pool, LOCAL_OWNER, run_id)
        .await
        .unwrap();
    assert!(res.variants.is_empty());
    assert_eq!(res.result["missing_labels"].as_array().unwrap().len(), 4);
    let run = tp_store::get_run(&pool, LOCAL_OWNER, run_id).await.unwrap();
    assert_eq!(run.state, RunState::Completed);
}

#[tokio::test]
async fn model_unavailable_falls_back_with_four_variants() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 120_000).await;
    let c = ctx(&pool, "w-test", empty_model());
    run_once(&c, never()).await.unwrap();
    let res = tp_store::get_variants(&pool, LOCAL_OWNER, run_id)
        .await
        .unwrap();
    assert_eq!(res.variants.len(), 4);
    let totals: Vec<i64> = res.variants.iter().map(|v| v.cash_total_minor).collect();
    assert_eq!(totals, [99_500, 102_500, 105_500, 111_500]);
    assert_eq!(res.result["model"]["outcome"], "unavailable");
    assert!(res.variants.iter().all(|v| v.payload["fallback"] == true));
    let evs = events(&pool, run_id).await;
    let mp = evs
        .iter()
        .find(|e| {
            e.kind.as_str() == "stage_finished" && e.stage.as_deref() == Some("model_proposal")
        })
        .unwrap();
    assert_eq!(mp.outcome.as_deref(), Some("fallback"));
    assert_eq!(mp.reason_code.as_deref(), Some("unavailable"));
}

#[tokio::test]
async fn invalid_brief_fails_without_retry() {
    let Some(pool) = db().await else { return };
    let mut b = brief(120_000);
    b["dates"] = json!({"start": "2027-07-01", "end": "2027-07-02"});
    let trip = tp_store::create_trip(&pool, LOCAL_OWNER, &b, "1")
        .await
        .unwrap();
    let run_id = tp_store::create_run(&pool, LOCAL_OWNER, trip.id, 1, "k", "h")
        .await
        .unwrap()
        .run
        .id;
    let c = ctx(&pool, "w-test", fixture_model());
    let it = run_once(&c, never()).await.unwrap();
    assert!(
        matches!(it, Iteration::Ran { end: RunEnd::Failed { ref code }, .. } if code == "outside_horizon"),
        "{it:?}"
    );
    let evs = events(&pool, run_id).await;
    assert_eq!(evs.last().unwrap().kind.as_str(), "run_failed");
    assert_eq!(
        evs.last().unwrap().reason_code.as_deref(),
        Some("outside_horizon")
    );
}

#[tokio::test]
async fn crash_recovery_second_worker_completes_after_lease_expiry() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 120_000).await;

    // Worker A: slow stages, short lease; killed mid-run (task aborted → no commit, no heartbeat).
    let mut a = ctx(&pool, "w-crash", fixture_model());
    a.cfg.stage_delay = Duration::from_secs(30);
    a.cfg.lease = Duration::from_millis(800);
    a.cfg.heartbeat = Duration::from_millis(200);
    let a = Arc::new(a);
    let a2 = a.clone();
    let task = tokio::spawn(async move { run_once(&a2, never()).await });
    // wait until A is inside the pipeline (brief stage started)
    for _ in 0..100 {
        if events(&pool, run_id).await.len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let before = events(&pool, run_id).await;
    assert_eq!(
        before.last().unwrap().kind.as_str(),
        "stage_started",
        "A is mid-run"
    );
    // heartbeats keep the lease alive past its nominal length while A lives
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let r = tp_store::get_run(&pool, LOCAL_OWNER, run_id).await.unwrap();
    assert_eq!(
        (r.state, r.attempt),
        (RunState::Running, 1),
        "heartbeat kept A's lease"
    );
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());

    // Worker B before expiry finds nothing claimable.
    let b = ctx(&pool, "w-recover", fixture_model());
    tokio::time::sleep(Duration::from_millis(1000)).await; // > lease, heartbeat stopped
    let it = run_once(&b, never()).await.unwrap();
    assert_eq!(
        it,
        Iteration::Ran {
            run_id,
            attempt: 2,
            end: RunEnd::Completed { variants: 4 }
        }
    );

    let evs = events(&pool, run_id).await;
    assert_gapless(&evs);
    let terminal: Vec<&str> = evs
        .iter()
        .map(|e| e.kind.as_str())
        .filter(|k| matches!(*k, "run_completed" | "run_failed" | "run_canceled"))
        .collect();
    assert_eq!(terminal, ["run_completed"]);
    assert!(evs.iter().any(|e| e.outcome.as_deref() == Some("retrying")
        && e.reason_code.as_deref() == Some("lease_expired")));
    assert!(
        evs.iter().filter(|e| e.attempt == 2).count() > 5,
        "attempt-2 events present"
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM variant WHERE run_id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 4, "exactly one set of variants");
    let r = tp_store::get_run(&pool, LOCAL_OWNER, run_id).await.unwrap();
    assert_eq!(
        (r.state, r.attempt, r.lease_owner),
        (RunState::Completed, 2, None)
    );
}

#[tokio::test]
async fn cancel_mid_run_stops_worker_without_variants() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 120_000).await;
    let mut a = ctx(&pool, "w-cancel", fixture_model());
    a.cfg.stage_delay = Duration::from_millis(400);
    a.cfg.heartbeat = Duration::from_millis(100);
    let a = Arc::new(a);
    let a2 = a.clone();
    let task = tokio::spawn(async move { run_once(&a2, never()).await });
    tokio::time::sleep(Duration::from_millis(600)).await;
    tp_store::cancel_run(&pool, LOCAL_OWNER, run_id)
        .await
        .unwrap();
    let it = tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        matches!(
            it,
            Iteration::Ran {
                end: RunEnd::Lost(_),
                ..
            }
        ),
        "{it:?}"
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM variant WHERE run_id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    let evs = events(&pool, run_id).await;
    assert_gapless(&evs);
    assert_eq!(evs.last().unwrap().kind.as_str(), "run_canceled");
}

#[tokio::test]
async fn forced_shutdown_releases_lease_for_another_worker() {
    let Some(pool) = db().await else { return };
    let run_id = queue(&pool, 120_000).await;
    let mut a = ctx(&pool, "w-stop", fixture_model());
    a.cfg.stage_delay = Duration::from_secs(30);
    let a = Arc::new(a);
    let (force_tx, force_rx) = watch::channel(false);
    let a2 = a.clone();
    let task = tokio::spawn(async move { run_once(&a2, force_rx).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    force_tx.send(true).unwrap();
    let it = task.await.unwrap().unwrap();
    assert_eq!(it, Iteration::Released { run_id });
    let r = tp_store::get_run(&pool, LOCAL_OWNER, run_id).await.unwrap();
    assert_eq!((r.state, r.lease_token), (RunState::Queued, None));
    let b = ctx(&pool, "w-next", fixture_model());
    // the released run is eligible again after a short jittered delay (< 1.5 s)
    let mut it = Iteration::Idle;
    for _ in 0..40 {
        it = run_once(&b, never()).await.unwrap();
        if it != Iteration::Idle {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        matches!(
            it,
            Iteration::Ran {
                attempt: 2,
                end: RunEnd::Completed { variants: 4 },
                ..
            }
        ),
        "{it:?}"
    );
}
