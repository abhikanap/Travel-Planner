# Architecture

This page describes the system as it is built in the repository today, Phase 1A, local only. Anything that is designed but not implemented is marked **Proposed**.

One Rust workspace builds three binaries: `tp-api`, `tp-worker` and `tp-admin`. One PostgreSQL database holds both the planning records and the job queue. The React UI is a static bundle served by `tp-api` from the same origin. A Python evaluator and a Playwright journey test the system from outside, through the same HTTP contract the browser uses.

```mermaid
flowchart LR
    UI[React UI<br/>apps/web] -->|HTTP /api/v1| API[tp-api<br/>Axum]
    UI -->|SSE stream| API
    API -->|trips, runs, events,<br/>selection| PG[(PostgreSQL<br/>migrations/0001_core.sql)]
    W[tp-worker] -->|claim, heartbeat,<br/>fenced events and commit| PG
    W --> D[tp-domain<br/>planner, schedule, policy]
    API --> D
    W --> M[ModelPort<br/>tp-adapters]
    M --> R[Fixture replay<br/>fixtures/model-replay]
    M --> C[Local Codex CLI<br/>codex exec]
    D --> F[NYC catalog<br/>fixtures/nyc/v1]
    A[tp-admin] -->|migrate, seed| PG
    E[Python evaluator<br/>evals/] -->|public contract| API
    P[Playwright<br/>e2e/] --> UI
```

## Crates and responsibilities

| Crate (package) | Path | Responsibility |
| --- | --- | --- |
| `tp-domain` | `crates/domain` | Pure logic with no I/O apart from `Catalog::load(dir)`. `brief` (validation, normalisation, flexible-date starts, at most 14), `horizon` (D01 last eligible day), `catalog` (fixture loader, offer revisions), `planner` (search membership, eligibility, combinations, labels, missing-label reasons), `schedule` (day rows), `paths` (multi-leg chains), `access` (leg eligibility), `transit` (scheduled departures), `blocking` (structured failure reasons), `policy` (deterministic clause answers), `money`, `time`, `wire` (JSON shapes) |
| `tp-store` | `crates/store` | SQLx (runtime queries, no compile-time macros) over PostgreSQL. Modules `db`, `seed`, `trips`, `runs`, `events`, `selection`, `jobs`. Binary `tp-admin` with `migrate`, `seed <dir>` and `counts` |
| `tp-adapters` | `crates/adapters` | `ModelPort` trait, `FixtureReplay`, `LocalCodex`, canonical JSON and the replay input hash, task specs with prompts (`prompts/*.v1.md`) and output schemas (`schemas/*.v1.schema.json`), output validators |
| `tp-worker` | `crates/worker` | Worker loop (sweep, claim, heartbeat, process), the seven-stage pipeline, result validation before publication, and a `tp-worker enqueue <brief.json>` dev helper |
| `tp-api` | `crates/api` | Axum router for the 14 contract operations plus `/healthz` and `/readyz`. Request and response JSON Schema checks, idempotency, ETag/If-Match, owner scoping, the SSE stream, and the static UI with SPA fallback |

The UI (`apps/web`) is React, TypeScript and Vite. Its API types follow `contracts/openapi.yaml`. It applies events through a reducer keyed by `seq`, falls back to polling when SSE drops, and can run against a mock API built from the contract examples (`make web-mock`).

## Data flow for one planning run

```mermaid
sequenceDiagram
    participant U as Browser
    participant A as tp-api
    participant D as PostgreSQL
    participant W as tp-worker
    participant M as ModelPort
    U->>A: POST /trips (brief)
    A->>A: schema + semantic checks (horizon, party, budget)
    A->>D: insert trip (revision 1)
    U->>A: POST /trips/{id}/runs (Idempotency-Key, trip_revision)
    A->>D: insert run (queued) + run_queued event seq 1
    A-->>U: 202 RunStatus
    U->>A: GET /runs/{id}/stream (Last-Event-ID)
    W->>D: claim_next (FOR UPDATE SKIP LOCKED)
    loop each stage
        W->>D: append_event_fenced (stage_started / tool_finished / stage_finished)
        A-->>U: id: seq, event: run_event
    end
    W->>M: propose_candidates (cand-… IDs)
    M-->>W: ranking or error (fallback)
    W->>D: commit_result_fenced (variants + run_completed, one transaction)
    A-->>U: run_completed
    U->>A: GET /runs/{id}/variants
    U->>A: PUT /trips/{id}/selection
```

