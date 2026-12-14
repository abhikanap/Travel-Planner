# Storage and API contracts

The machine-readable contract is the source of truth:

| File | Contents |
| --- | --- |
| `contracts/openapi.yaml` | OpenAPI 3.1, base path `/api/v1`, 14 operations |
| `contracts/schemas/*.schema.json` | 14 JSON Schemas (draft 2020-12): `common`, `error`, `trip-brief`, `trip`, `trip-patch`, `run-request`, `run-status`, `run-event`, `events-page`, `variants-result`, `selection-request`, `selection-response`, `policy-question`, `policy-answer` |
| `contracts/examples/{valid,invalid}/` | Worked examples. `examples/expected.json` says how each invalid one must be rejected |
| `contracts/validate.py` | Validator: metaschema, every `$ref`, every example, and the semantic brief rules (the horizon needs "today", which a schema cannot know) |
| `specs/001-nyc-family-weekend.md` | Prose feature spec: inputs, outputs, invariants, failure states |

`make test-contracts` runs the validator and its pytest suite. `tp-api` loads the same schemas at runtime. It validates every request body and, in tests, every response against them.

## Conventions

- **Money.** Signed integers in minor units (`*_minor`) plus a `currency`. Phase 1A is USD only, and a budget in another currency is `invalid_budget`.
- **Time.** Instants are RFC 3339 UTC with `Z`. Civil times are `YYYY-MM-DDTHH:MM` plus an IANA zone (`America/New_York`). Durations are computed from UTC instants.
- **IDs.** UUIDs for trips, runs and variants. Catalog IDs are readable strings (`off-hotel-flex`, `pl-museum-main`, `rt-…`, `cl-…`). Model candidate IDs are `cand-<12 hex>`.
- **Owner scope.** Every query is scoped to the session owner. In local mode that is the single local owner. A resource the owner cannot see returns 404 `not_found`, never 403.
- **Errors.** `{"error": {"code", "field", "retryable", "message"}}`, or `{"errors": [...]}` when several fields fail (422). Brief checks run in order: destination, origin, dates, party, budget.

## HTTP operations

| Operation | Input | Success | Contracted failures |
| --- | --- | --- | --- |
| `POST /trips` | TripBrief | 201 Trip, `ETag: "1"`, `Location` | 400 `invalid_request`; 422 brief codes |
| `GET /trips/{id}` | — | 200 Trip + ETag | 404 |
| `PATCH /trips/{id}` | Merge patch + `If-Match` | 200 Trip, revision + 1 | 412 `stale_revision`; 428 missing If-Match; 422 |
| `DELETE /trips/{id}` | — | 204 (a repeat is also 204) | 404 |
| `POST /trips/{id}/runs` | `{trip_revision}` + `Idempotency-Key` header | 202 RunStatus (`queued`), `Location` | 422 missing key; 409 `idempotency_conflict` or `stale_revision` |
| `GET /runs/{id}` | — | 200 RunStatus | 404 |
| `GET /runs/{id}/events?after=N&limit=L` | Exclusive cursor, limit ≤ 100 | 200 `{events, next_after}` | 404; 410 `history_expired` |
| `GET /runs/{id}/stream` | `Last-Event-ID` (preferred) or `after` | SSE: `id: <seq>`, `event: run_event`, `data: <RunEvent>` | 404; 503 when too many streams |
| `POST /runs/{id}/cancel` | — | 200 RunStatus (idempotent) | 404 |
| `GET /runs/{id}/variants` | — | 200 VariantsResult | 409 `pending` (retryable) |
| `PUT /trips/{id}/selection` | `{run_id, variant_id, expected_revision}` (0 for the first save) | 200 `{trip_id, run_id, variant_id, revision}` | 409 `stale_revision` or `offer_expired`; 422 `invalid_request` (other trip, over cap) |
| `GET /trips/{id}/selection` | — | 200 saved snapshot + `expired_offer_ids` | 404 until selected |
| `POST /runs/{id}/policy-answers` | `{offer_id, question, scenario_time_local, scenario_zone?}` | 200 PolicyAnswer | 422; 503 `model_unavailable` |
| `GET /trips/{id}/export` | — | — | 501 `not_implemented` (Phase 2, **Proposed**) |

Health endpoints, outside `/api/v1`: `GET /healthz` checks the process only, and `GET /readyz` checks SQL connectivity and the schema. Unknown `/api/*` paths return a JSON 404. Every other path serves the UI, falling back to `index.html`.

Error codes: `outside_horizon`, `invalid_range`, `conflicting_dates`, `unsupported_destination`, `missing_origin`, `inconsistent_party`, `invalid_budget`, `invalid_request`, `stale_revision`, `idempotency_conflict`, `not_found`, `pending`, `history_expired`, `offer_expired`, `model_unavailable`, `not_implemented`.

