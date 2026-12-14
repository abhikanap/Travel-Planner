# Execution lifecycle

As soon as the server accepts a run, the traveler can open **How this plan is being made** and watch it happen. The panel shows which stage is active, which tools reported, what was excluded and why, whether the model proposal was used or a fallback, and when the plans become available. After a reload or a dropped connection, the same run reopens at its latest committed event. Every row in that panel comes from a stored public event, never from client-side guesses.

![Inspector mid-run: one stage active, earlier stages done](../evidence/W05a/screenshots/1280-02-inspector-active-stage.png)

## Run stages and their events

A run moves through seven stages. Each stage emits `stage_started` and `stage_finished`; `research` also emits one `tool_finished` per tool. The worked family weekend produces 20 events with gapless sequence numbers.

| Seq (worked case) | Event | What the traveler sees |
| --- | --- | --- |
| 1 | `run_queued` | Run ID and start time. Written in the same transaction as the run |
| 2–3 | `brief` started and finished | Constraint count. An invalid brief ends here with `run_failed` and the field's error code |
| 4–9 | `research` started, `tool_finished` × 4 (`offers.search`, `places.lookup`, `routes.lookup`, `policies.lookup`), finished | Candidates, accepted and excluded counts, records per tool |
| 10–11 | `eligibility` | Accepted and excluded items, each with a one-line reason (for example, the annex museum: "Step-free entry unverified") |
| 12–13 | `scheduling` | Feasible combinations. `partial` with `infeasible` when none fit |
| 14–15 | `model_proposal` | `passed` when the model's ranking was used, `fallback` with the model outcome when it was not, and `skipped` when there was nothing to rank |
| 16–17 | `validation` | Feasible variants, missing labels, and the hold excluded from cash (`holds_excluded_minor: 10000`) |
| 18–19 | `publication` | Variant count and missing-label count |
| 20 | `run_completed` | Terminal. Committed together with the variants, so the "Compare" link always works |

`run_failed` and `run_canceled` are the other terminal events. Nothing is written after a terminal event. When a worker loses its lease mid-run (crash, restart), the sweeper closes the open stage with `outcome: retrying`, and the next attempt's events carry `attempt: 2`. The inspector groups the retry under the same stage.

Event fields are allowlisted: `run_id`, `seq`, `version`, `kind`, `stage`, `attempt`, `at`, `duration_ms`, `outcome`, `counts`, `reason_code`, `evidence_ids`, and optional `span_id`, `parent_span` and `tool`. The schema sets `additionalProperties: false`, so prompts, model deliberation, raw provider payloads and private traveler fields cannot be published.

## Delivery from worker to browser

```mermaid
sequenceDiagram
    participant B as Browser
    participant A as tp-api
    participant D as PostgreSQL
    participant W as tp-worker
    B->>A: POST /trips/{id}/runs
    A->>D: run (queued) + run_queued (seq 1)
    A-->>B: 202 run_id
    B->>A: GET /runs/{id}/stream
    W->>D: fenced append: stage and tool events
    A->>D: poll run.last_event_seq every 250 ms
    A-->>B: id: seq / event: run_event / data: {...}
    Note over B,A: connection drops
    B->>A: GET /runs/{id}/stream with Last-Event-ID: 9
    A->>D: events with seq > 9
    A-->>B: replay 10..n, then follow live
    W->>D: variants + run_completed in one transaction
    A-->>B: run_completed, stream closes
    B->>A: GET /runs/{id}/variants
```

**Server.** The stream resumes after `Last-Event-ID` (or `?after=N`), replays committed rows in pages of 100, then tails the run. It sends a `: hb` heartbeat comment every 15 s and closes after the terminal event or after 30 minutes. At most 64 streams can be open at once, and beyond that the API returns 503 with `retryable: true`. Details are in [architecture: SSE](architecture.md#sse-stream-with-replay).

**Browser** (`apps/web/src/api`). A reducer keyed by `seq` applies each event once. It drops duplicates and events from another run, and it tracks the highest gapless sequence as its resume cursor. When the EventSource fails, the UI shows "Reconnecting · last event …", polls `GET /runs/{id}/events?after=<cursor>` and switches back to the stream when it can. A fresh page rebuilds the whole history from sequence 0. After completion, the variants fetch retries on `pending` and on network errors. Stage changes are announced in a polite live region, and keyboard focus stays on the selected control.

## What was verified on the real stack

The Playwright journey and the recovery script exercise each of these at 1280 and 390 px. The evidence is in `evidence/W05a/`.

| Behaviour | How it was tested | Result |
| --- | --- | --- |
| A stage is visibly active before completion | The UI shows `stage-active` while `GET /runs/{id}` reports `running` | Pass |
| Offline mid-run, then back online | The open stream is dropped and the UI polls from the last sequence, then completes | Pass |
| UI history equals the JSON replay | First delivery per sequence (SSE and poll) compared with `GET /events` | 20/20 events, gapless |
| Server cuts the stream | `docker compose restart -t 0 api` mid-run, plus an injected duplicate event | No duplicate or missing rows (21 deliveries → 20 events) |
| Reload | A fresh page rebuilds the same history from sequence 0 | Pass |
| Worker crash | `make e2e-recovery`: SIGKILL mid-run | Completes on attempt 2 with exactly one `run_completed` |

## Actions after a run

Saving a selection is a separate traveler action with its own revision (`PUT /trips/{id}/selection`). It never changes the completed run. A policy question (`POST /runs/{id}/policy-answers`) is answered from the clause of that exact offer version, and the planning timeline is not touched. Editing the trip (for example, the budget) and starting a new run creates a new, separate timeline. The earlier run and its results stay readable.

## Not built yet

**Proposed:** a child activity in the inspector for each policy question (retrieval, rate clarification, clause check). Also proposed: an expired-history state ("Detailed history expired", `410 history_expired`) once retention is configured, and closing streams when a hosted session expires. The contract already reserves these. The local build never expires history.