The worker's pipeline (`crates/worker/src/pipeline.rs`) runs these stages in order, each bracketed by `stage_started` and `stage_finished` events:

| Stage | What happens | Public counts |
| --- | --- | --- |
| `brief` | Re-validates the request snapshot against the frozen clock. A failure ends the run as `failed` with the brief's error code | `constraints` |
| `research` | Computes the deterministic plan once. Emits four `tool_finished` events: `offers.search`, `places.lookup`, `routes.lookup`, `policies.lookup` | candidates, accepted, excluded, records |
| `eligibility` | Reports place and offer exclusions with reason codes | accepted, excluded, `exclusions` |
| `scheduling` | Reports feasible combinations. `partial` with `infeasible` when there are none | `feasible_candidates` |
| `model_proposal` | Calls `ModelPort`. Outcome `passed` (model ok), `skipped` (`not_called`: no candidates) or `fallback` (with the model outcome as reason) | `candidates` |
| `validation` | Independent re-check before publishing (see below). A failure ends the run with `validation_failed` | `feasible_variants`, `missing_labels`, `holds_excluded_minor` |
| `publication` | Writes variants, `missing_labels`, `warnings`, `model` and run evidence, then `run_completed`, in one fenced transaction | `variants`, `missing_labels` |

The worked case produces 20 gapless events: `run_queued`, seven started/finished pairs, four tool events and `run_completed`.

**Validation before publication** (`validate_result`). For each variant, the cash total must equal the sum of the cost lines with `included_in_cash: true`, and a refundable hold must never be counted in cash. The holds total must equal the sum of the hold lines. Ranks must run 1..n, labels must be distinct, and no two variants may share the same set of offer IDs and stop IDs. Every one of the four labels must be either published or listed exactly once in `missing_labels`.

## Job queue

The `run` row is the job. Lease logic lives in `crates/store/src/jobs.rs` and the loop in `crates/worker/src/runner.rs`.

| Mechanism | Built behaviour |
| --- | --- |
| Claim | `claim_next` selects one `queued` run with `next_eligible_at <= now()` using `FOR UPDATE SKIP LOCKED` in a short transaction. It increments `attempt`, sets a fresh `lease_token`, `lease_owner` and `lease_expires_at`, and on the first claim sets `deadline_at`. Concurrent workers never claim the same run |
| Lease | 60 s by default (`TP_LEASE_MS`) |
| Heartbeat | Every 15 s by default (`TP_HEARTBEAT_MS`). It extends the lease while the token is current. If the heartbeat is refused, the run is marked lost and the pipeline stops writing |
| Attempts | At most 3 (`run.max_attempts`). Retries use bounded exponential backoff with jitter: base 1 s, doubling, ±50 %, at most 60 s, never below a provider's retry hint |
| Deadline | 5 minutes from the first claim (`TP_DEADLINE_MS`). No retry is scheduled past it |
| Fenced writes | `append_event_fenced`, `commit_result_fenced` and `fail_or_requeue` lock the run row and check `state = 'running'` and the lease token before writing. A reclaimed, canceled, deleted or expired run refuses the write (`FenceReason`) |
| Sweeper | Each loop iteration first calls `sweep_expired`. It requeues expired leases that are below both the attempt limit and the deadline, with a `retrying` event on the open stage, and fails the rest |
| Shutdown | The first SIGINT/SIGTERM stops claiming and finishes the in-flight run. A second signal releases the lease and exits |

Table constraints back this up. `run_lease_ck` makes the lease columns all-or-nothing and allowed only while `running`. `run_result_ck` allows a `result` only when the run is `completed`. Event `seq` values are allocated under the run row lock, so they are gapless and strictly increasing. Crash recovery is tested end to end: `make e2e-recovery` kills the worker container mid-run, and the run completes on attempt 2 with exactly one `run_completed`.

```mermaid
stateDiagram-v2
    [*] --> queued: POST /runs
    queued --> running: claim (SKIP LOCKED)
    running --> queued: retryable error or expired lease (sweeper), attempts and deadline left
    running --> completed: fenced commit
    running --> failed: terminal error, attempts or deadline exhausted
    queued --> canceled: POST /cancel
    running --> canceled: POST /cancel
```

