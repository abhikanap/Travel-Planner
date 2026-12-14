# W04 · planner gaps merged (W04a + W04b + W04c) — integrator verification

Date: 2026-12-13. Build: `main` after merging wp/W04b, wp/W04a, wp/W04c and the integrator commit
"Domain: one shared Blocking type". Stack: `TP_PROJECT=tp-w04main TP_APP_PORT=8110 TP_DB_PORT=55470 make stack-up`
(image `travel-planner:tp-w04main`, so no other agent's build could be picked up).

| Check | Command | Result |
| --- | --- | --- |
| Rust workspace | `cargo test --workspace` | 180 passed, 0 failed, 1 ignored (opt-in live Codex) — [log](workspace-tests.log) |
| Clippy (tp-domain, all targets) | `cargo clippy -p tp-domain --all-targets` | clean |
| Fixtures | `python3 tools/manifest.py --check` | 0 errors — [log](fixtures-check.log) |
| Gold-candidate split | `uv run python -m tp_eval --base-url http://127.0.0.1:8110 --split gold-candidate` | **10/10 pass, 0 xfail**; all gates pass — [log](eval-gold.log), [summary](eval-gold/summary.md) |
| Dev split | `… --split dev` | 9/9 pass; all gates pass — [log](eval-dev.log), [summary](eval-dev/summary.md) |
| Browser journey | `make e2e` (1280 + 390 px) | 5 passed, 1 skipped by design, 0 failed; no page or console errors — [log](e2e.log) |

## Gaps closed

| Gold case | Before | After | Packet |
| --- | --- | --- | --- |
| gold-si-ferry-buffer | xfail: feasible plan returned | infeasible, `departure_buffer_missed` [rt-si-ferry-return, rt-si-greenbelt-terminal-bus, pl-si-greenbelt] | W04a |
| gold-bx-step-free | xfail: feasible plan returned | infeasible, `accessible_leg_unavailable` [rt-hotel-bx-wildlife-accessible, pl-bx-wildlife] | W04b |
| gold-bk-veg-lunch | xfail: insufficient_evidence | feasible, value 15500 (off-bk-meals, off-bk-transfer-subway, off-bk-adm-lantern) | W04c |

## Integrator changes during the merge

- `schedule.rs` conflicts: `try_hop` keeps W04c path legs **and** W04b's first-stop approach check. The anchor block keeps
  W04a crossing rows; W04c's lunch-first rebuild is offered only when the anchor is not behind a scheduled crossing
  (lunch-first truncates and re-plans the day and does not model crossings).
- One shared `crate::blocking::Blocking` (`"<message> [<code>: refs]"`) replaces the two separate structs/encodings
  W04a and W04b introduced. The planner decodes once, warns once per cause, and fills `PlanOutcome.blocking` only when no
  combination is feasible.
- `compose.yaml` image tag is `travel-planner:${TP_IMAGE_TAG:-local}`; `make` sets it to the Compose project, so parallel
  agent stacks no longer share one image.
- Removed the unused `tokio-stream` workspace dependency.

## Known limits (carried forward)

- The eval runner checks the blocking reason code, not the ref IDs; the domain tests assert ref IDs exactly.
- The hotel → ferry-terminal leg is not modelled (the day starts at the Manhattan terminal), and Staten Island activities
  are not shortened to make the last ferry — the trip is reported infeasible instead.
- The step-free approach leg to the first stop is checked but not drawn as a schedule row.
