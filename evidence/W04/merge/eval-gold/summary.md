# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8110` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `0ec2c796c567008c…`, fixtures digest `ad29b0ab0ca7d661…` · code `c9c44fa7ad7c-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:23:05+00:00 → 2026-12-14T00:23:39+00:00
- Cases: **10** (gold-candidate 10); outcomes: pass 10
- Held-out gold target 25 trips; gold candidates available: 10

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/7 | 0 violations | 0 violation(s) over 7 published variants and 10 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 9/9 | all | 9/9 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 2/2 | all critical correct, 0 unsupported | 2/2 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 0/0 | 100% | 0/0 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 5/5 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/10 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 10/10 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3174.0 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | pass | 3357.7 |  |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3423.0 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | pass | 3397.1 |  |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3278.9 |  |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3453.8 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3332.2 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3397.1 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | pass | 3364.7 |  |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3384.5 |  |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
