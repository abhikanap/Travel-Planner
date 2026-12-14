#![allow(clippy::field_reassign_with_default)]
//! HTTP integration tests for tp-api against a live PostgreSQL (DATABASE_URL).
//!
//! Each test migrates a fresh, uniquely named schema and serves the router on an ephemeral
//! loopback port; requests go through reqwest (SSE through eventsource-stream). Every JSON
//! response body is validated against `contracts/schemas` (tp_api::contracts).
//! Without DATABASE_URL the tests skip; TP_REQUIRE_DB=1 makes that a failure.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use eventsource_stream::Eventsource;
use futures::StreamExt;
use reqwest::{Client, Response, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tp_api::contracts::contracts;
use tp_api::{AppState, Config, PolicyEngine};
use tp_store::{EventKind, NewEvent, Stage};
use uuid::Uuid;

// ------------------------------------------------------------------ harness

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn fresh_db() -> Option<PgPool> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        assert!(
            std::env::var("TP_REQUIRE_DB").is_err(),
            "TP_REQUIRE_DB is set but DATABASE_URL is not"
        );
        eprintln!("skipping: DATABASE_URL not set");
        return None;
    };
    let schema = format!("api_{}", Uuid::new_v4().simple());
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
    tp_store::migrate(&pool).await.expect("migrate");
    Some(pool)
}

struct Api {
    base: String,
    http: Client,
    pool: PgPool,
    state: AppState,
}

async fn serve(state: AppState) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = tp_api::router(state);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

async fn api_with(cfg: Config, seed: bool) -> Option<Api> {
    let pool = fresh_db().await?;
    let fixtures = repo().join("fixtures/nyc/v1");
    if seed {
        tp_store::seed_fixtures(&pool, &fixtures)
            .await
            .expect("seed");
    }
    let state = AppState::new(
        pool.clone(),
        cfg,
        PolicyEngine::load(&fixtures).expect("catalog"),
    );
    let base = serve(state.clone()).await;
    Some(Api {
        base,
        http: Client::new(),
        pool,
        state,
    })
}

async fn api() -> Option<Api> {
    let mut cfg = Config::default();
    cfg.poll_interval = Duration::from_millis(50);
    api_with(cfg, false).await
}

