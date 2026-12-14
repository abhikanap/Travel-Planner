# W04e · remaining planner gaps — final verification on `main` (W04e1 + W04e2 + W04e3)

Date: 2026-12-13. Stack: `TP_PROJECT=tp-w04main TP_APP_PORT=8110 TP_DB_PORT=55470 make stack-up` (own image tag).

| Check | Result |
| --- | --- |
| `cargo test --workspace` | 198 passed, 0 failed, 1 ignored (opt-in live Codex) — [log](workspace-tests.log) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `python3 tools/manifest.py --check` | 0 errors — [log](fixtures-check.log) |
| Gold-candidate split (25 trips) | **25/25 pass, 0 xfail**; 0 hard-constraint violations over 22 published variants; all gates pass — [log](eval-gold.log), [summary](eval-gold/summary.md) |
| Dev split | 9/9 pass; all gates pass — [log](eval-dev.log), [summary](eval-dev/summary.md) |
| Eval self-tests | pytest 48 passed; offline checks 158/158 |
| Browser journey (`make e2e`, 1280 + 390 px) | 5 passed, 1 skipped by design, 0 failed — [log](e2e.log) |

## Gaps closed

| Gold case | Before | After | Packet |
| --- | --- | --- | --- |
| gold-mn-theater | xfail: fixed 20:00 day end, all labels infeasible | Show 19:00–21:30, walk back 21:45–21:57; value 119700, balanced 123700, two labels missing for stated reasons | W04e1 |
| gold-bx-weekend | xfail: Sunday ticket placed on Saturday | Value 105500 with the orchid visit Sunday 11:00–12:15; balanced 110000 with wildlife Sunday 10:00–13:00 | W04e2 |
| gold-si-step-free | xfail: `insufficient_evidence` | `infeasible` with `required_condition_unmet` naming the place | W04e3 |

## Integrator changes during the merge

- `schedule.rs`: when the anchor cannot be placed, the W04e2 session reason is reported first, then the W04e1 evening-limit
  reason, then the generic window message.
- The W04e1 evening tests moved the show by editing the place's timed entry only; with W04e2 a ticket's dated session
  wins, so the test helpers now move (or remove) the ticket's `session_local` together with the show.
- `tests/sessions.rs`: the new `ScheduleInput.lodging` field (`None`).

## Known limits (carried forward)

- No evening extension on the trip's last day; with no lodging or no ≤3-leg route back, the day still ends at 20:00; the
  walk back to lodging after a return ferry is not drawn.
- Session failures are plain-text reasons (no structured code; no case needs one yet).
- A known-false lunch place not tied to an offer is infeasible through the schedule failure, without a structured block.
- The 25 gold trips are candidates: freezing them needs a human reviewer's sign-off.
