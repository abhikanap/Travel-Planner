# 000 · Shared interfaces for parallel work packets

This file is the seam between packets built in parallel. It turns the handbook (`docs/*.md`) into concrete names. If a packet must change anything here, it says so in its report; the integrator updates this file. Wire shapes are `snake_case` JSON. Money is integer minor units (`*_minor`) plus `currency`. Instants are RFC 3339 UTC; civil times are `YYYY-MM-DDTHH:MM` plus an IANA zone.

## 1 · Repository layout and ownership

| Path | Owner packet | Notes |
| --- | --- | --- |
| `specs/001-nyc-family-weekend.md`, `contracts/` | W01 contracts | OpenAPI 3.1 `contracts/openapi.yaml`, JSON Schemas `contracts/schemas/*.schema.json`, examples `contracts/examples/{valid,invalid}/*.json`, validator `contracts/validate.py` |
| `fixtures/nyc/v1/`, `registry/` | W02a fixtures | Seed catalog (section 3), manifests and digest tool `tools/manifest.py` |
| `crates/domain` (`tp_domain`) | W03a domain | Pure logic, no I/O except `Catalog::load(dir)` |
| `migrations/`, `crates/store` (`tp_store`) modules `db`, `seed`, `trips`, `runs`, `events`, `selection` | W02b store | SQL migrations, seed loader, CRUD |
| `crates/store` module `jobs`, `crates/worker` | W02c worker | Lease, heartbeat, fenced commit, sweeper, pipeline |
| `crates/api` | W03b api | Axum HTTP + SSE, serves `apps/web/dist` at `/` |
| `crates/adapters` (`tp_adapters`) | W03c model | `ModelPort`, fixture replay, local Codex |
| `apps/web` | W03d web | React + TypeScript + Vite |
| `evals/` | W06a eval | Python pytest runner over HTTP |
| `e2e/`, `ops/`, `Dockerfile`, compose services | W05a e2e | Images, full-stack Compose, Playwright |
| `progress.md`, `Ideation.md`, `docs/`, this file, root `Cargo.toml`, `Makefile` | integrator | Packets append Makefile targets only for their own area and note them in the report |

## 2 · Domain API (`tp_domain`)

```rust
pub fn horizon_last_day(today_local: NaiveDate) -> NaiveDate;          // D01: last day of 2nd following quarter
pub fn validate_brief(b: &TripBrief, today_local: NaiveDate) -> Result<NormalizedTrip, Vec<FieldError>>;
pub fn plan(cat: &Catalog, trip: &NormalizedTrip, opts: &PlanOptions) -> PlanOutcome;
pub fn answer_policy(cat: &Catalog, q: &PolicyQuestion) -> PolicyAnswer;
impl Catalog { pub fn load(dir: &Path) -> anyhow::Result<Catalog>; }
```

`PlanOutcome` carries `variants: Vec<Variant>`, `missing_labels: Vec<MissingLabel>`, `exclusions`, and `stage_counts` (per stage: accepted, excluded, candidates) so the worker can emit events. Optional `PlanOptions.model_ranking` lets a validated model proposal reorder candidates; Rust recomputes feasibility afterwards.

Clock for the worked case: `2026-12-13T15:00:00-05:00`, zone `America/New_York`. Horizon: 2026-12-13 → last eligible day **2027-06-30**; `2027-07-01` is rejected.

## 3 · Fixture files (`fixtures/nyc/v1/`)

All files are JSON arrays unless noted. Every record has `id` and `source_id` (→ `sources.json`) unless noted.

- `manifest.json` (object): `{id:"nyc-offers/v1", clock, timezone:"America/New_York", currency:"USD", files:{"offers.json":"<sha256>",...}, digest}`
- `sources.json`: `{id, uri, publisher, captured_at, effective_from, effective_to, rights:"project-authored", content_sha256, locator}`
- `offers.json`: `{id, version, provider, kind, title, party_total_minor, currency, price_label, checked_at, expires_at, local_zone, supplier_url, included_in_cash, parent_offer_id, terms_version_id, dates:{start,end}, party:{adults,children,rooms}, attributes:{...}, source_id}`
  - `kind`: `transport | lodging | meals | admissions | transfers | mandatory_fee | hold`
  - `price_label`: `quote | estimate | refundable_hold`
  - `attributes` (all optional): `refundable` (bool|null), `comfort` (0–5), `transfer_minutes` (party round-trip minutes), `interest_tags` ([..]), `interest_score` (int), `place_id`, `depart_local`, `arrive_local`, `airport`
