# 001 · NYC family weekend (Phase 1A contract)

Status: W01 contract, 2026-12-13. Machine-readable contract: `contracts/openapi.yaml`, `contracts/schemas/*.schema.json`, examples in `contracts/examples/`. Validator: `cd contracts && uv run python validate.py`. Seam names come from `specs/000-interfaces.md` §4; the product source is `docs/product.md`.

## 1 · Requirements covered

| ID | Contract surface | Schema / example |
| --- | --- | --- |
| TP-01 | `POST /api/v1/trips`, `GET/PATCH /trips/{id}`: destination, origin or local-only, fixed **xor** flexible dates, party age bands and rooms, cash cap | `trip-brief`, `trip`, `trip-patch`; `trip-brief__january_family`, `__flexible_dates`, `__local_only` |
| TP-02 | `required` / `preferred` / `interests` arrays; exclusions with one-line reason; trade-offs per variant; blank origin → `missing_origin` | `trip-brief`, `variants-result` (`exclusions`, `tradeoffs`) |
| TP-03 | Cost lines: type, party total, price label, local expiry and zone, supplier link, inclusion in cash, holds outside cash | `variants-result#/$defs/cost_line` |
| TP-04 | Day rows: local and UTC times, zone, duration, kind (visit/meal/travel/buffer/rest), reference, source, maps link | `variants-result#/$defs/day_row` |
| TP-05 | Up to four labeled variants, one reason per missing label, select / save / reload with revision | `variants-result`, `selection-request`, `selection-response` |
| TP-06 | `POST /runs/{id}/policy-answers`: quote, section, local cutoff, penalty; unknown / conflict / needs_input | `policy-question`, `policy-answer` |
| TP-13 | Run admission, status, JSON event page, SSE stream, cancel; public event schema v1 | `run-request`, `run-status`, `run-event`, `events-page` |

TP-07 to TP-12 are out of scope here (see §7); export is a Phase 2 stub in the OpenAPI file.

## 2 · Actors

- **Traveler** (session owner): creates and edits the brief, starts runs, watches the timeline, compares, selects, asks policy questions.
- **API** (W03b): validates, owns idempotency and concurrency, scopes every read to the owner, streams events.
- **Worker** (W02c): claims runs, emits lifecycle events, commits variants and the terminal event together.
- **Evaluator** (W06a): reads the same public payloads over HTTP; distinguishes `unknown` from `conflict`.

## 3 · Inputs and outputs

| Operation | Input | Success output | Contracted failures |
| --- | --- | --- | --- |
| `POST /trips` | TripBrief | 201 Trip, `ETag: "1"`, `Location` | 400 `invalid_request`; 422 brief codes (§5) |
| `GET /trips/{id}` | — | 200 Trip + ETag | 404 |
| `PATCH /trips/{id}` | merge patch + `If-Match` | 200 Trip, revision + 1 | 412 `stale_revision`; 428 missing If-Match; 422 |
| `DELETE /trips/{id}` | — | 204 (repeat is 204) | 404 |
| `POST /trips/{id}/runs` | `{trip_revision}` + `Idempotency-Key` | 202 RunStatus (`queued`), `Location` | 400 missing key; 409 `idempotency_conflict` / `stale_revision` |
| `GET /runs/{id}` | — | 200 RunStatus | 404 |
| `GET /runs/{id}/events?after=N&limit=L` | exclusive cursor, limit ≤ 100 | 200 EventsPage | 404; 410 `history_expired` |
| `GET /runs/{id}/stream` | `Last-Event-ID` (preferred) or `after` | SSE: `id:<seq>`, `event: run_event`, `data:<RunEvent>` | 404; 410 |
| `POST /runs/{id}/cancel` | — | 200 RunStatus (idempotent) | 404 |
| `GET /runs/{id}/variants` | — | 200 VariantsResult | 409 `pending` (retryable) |
| `PUT /trips/{id}/selection` | `{run_id, variant_id, expected_revision}` | 200 `{trip_id, run_id, variant_id, revision}` | 409 `stale_revision` / `offer_expired`; 422 `invalid_request` (other trip, over cap) |
| `GET /trips/{id}/selection` | — | 200 saved snapshot + `expired_offer_ids` | 404 until selected |
| `POST /runs/{id}/policy-answers` | PolicyQuestion | 200 PolicyAnswer | 422; 503 `model_unavailable` |
| `GET /trips/{id}/export` | — | Phase 2 | 501 `not_implemented` in Phase 1A |

Every error body is `{"error":{code, field, retryable, message?}}` or, for several fields, `{"errors":[…]}`.

## 4 · Invariants

