# Evaluation

The central question is whether a traveler can follow and afford the plan, and trust what the planner says about the terms. The evaluator in `evals/` answers it from outside the system. It drives the public HTTP contract, the same one the browser uses, and checks every published plan against an oracle written independently of the Rust planner.

```mermaid
flowchart LR
    Cases[evals/cases/*.yaml<br/>hand-derived expectations] --> Runner[tp_eval runner]
    Fixtures[fixtures/nyc/v1] --> Oracle[Python oracle<br/>never calls Rust]
    Oracle --> Runner
    Runner -->|POST /trips, /runs, policy, selection| API[tp-api + tp-worker]
    API --> Runner
    Runner --> Checks[contract, hard-constraint<br/>and event checks]
    Checks --> Gates[gates]
    Gates --> Report[report.json + summary.md<br/>exit code]
```

## Test layers

| Layer | Where | Command | What it catches |
| --- | --- | --- | --- |
| Domain unit and property tests | `crates/domain/tests` (`planner`, `schedule`, `ferry`, `access`, `multistop`, `policy`, `brief`, `fixtures`, `props`) | `make test-rust` | Totals in minor units, horizon boundaries, label rules, schedule rows, DST, leg rules, policy cutoffs |
| Store, jobs, worker and API integration | `crates/store/tests`, `crates/worker/tests`, `crates/api/tests` | `make test-db` | Migrations, idempotent seed, leases and fencing, sweeper, crash recovery, idempotency, owner scoping, SSE replay, response schemas |
| Model adapter | `crates/adapters/tests` (fake CLI, replay, env override). One live Codex test is opt-in and ignored by default | `make test-rust` | Timeouts, process-group kill, refusals, invalid output, replay hashing |
| Contracts | `contracts/` | `make test-contracts` | Schemas, `$ref`s and valid and invalid examples |
| Fixtures | `tools/manifest.py` | `make fixtures-check` | Digests, references, worked-case totals (a second independent implementation) |
| Web UI | `apps/web/src/test` | `make web-test` | Reducer, stream, formatting, offer sort, views |
| Browser journey | `e2e/tests/journey.spec.ts` | `make e2e` | TP-01/03/04/05/06/09/13 on the real stack at 1280 and 390 px, API restart mid-stream, duplicate events |
| Crash recovery | `e2e/recovery.sh` | `make e2e-recovery` | Worker SIGKILL: completes on attempt 2 with one terminal event |
| Scenario evaluation | `evals/` | `make eval-nyc`, `make eval-gold` | Everything below |

## The runner

```sh
cd evals
uv run pytest -q                                   # runner self-tests
uv run python -m tp_eval --offline                 # oracle self-checks, no server
uv run python -m tp_eval --base-url http://127.0.0.1:8080 --cases cases \
    --split dev --repeat 50 --out ../evidence/W06a/run-fixture
```

| Option | Default | Meaning |
| --- | --- | --- |
| `--base-url` | `http://127.0.0.1:8080` | Stack under test |
| `--cases` | `evals/cases` | Case directory |
| `--split` | `dev` | `dev`, `gold-candidate`, `gold` or `all` |
| `--mode` | `fixture` | Profile label in the report (`fixture`, `local-codex`, `hosted`) |
| `--repeat N` | 0 | N warm runs of the latency case (`--latency-case`, default `dev-family-cutoff`) after one warm-up |
| `--deadline` | 60 | Seconds to wait for each run |
| `--only ID` | all | Run only these case IDs (repeatable) |
| `--out` | `evidence/W06a/run-<mode>` | Writes `report.json` and `summary.md` |

The runner exits 0 only when every mandatory gate passes, no non-xfail case errored, every required case for the split is present and every case file validates against `evals/tp_eval/case.schema.json`. Reports carry the code revision, the release digest from `registry/releases/nyc-local-v1.json`, the frozen clock and redacted trace IDs (short hashes of run IDs).

`--offline` needs no server. It runs the oracle against every case's frozen expectations, the scenario files and the contract examples, and it checks that deliberately corrupted payloads are rejected (for example, a total off by 100 or overlapping rows).

## Splits

