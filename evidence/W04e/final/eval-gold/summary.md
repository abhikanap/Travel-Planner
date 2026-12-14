# Travel Planner evaluation · fixture · split `gold-candidate`

- Base URL: `http://127.0.0.1:8110` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `e24d00d794107d4d…`, fixtures digest `5b8eb849e8e4aa83…` · code `7aab1713f96e-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:57:24+00:00 → 2026-12-14T00:58:46+00:00
- Cases: **25** (gold-candidate 25); outcomes: pass 25
- Held-out gold target 25 trips; gold candidates available: 25

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/22 | 0 violations | 0 violation(s) over 22 published variants and 24 event streams (incl. response-schema checks) |
| feasible_classification_gold_candidate | advisory | PASS | 23/23 | all | 23/23 gold-candidate cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 10/10 | all critical correct, 0 unsupported | 10/10 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 2/2 | 100% | 2/2 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 14/14 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/25 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 25/25 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| gold-bk-seasonal-closed | gold-candidate | plan | TP-04, TP-07 | pass | 3039.0 |  |
| gold-bk-theme-park | gold-candidate | plan | TP-03, TP-04, TP-07 | pass | 3351.2 |  |
| gold-bk-veg-dinner-preferred | gold-candidate | plan | TP-02, TP-05 | pass | 3364.0 |  |
| gold-bk-veg-dinner | gold-candidate | plan | TP-02 | pass | 3395.7 |  |
| gold-bk-veg-lunch | gold-candidate | plan | TP-02, TP-04, TP-07 | pass | 3371.7 |  |
| gold-bx-cap-fee | gold-candidate | plan | TP-03, TP-05 | pass | 3371.6 |  |
| gold-bx-family | gold-candidate | plan | TP-03, TP-04 | pass | 3395.3 |  |
| gold-bx-step-free | gold-candidate | plan | TP-02, TP-04 | pass | 3329.7 |  |
| gold-bx-veg-lunch | gold-candidate | plan | TP-02, TP-04 | pass | 3436.5 |  |
| gold-bx-weekend | gold-candidate | plan | TP-03, TP-05, TP-07 | pass | 3387.8 |  |
| gold-mn-dst-flex | gold-candidate | plan | TP-03, TP-04, TP-05, TP-06 | pass | 3302.9 |  |
| gold-mn-forecast-advisory | gold-candidate | plan | TP-04, TP-08 | pass | 3346.0 |  |
| gold-mn-last-entry | gold-candidate | plan | TP-04, TP-05 | pass | 3341.9 |  |
| gold-mn-theater | gold-candidate | plan | TP-03, TP-04, TP-05, TP-07 | pass | 3360.2 |  |
| gold-qn-bags-cap | gold-candidate | plan | TP-03, TP-05 | pass | 3355.0 |  |
| gold-qn-bags | gold-candidate | plan | TP-03, TP-05 | pass | 3467.4 |  |
| gold-qn-expired-quote | gold-candidate | plan | TP-01, TP-03, TP-05 | pass | 3349.6 |  |
| gold-qn-party-mismatch | gold-candidate | plan | TP-01, TP-02 | pass | 3285.3 |  |
| gold-qn-rooms-reject | gold-candidate | reject | TP-01 | pass | 1.1 |  |
| gold-qn-saver-conflict | gold-candidate | policy | TP-06 | pass | 3382.3 |  |
| gold-si-ferry-buffer | gold-candidate | plan | TP-04 | pass | 3330.1 |  |
| gold-si-flex-dates | gold-candidate | plan | TP-01, TP-04, TP-05 | pass | 3379.1 |  |
| gold-si-horizon-edge | gold-candidate | plan | TP-01, TP-04, TP-08 | pass | 3382.4 |  |
| gold-si-museum | gold-candidate | plan | TP-04, TP-08 | pass | 3429.0 |  |
| gold-si-step-free | gold-candidate | plan | TP-02, TP-07 | pass | 3366.9 |  |

## Failed or advisory rows

| Case | Metric | Expected | Actual | Result |
| --- | --- | --- | --- | --- |
| gold-bk-seasonal-closed | blocking_reason | venue_closed | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
| gold-bk-veg-dinner | blocking_reason | required_evidence_missing | ["insufficient_evidence", "unschedulable_combinations"] | fail (advisory) |
| gold-mn-last-entry | blocking_reason | last_entry_conflict | ["infeasible", "unschedulable_combinations"] | fail (advisory) |