1. **Money**: every amount is a signed integer in minor units (`*_minor`) with a `currency`; Phase 1A is USD only. A budget currency other than the destination currency is `invalid_budget` (`budget.currency`).
2. **Cash total**: `cash_total_minor` = sum of `party_total_minor` over cost lines with `included_in_cash: true`. A `hold` line always has `price_label: refundable_hold` and `included_in_cash: false` and is summed in `holds_total_minor`. An itemized mandatory fee already included in its parent carries `parent_line_id` and is counted once.
3. **Horizon (D01)**: the last eligible day is the last day of the second quarter after the quarter containing *today* in the destination's local calendar (`America/New_York`). With the fixture clock `2026-12-13T15:00:00-05:00` it is **2027-06-30**. Trip start (or `earliest`) must be ≥ today; trip end (or `latest`) must be ≤ the last eligible day. The JSON Schema cannot know today, so the server runs the semantic check (`check_brief` in `contracts/validate.py`, `tp_domain::validate_brief` in Rust).
4. **Dates**: fixed `{start, end}` or flexible `{earliest, latest, days}`, never both. Days are inclusive (arrival and departure both count); a two-day stay has one hotel night. `end ≥ start`; for flexible, `1 ≤ days ≤ latest − earliest + 1`.
5. **Party**: `adults ≥ 1`, `1 ≤ rooms ≤ adults`, one `child_age_bands` entry per child (`0-1 | 2-5 | 6-12 | 13-17`). Every quote covers the whole party.
6. **Origin**: required unless `local_only: true`.
7. **Labels** (000 §3): exactly `value`, `balanced`, `flexible_comfort`, `interest_led`, in that stable order; ranks are 1..n in that order. Present labels plus `missing_labels` cover each label exactly once. Each pair of variants differs in `offer_ids` or `stop_ids`. Selection rule: value = min cash; balanced = min `cash_usd + transfer_minutes`; flexible_comfort = refundable lodging with a supported clause, min cash; interest_led = max summed `interest_score`, then min cash; ties → fresher `checked_at`, then lexicographic offer IDs. Over-cap combinations are excluded; a label with no remaining choice gets `reason_code: over_cap` (or `infeasible`, `insufficient_evidence`, `no_distinct_choice`, `no_refundable_lodging`).
8. **Cost line order**: `party_total_minor` ascending, `checked_at` descending, `offer_id` ascending.
9. **Times**: instants are RFC 3339 UTC with `Z`; civil times are `YYYY-MM-DDTHH:MM` plus an IANA zone. `duration_min` is derived from `end_utc − start_utc` (DST-safe).
10. **Events**: `seq` starts at 1 (`run_queued`, written with the run) and strictly increases per run. Polling and SSE carry the identical envelope. Only allowlisted public fields exist (`additionalProperties: false`): no prompts, deliberation, raw provider payloads or private traveler fields. No event follows a terminal event (`run_completed | run_failed | run_canceled`). The final event and the result commit in one transaction.
11. **Idempotency**: same `Idempotency-Key` + same body hash → same run (202, same `run_id`); same key + different body → 409 `idempotency_conflict`. Records are kept ≥ 24 h.
12. **Owner scope**: inaccessible resources return 404 `not_found`, never 403.
13. **Immutability**: a completed result and its variants never change; a later offer version (e.g. `off-hotel-flex` v2 with a USD 20 resort fee → 107500) affects only new runs; a saved selection keeps its amounts.

## 5 · Brief validation codes (HTTP 422)

| Code | Field | Trigger |
| --- | --- | --- |
| `outside_horizon` | `dates.end` / `dates.latest` | after the last eligible day (2027-06-30 for the fixture clock) |
| `outside_horizon` | `dates.start` / `dates.earliest` | before today |
| `invalid_range` | `dates.end` / `dates.latest` / `dates.days` | end before start; days not fitting the window |
| `conflicting_dates` | `dates` | fixed and flexible keys both present (also fails the schema `oneOf`) |
| `missing_origin` | `origin` | blank or absent origin and `local_only` not true |
| `unsupported_destination` | `destination` | anything other than `nyc` in Phase 1A |
| `inconsistent_party` | `party.adults` / `party.rooms` | zero adults; rooms > adults |
| `invalid_budget` | `budget.minor` / `budget.currency` | non-positive cap; currency ≠ destination currency |

All are `retryable: false`. Several failures return `{"errors":[…]}` in check order (destination, origin, dates, party, budget).

## 6 · Worked examples (fixture clock 2026-12-13, USD, party of 2 adults + 1 child aged 6-12, 1 room)

