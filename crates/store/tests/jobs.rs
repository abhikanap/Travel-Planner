//! Integration tests for `tp_store::jobs` (W02c) against a live PostgreSQL (DATABASE_URL).
//! Each test migrates a fresh, uniquely named schema. Without DATABASE_URL the tests skip
//! (TP_REQUIRE_DB=1 makes that a failure).

use std::collections::HashSet;
use std::str::FromStr;
use std::time::Duration;

use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tp_store::jobs::LEASE;
use tp_store::*;
use uuid::Uuid;

async fn db() -> Option<PgPool> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        assert!(
            std::env::var("TP_REQUIRE_DB").is_err(),
            "TP_REQUIRE_DB is set but DATABASE_URL is not"
        );
        eprintln!("skipping: DATABASE_URL not set");
        return None;
    };
    let schema = format!("j_{}", Uuid::new_v4().simple());
    let admin = tp_store::connect(&url).await.expect("connect");
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .expect("create schema");
    admin.close().await;
    let opts = PgConnectOptions::from_str(&url)
        .expect("url")
        .options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(16)
        .connect_with(opts)
        .await
        .expect("pool");
    migrate(&pool).await.expect("migrate");
    Some(pool)
}

fn brief() -> Value {
    json!({"destination":"nyc","origin":"BOS","local_only":false,
           "dates":{"start":"2027-01-16","end":"2027-01-17"},
           "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
           "budget":{"currency":"USD","minor":120000},
           "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]})
}

async fn queued_run(pool: &PgPool) -> Run {
    let trip = create_trip(pool, LOCAL_OWNER, &brief(), "1").await.unwrap();
    let key = Uuid::new_v4().to_string();
    create_run(pool, LOCAL_OWNER, trip.id, 1, &key, "h")
        .await
        .unwrap()
        .run
}

async fn count(pool: &PgPool, sql: &str, run_id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(run_id)
        .fetch_one(pool)
        .await
        .expect(sql)
}

async fn kinds(pool: &PgPool, run_id: Uuid) -> Vec<String> {
    list_events(pool, LOCAL_OWNER, run_id, 0, 100)
        .await
        .unwrap()
        .events
        .iter()
        .map(|e| e.kind.to_string())
        .collect()
}

fn variants(n: usize) -> Vec<NewVariant> {
    let labels = [
        ("value", 99_500),
        ("balanced", 102_500),
        ("flexible_comfort", 105_500),
        ("interest_led", 111_500),
    ];
    labels
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, (label, total))| {
            let id = Uuid::new_v4();
            NewVariant {
                id,
                label: label.to_string(),
                rank: i as i32 + 1,
                cash_total_minor: *total,
                holds_total_minor: 0,
                currency: "USD".into(),
                payload: json!({"variant_id": id, "label": label, "cash_total_minor": total}),
            }
        })
        .collect()
}

fn result_json() -> Value {
    json!({"missing_labels": [], "warnings": [],
           "model": {"profile": "fixture", "outcome": "ok", "model_id": null}})
}

const SHORT: Duration = Duration::from_millis(300);

async fn expire(lease: &Lease) {
    let left = (lease.expires_at - chrono::Utc::now())
        .to_std()
        .unwrap_or_default();
    tokio::time::sleep(left + Duration::from_millis(150)).await;
}

fn stage_event(stage: Stage) -> NewEvent {
    let mut ev = NewEvent::new(EventKind::StageStarted).stage(stage);
    ev.outcome = None;
    ev
}

// ------------------------------------------------------------------ claim

#[tokio::test]
async fn claim_sets_lease_and_deadline_and_emits_nothing() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().expect("work");
    assert_eq!(lease.run_id, run.id);
    assert_eq!(lease.attempt, 1);
    assert_eq!(lease.request_snapshot, brief());
    let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!(r.state, RunState::Running);
    assert_eq!(r.lease_token, Some(lease.token));
    assert_eq!(r.lease_owner.as_deref(), Some("w1"));
    let deadline = r.deadline_at.expect("deadline set on first claim");
    let span = (deadline - r.created_at).num_seconds();
    assert!((295..=305).contains(&span), "deadline ≈ 5 min, got {span}s");
    assert_eq!(r.last_event_seq, 1, "claim appends no event");
    assert!(
        claim_next(&pool, "w2", LEASE).await.unwrap().is_none(),
        "nothing else queued"
    );
}