- `places.json`: `{id, name, borough, category, setting, duration_min, reservation, cost_basis, cost_minor, step_free, dietary, pet_friendly, opening:[{date,open,close}], timed_entry, lat, lon, review_based, photo:{file,credit,alt,licence}|null, maps_query, source_id}`
  - `category`: `museum | restaurant | show | outdoor | theme_park | occasion`; `setting`: `indoor | outdoor | mixed`; `reservation`: `required | not_required | unknown`; `step_free`: true/false/null (null = unknown)
- `routes.json`: `{id, from_place, to_place, mode, minutes, step_free, available, source_id}`; `mode`: `subway | walk | car | ferry | bus | air`
- `clauses.json`: `{id, offer_id, offer_version, source_version_id, section, text, kind:"cancellation", cutoff_local, cutoff_zone, penalty_before_minor, penalty_after_minor, currency, conflict_group}`
- Optional for W04 breadth: `notices.json`, `forecast.json`, `contacts.json`, `scenarios/*.json` (borough cases).

### Additions merged from W02a (2026-12-13)

Edit `fixtures/nyc/generate_v1.py`, then `make fixtures`; never hand-edit the JSON. Additions to the format above: `revisions/off-hotel-flex-v2.json` (offer v2, `mandatory_fee` offer `off-fee-hotel-flex-resort` 2000 with parent `off-hotel-flex`, clause `cl-hotel-flex-cancel-v2`, `replaces` list); place `kind` (`poi | airport | lodging | terminal`, non-poi has `category:null`), `dietary:null` = no evidence, optional `last_entry`, `interest_tags`, `meal_slots`, `rest_spot`, `weather_alternative`; route `buffer_min`/`buffer_note`, ferry `departures_local`/`boarding_buffer_min`, `unavailable_reason`; offer attributes `max_occupancy`, `rate_class`, `bags_included`, `return_depart_local`, `return_arrive_local`; `notices.json` mixes `type: feed|notice`; `forecast.json` mixes `type: daily|seasonal`. Search membership: an offer joins a search only when `dates` and `party` match the brief exactly; mandatory fees add to their parent; lodging with `max_occupancy` below party size is excluded. Borough scenarios (`scenarios/*.json`) use other dates so they never enter the worked-case search. Proposed blocking reason codes: `last_entry_conflict`, `required_evidence_missing`, `accessible_leg_unavailable`, `departure_buffer_missed`, `over_cap`. Required tags in use: `vegetarian_lunch`, `vegetarian_dinner`, `step_free`.

### Worked case seed (must exist with these IDs and amounts — party totals, USD)

| id | kind | total | notes |
| --- | --- | ---: | --- |
| `off-air-bos-jfk` | transport | 450.00 | depart BOS 2027-01-16 06:00, arrive JFK 07:30; return JFK 2027-01-17 18:00 |
| `off-hotel-std` | lodging | 260.00 | one night incl. fees; `refundable:null`; **no clause** (policy → unknown) |
| `off-hotel-flex` | lodging | 320.00 | `refundable:true`, comfort 4, clause `cl-hotel-flex-cancel` |
| `off-hold-flex` | hold | 100.00 | `refundable_hold`, `included_in_cash:false`, `parent_offer_id:"off-hotel-flex"` |
| `off-meals-family` | meals | 150.00 | `estimate` |
| `off-transfer-subway` | transfers | 60.00 | `transfer_minutes:90` |
| `off-transfer-car` | transfers | 90.00 | `transfer_minutes:40` |
| `off-adm-museum` | admissions | 75.00 | `interest_score:1`, place `pl-museum-main` |
| `off-adm-museum-program` | admissions | 195.00 | `interest_score:2`, place `pl-museum-main` |

Clause `cl-hotel-flex-cancel`, section **“Cancellation · refundable room”**, text “Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night charge is retained.” `cutoff_local:"2027-01-15T18:00"`, penalty 0 before, 32000 at/after.

