# W03b evidence: HTTP API + SSE (`crates/api`, binary `tp-api`)

| File | What it shows |
| --- | --- |
| `cargo-test.log` | `TP_REQUIRE_DB=1 cargo test -p tp-api` against `TP_DB_PORT=55422 docker compose -p tp-w03b up -d --wait db`: 3 unit tests + 15 HTTP integration tests passed, 0 failed. Every JSON response body in the integration tests is validated against `contracts/schemas` (embedded, `jsonschema` 0.66, draft 2020-12 with formats). |
| `clippy.log` | `cargo clippy -p tp-api --all-targets -- -D warnings`: clean (the only warning is the workspace's unused `tokio-stream` entry in the root `Cargo.toml`). |
| `curl-session.sh` | The script that produced the transcript. |
| `curl-session.log` | Real transcript against `tp-api` on 127.0.0.1:18080 with a migrated and seeded DB (`tp-admin migrate`, `tp-admin seed fixtures/nyc/v1`): healthz/readyz; create trip (201, `ETag: "1"`, Location); create run twice with the same Idempotency-Key (same run id, 202 + Location); changed body (409 `idempotency_conflict`); events page; `curl -N` SSE replaying the queued event (`id: 1`, `event: run_event`); variants while queued (409 `pending`, retryable); policy answers at 18:00 (32000), 17:59 (0), `off-hotel-std` (unknown); July 1 brief (422 `outside_horizon@dates.end`); PATCH without If-Match (428) and stale (412); cancel, then SSE replay through `run_canceled` and close; export 501. |

Integration tests (`crates/api/tests/api.rs`), each on a fresh migrated schema with the router on an ephemeral loopback port:

- `create_get_trip_with_etag_and_location`: 201 + ETag + Location, GET equal, normalization, 404 envelope for unknown/malformed IDs and unknown API paths
- `invalid_briefs_are_422_with_contract_codes`: July 1 → `outside_horizon@dates.end`; June 30 accepted; both date shapes → `conflicting_dates@dates`; missing origin → `missing_origin@origin`; local-only accepted; several errors → `errors` list in check order; `2027-02-30` → `invalid_range@dates.end`; extra field → `invalid_request`; malformed JSON → 400
- `patch_requires_if_match_and_rejects_stale`: 428 / 412 / 200 with `ETag: "2"` / old ETag 412 / merged brief revalidated (422) / empty patch 422
- `delete_trip_twice_then_gone`: 204, 204, then trip and run 404
- `export_is_501_and_health_endpoints`
- `run_admission_is_idempotent`: missing/short key 422, same key+body same run, changed body 409 `idempotency_conflict`, new key stale revision 409 `stale_revision`, schema 422, unknown trip 404, Retry-After on GET
- `ten_concurrent_same_key_posts_create_one_run`: 10 parallel POSTs → all 202, one run id, one run row
- `events_page_with_cursor_and_limit`: limit/after paging, next_after, empty tail, limit=101 and after=-1 → 422, cancel idempotent, `terminal:true`
- `sse_replays_then_tails_live_events_and_closes_on_terminal`: events appended via `tp_store::append_event` while connected arrive in order with `id` = seq; terminal event then close; Last-Event-ID=2 (wins over after=0) → 3,4,5; `?after=3` → 4,5; Last-Event-ID=terminal → closes immediately
- `sse_heartbeat_404_and_stream_cap`: `: hb` heartbeat comment, stream cap 503 + Retry-After, permit released on disconnect, unknown run 404
- `variants_pending_then_completed_result`: 409 pending (retryable) while queued; completed result written in SQL → 200 schema-valid, ranks 1-4, 99500/102500/105500/111500; canceled run → 409 pending not retryable
- `selection_put_get_stale_and_invalid`: 404 before; queued run 422; first write rev 1; stale 409; rev 2; GET with variant snapshot and `expired_offer_ids`; unknown variant 422; run of another trip 422; over-cap (cap 100000) 422 and value variant accepted
- `selection_of_expired_quote_is_409_offer_expired` (clock moved past quote expiry)
- `policy_answers_from_fixture_clauses` (DB seeded with `tp_store::seed_fixtures`): 17:59 → 0, 18:00 → 32000, `off-hotel-std` → unknown, no time → needs_input, schema 422, unknown run 404
- `other_owner_sees_404_everywhere`: second owner via `tp_store::ensure_owner` and `AppState::for_owner` (internal only) gets 404 on every read/write; their DELETE is a no-op 204

Containers were removed with `docker compose -p tp-w03b down -v`.
