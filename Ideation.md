# 🗽 Travel Planner

**Phase 1 designs a New York trip a traveler can actually follow.** Given an origin, travel dates or a flexible stay length, party size, interests and a total budget, the planner compares flight and hotel offers, builds day-by-day variants, explains the terms behind each offer and lets the traveler save a choice. Every price, reservation rule and policy answer should lead back to the evidence used to produce it.

The first development environment is a laptop with seeded data, containers and local Codex access. The first usable milestone is deliberately small. A traveler can watch the planning stages and compare up to four distinct feasible plans for one family, inspect a quoted cancellation clause and reopen the selected plan. Later Phase 1 milestones add broader NYC coverage, live research and a hosted service. Phase 2 adds Italy and Barcelona, then additional European destinations through destination packs.

![A trip moves from traveler preferences through evidence and validation to a selected itinerary.](docs/assets/trip-flow.svg)

## 🧭 Read the design

| Guide | What the implementing agent should take from it |
| --- | --- |
| [Product specification](docs/product.md) | Traveler journeys, constraints, interface states and acceptance examples |
| [Architecture and Codex](docs/architecture.md) | Rust, JavaScript, Python, service boundaries, model execution and technology alternatives |
| [Agentic lifecycle](docs/lifecycle.md) | Live workflow, replayable execution history, interactive fixture and eight learning stages |
| [Storage and API contracts](docs/contracts.md) | Durable records, HTTP operations, ownership, concurrency and sample payloads |
| [Travel data and registries](docs/evidence.md) | NYC fixtures, research, fine print, provenance, refresh and versioning |
| [Tests and evaluation](docs/evaluation.md) | Five-borough accuracy suite, scoring, regression gates and replay |
| [Delivery and agent handoff](docs/delivery.md) | Dependency-ordered work packets, spec changes and definition of done |
| [Local development and deployment](docs/operations.md) | Startup topology, Astro docs, environment configuration and release runbook |
| [Progress tracker](progress.md) | Material changes, verification, open decisions and next work packet |

To read these pages as a website, from this directory run `cd docs-site`, `npm ci` and `npm run dev`. Open the address Astro prints. The site builds from these same Markdown files.

## 🎟️ What a traveler gets

| Need | NYC experience |
| --- | --- |
| Choose a trip within the next two quarters | Enter origin, fixed or flexible dates, days and a party-wide cash cap. Compare complete, itemized offers for the same party and dates. |
| Make the trip personal | Prioritize museums, Broadway, theme parks, outdoors, food or a special occasion. Account for ages, mobility, pets, dietary restrictions and preferred pace. |
| See a realistic day | Follow local times for visits, meals, transit and rest. Check closures, timed entry, reservation costs, review context, licensed photos and Google Maps searches. |
| Understand the small print | Ask about cancellation, baggage, deposits or pet fees. Read the dated clause for the exact offer and see missing or conflicting evidence. |
| Choose between alternatives | Compare Value, Balanced, Flexible/Comfort and Interest-led by total, walking time, interests and flexibility. Display points separately from cash, with assumptions and redemption terms. |
| Follow the planning run | Inspect source checks, timing, exclusions and validation as they happen. Return to the same event history after reconnecting. |
| Prepare for disruptions | Distinguish seasonal packing guidance from a dated forecast. Show official contacts and time-stamped natural-hazard or geopolitical advisories with coverage status. |
| Act on a decision | Save a version and open supplier reservation links. The proposed first release leaves payment and confirmation with the supplier. |

## 🗺️ Delivery map

| Milestone | Demonstration at exit |
| --- | --- |
| 0 · Ideation | Shared product and engineering specs, runnable docs site, decisions and pending work tracked |
| 1A · Local walking skeleton | NYC seeded case completes in fixture mode, then the same contract runs through local Codex |
| 1B · NYC experience | Five-borough evidence, budget alternatives, fine-print Q&A, accessible visual UI and regression results |
| 1C · Connected NYC | Approved live providers, measured freshness, honest partial results and replayable evaluation |
| 1D · Hosted NYC | Private staging passes ownership, recovery and cost checks before public release |
| 2 · Europe | Italy and Barcelona packs support multi-city schedules and a traveler-reviewed Schengen itinerary export |

## 🔎 Decisions that shape the design

**“Cheapest” needs a comparison set.** Rank eligible offers returned for the same search by whole-party cash total, including mandatory fees. Show search time, providers and exclusions. An offer with an unknown mandatory fee can be shown for follow-up but cannot win that ranking.

**“Next two quarters” needs a testable end date.** Proposed default is today through the last day of the second following calendar quarter, inclusive in destination time. As of December 13, 2026 in NYC, June 30, 2027 is the last eligible trip day. Both first and last day must fit. This interpretation and the suggested supplier handoff are open product decisions in the tracker.

**Research needs an offline counterpart.** Synthetic offers, reviews, photos with documented reuse rights, routes and policies let anyone reproduce the same result. Live research adds source timestamps, availability and provider limitations. Academic use still requires checking each dataset and asset’s reuse terms.

**The development harness and the product have different jobs.** Claude or another coding harness implements a reviewed work packet. The running planner uses Codex to propose or explain a plan using supplied evidence. Rust owns eligibility, arithmetic and publication. Python evaluates the result independently.

Update this page when the vision, phase boundaries or defaults change. Add the corresponding dated entry and evidence to [progress.md](progress.md).