Place `pl-museum-main` (Manhattan, step-free true, timed entry 09:30), `pl-museum-annex` (step-free **null** → excluded when step-free is required), a vegetarian lunch place, and routes such that the day reproduces the product excerpt (09:30 museum 60 min, 15 min buffer, 20 min train, 45 min lunch, 30 min rest).

### Label selection rule (deterministic, stable label order)

Enumerate one offer per kind among transport, lodging, meals, transfers, admissions. Exclude over-cap and ineligible combinations. Then, in order, pick the best remaining distinct combination:

1. **value** — minimum cash total.
2. **balanced** — minimum `cash_total_usd + transfer_minutes` (USD 1 per minute).
3. **flexible_comfort** — lodging must be `refundable:true` with a supported clause; minimum cash.
4. **interest_led** — maximum summed `interest_score`; then minimum cash.

Ties: fresher `checked_at`, then lexicographic offer IDs. Expected: **99500 / 102500 / 105500 / 111500**. At cap 100000 only value remains; the others get `reason_code:"over_cap"`. Holds never count in `cash_total_minor`. A later `off-hotel-flex` version 2 with a 20.00 mandatory resort fee gives 107500 for a new run; saved selections keep old amounts.

## 4 · Wire shapes (formalized by W01 in `contracts/`)

**TripBrief** (`POST /api/v1/trips`)
```json
{"destination":"nyc","origin":"BOS","local_only":false,
 "dates":{"start":"2027-01-16","end":"2027-01-17"},
 "party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},
 "budget":{"currency":"USD","minor":120000},
 "required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]}
```
Flexible dates use `{"earliest","latest","days"}` instead of `{"start","end"}`; both at once → `conflicting_dates`.

**Error envelope**: `{"error":{"code","field","retryable","message"}}`, or `{"errors":[...]}` for several fields (HTTP 422). Codes: `outside_horizon, invalid_range, conflicting_dates, unsupported_destination, missing_origin, inconsistent_party, invalid_budget, stale_revision, idempotency_conflict, not_found, pending`.

**Run status** (`GET /runs/{id}`): `{run_id, trip_id, state: queued|running|completed|failed|canceled, stage, attempt, last_event_seq, error_code, result_url}`

**Event** (`GET /runs/{id}/events?after=N`, SSE `id:` = seq):
```json
{"run_id":"…","seq":14,"version":1,"kind":"stage_finished","stage":"validation","attempt":1,
 "at":"2026-12-13T20:00:03Z","duration_ms":118,"outcome":"passed","counts":{"feasible_variants":4},
 "reason_code":null,"evidence_ids":[]}
```
`kind`: `run_queued | stage_started | stage_finished | tool_finished | run_completed | run_failed | run_canceled`. `stage`: `brief | research | eligibility | scheduling | model_proposal | validation | publication`. Page: `{events:[...], next_after}`.

**Variants** (`GET /runs/{id}/variants`): `{run_id, variants:[Variant], missing_labels:[{label, reason_code, reason}], warnings:[], model:{profile, outcome, model_id}}`.
`Variant`: `{variant_id, label, rank, cash_total_minor, holds_total_minor, currency, offer_ids, stop_ids, cost_lines:[CostLine], days:[{date, borough, rows:[DayRow]}], tradeoffs:[{key, text}], exclusions:[{item_id, reason}], fallback}`.
`CostLine`: `{line_id, offer_id, type, title, party_total_minor, currency, price_label, checked_at, expires_at, local_zone, supplier_url, included_in_cash, parent_line_id}`.
`DayRow`: `{start_local, end_local, timezone, start_utc, end_utc, duration_min, kind: visit|meal|travel|buffer|rest, title, ref_id, source_id, maps_url}`.

**Selection** (`PUT /trips/{id}/selection`): `{run_id, variant_id, expected_revision}` → `{trip_id, run_id, variant_id, revision}`.

**Policy answer** (`POST /runs/{id}/policy-answers`): request `{offer_id, question, scenario_time_local}` → `{status: supported|unknown|conflict|needs_input, display, penalty_minor, currency, cutoff_local, cutoff_zone, section, quote, clause_ids, reason}`.

### Contract decisions merged from W01 (2026-12-13)