| Split | Cases | Purpose |
| --- | --- | --- |
| `dev` | 9 (`dev-*`) | Authoring examples built around the worked family weekend: four totals and cutoff answers, cap USD 1,000, exactly at cap, step-free exclusion, horizon rejection, conflicting dates, idempotency, select and reload. All are mandatory |
| `gold-candidate` | 25 (`gold-<borough>-*`, five per borough: `mn`, `bk`, `qn`, `bx`, `si`) | Held-out trips across the five boroughs, feasible and infeasible, drawn from `fixtures/nyc/v1/scenarios/*.json`. They are reported, not yet frozen |
| `gold` | 0 | The frozen release suite. Cases move here only after a reviewer has traced every expected fact to a seed record and signed off |

`evals/cases/suite.yaml` lists the required case IDs per split and the gold target (25). A missing required case fails the run.

## Gates

| Gate | Mandatory | Rule |
| --- | --- | --- |
| `hard_constraint_validity` | Yes | 0 violations over every published variant and event stream, xfail cases included. The checks cover response schemas, cash total = included lines, holds outside cash, cap, no overlapping rows, local and UTC agreement, required conditions, exclusions not scheduled, and gapless events with one terminal event |
| `feasible_classification` | Yes (dev) | Every non-xfail dev case is classified feasible or infeasible as expected. Errors count as wrong |
| `feasible_classification_gold_candidate` | No | The same check for the gold-candidate split, reported only |
| `policy_correctness` | Yes | All policy assertions on `critical: true` cases are correct, and there are 0 unsupported answers anywhere |
| `citation_linkage` | Yes | Every `supported` answer cites an existing clause of that offer, with section, verbatim quote and cutoff |
| `comparable_cheapest` | No | The Value total equals the oracle's own enumerated minimum (advisory until the gold set is frozen) |
| `no_runner_errors` | Yes | No setup or timeout errors in non-xfail cases |
| `required_cases_present` | Yes | Every ID in `suite.yaml` for the split exists |
| `latency_p95` | No | p95 ≤ 5,000 ms over `--repeat` warm runs |

Measured baselines: p95 603 ms over 50 warm runs on the host with no stage delay, and 3.4 s in containers with the deliberate 400 ms per-stage delay.

## Case format

One YAML file per case. Required keys: `case_id`, `split`, `requirements`, `clock`, `dataset`, `mode`, `expect`.

```yaml
case_id: gold-si-ferry-buffer
split: gold-candidate
requirements: [TP-04]
clock: "2026-12-13T15:00:00-05:00"
dataset: nyc-offers/v1
mode: plan                      # plan | reject | idempotency | select_reload | policy
borough: Staten Island
source: fixtures/nyc/v1/scenarios/staten-island.json case gold-si-ferry-buffer
explanation: "hand arithmetic showing how each expected number follows from the fixtures"
input_ref: scenario:staten-island/gold-si-ferry-buffer   # or a name in cases/inputs.yaml
# brief: {...}  or  brief_patch: {...}  to inline or adjust the TripBrief
# critical: true                 # policy assertions feed the mandatory policy gate
# xfail: "reason, observed date"
expect:
  feasible: false
  blocking: {reason_code: departure_buffer_missed,
             ref_ids: [rt-si-ferry-return, rt-si-greenbelt-terminal-bus, pl-si-greenbelt]}
```

| `expect` key | Checked against |
| --- | --- |
| `feasible` | Whether any variant was published |
| `cash_totals_minor`, `holds_total_minor` | Per-label totals |
| `labels`, `missing_labels` | Published labels in order, and the reason code per missing label |
| `value_offer_ids` | The Value plan's base offers (fees and holds ignored) |
| `excluded_items` | Listed in every variant's exclusions and never scheduled |
| `blocking` | Reason code among the missing-label codes and warnings (advisory) |
| `day_excerpt` | Rows `[start, end, kind, ref_id, minutes]` for one date of the Value plan |
| `policy` | A list of questions with the expected `status`, `penalty_minor`, `clause_ids` and `cutoff_local` |
| `error` | `reject` mode: HTTP status, error code and field |
| `same_run_id`, `changed_body_conflict` | `idempotency` mode |
| `selection_persists`, `stale_selection_rejected` | `select_reload` mode |

