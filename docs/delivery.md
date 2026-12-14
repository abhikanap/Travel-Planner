# Delivery

The project is built in small work packets. Each packet ends in an observable traveler or operator outcome and leaves evidence under `evidence/<packet>/`. The dated timeline, with every merge and re-run, is in [progress.md](../progress.md).

## How a packet is built

```mermaid
flowchart LR
    Need[Requirement TP-xx] --> Spec[Spec note and examples]
    Spec --> Contract[Schema or failing check]
    Contract --> Code[Smallest complete slice]
    Code --> Eval[Tests, eval run, evidence]
    Eval --> Merge{Checks pass on main?}
    Merge -->|Yes| Track[Docs and progress updated]
    Merge -->|No| Code
```

1. Each packet works on its own git branch (`wp/<id>`) in its own worktree. Packets that need a database or stack use their own Compose project and ports, so they can run side by side (see [operations](operations.md#running-parallel-stacks)).
2. Shared seams (crate APIs, fixture formats, wire shapes, storage functions) are written down first in `specs/000-interfaces.md`. A packet that needs to change a seam says so in its report. After merging, the integrator records the decision in that file as a "decision merged" note.
3. Packets touch only the paths they own. Each one saves real command output, screenshots and reports to `evidence/<id>/`, with a README that says what each file proves.
4. The integrator merges each branch into `main`, re-runs its checks on `main`, fixes seam mismatches found on the real stack, and records the result in `progress.md`.

## Packet status

| Packet | Scope | State | Evidence |
| --- | --- | --- | --- |
| S0 · Scaffold | Cargo workspace with five crates, Compose database, Makefile, interface brief | Done | `cargo build` |
| W01 · Contracts | Spec 001, OpenAPI with 14 operations, 14 schemas, valid and invalid examples, validator | Done | [evidence/W01](../evidence/W01/README.md) |
| W02a · Fixtures | NYC seed catalog, worked case plus five boroughs, registry manifests, digest tool | Done | [evidence/W02a](../evidence/W02a/README.md) |
| W02b · Store | Migration, idempotent seed, trips, runs, events, selection | Done | [evidence/W02b](../evidence/W02b/README.md) |
| W02c · Worker | Leases, heartbeats, fenced commit, sweeper, seven-stage pipeline, crash recovery | Done | [evidence/W02c](../evidence/W02c/README.md) |
| W03a · Domain | Horizon, brief validation, four-label planner, schedule, policy resolver | Done | [evidence/W03a](../evidence/W03a/README.md) |
| W03b · API | 14 operations, SSE with replay, idempotency, owner scoping | Done | [evidence/W03b](../evidence/W03b/README.md) |
| W03c · Model | `ModelPort`, fixture replay, local Codex adapter, live synthetic inference | Done | [evidence/W03c](../evidence/W03c/README.md) |
| W03d · Web | React UI: brief, live inspector, compare, policy Q&A, select and reload | Done | [evidence/W03d](../evidence/W03d/README.md) |
| W05a · E2E | Container image, full-stack Compose, Playwright journey, SIGKILL recovery | Done | [evidence/W05a](../evidence/W05a/README.md) |
| W06a · Eval | Independent oracle, HTTP runner, cases, gates, report | Done | [evidence/W06a](../evidence/W06a/README.md) |
| W04a · Ferry | Scheduled departures and boarding buffers (`departure_buffer_missed`) | Done | [evidence/W04a](../evidence/W04a/README.md) |
| W04b · Access | Unavailable routes, required step-free legs (`accessible_leg_unavailable`) | Done | [evidence/W04b](../evidence/W04b/README.md) |
| W04c · Paths | Multi-stop day paths of up to 3 legs | Done | [evidence/W04c](../evidence/W04c/README.md) |
| W04d · Gold breadth | 15 new gold-candidate trips (25 total, five per borough) | Done | [evidence/W04d](../evidence/W04d/README.md), [W04 final](../evidence/W04/final/README.md) |
| W04e · NYC gaps | Evening shows past 20:00, dated tickets, places known not to be step-free | **Done** | `evidence/W04e/final/` · gold 25/25 |
| Documentation refresh | README and these pages rewritten to describe the system as built; docs site navigation and link check | **Done** | `evidence/W07d/` |

The phase-1A integration result, with every packet merged and checked on one build, is in [evidence/integration/final](../evidence/integration/final/README.md).

## What comes next

| Packet / phase | Depends on | Work | Exit demonstration |
| --- | --- | --- | --- |
| Gold sign-off | W04e | A reviewer traces every expected fact in the 25 gold candidates to a seed record, then they move to the frozen `gold` split | `gold` split passes with its denominators published |
| W05 · UI breadth (rest) | W04 | Catalog browsing (TP-07), photo credits, reservation checklist, packing and contacts | Keyboard and mobile journey covers the new views |
| W06 · Evaluation (rest) | W04–W05 | Human preference review, repeated live-model runs, report view | Release gates approved on measured baselines |
| W07 · Connected NYC | W06 | One dated venue source and its terms first, then inventory, routes, weather and advisories as access allows. Rate and cost ceilings, rights-aware retention | At least one connected case cites fresh sources, and replay works with permitted snapshots |
| W08 · Hosted NYC | W06; W07 for connected release | OIDC owners, hosted model adapter, managed PostgreSQL, staged deploy, redacted telemetry, backups | Two-owner isolation, a hosted synthetic plan, restore and rollback in staging |
| W09 · Europe packs | W07, W08 | Rome and Barcelona fixtures, EUR, multi-city nights | Shared suite passes for NYC and both cities |
| W10 · Export | W09 | Traveler-reviewed printable itinerary, confirmation states, consular links | A reviewer reconciles every night and leg in a multi-city export |

## Capability map

| Capability | Requirement IDs | Built in | Evidence |
| --- | --- | --- | --- |
| Brief, horizon, party | TP-01, TP-02 | W01, W03a, W03b, W03d | Contract examples, domain tests, eval `dev-horizon-reject`, `dev-conflicting-dates` |
| Prices and offers | TP-03 | W02a, W03a, W03d | Eval totals, Playwright offer order |
| Schedules and selection | TP-04, TP-05 | W03a, W04a–c, W03d | Domain schedule tests, eval day excerpts, select and reload |
| Grounded terms | TP-06 | W03a, W03b | Eval policy gate and citation linkage |
| Visual and keyboard experience | TP-09 | W03d, W05a | Playwright at 1280 and 390 px |
| Execution lifecycle | TP-13 | W01 schema, W02b storage, W02c events, W03b SSE, W03d inspector, W05a journey | Recovery log, reconciliation counts |
| Catalog, advisories, points | TP-07, TP-08, TP-10 | Not yet | — |
| Europe and export | TP-11, TP-12 | Not yet | — |

## Definition of done

A packet is done when its checks pass on `main` after the merge, not just on its branch. It also needs saved evidence under `evidence/<id>/`, any seam change recorded in `specs/000-interfaces.md`, the docs updated if behaviour changed, and a dated entry in `progress.md`. A database change needs a migrate-twice and seed-twice check. A model or prompt change needs a replay re-record and a baseline comparison. A new live source needs its access terms, a failure fixture and a freshness check. A design or a screenshot alone does not close an implementation packet.
