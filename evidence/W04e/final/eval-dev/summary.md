# Travel Planner evaluation · fixture · split `dev`

- Base URL: `http://127.0.0.1:8110` · clock `2026-12-13T15:00:00-05:00`
- Release `nyc-local@1` sha256 `e24d00d794107d4d…`, fixtures digest `5b8eb849e8e4aa83…` · code `7aab1713f96e-dirty`
- Runner 0.1.0 · oracle nyc-oracle/1 · 2026-12-14T00:58:46+00:00 → 2026-12-14T00:59:10+00:00
- Cases: **9** (dev 9); outcomes: pass 9
- Held-out gold target 25 trips; gold candidates available: 25

**Exit code 0** — all mandatory gates passed

## Gates

| Gate | Mandatory | Result | n/N | Threshold | Detail |
| --- | --- | --- | --- | --- | --- |
| hard_constraint_validity | yes | PASS | 0/18 | 0 violations | 0 violation(s) over 18 published variants and 7 event streams (incl. response-schema checks) |
| feasible_classification | yes | PASS | 6/6 | all | 6/6 dev cases classified as expected (non-xfail; errors count as wrong) |
| policy_correctness | yes | PASS | 6/6 | all critical correct, 0 unsupported | 6/6 critical policy assertions correct; 0 unsupported answer(s) overall |
| citation_linkage | yes | PASS | 2/2 | 100% | 2/2 supported answers cite an existing clause of the offer (section, verbatim quote, cutoff) |
| comparable_cheapest | advisory | PASS | 6/6 | 100% | value variant total equals the oracle's enumerated minimum |
| no_runner_errors | yes | PASS | 0/9 |  | no setup/timeout errors in non-xfail cases |
| required_cases_present | yes | PASS | 9/9 |  | all required cases present |

## Cases

| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |
| --- | --- | --- | --- | --- | --- | --- |
| dev-conflicting-dates | dev | reject | TP-01 | pass | 1.4 |  |
| dev-family-cap-1000 | dev | plan | TP-05 | pass | 3029.2 |  |
| dev-family-cutoff | dev | plan | TP-03, TP-05, TP-06 | pass | 3449.4 |  |
| dev-family-exactly-at-cap | dev | plan | TP-05 | pass | 3249.9 |  |
| dev-family-step-free | dev | plan | TP-02, TP-07 | pass | 3498.3 |  |
| dev-family-weekend | dev | plan | TP-03, TP-04, TP-05, TP-06 | pass | 3251.9 |  |
| dev-horizon-reject | dev | reject | TP-01 | pass | 3.3 |  |
| dev-idempotency | dev | idempotency | TP-13 | pass | 3403.7 |  |
| dev-select-reload | dev | select_reload | TP-05 | pass | 3392.9 |  |
