# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8090` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `0ec2c796c567008c…`, fixtures digest `ad29b0ab0ca7d661…` · code `d4c19e724035-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-13T22:41:31+00:00 → 2026-12-13T22:42:05+00:00
- Cases: **10** (gold-candidate 10); outcomes: pass 7, xfail 3
- Held-out gold target 25 trips; gold candidates available: 10

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/8 | 0 violations | 0 violation(s) over 8 published variants and 10 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 6/6 | all | 6/6 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 2/2 | all critical correct, 0 unsupported | 2/2 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 0/0 | 100% | 0/0 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 6/6 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/10 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 10/10 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3360.8 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | xfail | 3422.4 | feasible, cash_total.value, value_offer_ids (xfail: Planner (W03a) reports insufficient_evidence: it cannot schedule the 11:00-16:00 vegetarian cafe lunch before the 17:00 lantern visit (cafe -> park -> lantern is two hops; multi-stop days are not yet modelled, 000 §4 W03a note). Observed 2026-12-13.) |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3359.0 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | xfail | 3328.0 | feasible (xfail: accessible_leg_unavailable is not modelled yet (000 §4 W03a note): the planner ignores route availability/step-free legs and returns a feasible plan. Observed 2026-12-13.) |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3460.8 |  |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3357.3 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3467.3 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3388.2 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | xfail | 3316.7 | feasible (xfail: Ferry departures and boarding buffers (departure_buffer_missed) are not modelled yet (000 §4 W03a note); the planner returns a feasible plan. Observed 2026-12-13.) |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3445.0 |  |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-bk-veg-lunch | feasible | true | false | fail |
| gold-bk-veg-lunch | cash_total.value | 15500 | null | fail |
| gold-bk-veg-lunch | value_offer_ids | ["off-bk-adm-lantern", "off-bk-meals", "off-bk-transfer-subway"] | null | fail |
| gold-bx-step-free | feasible | false | true | fail |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-si-ferry-buffer | feasible | false | true | fail |
