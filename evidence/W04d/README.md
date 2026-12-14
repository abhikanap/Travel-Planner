# W04d · NYC breadth for the gold set (data and cases only)

Date: 2026-12-13 (fixture clock `2026-12-13T15:00:00-05:00`). Branch `wp/W04d`.

The set now has **25 gold-candidate trips, five per borough. They await human review.** None is frozen as `gold`. A reviewer still has to trace every expected fact to a seed record and sign off. W04d added 15 of the 25 trips. I worked out every expectation by hand from the fixture records and wrote the arithmetic into each case's `explanation` (in the case YAML and the scenario JSON). Two independent engines confirmed the label totals: `tools/manifest.py` (`compute_labels`) and `evals/tp_eval/oracle.py`. Neither engine reads planner output.

The worked NYC family weekend is unchanged: 99500 / 102500 / 105500 / 111500, and only Value remains at a 100000 cap. Every new offer uses its own dates or its own party, so none of them joins the worked search. `replay_fixtures.rs` passes.

## Commands and results

| Command | Result | Log |
| --- | --- | --- |
| `make fixtures` then `python3 tools/manifest.py --check` | OK, 0 errors; worked labels 99500/102500/105500/111500 | `manifest-check.log` |
| `cargo test --workspace` | 161 passed, 0 failed, 1 ignored (DB tests skip without `DATABASE_URL`); `checked_in_replays_hit_worked_case` ok | `cargo-test.log` |
| `cd evals && uv run pytest -q` | 48 passed | `pytest.log` |
| `cd evals && uv run python -m tp_eval --offline --out ../evidence/W04d/offline` | 158/158 self-checks; 34 cases (dev 9, gold-candidate 25) | `offline.log`, `offline/offline.json` |
| `TP_PROJECT=tp-w04d TP_APP_PORT=8104 TP_DB_PORT=55464 make stack-up` | image built from this worktree; api, worker and db healthy | `stack-up.log` |
| `uv run python -m tp_eval --base-url http://127.0.0.1:8104 --cases cases --split gold-candidate --out ../evidence/W04d/eval-gold` | **18 pass, 7 xfail, 0 fail**, exit 0; hard-constraint validity 0 violations over 22 variants and 24 event streams; policy 10/10 critical; citations 2/2; comparable cheapest 14/14; feasible classification 16/16 (non-xfail) | `eval-gold.log`, `eval-gold/report.json`, `eval-gold/summary.md` |
| `… --split dev --out ../evidence/W04d/eval-dev` | **9/9 pass**, every mandatory gate passes, exit 0 | `eval-dev.log`, `eval-dev/` |
| `TP_PROJECT=tp-w04d make stack-down` | stack and volume removed | `stack-down.log` |

## The 15 new cases

| Case | Borough | Req. | Expected (hand arithmetic in the case) | Live result |
| --- | --- | --- | --- | --- |
| gold-mn-theater | Manhattan | TP-03/04/05/07 | Value 119700, balanced 123700; flexible no_refundable_lodging, interest_led no_distinct_choice; show 19:00–21:30 | **xfail**: fixed 20:00 day end |
| gold-mn-dst-flex | Manhattan | TP-03/04/05/06 | 138000 / 141000 / 146000 (+10000 hold) / 150000 exactly at cap; trip crosses DST; cutoff 15:59 → 0, 16:00 → 29000, no time → needs_input, std → unknown | pass (critical policy) |
| gold-mn-forecast-advisory | Manhattan | TP-04/08 | 17700; inside the daily forecast and an active winter advisory | pass |
| gold-bk-veg-dinner-preferred | Brooklyn | TP-02/05 | A preferred (soft) vegetarian dinner without evidence stays feasible at 15500 and appears as a trade-off | pass |
| gold-bk-theme-park | Brooklyn | TP-03/04/07 | Theme park day 23400 | pass |
| gold-bk-seasonal-closed | Brooklyn | TP-04/07 | Infeasible: the park is closed in March (seasonal) | pass |
| gold-qn-expired-quote | Queens | TP-01/03/05 | 117500; the 36000 promo quote expired and is excluded (an engine that keeps it would report 111500) | pass |
| gold-qn-party-mismatch | Queens | TP-01/02 | No quote covers 2 adults + 2 children, so all four labels are infeasible | pass |
| gold-qn-rooms-reject | Queens | TP-01 | 3 rooms > 2 adults → 422 `inconsistent_party@party.rooms` | pass |
| gold-bx-cap-fee | Bronx | TP-03/05 | 22800 including the 600 mandatory fee is over a 22799 cap → value over_cap | pass |
| gold-bx-veg-lunch | Bronx | TP-02/04 | A required vegetarian lunch with evidence: 22800 | pass |
| gold-bx-weekend | Bronx | TP-03/05/07 | Occasion 105500 (value), wildlife + fee 110000 (balanced); orchid ticket dated Sunday 11:00 | **xfail**: session date ignored |
| gold-si-flex-dates | Staten Island | TP-01/04/05 | Flexible window: 05-15 misses the ferry buffer, so value is 13600 on 05-16 | **xfail**: ferry |
| gold-si-step-free | Staten Island | TP-02/07 | A known step-free "no" → infeasible (not insufficient_evidence) | **xfail**: wrong reason code |
| gold-si-horizon-edge | Staten Island | TP-01/04/08 | Ends 2027-06-30, the last eligible day: accepted, 98600; seasonal weather; ferry feed has no successful check | pass |

## Coverage table (feature → case IDs)