#[tokio::test]
async fn two_concurrent_claimers_never_get_the_same_run() {
    let Some(pool) = db().await else { return };
    let mut created = HashSet::new();
    for _ in 0..10 {
        created.insert(queued_run(&pool).await.id);
    }
    let mut handles = Vec::new();
    for w in 0..2 {
        let pool = pool.clone();
        handles.push(tokio::spawn(async move {
            let mut got = Vec::new();
            while let Some(l) = claim_next(&pool, &format!("w{w}"), LEASE).await.unwrap() {
                got.push(l.run_id);
            }
            got
        }));
    }
    let mut all = Vec::new();
    for h in handles {
        all.extend(h.await.unwrap());
    }
    let unique: HashSet<_> = all.iter().copied().collect();
    assert_eq!(all.len(), 10, "every run claimed exactly once: {all:?}");
    assert_eq!(unique, created);
}

// ------------------------------------------------------------------ heartbeat

#[tokio::test]
async fn heartbeat_extends_lease() {
    let Some(pool) = db().await else { return };
    queued_run(&pool).await;
    let mut lease = claim_next(&pool, "w1", Duration::from_secs(2))
        .await
        .unwrap()
        .unwrap();
    let first = lease.expires_at;
    tokio::time::sleep(Duration::from_millis(200)).await;
    lease.lease = Duration::from_secs(30);
    let renewed = heartbeat(&pool, &lease).await.unwrap();
    assert!(
        (renewed - first).num_seconds() >= 27,
        "{first} -> {renewed}"
    );
    let stored = get_run(&pool, LOCAL_OWNER, lease.run_id).await.unwrap();
    assert_eq!(stored.lease_expires_at, Some(renewed));
    assert!(stored.heartbeat_at.unwrap() > stored.created_at);
}

#[tokio::test]
async fn heartbeat_fails_after_cancel_or_delete() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();
    cancel_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    let err = heartbeat(&pool, &lease).await.unwrap_err();
    assert!(
        matches!(err, JobError::Fenced(FenceReason::Canceled)),
        "{err}"
    );

    let run2 = queued_run(&pool).await;
    let lease2 = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();
    assert!(delete_trip(&pool, LOCAL_OWNER, run2.trip_id).await.unwrap());
    let err = heartbeat(&pool, &lease2).await.unwrap_err();
    assert!(
        matches!(err, JobError::Fenced(FenceReason::Deleted)),
        "{err}"
    );
}

// ------------------------------------------------------------------ fencing

#[tokio::test]
async fn stale_token_cannot_append_or_commit_after_reclaim() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let stale = claim_next(&pool, "w-old", SHORT).await.unwrap().unwrap();
    append_event_fenced(&pool, &stale, stage_event(Stage::Brief))
        .await
        .unwrap();
    expire(&stale).await;
    let swept = sweep_expired(&pool).await.unwrap();
    assert_eq!(
        swept,
        SweepReport {
            requeued: 1,
            failed: 0
        }
    );
    let fresh = claim_next(&pool, "w-new", LEASE).await.unwrap().unwrap();
    assert_eq!(fresh.run_id, run.id);
    assert_eq!(fresh.attempt, 2);

    let err = append_event_fenced(&pool, &stale, stage_event(Stage::Research))
        .await
        .unwrap_err();
    assert!(
        matches!(err, JobError::Fenced(FenceReason::TokenMismatch)),
        "{err}"
    );
    let err = commit_result_fenced(&pool, &stale, &variants(4), &result_json(), &[])
        .await
        .unwrap_err();
    assert!(
        matches!(err, JobError::Fenced(FenceReason::TokenMismatch)),
        "{err}"
    );
    let err = heartbeat(&pool, &stale).await.unwrap_err();
    assert!(err.is_fenced());
    let err = fail_or_requeue(&pool, &stale, "x", true, None)
        .await
        .unwrap_err();
    assert!(err.is_fenced());
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM variant WHERE run_id = $1",
            run.id
        )
        .await,
        0
    );

    // the new holder still works
    let ev = append_event_fenced(&pool, &fresh, stage_event(Stage::Brief))
        .await
        .unwrap();
    assert_eq!(ev.attempt, 2);
    commit_result_fenced(&pool, &fresh, &variants(4), &result_json(), &[])
        .await
        .unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM variant WHERE run_id = $1",
            run.id
        )
        .await,
        4
    );
}

#[tokio::test]
async fn canceled_run_rejects_commit_and_gets_zero_variants() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();
    append_event_fenced(&pool, &lease, stage_event(Stage::Brief))
        .await
        .unwrap();
    let canceled = cancel_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!(canceled.state, RunState::Canceled);
    assert_eq!(canceled.lease_token, None, "cancel invalidates the token");

    let err = commit_result_fenced(&pool, &lease, &variants(4), &result_json(), &[])
        .await
        .unwrap_err();
    assert!(
        matches!(err, JobError::Fenced(FenceReason::Canceled)),
        "{err}"
    );
    let err = append_event_fenced(&pool, &lease, stage_event(Stage::Research))
        .await
        .unwrap_err();
    assert!(err.is_fenced());
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM variant WHERE run_id = $1",
            run.id
        )
        .await,
        0
    );
    let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!(r.state, RunState::Canceled);
    assert_eq!(r.result, None);
    assert_eq!(
        kinds(&pool, run.id).await,
        ["run_queued", "stage_started", "run_canceled"]
    );
}

