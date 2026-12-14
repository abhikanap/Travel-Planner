# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:18086` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `0ec2c796c567008c…`, fixtures digest `ad29b0ab0ca7d661…` · code `c48a986c9f4a-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-13T22:04:59+00:00 → 2026-12-13T22:05:05+00:00
- Cases: **10** (gold-candidate 10); outcomes: pass 6, xfail 4
- Held-out gold target 25 trips; gold candidates available: 10

**Exit code 1** — mandatory gates failed: hard_constraint_validity

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | FAIL | 1/9 | 0 violations | 1 violation(s) over 9 published variants and 10 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 5/5 | all | 5/5 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 2/2 | all critical correct, 0 unsupported | 2/2 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 0/0 | 100% | 0/0 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 7/7 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/10 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 10/10 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | xfail | 560.3 | feasible 1 hard violation(s) (xfail: Planner (W03a) publishes a plan with no dinner row while vegetarian_dinner is required (hearth excluded for missing evidence, but the requirement itself is dropped). Hard-constraint check flags it. Observed 2026-12-13.) |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | xfail | 660.3 | feasible, cash_total.value, value_offer_ids (xfail: Planner (W03a) reports insufficient_evidence: it cannot schedule the 11:00-16:00 vegetarian cafe lunch before the 17:00 lantern visit (cafe -> park -> lantern is two hops; multi-stop days are not yet modelled, 000 §4 W03a note). Observed 2026-12-13.) |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 563.6 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | xfail | 556.0 | feasible (xfail: accessible_leg_unavailable is not modelled yet (000 §4 W03a note): the planner ignores route availability/step-free legs and returns a feasible plan. Observed 2026-12-13.) |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 555.6 |  |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 674.5 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 460.2 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 692.5 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | xfail | 447.9 | feasible (xfail: Ferry departures and boarding buffers (departure_buffer_missed) are not modelled yet (000 §4 W03a note); the planner returns a feasible plan. Observed 2026-12-13.) |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 558.0 |  |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | feasible | false | true | fail |
| gold-bk-veg-dinner | hard:required_condition_violated | no violation | variants[0].days: vegetarian_dinner required but no dinner row is scheduled | fail |
| gold-bk-veg-lunch | feasible | true | false | fail |
| gold-bk-veg-lunch | cash_total.value | 15500 | null | fail |
| gold-bk-veg-lunch | value_offer_ids | ["off-bk-adm-lantern", "off-bk-meals", "off-bk-transfer-subway"] | null | fail |
| gold-bx-step-free | feasible | false | true | fail |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-si-ferry-buffer | feasible | false | true | fail |