## Example exchange

```http
POST /api/v1/trips
{"destination":"nyc","origin":"BOS","local_only":false,
 "dates":{"start":"2027-01-16","end":"2027-01-17"},
 "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
 "budget":{"currency":"USD","minor":120000},
 "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]}
→ 201  ETag: "1"

POST /api/v1/trips/{trip_id}/runs     Idempotency-Key: 7c1e…
{"trip_revision":1}
→ 202  {"run_id":"…","state":"queued","attempt":0,"last_event_seq":1,…}
```

The same brief ending on 2027-07-01 is rejected with `{"error":{"code":"outside_horizon","field":"dates.end","retryable":false}}`. Ending on 2027-06-30 is accepted. Sending both fixed and flexible dates gives `conflicting_dates`.

A public event, taken from the contract example `run-event__validation_passed` (illustrative sequence number; in a real worked-case run the validation stage finishes at seq 17):

```json
{"run_id":"00000000-0000-4000-8000-000000000001","seq":14,"version":1,"kind":"stage_finished",
 "stage":"validation","attempt":1,"at":"2026-12-13T20:00:03Z","duration_ms":118,
 "outcome":"passed","counts":{"feasible_variants":4},"reason_code":null,"evidence_ids":[]}
```

## Invariants the server enforces

1. **Cash total.** `cash_total_minor` is the sum of `party_total_minor` over cost lines with `included_in_cash: true`. A hold line has `price_label: refundable_hold` and `included_in_cash: false`, and is summed in `holds_total_minor`. A mandatory fee itemised under its parent carries `parent_line_id` and is counted once.
2. **Labels.** Exactly `value`, `balanced`, `flexible_comfort`, `interest_led`, in that order, with ranks 1..n. The published labels plus `missing_labels` cover each label exactly once. Every pair of variants differs in `offer_ids` or `stop_ids`. Missing reasons are `over_cap`, `infeasible`, `insufficient_evidence`, `no_distinct_choice` and `no_refundable_lodging`.
3. **Cost line order.** `party_total_minor` ascending, then `checked_at` descending, then `offer_id` ascending.
4. **Horizon (D01).** Trip start ≥ today, and trip end ≤ the last day of the second calendar quarter after today's quarter, in New York local time.
5. **Dates.** Days are inclusive, so a two-day stay has one hotel night. For flexible dates, `1 ≤ days ≤ latest − earliest + 1`.
6. **Party.** `adults ≥ 1`, `1 ≤ rooms ≤ adults` (`rooms = 0` only for local-only trips), and one age band per child (`0-1`, `2-5`, `6-12` or `13-17`).
7. **Events.** `seq` starts at 1 (`run_queued`, written with the run) and strictly increases. No event follows a terminal one (`run_completed`, `run_failed`, `run_canceled`). The final event and the result commit in one transaction. Polling and SSE return the same envelope, with allowlisted fields only.
8. **Idempotency.** The same key and body give the same run. The same key with a different body gives 409. Records are kept 24 h.
9. **Concurrency.** Trip edits use ETag/If-Match. Selections use `expected_revision`.
10. **Immutability.** A completed result never changes. A later offer version affects only new runs, and a saved selection keeps its amounts.

## Storage

```mermaid
erDiagram
    OWNER ||--o{ TRIP : owns
    TRIP ||--o{ RUN : requests
    RUN ||--o{ RUN_EVENT : records
    RUN ||--o{ VARIANT : publishes
    RUN ||--o{ RUN_EVIDENCE : used
    TRIP ||--o| SELECTION : saves
    VARIANT ||--o| SELECTION : chosen
    OFFER ||--o{ CLAUSE : governed_by
    SOURCE_VERSION ||--o{ OFFER : supports
    PLACE ||--o{ ROUTE_LEG : connects
    OWNER ||--o{ IDEMPOTENCY_RECORD : keys
```

The schema is a single migration, `migrations/0001_core.sql`, with 14 tables: `owner`, `trip`, `run`, `run_event`, `source_version`, `place`, `route_leg`, `offer`, `clause`, `variant`, `selection`, `registry_release`, `run_evidence` and `idempotency_record`. Phase 1A stores the full Variant wire object in `variant.payload`, and `missing_labels`, `warnings` and `model` in `run.result`. Table-by-table constraints, the lease columns and the claim and commit protocol are described in [architecture](architecture.md#storage) and [architecture: job queue](architecture.md#job-queue).

**Proposed** for later releases: ordered additive migrations with a restore check before any destructive change, OIDC-backed owners instead of the single local owner, and retention schedules for private trips and event history.
