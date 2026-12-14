# W04 · NYC breadth — final verification on `main` (W04a + W04b + W04c + W04d)

Date: 2026-12-13. Stack: `TP_PROJECT=tp-w04main TP_APP_PORT=8110 TP_DB_PORT=55470 make stack-up` (own image tag).

| Check | Result |
| --- | --- |
| `cargo test --workspace` | 180 passed, 0 failed, 1 ignored (opt-in live Codex) — [log](workspace-tests.log) |
| `python3 tools/manifest.py --check` | 0 errors — [log](fixtures-check.log) |
| Gold-candidate split (25 trips, 5 per borough) | **22 pass, 3 xfail, 0 fail**; 0 hard-constraint violations over 20 published variants; all gates pass — [log](eval-gold.log), [summary](eval-gold/summary.md) |
| Dev split | 9/9 pass; all gates pass — [log](eval-dev.log), [summary](eval-dev/summary.md) |
| Eval self-tests | pytest 48 passed; offline checks 158/158 |
| Browser journey (`make e2e`, 1280 + 390 px) | 5 passed, 1 skipped by design, 0 failed — [log](e2e.log) |

`gold-si-flex-dates` (added by W04d as xfail because ferries were not modelled) passed once W04a was on `main`
(XPASS), so its xfail line was removed.

## Gold set: 25 candidates, not frozen

Every expectation was derived from the fixture data by hand; the arithmetic sits in each case's `explanation`.
Coverage table and per-case notes: [evidence/W04d/README.md](../../W04d/README.md). Freezing needs a human
reviewer's sign-off.

## Remaining planner gaps (xfail, next packet)

| Case | Gap |
| --- | --- |
| gold-mn-theater | The day window ends at a fixed 20:00 (`DAY_END`), so a 19:00–21:30 show can never be scheduled |
| gold-bx-weekend | Dated tickets (`session_local`) are ignored: the Sunday 11:00 orchid ticket is placed on Saturday |
| gold-si-step-free | A place that is known not step-free is reported as `insufficient_evidence` instead of `infeasible` (`required_condition_unmet`) |

Also observed by W04d but not asserted: some extra stops appear without a travel leg or route record.
Not coverable yet: points (not in the brief or fixtures); forecast/notice output (runner has no assertion surface).