## SSE stream with replay

`GET /api/v1/runs/{id}/stream` (`crates/api/src/stream.rs`):

- The cursor is the `Last-Event-ID` header if present, otherwise `?after=N`, otherwise 0.
- It replays committed events with `seq > cursor` in pages of 100, then tails by re-reading the run row every 250 ms. New rows are read only when `run.last_event_seq` has moved past the cursor.
- Each message is `id: <seq>`, `event: run_event`, `data: <RunEvent JSON>`. This is the same envelope as the JSON page `GET /runs/{id}/events?after=N`.
- A `: hb` comment with no id is sent every 15 s. The response sets `X-Accel-Buffering: no`.
- The stream closes after the terminal event, when the run disappears, or after 30 minutes (the client reconnects with `Last-Event-ID`). At most 64 concurrent streams are allowed (`TP_MAX_STREAMS`). Beyond that the API returns 503 with `retryable: true`.

Events carry only allowlisted public fields: kind, stage, attempt, instant, duration, outcome, counts, reason code, evidence IDs and span/tool names. The event schema sets `additionalProperties: false`, so prompts, model deliberation and raw provider payloads cannot appear.

## Storage

`migrations/0001_core.sql` creates 14 tables. Wire objects are kept as JSON where Phase 1A only needs to store and return them.

| Table | Purpose and key constraints |
| --- | --- |
| `owner` | `(issuer, subject)` unique. Local mode seeds the single owner `00000000-0000-4000-8000-0000000000aa` |
| `trip` | Owner FK, brief JSON, revision. Index on `(owner_id, updated_at)` |
| `run` | Trip and owner FK, `request_snapshot`, state, stage, attempt, `max_attempts` (3), lease columns, `next_eligible_at`, `deadline_at`, `last_event_seq`, `result` (missing labels, warnings, model). Partial indexes for claimable and expiring runs |
| `run_event` | Primary key `(run_id, seq)`, `seq >= 1`, checked `kind` and `stage` enums |
| `source_version`, `place`, `route_leg`, `offer`, `clause` | Catalog seeded from `fixtures/nyc/v1`. Each record keeps its full fixture JSON in `raw` |
| `variant` | One row per published plan. `payload` holds the full Variant. `(run_id, rank)` and `(run_id, label)` unique, rank 1–4 |
| `selection` | One per trip. Composite FKs ensure the variant belongs to the run and the run belongs to the trip |
| `registry_release`, `run_evidence` | Manifest digests, and the evidence records each run used |
| `idempotency_record` | `(owner_id, operation, client_key)` key, request hash, resource and response, kept 24 h |

The seed (`tp-admin seed fixtures/nyc/v1`) is idempotent: running it twice gives identical counts. It loads sources, places, routes, offers and clauses. Revisions, notices, forecast, contacts and borough scenarios are hash-checked but not loaded into tables. The planner reads the catalog from the fixture directory at start-up (`TP_FIXTURES_DIR`).

## ModelPort and replay keys

```rust
#[async_trait] pub trait ModelPort: Send + Sync {
    fn profile(&self) -> &str;   // "fixture" | "local-codex"
    async fn call(&self, req: ModelRequest) -> Result<ModelResponse, ModelError>;
}
// ModelError: Timeout | Throttled | Unavailable | Refused | InvalidOutput
```

`tp_adapters::model_port_from_env()` reads `MODEL_PROVIDER`:

| Profile | Built behaviour |
| --- | --- |
| `fixture` (default) | `FixtureReplay` loads every `*.json` in `TP_MODEL_REPLAY_DIR` (default `fixtures/model-replay/nyc-v1`). Entries are keyed by `(task, input_hash)`. At load time it re-checks each hash against the stored input and validates each output against the task schema. A miss returns `Unavailable`, so the run falls back |
| `local-codex` | `LocalCodex` runs one `codex exec --ephemeral --skip-git-repo-check --sandbox read-only --ignore-rules --output-schema … --output-last-message … -` child per call. Each child gets a fresh temporary directory and the prompt on stdin. API-key variables are removed from its environment, so the CLI uses its own sign-in. The whole process group is killed on timeout. Prompt and output are each capped at 64 KiB. A model probe runs once per process: the configured model (`CODEX_MODEL`, or the CLI default) is tried first, then `CODEX_MODEL_FALLBACKS` (default `gpt-6-sol`). The resolved model is recorded on the run |

