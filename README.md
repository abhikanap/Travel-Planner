# Travel Planner

Travel Planner is a local-first trip planner for New York City. You give it an origin, fixed or flexible dates, a party (adults, child age bands, rooms), a cash cap and a few required or preferred conditions. It returns up to four distinct, itemised plans, labelled Value, Balanced, Flexible/Comfort and Interest-led. Each plan has a timed day-by-day itinerary and a whole-party cost breakdown, and you can ask a grounded question about an offer's cancellation terms. Everything runs on a laptop: a Rust API and worker, PostgreSQL in a container, a React UI and seeded synthetic NYC data. A language model can propose a ranking of the candidate plans, but deterministic Rust code decides eligibility, does all the arithmetic and publishes the result. An independent Python evaluator then checks that result over HTTP.

![Compare view: four plans at USD 995, 1,025, 1,055 and 1,115, with the refundable hold shown outside the cash total](evidence/W05a/screenshots/1280-05-compare-cap-1200.png)

![Live planning inspector: seven stages completed, with counts per stage](evidence/W05a/screenshots/1280-04-inspector-completed.png)

These screenshots come from the Playwright journey against the real container stack (see [evidence/W05a](evidence/W05a/README.md)).

## Quick start

Prerequisites:

| Tool | Used for | Tested with |
| --- | --- | --- |
| Docker with Compose v2 | PostgreSQL and the full container stack | Docker 29 |
| Rust toolchain (stable, `cargo`) | Host builds and `make test` | Rust 1.100 |
| Node.js and npm | Traveler UI, Playwright journey, docs site | Node 24 and 26 |
| [uv](https://docs.astral.sh/uv/) (Python 3.11+) | Contract checks and the evaluation runner | Python 3.11 via uv |
| Google Chrome | `make e2e` (Playwright drives the system Chrome) | Chrome 158 |
| Codex CLI (optional) | Only for the `local-codex` model profile | codex-cli 0.160.0 |

Start the whole stack in containers. No API keys are needed:

```sh
make stack-up        # builds one image; starts db, migrate+seed, api, fixture worker
open http://127.0.0.1:8080
```

Plan the worked example: origin BOS, 16–17 January 2027, 2 adults and 1 child aged 6–12, 1 room, budget USD 1,200, vegetarian lunch Required, museum and slow pace Preferred.

Then, with the stack still running:

```sh
make e2e             # Playwright browser journey at 1280 and 390 px
make eval-nyc        # independent Python evaluator, dev split, gates and report
make test            # Rust workspace tests + contract checks (needs the database: make db)
make stack-down      # stop and delete the database volume
```

The [operations guide](docs/operations.md) lists every target and environment variable, explains how to run parallel stacks and covers troubleshooting.

## Repository map

| Path | What it holds |
| --- | --- |
| `crates/domain` (`tp-domain`) | Pure planning logic: brief validation and horizon, catalog loader, candidate enumeration and labels, day schedules, leg rules, policy answers. No I/O apart from loading the catalog |
| `crates/store` (`tp-store`, binary `tp-admin`) | PostgreSQL access: migrations, idempotent fixture seed, trips, runs, events, selections, and the job lease layer (claim, heartbeat, fenced commit, sweeper) |
| `crates/adapters` (`tp-adapters`) | `ModelPort` trait, fixture replay, local Codex CLI adapter, prompts and output schemas |
| `crates/worker` (`tp-worker`) | Planning worker: claims queued runs and runs the seven-stage pipeline, emitting public events and committing results under a lease |
| `crates/api` (`tp-api`) | Axum HTTP API (`/api/v1`), SSE event stream with replay, schema validation at runtime. Also serves the built UI |
| `apps/web` | React + TypeScript + Vite traveler UI (brief, live inspector, compare, offers, itinerary, policy Q&A, saved plan) |
| `contracts` | OpenAPI 3.1, JSON Schemas, valid and invalid examples, and a validator |
| `specs` | Interface brief shared between components (`000`) and the NYC family-weekend feature spec (`001`) |
| `migrations` | SQL schema (`0001_core.sql`) |
| `fixtures` | Synthetic NYC catalog (`nyc/v1`), its generator, and recorded model replies (`model-replay/nyc-v1`) |
| `registry` | Versioned manifests for providers, prompts, the dataset and the local release |
| `tools` | `manifest.py`: fixture digest and worked-case checker |
| `evals` | Python evaluator: independent oracle, HTTP runner, cases, gates and report |
| `e2e` | Playwright browser journey and the worker crash-recovery script |
| `ops` | Notes on the container stack |
| `docs`, `website` | This documentation, and the Astro site that publishes it |
| `evidence` | Saved command output, screenshots and reports from each verification run |
| `Makefile`, `compose.yaml`, `Dockerfile` | Entry points, local topology, image build |

## How it works

1. **Brief.** The UI posts a trip brief to `POST /api/v1/trips`. The API validates it against the JSON Schema and the semantic rules: destination, origin or local-only, dates, party and budget, in that order.
2. **Validation and horizon.** Dates must fall between today and the last day of the second calendar quarter after the current one, in New York time. With the fixture clock (13 December 2026) the last eligible day is 30 June 2027. Starting a run (`POST /trips/{id}/runs`, with an `Idempotency-Key`) queues a job in PostgreSQL.
3. **Candidates.** The worker claims the job and loads the offers that match the exact dates and party. It excludes places whose required evidence is missing (for example, "Step-free entry unverified"). It then enumerates one offer per kind (transport, lodging, meals, transfers, admissions) and keeps only the combinations whose day schedule is feasible.
4. **Model ranking via `ModelPort`.** The feasible candidates, identified by opaque `cand-…` IDs, go to the model port. In the default `fixture` profile a recorded reply is replayed by input hash. In the `local-codex` profile a `codex exec` child process is called. The reply is validated against the candidate list, and any error falls back to the deterministic choice with `fallback: true`.
5. **Planner labels.** In stable order, each label takes the best remaining distinct, within-cap candidate. Value has the lowest cash. Balanced has the lowest cash plus one dollar per transfer minute. Flexible/Comfort needs a refundable room with supported terms, then the lowest cash. Interest-led has the highest interest score, then the lowest cash. A label with no candidate gets one reason, such as `over_cap`.
6. **Schedule.** Each plan's days are built in local and UTC time. The rules cover 15-minute buffers between stops, a 120-minute airport buffer, meals, a 30-minute rest, paths of up to three legs, ferry departures with boarding buffers, and step-free or unavailable legs. A plan that cannot be scheduled carries a structured blocking reason.
7. **Policy answers.** `POST /runs/{id}/policy-answers` answers from the clause attached to that exact offer version. It quotes the section, gives the local cutoff and states the penalty. Missing or conflicting terms both display "Unknown", with different machine reasons.
8. **Selection.** `PUT /trips/{id}/selection` saves one immutable variant with a revision, and reloading the trip shows the same choice. Completed results never change. A later offer version only affects new runs.

Every stage emits public events. The browser follows them over SSE and resumes after a disconnect with `Last-Event-ID`. See [architecture](docs/architecture.md) and [execution lifecycle](docs/lifecycle.md).

## The worked example

Two adults and one child aged 6–12 fly from Boston to NYC on 16–17 January 2027 with a USD 1,200 cap. All amounts are whole-party totals in USD from the synthetic catalog:

| Label | What changes | Cash total |
| --- | --- | ---: |
| Value | Air 450 + standard room 260 + meals 150 + subway transfers 60 + museum 75 | **995** |
| Balanced | Car transfers 90 instead of subway 60 (50 fewer transfer minutes) | **1,025** |
| Flexible/Comfort | Refundable room 320 instead of 260 | **1,055** |
| Interest-led | Museum programme 195 instead of the 75 ticket | **1,115** |

The Flexible/Comfort plan also lists a **USD 100 refundable hold**. It is shown on its own row and in `holds_total_minor`, and it is never counted as cash. With the cap lowered to USD 1,000, only Value remains and the other three labels each report `over_cap`. Asked about cancelling the refundable room, the planner answers USD 0 at 17:59 on 15 January and USD 320 from 18:00 (New York time). For the standard rate, which has no terms on file, it answers "Unknown".

## Test and evaluation status

| Layer | Command | What it covers |
| --- | --- | --- |
| Rust unit, property and integration tests | `make test-rust`, `make test-db` | Domain rules, store, job leases, worker pipeline, API (integration tests need the Compose database) |
| Contracts | `make test-contracts` | Every schema, `$ref`, and valid and invalid example |
| Fixtures | `make fixtures-check` | Digests, references, worked-case totals |
| Web UI | `make web-test` | Vitest and type check |
| Browser journey | `make e2e`, `make e2e-recovery` | Real stack at two widths, worker SIGKILL recovery |
| Evaluation | `make eval-nyc`, `make eval-gold` | Dev split (9 cases) and the **gold-candidate set of 25 trips** (five per borough), scored against an independent oracle |

<!-- STATUS -->
**Current status (2026-12-13, `main`):** 198 Rust tests pass (1 opt-in live Codex test ignored); the gold-candidate split passes **25/25 with no xfail**; the dev split passes 9/9 with every mandatory gate; the Playwright journey passes at 1280 and 390 px (5 passed, 1 skipped by design); SIGKILL worker recovery completes on attempt 2. Evidence: [W04e final verification](evidence/W04e/final/README.md).
<!-- /STATUS -->

The 25 gold-candidate trips are not yet frozen as a release suite: a reviewer still has to trace every expected fact to a seed record. Known planner gaps are listed as `xfail` with a reason; there are none at the moment. See [evaluation](docs/evaluation.md).

## Documentation

| Page | Contents |
| --- | --- |
| [Product](docs/product.md) | Requirements TP-01 to TP-13, which are built, and the worked case |
| [Architecture](docs/architecture.md) | Crates, data flow, job queue, SSE, storage, `ModelPort`, planner rules |
| [Execution lifecycle](docs/lifecycle.md) | Run stages, public events, reconnect and replay |
| [Storage and API contracts](docs/contracts.md) | HTTP operations, error envelope, tables, invariants |
| [Operations](docs/operations.md) | Make targets, environment variables, parallel stacks, recovery, troubleshooting |
| [Evaluation](docs/evaluation.md) | Runner, splits, gates, case format, xfail policy, adding a case |
| [Travel data and evidence](docs/evidence.md) | Fixture catalog, registry, provenance, index of `evidence/` |
| [Delivery](docs/delivery.md) | Work packets, what is done and what is next |
| [Progress log](progress.md) | Dated build timeline and decisions |
| [Original vision](Ideation.md) | The design brief the project started from |

The documentation site is published at **https://abhikanap.github.io/Travel-Planner/** (rebuilt by [the docs workflow](.github/workflows/docs-site.yml) on every push to `main`). To browse it locally: `make docs-dev`, or `cd website && npm ci && npm run dev`.

## Licence

MIT. See [LICENSE](LICENSE). All travel data in `fixtures/` is synthetic and project-authored. Offers, hotels, venues and clauses are fictional.