`contracts/` is now the authority for wire shapes; this section only lists what differs from the text above. Extra error codes: `invalid_request` (422; malformed body, missing header, mismatched run/trip, over-cap selection), `history_expired` (410), `offer_expired` (409), `model_unavailable` (503), `not_implemented` (501, export). Run admission returns `202` RunStatus. ETag is the quoted revision (`"1"`); missing If-Match → 428; trip revision mismatch at admission → 409 `stale_revision`. `missing_labels.reason_code` ∈ `over_cap | infeasible | insufficient_evidence | no_distinct_choice | no_refundable_lodging`. `model.outcome` ∈ `ok | timeout | throttled | unavailable | refused | invalid_output | abstained | not_called`. Event `outcome` ∈ `passed | failed | partial | retrying | skipped | fallback | canceled | completed | null`; optional `span_id`, `parent_span`, `tool` (required for `tool_finished`); `stage` null for `run_queued`. Party: `rooms ≤ adults`; `rooms = 0` only when `local_only` (integrator decision). Brief checks run in order destination, origin, dates, party, budget; start before today → `outside_horizon@dates.start`; currency ≠ USD → `invalid_budget@budget.currency`.

### Domain decisions merged from W03a (2026-12-13)

`PlanOptions{run_seed, model_ranking, now, offer_versions, max_candidates}`; `PlanOutcome` adds `warnings`, `candidates` (model input), `model_notes`, `searched_starts`. Revisions are opt-in: `Catalog::with_revisions()` for a new run that should see later quotes. A fee or hold attaches only when its `parent_offer_version` matches. A version without clauses inherits the latest earlier version's clauses. Missing-label mapping: duplicates only → `no_distinct_choice`; no refundable room with supported terms → `no_refundable_lodging`; nothing feasible with a required-evidence exclusion → `insufficient_evidence`; else `infeasible`. Exclusion `reason_code` ∈ `required_evidence_missing | required_condition_unmet | over_occupancy | quote_expired | currency_mismatch`; offers whose dates/party don't match are silently out of the search. `variant_id` is a deterministic UUID-shaped hash; `line_id = ln-<offer_id>`. **Candidate IDs are `cand-<12 hex>` hashes**: the worker builds model input from `PlanOutcome.candidates`, and replays are recorded from that real input (supersedes the readable IDs in the W03c note). Not yet modelled: ferry departures/boarding buffers, the last-entry/accessible-leg/departure-buffer reason codes (they surface as `warnings[unschedulable_combinations]`), more than one optional stop per day. (Multi-leg chains between stops, once only direct routes: now modelled, see the W04c note below.)

### Domain decisions merged from W04c (2026-12-13): multi-stop day chains