**Replay key.** `input_hash = sha256(canonical_json({task, schema_version, input}))`. Canonical JSON sorts object keys at every level and has no whitespace. `ProposeCandidatesInput::new` also sorts candidates by ID, sorts each candidate's offer IDs and orders label pools in label order. It sorts and de-duplicates `required`, `preferred` and `interests`, so a brief that lists conditions in any order hits the same replay. Candidate IDs are `cand-<12 hex>` hashes computed by the domain crate.

**Trust boundary.** The model only sees candidate summaries and returns `{"ranking": {label: cand-id | null}, "abstain": bool}`. `validate_against_candidates` rejects unknown IDs. The planner then re-applies every rule: a proposed candidate is accepted for a label only if it qualifies for that label, is within the cap and is distinct from earlier picks. Otherwise the deterministic pick is used and the reason is recorded in `model_notes`. Any model error gives `fallback: true` on every variant and `model.outcome` set to the error code (`timeout`, `throttled`, `unavailable`, `refused`, `invalid_output`). `abstained` and `not_called` are also possible outcomes. Setting `TP_RECORD_REPLAY=1` on a live worker writes successful replies as new replay entries.

The adapter also defines an `explain_clause` task with a prompt, schema, validator and a recorded replay. **Proposed:** wiring it into `POST /policy-answers`. Today the API answers policy questions with the deterministic resolver only. **Open item:** isolating the Codex child from the operator's own MCP servers and hooks before untrusted live excerpts are allowed.

## Planner rules

All of these live in `crates/domain` and are covered by tests in `crates/domain/tests/`.

### Search, eligibility and labels

- **Search membership.** An offer joins a search only when its `dates` and `party` match the brief exactly. Lodging with `max_occupancy` below the party size is excluded (`over_occupancy`). Expired quotes (`quote_expired`) and other currencies (`currency_mismatch`) are excluded. A mandatory fee adds to its parent offer, and a hold attaches to its parent, but only when the parent version matches.
- **Required conditions.** Known conditions are `step_free`, `pet_friendly`, `vegetarian_lunch`, `vegetarian_dinner`, `refundable`, `slow_pace` and `museum`. A required condition with unknown evidence excludes the item with `required_evidence_missing` and a one-line reason (for example "Step-free entry unverified"). A known failure is `required_condition_unmet`. A preferred condition that is missed becomes a trade-off on the plan.
- **Combinations.** One offer per kind among transport, lodging, meals, transfers and admissions. Transport is skipped for local-only trips, and lodging is skipped for zero-night trips. Combinations are enumerated per candidate start date (flexible windows search at most 14 starts) and capped at 50,000 candidates.
- **Labels**, in the stable order `value`, `balanced`, `flexible_comfort`, `interest_led`:
  - Value: minimum cash total.
  - Balanced: minimum `cash_usd + transfer_minutes`.
  - Flexible/Comfort: lodging must be `refundable: true` with a supported clause, then minimum cash.
  - Interest-led: maximum summed `interest_score`, then minimum cash.
  - Ties break on the fresher `checked_at`, then lexicographic offer IDs. Each label takes the best remaining combination that is within the cap and distinct (by offer IDs and stop IDs) from earlier picks.
- **Over-cap and other missing-label reasons.** A label whose only qualifying candidates are over the cap gets `over_cap`. Its message quotes the total of the plan that label's own rule would pick: Interest-led cites USD 1,115, not the cheapest over-cap plan. The other reasons are `no_distinct_choice` (only duplicates left), `no_refundable_lodging`, `insufficient_evidence` (nothing feasible and a required-evidence exclusion is the cause) and `infeasible`.
- **Holds** are separate cost lines with `price_label: refundable_hold` and `included_in_cash: false`, summed in `holds_total_minor` and never in `cash_total_minor`.
- **Offer revisions** are opt-in for new runs (`Catalog::with_revisions()`). `off-hotel-flex` version 2 adds a USD 20 resort fee, giving 1,075 for a new run. Saved selections keep their original amounts.

### Day schedules

