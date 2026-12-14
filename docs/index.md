# Documentation

Travel Planner turns one family trip brief into four comparable, fully scheduled NYC plans: **Value**, **Balanced**,
**Flexible/Comfort** and **Interest-led**. It runs entirely on your machine: a Rust API and worker, PostgreSQL, a React
traveler UI and a local model behind a replayable port. These pages describe the system as it is built today. Anything
designed but not yet implemented is marked **Proposed**.

![Four labelled plans side by side under a USD 1,200 cap](../evidence/W05a/screenshots/1280-05-compare-cap-1200.png)

## Start here

| If you want to… | Read |
| --- | --- |
| Run it in five minutes | [Quick start in the README](../README.md#quick-start), then [Operations](operations.md) |
| Understand what a traveler sees | [Product](product.md) |
| See how the pieces fit | [Architecture](architecture.md) |
| Follow one planning run from brief to plans | [Execution lifecycle](lifecycle.md) |

## Reference

| Page | What it covers |
| --- | --- |
| [Architecture](architecture.md) | Crates, data flow, job queue, live event stream, storage, the model port and every planner rule |
| [Execution lifecycle](lifecycle.md) | The eight stages, the public event stream, replay after a reload, and the inspector panel |
| [Storage and API contracts](contracts.md) | OpenAPI operations, JSON Schemas, database tables, error codes and idempotency |
| [Operations](operations.md) | Make targets, environment variables, parallel stacks, recovery test, the docs site and troubleshooting |
| [Evaluation](evaluation.md) | The runner, dev and gold-candidate splits, gates, case format and how expectations are derived |
| [Travel data and evidence](evidence.md) | The synthetic NYC catalog, its registry, and an index of every `evidence/` folder |
| [Delivery](delivery.md) | How work packets are built and merged, and which packets are done |

## Status

Every gold-candidate trip passes (25 of 25), the dev split passes 9 of 9, and 198 Rust tests pass. The full,
timestamped record of who built what, when it merged and how it was verified is in
[progress.md](../progress.md).