fn brief() -> Value {
    json!({"destination":"nyc","origin":"BOS","local_only":false,
           "dates":{"start":"2027-01-16","end":"2027-01-17"},
           "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
           "budget":{"currency":"USD","minor":120000},
           "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]})
}

/// Assert `v` validates against `contracts/schemas/<schema>.schema.json`.
fn check(schema: &str, v: &Value) {
    let errs = contracts().violations(schema, v);
    assert!(
        errs.is_empty(),
        "{schema} violations: {errs:?}\nbody: {v:#}"
    );
}

async fn body(r: Response) -> Value {
    r.json().await.expect("json body")
}

/// Assert an error envelope with exactly one item, returning it.
async fn one_error(r: Response, status: StatusCode, code: &str, field: Option<&str>) -> Value {
    assert_eq!(r.status(), status);
    let b = body(r).await;
    check("error", &b);
    let e = &b["error"];
    assert_eq!(e["code"], code, "{b}");
    assert_eq!(e["field"].as_str(), field, "{b}");
    e.clone()
}

impl Api {
    fn url(&self, p: &str) -> String {
        format!("{}{p}", self.base)
    }
    async fn post(&self, p: &str, b: &Value) -> Response {
        self.http.post(self.url(p)).json(b).send().await.unwrap()
    }
    async fn get(&self, p: &str) -> Response {
        self.http.get(self.url(p)).send().await.unwrap()
    }
    async fn create_trip(&self, b: &Value) -> Value {
        let r = self.post("/api/v1/trips", b).await;
        assert_eq!(r.status(), StatusCode::CREATED);
        let t = body(r).await;
        check("trip", &t);
        t
    }
    async fn create_run(&self, trip_id: &str, key: &str, rev: i64) -> Response {
        self.http
            .post(self.url(&format!("/api/v1/trips/{trip_id}/runs")))
            .header("Idempotency-Key", key)
            .json(&json!({"trip_revision": rev}))
            .send()
            .await
            .unwrap()
    }
    async fn new_run(&self) -> (String, String) {
        let t = self.create_trip(&brief()).await;
        let tid = t["trip_id"].as_str().unwrap().to_string();
        let r = self
            .create_run(&tid, &format!("key-{}", Uuid::new_v4().simple()), 1)
            .await;
        assert_eq!(r.status(), StatusCode::ACCEPTED);
        let s = body(r).await;
        check("run-status", &s);
        (tid, s["run_id"].as_str().unwrap().to_string())
    }
    async fn append(&self, run_id: &str, ev: NewEvent) -> i64 {
        tp_store::append_event(&self.pool, Uuid::parse_str(run_id).unwrap(), &ev)
            .await
            .expect("append")
            .seq
    }
    /// Publish the four worked-case variants (contracts example) as a completed result,
    /// directly in SQL (the worker's fenced commit is W02c's). Returns variant ids by rank.
    async fn complete(&self, run_id: &str) -> Vec<Uuid> {
        let run = Uuid::parse_str(run_id).unwrap();
        let ex: Value = serde_json::from_str(
            &std::fs::read_to_string(
                repo().join("contracts/examples/valid/variants-result__completed_four.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let mut ids = Vec::new();
        let mut tx = self.pool.begin().await.unwrap();
        for v in ex["variants"].as_array().unwrap() {
            let id = Uuid::new_v4();
            let mut p = v.clone();
            p["variant_id"] = json!(id);
            sqlx::query(
                "INSERT INTO variant (id, run_id, label, rank, cash_total_minor, holds_total_minor, currency, payload)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(id)
            .bind(run)
            .bind(v["label"].as_str().unwrap())
            .bind(v["rank"].as_i64().unwrap() as i32)
            .bind(v["cash_total_minor"].as_i64().unwrap())
            .bind(v["holds_total_minor"].as_i64().unwrap())
            .bind("USD")
            .bind(&p)
            .execute(&mut *tx)
            .await
            .unwrap();
            ids.push(id);
        }
        let mut done = NewEvent::new(EventKind::RunCompleted).stage(Stage::Publication);
        done.outcome = Some("completed".into());
        done.counts = Some(json!({"feasible_variants": 4}));
        tp_store::append_event_tx(&mut tx, run, &done)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE run SET state = 'completed', attempt = 1, result = $2, finished_at = now() WHERE id = $1",
        )
        .bind(run)
        .bind(json!({"missing_labels": ex["missing_labels"], "warnings": ex["warnings"], "model": ex["model"]}))
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        ids
    }
}

fn stage_ev(kind: EventKind, stage: Stage) -> NewEvent {
    let mut e = NewEvent::new(kind).stage(stage);
    if kind == EventKind::StageFinished {
        e.outcome = Some("passed".into());
        e.duration_ms = Some(12);
        e.counts = Some(json!({"accepted": 3, "excluded": 1}));
    }
    e
}

// ------------------------------------------------------------------ trips

#[tokio::test]
async fn create_get_trip_with_etag_and_location() {
    let Some(a) = api().await else { return };
    let r = a.post("/api/v1/trips", &brief()).await;
    assert_eq!(r.status(), StatusCode::CREATED);
    assert_eq!(r.headers()["etag"], "\"1\"");
    let loc = r.headers()["location"].to_str().unwrap().to_string();
    let t = body(r).await;
    check("trip", &t);
    assert_eq!(t["revision"], 1);
    assert_eq!(t["schema_version"], "trip-brief/1");
    assert_eq!(
        loc,
        format!("/api/v1/trips/{}", t["trip_id"].as_str().unwrap())
    );

    let r = a.get(&loc).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["etag"], "\"1\"");
    let g = body(r).await;
    check("trip", &g);
    assert_eq!(g, t);

    // normalization: duplicate conditions collapse, local_only becomes explicit
    let mut b = brief();
    b.as_object_mut().unwrap().remove("local_only");
    b["required"] = json!(["vegetarian_lunch", "vegetarian_lunch"]);
    let t = a.create_trip(&b).await;
    assert_eq!(t["brief"]["required"], json!(["vegetarian_lunch"]));
    assert_eq!(t["brief"]["local_only"], false);

    // unknown / malformed trip ids are 404 with the envelope
    one_error(
        a.get(&format!("/api/v1/trips/{}", Uuid::new_v4())).await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
    one_error(
        a.get("/api/v1/trips/not-a-uuid").await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
    one_error(
        a.get("/api/v1/nope").await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
}

#[tokio::test]
async fn invalid_briefs_are_422_with_contract_codes() {
    let Some(a) = api().await else { return };
    let mut july = brief();
    july["dates"]["end"] = json!("2027-07-01");
    one_error(
        a.post("/api/v1/trips", &july).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "outside_horizon",
        Some("dates.end"),
    )
    .await;

    let mut last_day = brief();
    last_day["dates"] = json!({"start":"2027-06-29","end":"2027-06-30"});
    a.create_trip(&last_day).await;

    let mut both = brief();
    both["dates"] = json!({"start":"2027-01-16","end":"2027-01-17","earliest":"2027-01-10","latest":"2027-01-20","days":2});
    one_error(
        a.post("/api/v1/trips", &both).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "conflicting_dates",
        Some("dates"),
    )
    .await;

    let mut no_origin = brief();
    no_origin.as_object_mut().unwrap().remove("origin");
    one_error(
        a.post("/api/v1/trips", &no_origin).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "missing_origin",
        Some("origin"),
    )
    .await;

    // local-only removes the origin requirement
    let mut local = no_origin.clone();
    local["local_only"] = json!(true);
    a.create_trip(&local).await;

    // several fields → errors list, in check order
    let mut several = brief();
    several["destination"] = json!("paris");
    several["dates"]["end"] = json!("2027-07-01");
    let r = a.post("/api/v1/trips", &several).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let b = body(r).await;
    check("error", &b);
    let codes: Vec<&str> = b["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["unsupported_destination", "outside_horizon"]);

    // impossible calendar date (does not deserialize) still gets the semantic code
    let mut bad_date = brief();
    bad_date["dates"]["end"] = json!("2027-02-30");
    one_error(
        a.post("/api/v1/trips", &bad_date).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_range",
        Some("dates.end"),
    )
    .await;

    // schema-only failure → invalid_request
    let mut extra = brief();
    extra["secret"] = json!("x");
    let r = a.post("/api/v1/trips", &extra).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let b = body(r).await;
    check("error", &b);
    assert_eq!(b["error"]["code"], "invalid_request");

    // malformed JSON → 400
    let r = a
        .http
        .post(a.url("/api/v1/trips"))
        .header("content-type", "application/json")
        .body("{nope")
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::BAD_REQUEST, "invalid_request", None).await;
}

#[tokio::test]
async fn patch_requires_if_match_and_rejects_stale() {
    let Some(a) = api().await else { return };
    let t = a.create_trip(&brief()).await;
    let url = a.url(&format!("/api/v1/trips/{}", t["trip_id"].as_str().unwrap()));
    let patch = json!({"budget": {"currency": "USD", "minor": 100000}});

    let r = a.http.patch(&url).json(&patch).send().await.unwrap();
    one_error(
        r,
        StatusCode::PRECONDITION_REQUIRED,
        "invalid_request",
        Some("If-Match"),
    )
    .await;

    let r = a
        .http
        .patch(&url)
        .header("If-Match", "\"7\"")
        .json(&patch)
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::PRECONDITION_FAILED,
        "stale_revision",
        Some("If-Match"),
    )
    .await;

    let r = a
        .http
        .patch(&url)
        .header("If-Match", "\"1\"")
        .header("content-type", "application/merge-patch+json")
        .body(patch.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["etag"], "\"2\"");
    let p = body(r).await;
    check("trip", &p);
    assert_eq!(p["revision"], 2);
    assert_eq!(p["brief"]["budget"]["minor"], 100000);
    assert_eq!(p["brief"]["origin"], "BOS");

    // replaying the old ETag is now stale
    let r = a
        .http
        .patch(&url)
        .header("If-Match", "\"1\"")
        .json(&patch)
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::PRECONDITION_FAILED,
        "stale_revision",
        Some("If-Match"),
    )
    .await;

    // the merged brief is revalidated
    let r = a
        .http
        .patch(&url)
        .header("If-Match", "\"2\"")
        .json(&json!({"dates":{"start":"2027-06-30","end":"2027-07-01"}}))
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "outside_horizon",
        Some("dates.end"),
    )
    .await;
    // empty patch fails the schema (minProperties 1)
    let r = a
        .http
        .patch(&url)
        .header("If-Match", "\"2\"")
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn delete_trip_twice_then_gone() {
    let Some(a) = api().await else { return };
    let (tid, rid) = a.new_run().await;
    let url = a.url(&format!("/api/v1/trips/{tid}"));
    assert_eq!(
        a.http.delete(&url).send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        a.http.delete(&url).send().await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    one_error(
        a.get(&format!("/api/v1/trips/{tid}")).await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
    one_error(
        a.get(&format!("/api/v1/runs/{rid}")).await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
}

#[tokio::test]
async fn export_is_501_and_health_endpoints() {
    let Some(a) = api().await else { return };
    let t = a.create_trip(&brief()).await;
    let r = a
        .get(&format!(
            "/api/v1/trips/{}/export",
            t["trip_id"].as_str().unwrap()
        ))
        .await;
    one_error(r, StatusCode::NOT_IMPLEMENTED, "not_implemented", None).await;
    one_error(
        a.get(&format!("/api/v1/trips/{}/export", Uuid::new_v4()))
            .await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
    assert_eq!(a.get("/healthz").await.status(), StatusCode::OK);
    let r = a.get("/readyz").await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(body(r).await["status"], "ready");
}

// ------------------------------------------------------------------ runs

#[tokio::test]
async fn run_admission_is_idempotent() {
    let Some(a) = api().await else { return };
    let t = a.create_trip(&brief()).await;
    let tid = t["trip_id"].as_str().unwrap();

    // missing / malformed Idempotency-Key
    let r = a
        .post(
            &format!("/api/v1/trips/{tid}/runs"),
            &json!({"trip_revision": 1}),
        )
        .await;
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("Idempotency-Key"),
    )
    .await;
    let r = a.create_run(tid, "short", 1).await;
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("Idempotency-Key"),
    )
    .await;

    let r1 = a.create_run(tid, "run-key-0001", 1).await;
    assert_eq!(r1.status(), StatusCode::ACCEPTED);
    let loc = r1.headers()["location"].to_str().unwrap().to_string();
    let s1 = body(r1).await;
    check("run-status", &s1);
    assert_eq!(s1["state"], "queued");
    assert_eq!(s1["last_event_seq"], 1);
    assert_eq!(s1["attempt"], 0);
    assert_eq!(s1["trip_revision"], 1);
    assert_eq!(
        loc,
        format!("/api/v1/runs/{}", s1["run_id"].as_str().unwrap())
    );

    let r2 = a.create_run(tid, "run-key-0001", 1).await;
    assert_eq!(r2.status(), StatusCode::ACCEPTED);
    assert_eq!(r2.headers()["location"].to_str().unwrap(), loc);
    let s2 = body(r2).await;
    assert_eq!(s2["run_id"], s1["run_id"]);

    // same key, changed body
    let r = a.create_run(tid, "run-key-0001", 2).await;
    one_error(
        r,
        StatusCode::CONFLICT,
        "idempotency_conflict",
        Some("Idempotency-Key"),
    )
    .await;
    // new key, stale revision
    let r = a.create_run(tid, "run-key-0002", 2).await;
    one_error(r, StatusCode::CONFLICT, "stale_revision", None).await;
    // body schema
    let r = a
        .http
        .post(a.url(&format!("/api/v1/trips/{tid}/runs")))
        .header("Idempotency-Key", "run-key-0003")
        .json(&json!({"trip_revision": 0}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    // unknown trip
    let r = a
        .create_run(&Uuid::new_v4().to_string(), "run-key-0004", 1)
        .await;
    one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;

    let r = a.get(&loc).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.headers().contains_key("retry-after"));
    check("run-status", &body(r).await);
}

#[tokio::test]
async fn ten_concurrent_same_key_posts_create_one_run() {
    let Some(a) = api().await else { return };
    let t = a.create_trip(&brief()).await;
    let tid = t["trip_id"].as_str().unwrap().to_string();
    let futs = (0..10).map(|_| {
        let (http, url) = (a.http.clone(), a.url(&format!("/api/v1/trips/{tid}/runs")));
        async move {
            let r = http
                .post(url)
                .header("Idempotency-Key", "concurrent-key-1")
                .json(&json!({"trip_revision":1}))
                .send()
                .await
                .unwrap();
            (r.status(), r.json::<Value>().await.unwrap())
        }
    });
    let results = futures::future::join_all(futs).await;
    let ids: std::collections::BTreeSet<String> = results
        .iter()
        .map(|(st, b)| {
            assert_eq!(*st, StatusCode::ACCEPTED, "{b}");
            check("run-status", b);
            b["run_id"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(ids.len(), 1, "{ids:?}");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM run WHERE trip_id = $1")
        .bind(Uuid::parse_str(&tid).unwrap())
        .fetch_one(&a.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn events_page_with_cursor_and_limit() {
    let Some(a) = api().await else { return };
    let (_, rid) = a.new_run().await;
    a.append(&rid, stage_ev(EventKind::StageStarted, Stage::Brief))
        .await;
    a.append(&rid, stage_ev(EventKind::StageFinished, Stage::Brief))
        .await;
    let mut tool = stage_ev(EventKind::ToolFinished, Stage::Research);
    tool.parent_span = Some("span-research".into());
    tool.outcome = Some("passed".into());
    a.append(&rid, tool).await;
    a.append(&rid, stage_ev(EventKind::StageStarted, Stage::Research))
        .await;

    let p1 = body(a.get(&format!("/api/v1/runs/{rid}/events?limit=2")).await).await;
    check("events-page", &p1);
    let seqs: Vec<i64> = p1["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(seqs, [1, 2]);
    assert_eq!(p1["next_after"], 2);
    assert_eq!(p1["terminal"], false);
    assert_eq!(p1["events"][0]["kind"], "run_queued");
    assert!(p1["events"][0]["stage"].is_null());

    let p2 = body(
        a.get(&format!("/api/v1/runs/{rid}/events?after=2&limit=100"))
            .await,
    )
    .await;
    check("events-page", &p2);
    let seqs: Vec<i64> = p2["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(seqs, [3, 4, 5]);
    assert_eq!(p2["next_after"], 5);
    assert_eq!(p2["events"][1]["kind"], "tool_finished");
    assert_eq!(p2["events"][1]["tool"], tp_api::wire::UNRECORDED_TOOL);
    assert_eq!(p2["events"][1]["parent_span"], "span-research");

    let p3 = body(a.get(&format!("/api/v1/runs/{rid}/events?after=5")).await).await;
    check("events-page", &p3);
    assert_eq!(p3["events"], json!([]));
    assert_eq!(p3["next_after"], 5);

    one_error(
        a.get(&format!("/api/v1/runs/{rid}/events?limit=101")).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("limit"),
    )
    .await;
    one_error(
        a.get(&format!("/api/v1/runs/{rid}/events?after=-1")).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("after"),
    )
    .await;

    // cancel: terminal event, idempotent
    let c1 = a
        .http
        .post(a.url(&format!("/api/v1/runs/{rid}/cancel")))
        .send()
        .await
        .unwrap();
    assert_eq!(c1.status(), StatusCode::OK);
    let c1 = body(c1).await;
    check("run-status", &c1);
    assert_eq!(c1["state"], "canceled");
    let c2 = body(
        a.http
            .post(a.url(&format!("/api/v1/runs/{rid}/cancel")))
            .send()
            .await
            .unwrap(),
    )
    .await;
    check("run-status", &c2);
    assert_eq!(c2["last_event_seq"], c1["last_event_seq"]);
    let p4 = body(a.get(&format!("/api/v1/runs/{rid}/events?after=5")).await).await;
    check("events-page", &p4);
    assert_eq!(p4["events"][0]["kind"], "run_canceled");
    assert_eq!(p4["terminal"], true);
}

// ------------------------------------------------------------------ SSE

type Sse = std::pin::Pin<Box<dyn futures::Stream<Item = eventsource_stream::Event> + Send>>;

async fn open_stream(a: &Api, rid: &str, last_event_id: Option<&str>, after: Option<i64>) -> Sse {
    let mut url = a.url(&format!("/api/v1/runs/{rid}/stream"));
    if let Some(n) = after {
        url.push_str(&format!("?after={n}"));
    }
    let mut req = a.http.get(url).header("accept", "text/event-stream");
    if let Some(id) = last_event_id {
        req = req.header("Last-Event-ID", id);
    }
    let r = req.send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(
        r.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );
    Box::pin(
        r.bytes_stream()
            .eventsource()
            .map(|e| e.expect("sse frame")),
    )
}

async fn next_event(s: &mut Sse) -> Option<(i64, Value)> {
    let ev = tokio::time::timeout(Duration::from_secs(5), s.next())
        .await
        .expect("stream stalled")?;
    assert_eq!(ev.event, "run_event");
    let data: Value = serde_json::from_str(&ev.data).unwrap();
    check("run-event", &data);
    let id: i64 = ev.id.parse().unwrap();
    assert_eq!(data["seq"].as_i64().unwrap(), id, "SSE id must equal seq");
    Some((id, data))
}

#[tokio::test]
async fn sse_replays_then_tails_live_events_and_closes_on_terminal() {
    let Some(a) = api().await else { return };
    let (_, rid) = a.new_run().await;
    let mut s = open_stream(&a, &rid, None, None).await;
    let (id, ev) = next_event(&mut s).await.unwrap();
    assert_eq!((id, ev["kind"].as_str().unwrap()), (1, "run_queued"));

    // live inserts while connected arrive in order
    let writer = {
        let (pool, run) = (a.pool.clone(), Uuid::parse_str(&rid).unwrap());
        tokio::spawn(async move {
            for (k, st) in [
                (EventKind::StageStarted, Stage::Brief),
                (EventKind::StageFinished, Stage::Brief),
                (EventKind::StageStarted, Stage::Research),
            ] {
                tokio::time::sleep(Duration::from_millis(120)).await;
                tp_store::append_event(&pool, run, &stage_ev(k, st))
                    .await
                    .unwrap();
            }
        })
    };
    let mut got = Vec::new();
    for _ in 0..3 {
        let (id, ev) = next_event(&mut s).await.unwrap();
        got.push((id, ev["kind"].as_str().unwrap().to_string()));
    }
    writer.await.unwrap();
    assert_eq!(
        got,
        [
            (2, "stage_started".to_string()),
            (3, "stage_finished".to_string()),
            (4, "stage_started".to_string())
        ]
    );

    // terminal event is delivered, then the stream ends
    a.complete(&rid).await;
    let (id, ev) = next_event(&mut s).await.unwrap();
    assert_eq!((id, ev["kind"].as_str().unwrap()), (5, "run_completed"));
    assert!(
        next_event(&mut s).await.is_none(),
        "stream must close after the terminal event"
    );

    // reconnect with Last-Event-ID=2 (wins over after=0): only >2, then close
    let mut s = open_stream(&a, &rid, Some("2"), Some(0)).await;
    let mut ids = Vec::new();
    while let Some((id, _)) = next_event(&mut s).await {
        ids.push(id);
    }
    assert_eq!(ids, [3, 4, 5]);

    // ?after=3 without Last-Event-ID
    let mut s = open_stream(&a, &rid, None, Some(3)).await;
    let mut ids = Vec::new();
    while let Some((id, _)) = next_event(&mut s).await {
        ids.push(id);
    }
    assert_eq!(ids, [4, 5]);

    // reconnect after the terminal event: closes with nothing to send
    let mut s = open_stream(&a, &rid, Some("5"), None).await;
    assert!(next_event(&mut s).await.is_none());
}

#[tokio::test]
async fn sse_heartbeat_404_and_stream_cap() {
    let mut cfg = Config::default();
    cfg.heartbeat = Duration::from_millis(200);
    cfg.max_streams = 1;
    let Some(a) = api_with(cfg, false).await else {
        return;
    };
    let (_, rid) = a.new_run().await;

    let r = a
        .http
        .get(a.url(&format!("/api/v1/runs/{rid}/stream")))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let mut raw = r.bytes_stream();
    let mut text = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !text.contains(": hb") {
        let chunk = tokio::time::timeout_at(deadline, raw.next())
            .await
            .expect("no heartbeat")
            .unwrap()
            .unwrap();
        text.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(
        text.contains("id: 1\n") && text.contains("event: run_event\n"),
        "{text}"
    );

    // second concurrent stream exceeds the cap
    let r = a.get(&format!("/api/v1/runs/{rid}/stream")).await;
    assert!(r.headers().contains_key("retry-after"));
    one_error(r, StatusCode::SERVICE_UNAVAILABLE, "pending", None).await;
    drop(raw);
    // the permit is released once the first stream is dropped
    let mut ok = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let r = a.get(&format!("/api/v1/runs/{rid}/stream?after=1")).await;
        if r.status() == StatusCode::OK {
            ok = true;
            break;
        }
    }
    assert!(ok, "stream permit not released");

    one_error(
        a.get(&format!("/api/v1/runs/{}/stream", Uuid::new_v4()))
            .await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
}

// ------------------------------------------------------------------ results

#[tokio::test]
async fn variants_pending_then_completed_result() {
    let Some(a) = api().await else { return };
    let (_, rid) = a.new_run().await;
    let e = one_error(
        a.get(&format!("/api/v1/runs/{rid}/variants")).await,
        StatusCode::CONFLICT,
        "pending",
        None,
    )
    .await;
    assert_eq!(e["retryable"], true);

    let ids = a.complete(&rid).await;
    let r = a.get(&format!("/api/v1/runs/{rid}/variants")).await;
    assert_eq!(r.status(), StatusCode::OK);
    let v = body(r).await;
    check("variants-result", &v);
    assert_eq!(v["run_id"], rid);
    let got: Vec<(String, i64, i64)> = v["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["variant_id"].as_str().unwrap().to_string(),
                x["rank"].as_i64().unwrap(),
                x["cash_total_minor"].as_i64().unwrap(),
            )
        })
        .collect();
    let want: Vec<(String, i64, i64)> = ids
        .iter()
        .zip([99500, 102500, 105500, 111500])
        .enumerate()
        .map(|(i, (id, cash))| (id.to_string(), i as i64 + 1, cash))
        .collect();
    assert_eq!(got, want);

    let s = body(a.get(&format!("/api/v1/runs/{rid}")).await).await;
    check("run-status", &s);
    assert_eq!(s["state"], "completed");
    assert_eq!(s["result_url"], format!("/api/v1/runs/{rid}/variants"));

    // a canceled run never has a result: 409 pending, not retryable
    let (_, rid2) = a.new_run().await;
    a.http
        .post(a.url(&format!("/api/v1/runs/{rid2}/cancel")))
        .send()
        .await
        .unwrap();
    let e = one_error(
        a.get(&format!("/api/v1/runs/{rid2}/variants")).await,
        StatusCode::CONFLICT,
        "pending",
        None,
    )
    .await;
    assert_eq!(e["retryable"], false);
}

#[tokio::test]
async fn selection_put_get_stale_and_invalid() {
    let Some(a) = api().await else { return };
    let (tid, rid) = a.new_run().await;
    let sel_url = format!("/api/v1/trips/{tid}/selection");
    one_error(
        a.get(&sel_url).await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;

    // a queued run cannot be selected
    let put = |run: &str, variant: &Uuid, rev: i64| json!({"run_id": run, "variant_id": variant, "expected_revision": rev});
    let r = a
        .http
        .put(a.url(&sel_url))
        .json(&put(&rid, &Uuid::new_v4(), 0))
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("run_id"),
    )
    .await;

    let ids = a.complete(&rid).await;
    let r = a
        .http
        .put(a.url(&sel_url))
        .json(&put(&rid, &ids[0], 0))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let s = body(r).await;
    check("selection-response", &s);
    assert_eq!(s["revision"], 1);

    let r = a
        .http
        .put(a.url(&sel_url))
        .json(&put(&rid, &ids[1], 0))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::CONFLICT, "stale_revision", None).await;

    let r = a
        .http
        .put(a.url(&sel_url))
        .json(&put(&rid, &ids[1], 1))
        .send()
        .await
        .unwrap();
    let s = body(r).await;
    check("selection-response", &s);
    assert_eq!(s["revision"], 2);

    let g = body(a.get(&sel_url).await).await;
    check("selection-response", &g);
    assert_eq!(g["variant_id"], ids[1].to_string());
    assert_eq!(g["variant"]["cash_total_minor"], 102500);
    assert_eq!(g["expired_offer_ids"], json!([]));

    // variant not in the run
    let r = a
        .http
        .put(a.url(&sel_url))
        .json(&put(&rid, &Uuid::new_v4(), 2))
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("variant_id"),
    )
    .await;

    // run of another trip
    let t2 = a.create_trip(&brief()).await;
    let r = a
        .http
        .put(a.url(&format!(
            "/api/v1/trips/{}/selection",
            t2["trip_id"].as_str().unwrap()
        )))
        .json(&put(&rid, &ids[0], 0))
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("run_id"),
    )
    .await;

    // over-cap: cap 100000 → only value (99500) may be saved
    let mut capped = brief();
    capped["budget"]["minor"] = json!(100000);
    let t3 = a.create_trip(&capped).await;
    let t3id = t3["trip_id"].as_str().unwrap();
    let s3 = body(a.create_run(t3id, "cap-run-key-1", 1).await).await;
    let r3 = s3["run_id"].as_str().unwrap();
    let ids3 = a.complete(r3).await;
    let url3 = a.url(&format!("/api/v1/trips/{t3id}/selection"));
    let r = a
        .http
        .put(&url3)
        .json(&put(r3, &ids3[1], 0))
        .send()
        .await
        .unwrap();
    one_error(
        r,
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_request",
        Some("variant_id"),
    )
    .await;
    let r = a
        .http
        .put(&url3)
        .json(&put(r3, &ids3[0], 0))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);

    // body schema
    let r = a
        .http
        .put(a.url(&sel_url))
        .json(&json!({"run_id": rid}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    check("error", &body(r).await);
}

#[tokio::test]
async fn selection_of_expired_quote_is_409_offer_expired() {
    // clock after the worked-case quotes expire (2026-12-16/20)
    let mut cfg = Config::default();
    cfg.clock = Config::parse_clock("2026-12-21T09:00:00-05:00").unwrap();
    let Some(a) = api_with(cfg, false).await else {
        return;
    };
    let (tid, rid) = a.new_run().await;
    let ids = a.complete(&rid).await;
    let r = a
        .http
        .put(a.url(&format!("/api/v1/trips/{tid}/selection")))
        .json(&json!({"run_id": rid, "variant_id": ids[0], "expected_revision": 0}))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::CONFLICT, "offer_expired", Some("variant_id")).await;
}

#[tokio::test]
async fn policy_answers_from_fixture_clauses() {
    let mut cfg = Config::default();
    cfg.poll_interval = Duration::from_millis(50);
    let Some(a) = api_with(cfg, true).await else {
        return;
    };
    let (_, rid) = a.new_run().await;
    let url = format!("/api/v1/runs/{rid}/policy-answers");
    let ask = |offer: &str, t: Option<&str>| {
        json!({"offer_id": offer, "question": "What would it cost to cancel on Friday?",
               "scenario_time_local": t, "scenario_zone": "America/New_York"})
    };

    let r = a
        .post(&url, &ask("off-hotel-flex", Some("2027-01-15T17:59")))
        .await;
    assert_eq!(r.status(), StatusCode::OK);
    let b = body(r).await;
    check("policy-answer", &b);
    assert_eq!(
        (
            b["status"].as_str().unwrap(),
            b["penalty_minor"].as_i64().unwrap()
        ),
        ("supported", 0)
    );
    assert_eq!(b["clause_ids"], json!(["cl-hotel-flex-cancel"]));
    assert_eq!(b["cutoff_local"], "2027-01-15T18:00");

    let b = body(
        a.post(&url, &ask("off-hotel-flex", Some("2027-01-15T18:00")))
            .await,
    )
    .await;
    check("policy-answer", &b);
    assert_eq!(
        (
            b["status"].as_str().unwrap(),
            b["penalty_minor"].as_i64().unwrap()
        ),
        ("supported", 32000)
    );

    let b = body(
        a.post(&url, &ask("off-hotel-std", Some("2027-01-15T17:59")))
            .await,
    )
    .await;
    check("policy-answer", &b);
    assert_eq!(b["status"], "unknown");
    assert_eq!(b["display"], "Unknown");
    assert!(b["penalty_minor"].is_null());

    let b = body(a.post(&url, &ask("off-hotel-flex", None)).await).await;
    check("policy-answer", &b);
    assert_eq!(b["status"], "needs_input");

    let r = a.post(&url, &json!({"offer_id": "off-hotel-flex"})).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    check("error", &body(r).await);
    one_error(
        a.post(
            &format!("/api/v1/runs/{}/policy-answers", Uuid::new_v4()),
            &ask("off-hotel-flex", Some("2027-01-15T18:00")),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not_found",
        None,
    )
    .await;
}

// ------------------------------------------------------------------ ownership

#[tokio::test]
async fn other_owner_sees_404_everywhere() {
    let Some(a) = api().await else { return };
    let (tid, rid) = a.new_run().await;
    let ids = a.complete(&rid).await;
    let other = tp_store::ensure_owner(&a.pool, "test", "someone-else")
        .await
        .unwrap();
    let ob = serve(a.state.for_owner(other)).await;
    let h = &a.http;
    let u = |p: &str| format!("{ob}{p}");

    for p in [
        format!("/api/v1/trips/{tid}"),
        format!("/api/v1/trips/{tid}/selection"),
        format!("/api/v1/trips/{tid}/export"),
        format!("/api/v1/runs/{rid}"),
        format!("/api/v1/runs/{rid}/events"),
        format!("/api/v1/runs/{rid}/stream"),
        format!("/api/v1/runs/{rid}/variants"),
    ] {
        let r = h.get(u(&p)).send().await.unwrap();
        one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;
    }
    let r = h
        .patch(u(&format!("/api/v1/trips/{tid}")))
        .header("If-Match", "\"1\"")
        .json(&json!({"origin":"JFK"}))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;
    let r = h
        .post(u(&format!("/api/v1/trips/{tid}/runs")))
        .header("Idempotency-Key", "other-owner-key")
        .json(&json!({"trip_revision":1}))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;
    let r = h
        .post(u(&format!("/api/v1/runs/{rid}/cancel")))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;
    let r = h
        .post(u(&format!("/api/v1/runs/{rid}/policy-answers")))
        .json(&json!({"offer_id":"off-hotel-flex","question":"q"}))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;
    let r = h
        .put(u(&format!("/api/v1/trips/{tid}/selection")))
        .json(&json!({"run_id":rid,"variant_id":ids[0],"expected_revision":0}))
        .send()
        .await
        .unwrap();
    one_error(r, StatusCode::NOT_FOUND, "not_found", None).await;
    // delete by another owner is a harmless no-op
    assert_eq!(
        h.delete(u(&format!("/api/v1/trips/{tid}")))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );

    // the owner still has everything
    assert_eq!(
        a.get(&format!("/api/v1/trips/{tid}")).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        a.get(&format!("/api/v1/runs/{rid}/variants"))
            .await
            .status(),
        StatusCode::OK
    );
}