| Rule | Value or behaviour |
| --- | --- |
| Day window | 09:00–20:00 local, and 18:00 on the last day of a local-only trip. Day one starts after arrival plus the transfer |
| Buffer between stops | 15 min (`STOP_BUFFER_MIN`), as its own `buffer` row before each travel leg |
| Airport buffer | 120 min before a departing flight (`AIRPORT_BUFFER_MIN`). The last activity ends before departure minus the transfer and this buffer |
| Visits | The fixture duration (default 60 min) inside the opening hours, timed-entry slot and last-entry time |
| Meals | 45 min by default. A required vegetarian lunch or dinner must be placed at an evidenced place inside its opening window, or the combination is infeasible: it is never silently dropped. Dinner starts no earlier than 17:30. A preferred meal that cannot be placed becomes a trade-off |
| Rest | 30 min unscheduled `rest` row, at a rest spot when one is reachable |
| Extra stops | At most one optional (free, no-reservation) stop per day |
| Multi-stop paths | With no direct route between two stops, the shortest chain of at most 3 legs (`paths::MAX_LEGS`) through intermediate places is used. Cost is the elapsed minutes (buffer plus travel per leg). Ties go to fewer legs, then to the route-ID sequence. Each leg gets its own buffer and travel rows. If lunch cannot fit after a fixed-slot anchor, it is tried first and the chain leads into the anchor |
| Ferry departures | A route with `departures_local` waits for the next departure that leaves at least `boarding_buffer_min` after reaching the terminal. A boarding `buffer` row ends at the departure. The return crossing is scheduled after the day's last stop and is never dropped. With no departure left, the combination fails with `departure_buffer_missed` |
| Step-free and unavailable legs | A route with `available: false` is never used. With `step_free` required, only routes with `step_free: true` qualify (`null` is not a guarantee), including the approach leg into the first stop of a day. If the only step-free approach is unavailable, the failure is `accessible_leg_unavailable`. With `step_free` only preferred, the other leg is used and recorded as a trade-off |
| Times | Every row carries local and UTC instants and an IANA zone. `duration_min` is computed from UTC, so it is correct across DST |

**Structured blocking reasons.** A schedule failure with a machine-readable cause is encoded by `tp_domain::blocking::Blocking` as `"<message> [<code>: ref, ref, …]"` and decoded by the planner. It surfaces as `PlanOutcome.blocking` and as a wire warning `{code, item_id, message}` next to the general `unschedulable_combinations` warning. The codes in use are `departure_buffer_missed` and `accessible_leg_unavailable`. `last_entry_conflict` is defined in the fixture vocabulary but not yet emitted as a structured block. The missing labels stay `infeasible`.

### Policy answers

`tp_domain::answer_policy` binds a question to one offer and version. If there is no version, it uses the latest, and a version without clauses inherits the latest earlier version's clauses. It then applies the clause's cutoff and penalties to the traveler's scenario time in the clause's zone.

| Status | When | Display |
| --- | --- | --- |
| `supported` | One applicable clause. Returns the quote, section, `cutoff_local`, `cutoff_zone` and `penalty_minor` | The amount |
| `unknown` | `missing_terms`, `unknown_offer`, `no_offer`, `unparseable_terms` | "Unknown" |
| `conflict` | `conflicting_terms` (clauses in the same conflict group disagree) | "Unknown" |
| `needs_input` | `ambiguous_rate`, `missing_scenario_time`, `invalid_scenario_time`, with `missing_inputs` | A prompt for the missing input |

## Design choices

| Choice | Why, and what would change it |
| --- | --- |
| Rust for API, worker and planner | One constraint engine is shared by the API (brief checks, policy) and the worker (planning). Revisit if a provider requires a Python-only SDK, in which case add an adapter process |
| PostgreSQL as both store and queue | A run's variants and its terminal event commit in one transaction, and `SKIP LOCKED` leases are simple to test. Revisit if queue polling contends with trip queries |
| SSE with durable replay, plus polling | The traveler mostly receives updates. Cancel and select use plain HTTP. Ordered, stored events make reload and audit trivial |
| Deterministic planner with an optional model ranking | Every number is reproducible, and the independent oracle can recompute it. The model can only choose among pre-validated candidates |
| Fixture replay by input hash | The full workflow runs offline and identically in CI, containers and on a laptop |
| Compose locally | One image with three entry points mirrors a future web service + worker + managed database deployment. **Proposed:** a hosted target (container platform with managed PostgreSQL, OIDC sessions and a hosted model adapter) |