// ------------------------------------------------------------------ commit

#[tokio::test]
async fn commit_is_atomic_variants_and_terminal_event_together() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();

    // A failing commit (duplicate rank → unique violation) writes nothing: no variants,
    // no terminal event, run still running under the same lease.
    let mut bad = variants(2);
    bad[1].rank = 1;
    let err = commit_result_fenced(&pool, &lease, &bad, &result_json(), &[])
        .await
        .unwrap_err();
    assert!(matches!(err, JobError::Store(StoreError::Db(_))), "{err}");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM variant WHERE run_id = $1",
            run.id
        )
        .await,
        0
    );
    assert_eq!(kinds(&pool, run.id).await, ["run_queued"]);
    let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!(
        (r.state, r.lease_token),
        (RunState::Running, Some(lease.token))
    );

    let evidence = [
        EvidenceRef::new("offer", "off-air-bos-jfk", 1),
        EvidenceRef::new("offer", "off-air-bos-jfk", 1),
        EvidenceRef::new("registry_release", "digest-x", 0),
    ];
    let ev = commit_result_fenced(&pool, &lease, &variants(4), &result_json(), &evidence)
        .await
        .unwrap();
    assert_eq!(ev.kind, EventKind::RunCompleted);
    assert_eq!(ev.counts, Some(json!({"variants": 4, "missing_labels": 0})));
    let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!(r.state, RunState::Completed);
    assert!(r.finished_at.is_some());
    assert_eq!(
        (r.lease_token, r.lease_owner, r.lease_expires_at),
        (None, None, None)
    );
    assert_eq!(r.result, Some(result_json()));
    let res = get_variants(&pool, LOCAL_OWNER, run.id).await.unwrap();
    let totals: Vec<i64> = res.variants.iter().map(|v| v.cash_total_minor).collect();
    assert_eq!(totals, [99_500, 102_500, 105_500, 111_500]);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM run_evidence WHERE run_id = $1",
            run.id
        )
        .await,
        2
    );
    assert_eq!(kinds(&pool, run.id).await, ["run_queued", "run_completed"]);

    // second commit with the same lease is fenced (run no longer running)
    let err = commit_result_fenced(&pool, &lease, &variants(4), &result_json(), &[])
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            JobError::Fenced(FenceReason::NotRunning(RunState::Completed))
        ),
        "{err}"
    );
}

#[tokio::test]
async fn zero_variant_commit_completes_with_reasons() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();
    let result = json!({"missing_labels": [
        {"label": "value", "reason_code": "over_cap", "reason": "over budget"}],
        "warnings": [], "model": {"profile": "fixture", "outcome": "not_called", "model_id": null}});
    let ev = commit_result_fenced(&pool, &lease, &[], &result, &[])
        .await
        .unwrap();
    assert_eq!(ev.counts, Some(json!({"variants": 0, "missing_labels": 1})));
    let res = get_variants(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert!(res.variants.is_empty());
    assert_eq!(res.result, result);
}

// ------------------------------------------------------------------ fail / requeue

#[tokio::test]
async fn fail_or_requeue_retries_then_fails_at_limit() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    for attempt in 1..=3 {
        // wait out the backoff of the previous attempt
        let lease = loop {
            if let Some(l) = claim_next(&pool, "w1", LEASE).await.unwrap() {
                break l;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(lease.attempt, attempt);
        append_event_fenced(&pool, &lease, stage_event(Stage::Research))
            .await
            .unwrap();
        let out = fail_or_requeue(&pool, &lease, "provider_timeout", true, None)
            .await
            .unwrap();
        let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
        assert_eq!(r.lease_token, None);
        assert_eq!(r.error_code.as_deref(), Some("provider_timeout"));
        if attempt < 3 {
            assert!(matches!(out, FailOutcome::Requeued { .. }), "{out:?}");
            assert_eq!(r.state, RunState::Queued);
            assert!(r.next_eligible_at > chrono::Utc::now() - chrono::Duration::seconds(1));
        } else {
            assert_eq!(out, FailOutcome::Failed);
            assert_eq!(r.state, RunState::Failed);
        }
    }
    let k = kinds(&pool, run.id).await;
    assert_eq!(k.last().unwrap(), "run_failed");
    assert_eq!(k.iter().filter(|x| *x == "run_failed").count(), 1);
    let events = list_events(&pool, LOCAL_OWNER, run.id, 0, 100)
        .await
        .unwrap()
        .events;
    let retrying = events
        .iter()
        .filter(|e| e.outcome.as_deref() == Some("retrying"))
        .count();
    assert_eq!(retrying, 2);
}

#[tokio::test]
async fn non_retryable_error_fails_immediately() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();
    let out = fail_or_requeue(&pool, &lease, "catalog_invalid", false, None)
        .await
        .unwrap();
    assert_eq!(out, FailOutcome::Failed);
    let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!((r.state, r.attempt), (RunState::Failed, 1));
    let last = list_events(&pool, LOCAL_OWNER, run.id, 0, 100)
        .await
        .unwrap()
        .events
        .pop()
        .unwrap();
    assert_eq!(last.kind, EventKind::RunFailed);
    assert_eq!(last.reason_code.as_deref(), Some("catalog_invalid"));
    assert_eq!(last.attempt, 1);
}