| Feature (docs/delivery.md W04 + capability table) | Cases |
| --- | --- |
| All five boroughs (5 gold candidates each) | mn: last-entry, theater, dst-flex, forecast-advisory, (dev-family-weekend); bk: veg-lunch, veg-dinner, veg-dinner-preferred, theme-park, seasonal-closed; qn: bags, bags-cap, saver-conflict, expired-quote, party-mismatch, rooms-reject; bx: family, step-free, cap-fee, veg-lunch, weekend; si: museum, ferry-buffer, flex-dates, step-free, horizon-edge |
| Theaters / timed entry | gold-mn-theater, gold-mn-dst-flex, gold-bx-family, gold-bx-weekend |
| Theme parks | gold-bk-theme-park, gold-bk-seasonal-closed |
| Occasion events | gold-bk-veg-lunch, gold-bk-veg-dinner-preferred, gold-bx-weekend |
| Booking window / horizon edges (D01) | gold-si-horizon-edge (last eligible day accepted), dev-horizon-reject, gold-si-flex-dates (flexible window) |
| Booking rules: expired quote, occupancy, exact party/date membership | gold-qn-expired-quote, gold-qn-bags (occupancy), gold-qn-party-mismatch |
| Seasonal closure | gold-bk-seasonal-closed |
| Notices / alerts (notices.json) | gold-mn-forecast-advisory (active advisory), gold-si-horizon-edge (feed never succeeded) |
| Forecast horizon (forecast.json) | gold-mn-forecast-advisory (Forecast), gold-si-horizon-edge and gold-si-museum (Seasonal) |
| Budget cap boundaries | gold-bx-cap-fee (one cent over, because of the fee), gold-mn-dst-flex (interest_led exactly at cap), gold-qn-bags-cap, dev-family-exactly-at-cap |
| Holds outside cash | gold-mn-dst-flex |
| Points | **not coverable**: TP-10 is not in the 1A brief schema, and the fixtures carry no points data |
| Cancellation cutoff per label / policy states | gold-mn-dst-flex (supported 0 / 29000, needs_input, unknown), gold-qn-saver-conflict (conflict) |
| Party / child-age eligibility | gold-qn-party-mismatch |
| Rooms vs party consistency | gold-qn-rooms-reject |
| Hard vs soft constraints | gold-bk-veg-dinner (required) vs gold-bk-veg-dinner-preferred (preferred); gold-bx-veg-lunch; gold-si-step-free; gold-bx-step-free |
| Uncertainty (unknown vs known "no") | gold-bk-veg-dinner (dietary null), gold-si-step-free (false), dev-family-step-free (null) |
| No-feasible-plan explanations | gold-mn-last-entry, gold-bk-veg-dinner, gold-bk-seasonal-closed, gold-qn-bags-cap, gold-qn-party-mismatch, gold-bx-cap-fee, gold-bx-step-free, gold-si-ferry-buffer, gold-si-step-free |
| Missing-label reasons | gold-mn-theater, gold-bx-weekend, gold-qn-expired-quote (no_distinct_choice, no_refundable_lodging); gold-qn-party-mismatch (infeasible); gold-bx-cap-fee (over_cap) |
| Mandatory fees | gold-bx-family, gold-bx-cap-fee, gold-bx-weekend, gold-qn-bags |
| Multi-day trips | gold-mn-dst-flex (3 days), gold-qn-expired-quote (3 days), gold-mn-theater, gold-bx-weekend, gold-si-horizon-edge (2 days) |
| DST-safe local/UTC rows | gold-mn-dst-flex (hard-constraint check over every row) |

The runner cannot assert TP-08 yet: the variants result has no field for notices or forecasts. I recorded the expected facts in the scenario JSON (`weather_label`, `forecast_id`, `active_notices`, `feed_status`) for the W05/W06 work that will expose them.

## New xfails (next planner gaps)

1. **gold-mn-theater**: the planner's day window ends at a fixed 20:00 (`DAY_END`), so no evening show (19:00–21:30) can ever be scheduled. It reports all four labels infeasible.
2. **gold-bx-weekend**: the planner ignores the offer's dated `session_local`. It places the Sunday 11:00 orchid ticket (and the Sunday wildlife ticket) on Saturday.
3. **gold-si-flex-dates**: ferry departures and the boarding buffer are not modelled. The planner picks 05-15 at 13500 instead of 05-16 at 13600. This is the same gap as gold-si-ferry-buffer, which W04a is fixing.
4. **gold-si-step-free**: when the place is known not step-free (`step_free: false`), the planner reports `insufficient_evidence` instead of `infeasible`.

Unasserted observation from probing the API: extra stops appear without a travel leg or a route record. One example is `pl-bk-park` on day 2 of the Bronx and Manhattan trips. W04c's multi-stop work may cover this.

## Supporting edits outside fixtures and cases

- `tools/manifest.py`: an offer flagged `attributes.expired_fixture: true` may expire before the clock, but it must have been checked before it expired. `compute_labels` drops expired quotes (spec reason `quote_expired`).
- `evals/tp_eval/oracle.py`: a known step-free `false` now gives the exclusion `required_condition_unmet`, so the oracle reports `infeasible`. An unknown `null` still gives `insufficient_evidence`, as 000 §4 W03a specifies.
- `evals/tp_eval/case.schema.json`: adds an optional `explanation` string.
- `evals/cases/suite.yaml`: lists all 25 required gold candidates and states that the set awaits reviewer sign-off.
