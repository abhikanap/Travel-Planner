# Final verification on `main` (integrator, 2026-12-13)

All runs below are against one build of `main` after every packet was merged. The container stack ran on ports 8090/55431 as Compose project `tp-final`, then was removed.

| File | Command | Result |
| --- | --- | --- |
| `workspace-tests.log` | `TP_REQUIRE_DB=1 cargo test --workspace` | 161 passed, 0 failed, 1 ignored (live Codex test, opt-in) |
| `web.log` | `npm test -- --run`, `npx tsc --noEmit` | 32 passed, tsc ok |
| `contracts.log` | `make test-contracts` | 41/41 examples, 18 pytest pass |
| (console) | `make fixtures-check` | 0 errors |
| `stack.log` | `make stack-up TP_PROJECT=tp-final TP_APP_PORT=8090 TP_DB_PORT=55431` | db, api healthy; worker up; image 153 MB |
| `e2e.log` | `make e2e` (Playwright, system Chrome, 1280 + 390 px) | 5 passed, 1 skipped by design (API-restart test is desktop-only), 0 failed |
| `recovery.log` | `make e2e-recovery` | Worker SIGKILLed mid-run; completed on attempt 2, exactly one `run_completed`, gapless events |
| `eval-dev/`, `eval-dev.log` | eval runner, dev split, 20 repeats | 9/9 pass, all mandatory gates pass; p95 3.4 s with the deliberate 400 ms per-stage delay |
| `eval-gold/`, `eval-gold.log` | eval runner, gold-candidate split | 7 pass, 3 xfail (known planner gaps), 0 hard-constraint violations |

The first container run failed `gold-bk-veg-dinner`: the Dockerfile's shared cargo target cache let a binary from an earlier checkout ship, because cargo trusts file mtimes. The Dockerfile now refreshes workspace source mtimes before `cargo build`; the rebuilt image passes every check above.
