# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8104` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `e24d00d794107d4d…`, fixtures digest `5b8eb849e8e4aa83…` · code `a8bf8ad930f7-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:24:40+00:00 → 2026-12-14T00:26:01+00:00
- Cases: **25** (gold-candidate 25); outcomes: pass 18, xfail 7
- Held-out gold target 25 trips; gold candidates available: 25

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/22 | 0 violations | 0 violation(s) over 22 published variants and 24 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 16/16 | all | 16/16 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 10/10 | all critical correct, 0 unsupported | 10/10 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 2/2 | 100% | 2/2 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 14/14 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/25 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 25/25 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-seasonal-closed | gold-candidate | plan | TP-04, TP-07 | pass | 3107.3 |  |
| gold-bk-theme-park | gold-candidate | plan | TP-03, TP-04, TP-07 | pass | 3442.1 |  |
| gold-bk-veg-dinner-preferred | gold-candidate | plan | TP-02, TP-05 | pass | 3298.4 |  |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3412.2 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | xfail | 3361.4 | feasible, cash_total.value, value_offer_ids (xfail: Planner (W03a) reports insufficient_evidence: it cannot schedule the 11:00-16:00 vegetarian cafe lunch before the 17:00 lantern visit (cafe -> park -> lantern is two hops; multi-stop days are not yet modelled, 000 §4 W03a note). Observed 2026-12-13.) |
| gold-bx-cap-fee | gold-candidate | plan | TP-03, TP-05 | pass | 3315.1 |  |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3408.1 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | xfail | 3346.8 | feasible (xfail: accessible_leg_unavailable is not modelled yet (000 §4 W03a note): the planner ignores route availability/step-free legs and returns a feasible plan. Observed 2026-12-13.) |
| gold-bx-veg-lunch | gold-candidate | plan | TP-02, TP-04 | pass | 3319.6 |  |
| gold-bx-weekend | gold-candidate | plan | TP-03, TP-05, TP-07 | xfail | 3427.7 | day_excerpt (xfail: Planner ignores the admission offer's dated session_local and anchors the visit on the first day the place is open: the Sunday 2027-04-25 11:00 orchid ticket is scheduled Saturday 2027-04-24 10:00-11:15 (the Sunday 10:00 wildlife ticket in balanced is also placed on Saturday). Totals and labels are correct. Observed 2026-12-13.) |
| gold-mn-dst-flex | gold-candidate | plan | TP-03, TP-04, TP-05, TP-06 | pass | 3344.0 |  |
| gold-mn-forecast-advisory | gold-candidate | plan | TP-04, TP-08 | pass | 3358.8 |  |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3322.6 |  |
| gold-mn-theater | gold-candidate | plan | TP-03, TP-04, TP-05, TP-07 | xfail | 3438.3 | feasible, cash_total.value, cash_total.balanced, labels, missing_label.flexible_comfort, missing_label.interest_led, value_offer_ids (xfail: Planner day window ends at a fixed 20:00 (DAY_END in crates/domain/src/schedule.rs), so the 19:00-21:30 timed show can never be scheduled; it reports all four labels infeasible ('cannot be visited within its opening or timed-entry window', warning unschedulable_combinations). The fixture opening is 19:00-21:30 on 2027-04-17 and the hotel is a 12-min walk away. Observed 2026-12-13.) |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3288.5 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3362.7 |  |
| gold-qn-expired-quote | gold-candidate | plan | TP-01, TP-03, TP-05 | pass | 3438.4 |  |
| gold-qn-party-mismatch | gold-candidate | plan | TP-01, TP-02 | pass | 3318.1 |  |
| gold-qn-rooms-reject | gold-candidate | reject | TP-01 | pass | 0.9 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3451.1 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | xfail | 3345.2 | feasible (xfail: Ferry departures and boarding buffers (departure_buffer_missed) are not modelled yet (000 §4 W03a note); the planner returns a feasible plan. Observed 2026-12-13.) |
| gold-si-flex-dates | gold-candidate | plan | TP-01, TP-04, TP-05 | xfail | 3332.8 | cash_total.value, value_offer_ids (xfail: Flexible-date search picks 2027-05-15 (value 13500, greenbelt walk) because ferry departures and the boarding buffer are not modelled (same gap as gold-si-ferry-buffer); the 16:50 boarding deadline for the last 17:00 return is missed, so 05-15 is infeasible and value should be 13600 on 2027-05-16. Observed 2026-12-13.) |
| gold-si-horizon-edge | gold-candidate | plan | TP-01, TP-04, TP-08 | pass | 3456.3 |  |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3358.9 |  |
| gold-si-step-free | gold-candidate | plan | TP-02, TP-07 | xfail | 3329.0 | missing_label.value (xfail: Planner reports missing_labels insufficient_evidence ('No eligible admissions offer') although the only admission's place has step_free: false, a known unmet condition (required_condition_unmet), not missing evidence; 000 §4 W03a maps that to infeasible. Feasibility (no plan) is correct. Observed 2026-12-13.) |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-seasonal-closed | blocking_reason | venue_closed | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-bk-veg-lunch | feasible | true | false | fail |
| gold-bk-veg-lunch | cash_total.value | 15500 | null | fail |
| gold-bk-veg-lunch | value_offer_ids | ["off-bk-adm-lantern", "off-bk-meals", "off-bk-transfer-subway"] | null | fail |
| gold-bx-step-free | feasible | false | true | fail |
| gold-bx-weekend | day_excerpt | [["11:00", "12:15", "visit", "pl-bx-orchid-show", 75]] | [] | fail |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-mn-theater | feasible | true | false | fail |
| gold-mn-theater | cash_total.value | 119700 | null | fail |
| gold-mn-theater | cash_total.balanced | 123700 | null | fail |
| gold-mn-theater | labels | ["value", "balanced"] | [] | fail |
| gold-mn-theater | missing_label.flexible_comfort | no_refundable_lodging | infeasible | fail |
| gold-mn-theater | missing_label.interest_led | no_distinct_choice | infeasible | fail |
| gold-mn-theater | value_offer_ids | ["off-mnth-adm-show", "off-mnth-air", "off-mnth-hotel", "off-mnth-meals", "off-mnth-transf… | null | fail |
| gold-si-ferry-buffer | feasible | false | true | fail |
| gold-si-flex-dates | cash_total.value | 13600 | 13500 | fail |
| gold-si-flex-dates | value_offer_ids | ["off-si-adm-museum", "off-si-meals-b", "off-si-transfer-b"] | ["off-si-adm-greenbelt", "off-si-meals-a", "off-si-transfer-a"] | fail |
| gold-si-step-free | missing_label.value | infeasible | insufficient_evidence | fail |
| gold-si-step-free | blocking_reason | required_condition_unmet | ["insufficient_evidence"] | fail (advisory) |
