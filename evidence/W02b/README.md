# W02b evidence · storage: migrations, seed loader, store crate

All logs are real command output captured on 2026-12-13 against a dedicated container
(`TP_DB_PORT=55411 docker compose -p tp-w02b up -d --wait db`, PostgreSQL 17-alpine).
`DATABASE_URL=postgres://tp:tp-local-only@127.0.0.1:55411/travel_planner`.

| File | Command | What it proves |
| --- | --- | --- |
| `cargo-test.log` | `cargo test -p tp-store` | 4 unit tests (manifest hash/digest rules, If-Match parsing) + 15 integration tests pass against the live database. Each integration test migrates its own fresh schema. |
| `clippy.log` | `cargo clippy -p tp-store --all-targets -- -D warnings` | No lints in tp-store (the only warnings are root `Cargo.toml` "unused workspace dependency" notices, owned by the integrator). |
| `migrate.log` | `tp-admin migrate` twice on an empty `public` schema | Migration applies on an empty DB, the second run is a no-op, sqlx records version 1 with its checksum. |
| `schema.log` | `docker compose -p tp-w02b exec db psql -U tp -d travel_planner -c '\dt'` | All 14 tables of 000 §5 exist (+ `_sqlx_migrations`). |
| `schema-detail.log` | `\d run`, `\d run_event`, `\d place`, `\d selection`, `\d variant`, `\d idempotency_record` | Columns, check constraints, composite FKs (selection → run(id, trip_id), selection → variant(id, run_id)), lease columns and claim indexes. |
| `seed-twice.log` | `tp-admin seed crates/store/tests/fixtures/nyc-mini` twice + `psql` counts | Seeding is idempotent: identical row counts and digest after run 1 and run 2. |
| `seed-w02a-probe.log` | `tp-admin seed fixtures/nyc/v1` twice into a scratch DB | Compatibility probe with W02a's real fixture set (read from the main checkout, not committed here): manifest hashes verify, 16 sources / 25 places / 43 routes / 36 offers / 3 clauses, identical on the second run. |

Integration tests (`crates/store/tests/store.rs`):

| Test | Requirement |
| --- | --- |
| `migrate_on_empty_db_creates_all_tables_and_local_owner` | migrate on empty DB; local owner seeded |
| `migrate_twice_is_a_noop` | migrate twice |
| `seed_twice_yields_identical_counts` | seed twice → same counts; worked-case values round-trip |
| `seed_rejects_tampered_file_and_writes_nothing` | manifest hash check; transactional seed |
| `run_records_manifest_digest_after_seed` | run carries manifest digest + request snapshot |
| `trip_create_get_patch_and_stale_revision` | ETag/If-Match, stale patch → `StaleRevision`, run needs current trip revision |
| `second_owner_gets_not_found_everywhere` | owner isolation on every store function |
| `create_run_queues_with_first_event` | `run_queued` seq 1 in the same txn; same key+hash → same run |
| `concurrent_duplicate_submits_create_one_run` | 10 concurrent same-key submits → 1 run, 1 event, 1 idempotency record |
| `changed_body_with_same_key_conflicts` | changed body (or trip) → `IdempotencyConflict` |
| `concurrent_appends_allocate_gapless_seq` | 20 concurrent `append_event` → gapless 2..21 after seq 1; pagination ≤ limit, clamp to 100 |
| `cancel_is_idempotent_and_terminal_runs_reject_events` | cancel idempotent; terminal run rejects events |
| `variants_pending_until_completed` | `Pending` until completed; ordered by rank; unique rank per run |
| `selection_revisions_and_mismatched_trip` | expected_revision 0 → 1 → 2, stale rejected, other trip's run/variant rejected by store and by composite FKs |
| `delete_trip_cascades_and_retry_is_safe` | cascade delete of runs/events/variants/selection/evidence/idempotency; retry returns `false` |