// ------------------------------------------------------------------ sweeper

#[tokio::test]
async fn sweeper_requeues_expired_lease_then_fails_after_three_attempts() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    for attempt in 1..=3 {
        let lease = claim_next(&pool, "w1", SHORT)
            .await
            .unwrap()
            .expect("claimable");
        assert_eq!(lease.attempt, attempt);
        append_event_fenced(&pool, &lease, stage_event(Stage::Brief))
            .await
            .unwrap();
        // not expired yet → sweeper leaves it alone
        assert_eq!(sweep_expired(&pool).await.unwrap(), SweepReport::default());
        expire(&lease).await;
        let rep = sweep_expired(&pool).await.unwrap();
        let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
        if attempt < 3 {
            assert_eq!(
                rep,
                SweepReport {
                    requeued: 1,
                    failed: 0
                }
            );
            assert_eq!(r.state, RunState::Queued);
            assert_eq!(r.error_code.as_deref(), Some("lease_expired"));
        } else {
            assert_eq!(
                rep,
                SweepReport {
                    requeued: 0,
                    failed: 1
                }
            );
            assert_eq!(r.state, RunState::Failed);
            assert_eq!(r.error_code.as_deref(), Some("attempts_exhausted"));
        }
        assert_eq!(r.lease_token, None);
    }
    assert!(claim_next(&pool, "w1", LEASE).await.unwrap().is_none());
    let k = kinds(&pool, run.id).await;
    assert_eq!(k.iter().filter(|x| *x == "run_failed").count(), 1);
    assert_eq!(k.last().unwrap(), "run_failed");
}

#[tokio::test]
async fn sweeper_fails_runs_past_the_deadline() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next_with_deadline(&pool, "w1", SHORT, Duration::from_millis(200))
        .await
        .unwrap()
        .unwrap();
    expire(&lease).await;
    let err = heartbeat(&pool, &lease).await.unwrap_err();
    assert!(
        matches!(err, JobError::Fenced(FenceReason::DeadlineExceeded)),
        "{err}"
    );
    assert_eq!(
        sweep_expired(&pool).await.unwrap(),
        SweepReport {
            requeued: 0,
            failed: 1
        }
    );
    let r = get_run(&pool, LOCAL_OWNER, run.id).await.unwrap();
    assert_eq!(r.state, RunState::Failed);
    assert_eq!(r.error_code.as_deref(), Some("deadline_exceeded"));
}

#[tokio::test]
async fn fenced_events_are_gapless_and_carry_attempt() {
    let Some(pool) = db().await else { return };
    let run = queued_run(&pool).await;
    let lease = claim_next(&pool, "w1", LEASE).await.unwrap().unwrap();
    let mut handles = Vec::new();
    for _ in 0..8 {
        let (pool, lease) = (pool.clone(), lease.clone());
        handles.push(tokio::spawn(async move {
            let mut ev = NewEvent::new(EventKind::ToolFinished).stage(Stage::Research);
            ev.parent_span = Some(jobs::tool_span("research-1", "offers.search"));
            append_event_fenced(&pool, &lease, ev).await.unwrap().seq
        }));
    }
    let mut seqs = Vec::new();
    for h in handles {
        seqs.push(h.await.unwrap());
    }
    seqs.sort();
    assert_eq!(seqs, (2..=9).collect::<Vec<i64>>());
    let page = list_events(&pool, LOCAL_OWNER, run.id, 1, 100)
        .await
        .unwrap();
    assert!(page.events.iter().all(|e| e.attempt == 1));
    assert_eq!(
        jobs::split_tool_span(page.events[0].parent_span.as_deref().unwrap()).1,
        Some("offers.search")
    );
}
