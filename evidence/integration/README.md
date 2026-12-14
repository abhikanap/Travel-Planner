# Integration evidence (integrator, main)

| File | What it proves |
| --- | --- |
| `workspace-tests.log` | After merging W02c + W03b: `TP_REQUIRE_DB=1 cargo test --workspace` → 158 passed, 0 failed, 1 ignored (the live Codex test, opt-in) |
| `real-stack-smoke.log` | Real host stack (Postgres container, `tp-api`, fixture `tp-worker`): trip 201, idempotent run 202 (same run for same key), live stages brief→publication, 20 gapless events with tool names, replay hit `model.outcome: ok` (recorded gpt-6-sol answer), totals 99500/102500/105500/111500 with the 10000 hold outside cash; cap 100000 → value only + 3 over_cap; policy 17:59 → 0, 18:00 → 32000 with quoted section, `off-hotel-std` → unknown. Ends with the re-run after the over-cap reason fix (Interest-led now cites USD 1,115). |
| `eval-dev-main/` | W06a runner on main against the review stack (stage delay 700 ms): dev 9/9, all mandatory gates pass, exit 0. Latency gate is advisory and fails only because of the deliberate stage delay (agent measured p95 603 ms without it). |
| `eval-gold-candidate-main/` | Gold-candidate split after the vegetarian-dinner fix: 7 pass, 3 xfail (planner gaps with reasons), 0 hard-constraint violations (was 1). |
