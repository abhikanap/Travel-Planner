# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8110` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `e24d00d794107d4d…`, fixtures digest `5b8eb849e8e4aa83…` · code `9323baaebfa7-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:30:00+00:00 → 2026-12-14T00:31:22+00:00
- Cases: **25** (gold-candidate 25); outcomes: pass 22, xfail 3
- Held-out gold target 25 trips; gold candidates available: 25

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/20 | 0 violations | 0 violation(s) over 20 published variants and 24 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 20/20 | all | 20/20 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 10/10 | all critical correct, 0 unsupported | 10/10 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 2/2 | 100% | 2/2 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 13/13 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/25 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 25/25 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-seasonal-closed | gold-candidate | plan | TP-04, TP-07 | pass | 3329.5 |  |
| gold-bk-theme-park | gold-candidate | plan | TP-03, TP-04, TP-07 | pass | 3386.0 |  |
| gold-bk-veg-dinner-preferred | gold-candidate | plan | TP-02, TP-05 | pass | 3386.7 |  |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3359.5 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | pass | 3411.8 |  |
| gold-bx-cap-fee | gold-candidate | plan | TP-03, TP-05 | pass | 3286.5 |  |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3435.9 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | pass | 3311.9 |  |
| gold-bx-veg-lunch | gold-candidate | plan | TP-02, TP-04 | pass | 3394.4 |  |
| gold-bx-weekend | gold-candidate | plan | TP-03, TP-05, TP-07 | xfail | 3401.2 | day_excerpt (xfail: Planner ignores the admission offer's dated session_local and anchors the visit on the first day the place is open: the Sunday 2027-04-25 11:00 orchid ticket is scheduled Saturday 2027-04-24 10:00-11:15 (the Sunday 10:00 wildlife ticket in balanced is also placed on Saturday). Totals and labels are correct. Observed 2026-12-13.) |
| gold-mn-dst-flex | gold-candidate | plan | TP-03, TP-04, TP-05, TP-06 | pass | 3320.2 |  |
| gold-mn-forecast-advisory | gold-candidate | plan | TP-04, TP-08 | pass | 3378.9 |  |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3322.2 |  |
| gold-mn-theater | gold-candidate | plan | TP-03, TP-04, TP-05, TP-07 | xfail | 3458.7 | feasible, cash_total.value, cash_total.balanced, labels, missing_label.flexible_comfort, missing_label.interest_led, value_offer_ids (xfail: Planner day window ends at a fixed 20:00 (DAY_END in crates/domain/src/schedule.rs), so the 19:00-21:30 timed show can never be scheduled; it reports all four labels infeasible ('cannot be visited within its opening or timed-entry window', warning unschedulable_combinations). The fixture opening is 19:00-21:30 on 2027-04-17 and the hotel is a 12-min walk away. Observed 2026-12-13.) |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3367.2 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3345.0 |  |
| gold-qn-expired-quote | gold-candidate | plan | TP-01, TP-03, TP-05 | pass | 3436.2 |  |
| gold-qn-party-mismatch | gold-candidate | plan | TP-01, TP-02 | pass | 3353.6 |  |
| gold-qn-rooms-reject | gold-candidate | reject | TP-01 | pass | 1.1 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3380.5 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | pass | 3388.7 |  |
| gold-si-flex-dates | gold-candidate | plan | TP-01, TP-04, TP-05 | pass | 3373.6 |  |
| gold-si-horizon-edge | gold-candidate | plan | TP-01, TP-04, TP-08 | pass | 3363.8 |  |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3275.0 |  |
| gold-si-step-free | gold-candidate | plan | TP-02, TP-07 | xfail | 3462.9 | missing_label.value (xfail: Planner reports missing_labels insufficient_evidence ('No eligible admissions offer') although the only admission's place has step_free: false, a known unmet condition (required_condition_unmet), not missing evidence; 000 §4 W03a maps that to infeasible. Feasibility (no plan) is correct. Observed 2026-12-13.) |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-seasonal-closed | blocking_reason | venue_closed | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-bx-weekend | day_excerpt | [["11:00", "12:15", "visit", "pl-bx-orchid-show", 75]] | [] | fail |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-mn-theater | feasible | true | false | fail |
| gold-mn-theater | cash_total.value | 119700 | null | fail |
| gold-mn-theater | cash_total.balanced | 123700 | null | fail |
| gold-mn-theater | labels | ["value", "balanced"] | [] | fail |
| gold-mn-theater | missing_label.flexible_comfort | no_refundable_lodging | infeasible | fail |
| gold-mn-theater | missing_label.interest_led | no_distinct_choice | infeasible | fail |
| gold-mn-theater | value_offer_ids | ["off-mnth-adm-show", "off-mnth-air", "off-mnth-hotel", "off-mnth-meals", "off-mnth-transf… | null | fail |
| gold-si-step-free | missing_label.value | infeasible | insufficient_evidence | fail |
| gold-si-step-free | blocking_reason | required_condition_unmet | ["insufficient_evidence"] | fail (advisory) |
