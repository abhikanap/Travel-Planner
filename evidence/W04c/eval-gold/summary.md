# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8103` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `0ec2c796c567008c…`, fixtures digest `ad29b0ab0ca7d661…` · code `a8bf8ad930f7-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:16:44+00:00 → 2026-12-14T00:17:19+00:00
- Cases: **10** (gold-candidate 10); outcomes: pass 8, xfail 2
- Held-out gold target 25 trips; gold candidates available: 10

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/9 | 0 violations | 0 violation(s) over 9 published variants and 10 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 7/7 | all | 7/7 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 2/2 | all critical correct, 0 unsupported | 2/2 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 0/0 | 100% | 0/0 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 7/7 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/10 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 10/10 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3299.4 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | pass | 3369.7 |  |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3357.9 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | xfail | 3356.2 | feasible (xfail: accessible_leg_unavailable is not modelled yet (000 §4 W03a note): the planner ignores route availability/step-free legs and returns a feasible plan. Observed 2026-12-13.) |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3361.2 |  |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3372.2 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3353.2 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3380.1 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | xfail | 3341.5 | feasible (xfail: Ferry departures and boarding buffers (departure_buffer_missed) are not modelled yet (000 §4 W03a note); the planner returns a feasible plan. Observed 2026-12-13.) |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3632.4 |  |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-bx-step-free | feasible | false | true | fail |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-si-ferry-buffer | feasible | false | true | fail |