## How expectations are derived independently

There are three independent sources of truth, so a bug has to fool all of them to pass:

1. **Hand-derived case expectations.** Each gold-candidate case states its numbers in `expect`. Its `explanation` shows the arithmetic from the fixture records, for example: "46000 air + 27000 room + 15000 meals = 88000; subway combo 88000 + 5000 + 26700 = 119700". The author derived these from `fixtures/nyc/generate_v1.py` and the written rules, not from planner output.
2. **The Python oracle** (`evals/tp_eval/oracle.py`) was written only from the fixture files and the rules in `specs/000-interfaces.md` §3 and `specs/001-nyc-family-weekend.md` §4. It never imports, calls or reads the Rust crates. It recomputes search membership, label outcomes, every variant's totals and policy answers, and it is used for `comparable_cheapest` and the hard-constraint checks.
3. **`tools/manifest.py`** is a third, separate implementation that recomputes the worked-case label totals when fixtures are regenerated.

The offline self-check cross-checks sources 1 and 2 before any server is contacted. If they disagree, either the case or the oracle is wrong, and that is fixed before the planner is judged. This process has found real planner bugs. One example: a required vegetarian dinner was silently dropped (`gold-bk-veg-dinner`). It is fixed now, and the schedule never drops a required meal.

## xfail policy

- A case may carry `xfail: "<reason, observed date>"` only for a **known planner gap** that has an issue or next work packet. The reason must say what the planner does today and why that is wrong. A case with a wrong expectation is fixed, not marked xfail.
- xfail cases still run. Their published variants still count towards `hard_constraint_validity`, so an xfail case can never hide an invalid total or overlapping schedule. They are excluded from the classification and error gates.
- Outcomes are reported as `pass`, `fail`, `error`, `xfail` (expected failure seen) or `xpass` (an xfail case now passes).
- **XPASS means remove the xfail line.** When a fix lands and a case reports `xpass`, the xfail line is deleted in the same change, so the case guards the fix from then on. Example: `gold-si-flex-dates` passed once ferry departures were modelled, and its xfail was removed.

Known gaps at the last full gold run, each tracked for the W04e packet:

| Case | Gap |
| --- | --- |
| `gold-mn-theater` | The day window ends at a fixed 20:00, so a 19:00–21:30 show cannot be scheduled |
| `gold-bx-weekend` | Dated tickets (`session_local`) are ignored, so a Sunday ticket is placed on Saturday |
| `gold-si-step-free` | A place that is known not to be step-free is reported as `insufficient_evidence` instead of `infeasible` |

The current pass and xfail counts are in the [README](../README.md#test-and-evaluation-status) status line and the newest `evidence/` run.

## How to add a case

1. **Add data if needed.** Edit `fixtures/nyc/generate_v1.py`, putting new scenario records under `scenarios/<borough>.json` with dates that do not overlap the worked-case search. Then run `make fixtures && make fixtures-check`. Never hand-edit the generated JSON.
2. **Write the case YAML** in `evals/cases/`. Use `gold-<borough>-<topic>.yaml` for held-out trips and `dev-<topic>.yaml` for authoring examples. Reference the brief with `input_ref` and fill `source` and `explanation`, deriving every number by hand from the fixture records.
3. **Register it** in `evals/cases/suite.yaml` under `required.<split>`.
4. **Run offline first:** `cd evals && uv run python -m tp_eval --offline`. The oracle must agree with your expectations. If it does not, find out which side is wrong.
5. **Run it against a stack:** `make stack-up`, then `uv run python -m tp_eval --split gold-candidate --only <case_id>`.
6. If it fails because of a genuine planner gap, add `xfail` with the observed behaviour and date, and open the follow-up. Otherwise fix the planner.
7. Commit the case together with the evidence of the run (`evidence/<packet>/`).

## Not yet covered

Points and redemptions (TP-10), forecasts and alerts (TP-08) and European destinations (TP-11/12) are not built, so they have no cases yet. **Proposed** for the frozen release: human preference review (interest fit, pace and trade-off clarity on a 1–5 scale) and repeated live-model runs per critical case with worst-case reporting.
