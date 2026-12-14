# W02c evidence · job leases + planning worker

All output below is real command output from 2026-12-13 against a Compose PostgreSQL started with
`TP_DB_PORT=55421 docker compose -p tp-w02c up -d --wait db` (removed afterwards with `down -v`).
`DATABASE_URL=postgres://tp:tp-local-only@127.0.0.1:55421/travel_planner`.

| File | What it proves |
| --- | --- |
| `store-jobs-tests.log` | `TP_REQUIRE_DB=1 cargo test -p tp-store --test jobs`: 13/13 pass. Two concurrent claimers never share a run; a stale token cannot append, commit, heartbeat or fail after lease expiry + reclaim; a canceled run rejects commit and has zero variants; the sweeper requeues an expired lease twice and fails it after 3 attempts (`attempts_exhausted`) and fails runs past the deadline; commit is atomic (a failing commit writes no variants and no terminal event; a good one writes variants, evidence, result and `run_completed` together); heartbeat extends the lease; fenced events are gapless. |
| `worker-tests.log` | `TP_REQUIRE_DB=1 cargo test -p tp-worker`: 2 unit + 10 integration pass. Worked case → 4 variants 99500/102500/105500/111500, `model.outcome: ok` (fixture replay hit), gapless events ending in `run_completed`, seven stages and four research tool rows; cap 100000 → 1 variant + 3 `over_cap`; cap 50000 → completed with 0 variants and 4 reasons; empty replay dir → `unavailable`, `fallback: true`, still 4 variants; out-of-horizon brief → `run_failed` `outside_horizon` with no retry; **crash recovery** (worker A aborted mid-run, lease expires, worker B reclaims at attempt 2 and completes: one terminal event, one set of 4 variants); cancel mid-run → worker stops, 0 variants; forced shutdown releases the lease and another worker completes it. |
| `input-hash-stability.log` | Planning twice with the same (and with a different) run seed gives the same `propose_candidates` input hash `8b946c89…` over 8 real domain candidates. |
| `local-codex-run.log` | Live `MODEL_PROVIDER=local-codex TP_RECORD_REPLAY=1 tp-worker --once`: Codex refused the configured model for the ChatGPT sign-in, fell back to `gpt-6-sol`, the proposal passed `validate_against_candidates`, the run published 4 variants with `model: {outcome: ok, profile: local-codex, model_id: gpt-6-sol}`, and the replay `fixtures/model-replay/nyc-v1/propose_candidates-8b946c8987de1e70.json` was recorded from the real pipeline input. |
| `manual-run.log` (+ `manual-run.sh`) | Fresh DB, `tp-admin seed`, `tp-worker enqueue`, `tp-worker --once` in fixture mode, then a psql dump of events, run row, result, variants and evidence. The cap-120000 run hits the re-recorded replay (`outcome: ok`); the cap-100000 run has no recorded replay (different input), so it shows the deterministic fallback (`unavailable`, `fallback: true`) with value 99500 + 3 `over_cap`. |
| `clippy.log` | `cargo clippy -p tp-store -p tp-worker --all-targets -- -D warnings`: clean. |
| `workspace-tests.log` | `TP_REQUIRE_DB=1 cargo test --workspace`: every suite passes (24 result lines, 0 failures), including W02b store tests and W03c adapter tests. |
| `worked-brief.json` | The brief used by the manual and Codex runs. |
