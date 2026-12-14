# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8102` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `0ec2c796c567008c…`, fixtures digest `ad29b0ab0ca7d661…` · code `a8bf8ad930f7-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:15:18+00:00 → 2026-12-14T00:15:56+00:00
- Cases: **10** (gold-candidate 10); outcomes: pass 8, xfail 2
- Held-out gold target 25 trips; gold candidates available: 10

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/7 | 0 violations | 0 violation(s) over 7 published variants and 10 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 7/7 | all | 7/7 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 2/2 | all critical correct, 0 unsupported | 2/2 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 0/0 | 100% | 0/0 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 5/5 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/10 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 10/10 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3393.6 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | xfail | 3599.2 | feasible, cash_total.value, value_offer_ids (xfail: Planner (W03a) reports insufficient_evidence: it cannot schedule the 11:00-16:00 vegetarian cafe lunch before the 17:00 lantern visit (cafe -> park -> lantern is two hops; multi-stop days are not yet modelled, 000 §4 W03a note). Observed 2026-12-13.) |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3719.2 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | pass | 3411.7 |  |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3426.7 |  |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3397.4 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3370.1 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3376.0 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | xfail | 3407.8 | feasible (xfail: Ferry departures and boarding buffers (departure_buffer_missed) are not modelled yet (000 §4 W03a note); the planner returns a feasible plan. Observed 2026-12-13.) |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3396.8 |  |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-bk-veg-lunch | feasible | true | false | fail |
| gold-bk-veg-lunch | cash_total.value | 15500 | null | fail |
| gold-bk-veg-lunch | value_offer_ids | ["off-bk-adm-lantern", "off-bk-meals", "off-bk-transfer-subway"] | null | fail |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-si-ferry-buffer | feasible | false | true | fail |
