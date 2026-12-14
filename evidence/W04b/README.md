# W04b evidence: route availability and step-free legs

Goal: gold case `evals/cases/gold-bx-step-free.yaml` passes (its `xfail:` line is removed).

## Commands and results (2026-12-13)

| Command | Result | Log |
| --- | --- | --- |
| `cargo test --workspace` | green: 167 passed, 1 ignored, 0 failed (includes 6 new in `crates/domain/tests/access.rs`) | `cargo-test.log` |
| `cargo clippy -p tp-domain --all-targets` | no warnings from tp-domain | n/a |
| `python3 tools/manifest.py --check` | `OK: 0 error(s)` | `manifest-check.log` |
| `TP_PROJECT=tp-w04b TP_APP_PORT=8102 TP_DB_PORT=55462 make stack-up` | api, worker, db healthy | `stack-up.log` |
| `uv run python -m tp_eval --base-url http://127.0.0.1:8102 --cases cases --split gold-candidate --out ../evidence/W04b/eval-gold` | exit 0; 8 pass, 2 xfail (`gold-bk-veg-lunch`, `gold-si-ferry-buffer`, not in scope); **gold-bx-step-free PASS**, `blocking_reason` = `accessible_leg_unavailable` found in the warnings | `eval-gold.log`, `eval-gold/` |
| `uv run python -m tp_eval ... --split dev --out ../evidence/W04b/eval-dev` | exit 0; 9/9 pass (includes `dev-family-step-free`, totals 99500/102500/105500/111500) | `eval-dev.log`, `eval-dev/` |
| `TP_PROJECT=tp-w04b make stack-down` | stopped, volume removed | `stack-down.log` |

## What changed

- New `crates/domain/src/access.rs`: `leg_qualifies` (available, and `step_free == Some(true)` when required), `approach` (first stop of a day must have a qualifying approach leg from a lodging/terminal/airport when any is on file), `Blocking` + `parse_blocking`, `approach_tradeoffs` (step-free preferred).
- `schedule.rs`: `Ctx::route` uses `leg_qualifies`; `try_hop` with no previous stop checks `approach`; the anchor returns the approach error; trade-offs from `approach_tradeoffs`.
- `planner.rs`: `PlanOutcome.blocking` and a warning `accessible_leg_unavailable` (`item_id` = route) when nothing is feasible; missing labels stay `infeasible` instead of `insufficient_evidence` when a blocking reason exists.
- Gold output: `reason_code accessible_leg_unavailable`, `ref_ids [rt-hotel-bx-wildlife-accessible, pl-bx-wildlife]`, explanation quotes the `unavailable_reason`.