- **Path rule** (`tp_domain::paths`, called from `Ctx::path` in `schedule.rs`): between two consecutive stops the direct route is used when one exists. Otherwise the planner searches for a chain of at most `paths::MAX_LEGS` = 3 legs through intermediate places. Each leg is a route accepted by `Ctx::route`, so availability, step-free and any later leg-eligibility rules apply to every leg. Intermediates are catalog places that are not excluded, and no place is used twice. Cost is elapsed minutes (each leg's buffer, default 15, plus its travel minutes). Ties break on fewer legs, then on the route-ID sequence (lexicographic), so the same input gives a byte-identical schedule. Every leg gets its own buffer row and travel row.
- **Lunch before a fixed slot**: when no lunch fits after the anchor (the admission's place) on its day, the builder tries lunch first, starting from the day's cursor before the anchor, and then the chain into the anchor's slot. An intermediate point of interest on that chain becomes a visit only when the trip asks for its category (interest or preference) and it is free, needs no reservation, and keeps the anchor reachable. Otherwise it is a pass-through leg. When the anchor's slot is later than the arrival, the final legs leave as late as possible. A wait of at least 30 min becomes an unscheduled rest row at the previous stop (at that place if it is open, else unlocated), and the day's general rest step is then skipped.
- **Required vs preferred**: a required vegetarian lunch that cannot be placed inside the place's opening window makes the combination infeasible and is never dropped. When no chain of ≤3 legs links any candidate lunch place with the anchor, the reason says so ("no route of at most 3 legs links a vegetarian lunch place with <anchor>"). A preferred lunch becomes a trade-off, as before.
- Rest-spot detours still use direct routes only. Eval case `gold-bk-veg-lunch` now passes (xfail removed): cafe 11:00–11:50, then walk to the park (a visit, because the trip prefers outdoor), rest, then train to the lantern at 17:00; value 15 500 with offers `off-bk-meals, off-bk-transfer-subway, off-bk-adm-lantern`. Tests: `crates/domain/tests/multistop.rs`.

### W04b decision merged (2026-12-13): leg eligibility

Module `tp_domain::access`. A route with `available: false` is never used for any trip. When `step_free` is **required**, only routes with `step_free: true` qualify (`null` is not a guarantee). The first stop of a day is approached from a non-POI place (lodging, terminal, airport): if the catalog lists approach legs into it, at least one must qualify, else the stop cannot open the day (if it is the admission anchor, the combination is unschedulable). If the only step-free approach is unavailable, the failure is `accessible_leg_unavailable` with `ref_ids [route_id, place_id]` and the route's `unavailable_reason` in the explanation. No approach legs on file → no constraint. With no feasible combination this surfaces as `PlanOutcome.blocking[{reason_code, ref_ids, explanation}]` (domain only) and a wire warning `{code: accessible_leg_unavailable, item_id: route_id, message}`; missing labels stay `infeasible` (not `insufficient_evidence`). When `step_free` is only **preferred**, the non-step-free approach is used and a `step_free` trade-off names the unavailable step-free route and the route used. Approach legs are checked, not drawn as rows, so existing day schedules are unchanged.
### W04e3 decision merged (2026-12-13): known unmet conditions vs missing evidence

A place whose required condition is **known false** (`step_free: false`, `pet_friendly: false`, a restaurant with `dietary` on file but no `vegetarian`/`vegan` when a vegetarian meal is required) is excluded with `required_condition_unmet`; the reason names the condition and value (e.g. `No step-free entry (step_free: false)`). Unknown evidence (`null`, empty `dietary`) stays `required_evidence_missing`. When every searched start fails because a required offer kind has no eligible offer, and every candidate of that kind (matching dates and party) was excluded with `required_condition_unmet`, the planner sets `PlanOutcome.blocking[{reason_code: required_condition_unmet, ref_ids: <place IDs, else offer IDs>, explanation}]`, a wire warning with the same code (`item_id` = first ref) and `missing_labels` `infeasible` whose reason quotes the explanation; unknown evidence on unrelated items no longer turns this into `insufficient_evidence`. **Mixed**: if any candidate of that kind was excluded for missing evidence, the labels are `insufficient_evidence` (the gap could be closed by evidence). Failures at the scheduling stage keep the W03a mapping. Eval case `gold-si-step-free` now passes (xfail removed). Tests: `crates/domain/tests/conditions.rs`.
### W04a decision merged (2026-12-13): scheduled departures

`Route` gains `departures_local` (`HH:MM` or local datetimes), `boarding_buffer_min` and `last_departure_note` (serde defaults). Logic lives in `tp_domain::transit`. A leg on a route with `departures_local` waits for the next departure that leaves at least `boarding_buffer_min` after arrival at the terminal (arriving exactly at departure − buffer boards); a boarding `buffer` row ends at the departure and the `travel` row starts at it. A stop reached through such a crossing gets the outbound crossing (latest departure that still reaches the stop by its earliest start, else the first one after the day start; the day starts at the near terminal, the lodging leg is not modelled) and the return crossing after the day's last stop. Access legs next to a crossing carry no generic stop buffer (the boarding buffer is the slack); a placeless rest that would cost the only remaining crossing is dropped with a `slow_pace` trade-off. No departure left → the combination is infeasible with `departure_buffer_missed`, ref IDs `[return route, access leg, stop]`; the return is never dropped. Schedule failures carry a structured block encoded as `"<message> [<code>: a, b, c]"` (`transit::Blocking::{encode,decode}`); the planner adds a `warnings[]` entry with `code` = the reason code, `item_id` = the first ref and the message ending `(refs: …)`, next to the existing `unschedulable_combinations` warning. `missing_labels.reason_code` stays `infeasible`.

### W04e2 decision merged (2026-12-13): dated ticket sessions

Module `tp_domain::sessions`. An admission offer's `attributes.session_local` (`YYYY-MM-DDTHH:MM`, venue local time; kept in `OfferAttributes::extra`) is a dated timed entry: `build_schedule` anchors a copy of the admission's place whose `timed_entry` is that session, so the visit is placed only on the session date and starts exactly at the session time (title "… visit within its reserved window"). A session date outside the trip's days → the combination is unschedulable with "<place> ticket session <date time> is outside the trip dates <start> to <end>"; a session that cannot be reached in time (day start, arrival, earlier legs, opening hours, day end) → "<place> ticket session <date time> cannot be reached in time …", except when the place's own timed entry already equals the session time, which keeps the generic "cannot be visited within its opening or timed-entry window" text. These are plain reasons (no `Blocking` code); they surface as `warnings[unschedulable_combinations]` and `missing_labels.reason_code = infeasible`. Undated admissions are unchanged, and every other fixture scenario plans byte-identically (checked by dumping all 26 scenario plans before/after). Eval case `gold-bx-weekend` now passes (xfail removed): value 105 500 with the orchid visit Sunday 2027-04-25 11:00–12:15, balanced 110 000 with the wildlife visit Sunday 10:00–13:00. Tests: `crates/domain/tests/sessions.rs`.
### W04e1 decision merged (2026-12-13): evening timed entries

Module `tp_domain::schedule::evening`. The default day window still ends at 20:00 (`DAY_END`) for every untimed stop, so all other schedules are byte-identical. A stop with a **timed entry** may run past 20:00 when the stop **and** the return to lodging end by `EVENING_HARD_END` = 23:00 local (inclusive). The extension applies only when the day's end is the unchanged default (so the departure-day transfer + airport buffer and the local-only `LOCAL_LAST_DAY_END` still win), the day is not the trip's last day, and the combination has a lodging place (`ScheduleInput.lodging`, new field; the planner passes the combination's lodging offer) with a path of ≤ `paths::MAX_LEGS` legs back to it. A day that runs past 20:00 ends with the return: one buffer row and one travel row per leg from the last stop to the lodging (skipped on a day behind a scheduled crossing, which already ends with the return crossing). When the evening limit is what blocks the admission anchor, the failure reason says so: `"<place> cannot be visited within its opening or timed-entry window: the HH:MM timed entry on <date> ends at HH:MM, past the day end HH:MM, and with the N-min return to lodging the day would end at HH:MM, after the 23:00 evening limit"` (or `"… and it is the trip's last day"` / `"… no return route to the lodging is on file"`); it surfaces as `warnings[unschedulable_combinations]` and missing labels stay `infeasible`. Eval case `gold-mn-theater` now passes (xfail removed): show 19:00–21:30, buffer 21:30–21:45, walk `rt-hotel-show-walk` 21:45–21:57; value 119 700, balanced 123 700, `flexible_comfort` `no_refundable_lodging`, `interest_led` `no_distinct_choice`. Tests: `crates/domain/tests/evening.rs`.

## 5 · Storage (`migrations/0001_core.sql`, W02b)

Tables per `docs/contracts.md`: `owner, trip, run, run_event, offer, clause, source_version, place, route_leg, variant, selection, registry_release, run_evidence, idempotency_record`. Simplifications for Phase 1A: `variant.payload jsonb` holds the full Variant wire object; `run.result jsonb` holds `missing_labels`, `warnings`, `model`. Local mode uses owner `00000000-0000-4000-8000-0000000000aa`. Use runtime `sqlx::query`/`query_as` (no compile-time `query!` macros) so builds never need a live database.

Store functions used across packets (W02b implements unless marked):
`connect(url)`, `migrate(&pool)`, `seed_fixtures(&pool, dir)` (idempotent), `create_trip`, `get_trip`, `patch_trip(if_match)`, `create_run(owner, trip_id, trip_revision, idempotency_key, body_hash)` (returns existing on same key+hash, `IdempotencyConflict` on changed body; inserts `run_queued` seq 1), `get_run`, `list_events(run_id, after, limit)`, `get_variants(run_id)`, `put_selection`, `get_selection`, `cancel_run`, `delete_trip`.
W02c adds `jobs::{claim_next, heartbeat, append_event_fenced, commit_result_fenced, fail_or_requeue, sweep_expired}`; lease 60 s, heartbeat 15 s, max 3 attempts, 5-minute deadline.

### Storage decisions merged from W02b (2026-12-13)

`tp_store` re-exports everything at the crate root (see `crates/store/src/lib.rs`). Differences from the list above: `create_run` returns `CreateRunOutcome {run, created}`; `list_events(pool, owner, run_id, after, limit)`; `delete_trip` returns `bool`; extra `StoreError::{Terminal, Invalid, Fixture}` with `code()` mapping to wire codes; `append_event_tx(&mut conn, run_id, &NewEvent)` locks the run row and allocates seq (W02c wraps it with the lease check). `place.kind` column added; `category` nullable. The seed loads sources, places, routes, offers and clauses; revisions, notices, forecast, contacts and scenarios are hash-checked but not loaded. Lease columns must be set together and only while `running`; `result` only when `completed`; `deadline_at` is set on first claim. Integration tests skip without `DATABASE_URL`; `TP_REQUIRE_DB=1` makes that a failure.

## 6 · Model port (`tp_adapters`, W03c)

```rust
#[async_trait] pub trait ModelPort: Send + Sync {
    fn profile(&self) -> &str;                              // "fixture" | "local-codex"
    async fn call(&self, req: ModelRequest) -> Result<ModelResponse, ModelError>;
}
pub struct ModelRequest { pub task: String, pub schema_version: String, pub input: serde_json::Value, pub evidence_ids: Vec<String>, pub timeout: Duration }
pub struct ModelResponse { pub output: serde_json::Value, pub model_id: Option<String>, pub latency_ms: u64 }
pub enum ModelError { Timeout, Throttled, Unavailable(String), Refused(String), InvalidOutput(String) }
```
Tasks: `propose_candidates` → `{"ranking":{"value":"cand-…",…},"abstain":false}`; `explain_clause` → `{"status","clause_ids","explanation"}`. Every model output is re-validated in Rust; an error yields `fallback:true` and model `outcome` ≠ `ok`.

### Model decisions merged from W03c (2026-12-13)

Build the port with `tp_adapters::model_port_from_env()` (`MODEL_PROVIDER=fixture` default → `FixtureReplay` from `TP_MODEL_REPLAY_DIR` or `fixtures/model-replay/nyc-v1`; `local-codex` → `LocalCodex`). Replays match on the canonical input hash, so the worker must build `propose_candidates` input with `ProposeCandidatesInput::new` and candidate IDs `cand-<std|flex>-<subway|car>-<museum|program>` (see `tp_adapters::worked_case`). `ProposeCandidatesInput::new` sorts and de-duplicates `required`, `preferred` and `interests` (W05a fix), so a browser brief with conditions in any order hits the same replay. Ranking entries and `rationale` keys are the four labels, each nullable. Check outputs with `validate_against_candidates` / `validate_clause_ids`; on error use the deterministic plan, set `fallback:true` and `model.outcome = err.outcome_code()`. Record `LocalCodex::check()` and `resolved_model()` in the run manifest. The configured default model is refused for a ChatGPT sign-in; the adapter falls back to `gpt-6-sol`. Open item: isolate the Codex child from user MCP servers and hooks before untrusted live excerpts are allowed.

## 7 · Rules for every packet agent

1. Work in your git worktree on branch `wp/<packet-id>`; commit there (end commit messages with the Co-Authored-By line given in your brief). Touch only paths you own; anything else goes in your report as a proposed change.
2. `export PATH=/opt/homebrew/bin:$HOME/.local/bin:$PATH` first. Use `uv` for Python (`uv run --with …` or a local `pyproject.toml` in your area).
3. Containers: run your own database with `TP_DB_PORT=<your port> docker compose -p tp-<packet-id> up -d --wait db` and remove it at the end with `docker compose -p tp-<packet-id> down -v`. Never stop containers you did not start.
4. Evidence: save real command output (`… 2>&1 | tee evidence/<packet-id>/<name>.log`), screenshots and JSON reports under `evidence/<packet-id>/`, plus `evidence/<packet-id>/README.md` listing each file and what it proves. No fabricated output.
5. Never read or print `~/.codex/auth.json`, API keys or any local Codex configuration file. Do not edit the user's Codex config.
6. Final report: branch and commit, files changed, commands run with pass/fail counts, evidence paths, deviations from this file, and follow-ups.