- **Accepted**: `trip-brief__january_family` (BOS → NYC, 2027-01-16..17, cap 120000) → 201, revision 1.
- **Rejected**: same brief ending 2027-07-01 → `{"error":{"code":"outside_horizon","field":"dates.end","retryable":false}}`. Ending 2027-06-30 is accepted.
- **Rejected**: both fixed and flexible dates → `conflicting_dates` on `dates`.
- **Completed run** (`variants-result__completed_four`): value 99500 (air 45000 + std room 26000 + meals 15000 + subway 6000 + museum 7500), balanced 102500 (car 9000), flexible_comfort 105500 (refundable room 32000, plus a 10000 refundable hold in `holds_total_minor`, excluded from cash), interest_led 111500 (museum program 19500). Each variant excludes `pl-museum-annex` with "Step-free entry unverified."
- **Cap 100000** (`variants-result__cap_1000_value_only`): only value; balanced, flexible_comfort and interest_led each `over_cap`; warning `binding_cap` invites editing the cap and starting a new run.
- **Lifecycle**: `run-event__validation_passed` is the docs/contracts.md event (seq 14, SSE id 14, `counts.feasible_variants: 4`).
- **Policy** on `off-hotel-flex`, clause `cl-hotel-flex-cancel`, section "Cancellation · refundable room", cutoff `2027-01-15T18:00` America/New_York: at 17:59 → `supported`, `penalty_minor: 0`; at 18:00 → `supported`, `penalty_minor: 32000`. `off-hotel-std` has no clause → `unknown`, display "Unknown", `reason: no_terms_for_rate`.
- **Day 1 excerpt**: 09:30–10:30 museum (60), 10:30–10:45 buffer (15), 10:45–11:05 train (20), 11:05–11:50 vegetarian lunch (45), 11:50–12:20 rest (30); UTC = local + 5 h in January.

## 7 · Exclusions

Not contracted in W01: TP-07 catalog browsing, TP-08 forecasts/alerts, TP-09 UI behavior, TP-10 points, TP-11 European packs, TP-12 export (stub returning 501), authentication flows (local loopback session only), the fixture file formats (000 §3, owned by W02a) and SQL storage (W02b). Source IDs in examples (`src-offers-v1`, `src-places-v1`, `src-routes-v1`) and route IDs (`rt-…`) are illustrative until W02a publishes the fixture registry.

## 8 · Failure states

| State | Contract |
| --- | --- |
| Brief invalid | 422 with field-level codes (§5); entries are retained by the client. |
| Stale edit / selection | 412 (trip If-Match) or 409 `stale_revision` (run admission, selection). |
| Duplicate submission | 202 with the same run; changed body → 409 `idempotency_conflict`. |
| Result not ready | 409 `pending`, `retryable: true`; poll `GET /runs/{id}` with `retry_after_ms`, at most every 5 s. |
| Run failed | RunStatus `state: failed` with `error_code`; terminal `run_failed` event; no variants. |
| Run canceled | `state: canceled`, terminal `run_canceled` event; cancel is idempotent. |
| Zero feasible plans | `state: completed`, `variants: []`, four `missing_labels` with reasons. |
| Model unavailable | Variants carry `fallback: true`, `model.outcome` ≠ `ok`; policy answers fall back to the deterministic clause rule, else 503 `model_unavailable`. |
| Missing / contradictory terms | 200 PolicyAnswer `unknown` / `conflict`, display "Unknown", reasons distinct. |
| Expired history | 410 `history_expired` with `summary_url`; RunStatus `history_expired: true`. |
| Expired offer at selection | 409 `offer_expired`; GET selection lists `expired_offer_ids` without repricing. |

## 9 · Acceptance checks

Run `cd contracts && uv run python validate.py` and `uv run pytest -q` (evidence in `evidence/W01/`).

1. Every schema passes the draft 2020-12 metaschema; every `$ref` in `openapi.yaml` and `schemas/` resolves; every `externalValue` file exists; all 14 API-surface operations are present with unique operationIds.
2. Every `examples/valid/*` passes its schema and semantic checks; every `examples/invalid/*` is rejected exactly as declared in `examples/expected.json` (schema, semantic, or both, with the expected code and field).
3. January trip accepted; 2027-07-01 rejected with `outside_horizon` on `dates.end`; 2027-06-30 accepted; conflicting dates rejected; missing origin without `local_only` rejected.
4. Worked totals 99500 / 102500 / 105500 / 111500 with a 10000 hold excluded from cash; cap 100000 leaves only value with three `over_cap` reasons; label coverage is exact.
5. Policy answers: 17:59 → 0, 18:00 → 32000, standard rate → unknown.
6. A private field (e.g. `prompt`) on an event fails the event schema.

Downstream packets consume these files unchanged: W02b stores the TripBrief and Variant payloads as JSON; W03b serves them and should validate responses against the schemas in tests; W03d generates client types from `openapi.yaml`; W06a asserts the examples over HTTP.
