# W05a evidence · containers and end-to-end browser journey

Recorded on 2026-12-13 against the real Compose stack (`-p tp-w05a`, app `127.0.0.1:8090`, db `127.0.0.1:55431`): PostgreSQL 17, the `travel-planner:local` image (153 MB) running `tp-admin` (migrate + seed), `tp-api` (API + SSE + UI) and the fixture `tp-worker` (`TP_STAGE_DELAY_MS=400`). Browser: system Google Chrome 158 through `@playwright/test` 1.66.0 (`channel: 'chrome'`). The stack was torn down afterwards with `docker compose -p tp-w05a down -v`.

| File | What it proves |
| --- | --- |
| `stack.log` | `docker compose build --no-cache` tail (release `tp-api`, `tp-worker` and `tp-admin` built in 44 s with warm BuildKit cache mounts; Vite UI build), image size 153 MB, user `tp:tp`, `tini` entrypoint. `make stack-up` brings the stack up with `--wait`. `docker compose ps -a` shows `migrate` Exited (0), api healthy, and ports bound to 127.0.0.1 only. Also the migrate/seed output, `/readyz` 200, `/healthz` 200, UI served at `/`, processes running as `tp`, and a second migrate run (idempotent seed, same counts) |
| `e2e.log` | `make e2e`: 5 passed, 1 skipped (the container-restart test runs only in the desktop project), 0 failed, in 1.0 min. Includes the per-width notes JSON: active stage seen, connection text while offline, reconciliation counts, model, offer order, cap reasons, overflow and error counts |
| `e2e-report.json` | Playwright JSON report for the same run, with steps, attachments and stats `{expected: 5, skipped: 1, unexpected: 0, flaky: 0}` |
| `recovery.log` | `make e2e-recovery`: worker SIGKILLed (exit 137) while the run was in `eligibility` on attempt 1, and the run stayed `running` while the dead worker held the lease. After `start worker`, the sweeper requeued the run and attempt 2 claimed it. Final state is `completed` on attempt 2: 30 gapless events, exactly one `run_completed`, the attempt-1 `eligibility` stage closed as `retrying`, totals 99500 / 102500 / 105500 / 111500 and model `ok` |
| `screenshots/` | One screenshot per step at 1280 and 390 px (`<width>-NN-<step>.png`). The table below lists them |

## Checks by requirement

| TP ID | Check (real stack, both widths unless noted) | Result | Screenshot |
| --- | --- | --- | --- |
| TP-01 | The form is set explicitly to the worked brief: BOS, 16–17 Jan 2027, 2 adults, 1 child (6–12), 1 room, USD 1,200, vegetarian lunch Required, museum and slow pace Preferred, step-free Off. Then end date 2027-07-01 → `aria-invalid`, field error “outside the planning horizon”, error summary “End date”, and the entry is kept | Pass | `*-01-brief-worked-case`, `*-12-brief-horizon-error` |
| TP-13 | While one stage row is `stage-active`, there is no terminal block and `GET /runs/{id}` says `running` | Pass | `*-02-inspector-active-stage` |
| TP-13 | The browser goes offline mid-run and the open stream is dropped. The UI shows “Reconnecting · last event …”, comes back online, polls from the last seq and completes | Pass | `*-03-inspector-offline`, `*-04-inspector-completed` |
| TP-13 | The UI's event list (first delivery per seq, recorded from SSE and poll responses) equals `GET /runs/{id}/events`. History is gapless from seq 1 with one `run_completed`. The inspector has exactly 7 stage rows, all passed, and each stage's tool names match the API `tool_finished` events | Pass (20/20 events, SSE + poll mix) | — |
| TP-13 | After a page reload, a fresh page rebuilds the same history from seq 0 (reconciled again) | Pass | `*-10-saved-after-reload` |
| TP-13 | The API container restarts mid-run (`docker compose restart -t 0 api`), so the server really cuts the SSE stream (stream_errors=1). A duplicate of an applied event is also injected. The UI drops the duplicate (21 deliveries → 20 events), shows no duplicate or missing rows and still matches the JSON replay. Desktop only | Pass | `1280-01-restart-reconnecting`, `1280-02-restart-completed` |
| TP-13 | Worker container SIGKILL mid-run (`e2e/recovery.sh`) → completes on attempt 2 with exactly one `run_completed` | Pass | `recovery.log` |
| TP-05 | Compare shows USD 995 / 1,025 / 1,055 / 1,115, “4 of 4”, and “Refundable hold USD 100 — not in cash total” on Flexible/Comfort | Pass | `*-05-compare-cap-1200` |
| Model | `model fixture · ok`, no “Deterministic fallback used” chip, and the API reports `model {profile: fixture, outcome: ok, model_id: gpt-6-sol}` with `fallback: false` on all four variants (replay hit) | Pass after fix 1 below | `*-05-compare-cap-1200` |
| TP-03 | Offer rows are in the exact order of the TP-03 rule applied to the API cost lines (total ↑, then `checked_at` ↓, then ID). Each row has an `https` supplier link and an `America/New_York` expiry. The USD 100 hold is marked “not in cash total” | Pass | `*-06-offers-sorted` |
| TP-04 | Itinerary headers are Local time / Planned item / Duration. Buffer and rest rows are present, every duration is “N min”, and the Open in Maps links point to `https://www.google.com/maps…` | Pass | `*-07-itinerary` |
| TP-06 | `off-hotel-flex` at 17:59 → USD 0 and at 18:00 → USD 320. The quote is “Cancel before January 15 at 18:00 New York time…” / “From 18:00, the one-night charge is retained.” with section “Cancellation · refundable room” and the deadline in America/New_York | Pass | `*-08-policy-1759`, `*-09-policy-1800` |
| TP-05 | Select Flexible/Comfort → “Saved · rev 1”. After a page reload, the saved card is Flexible/Comfort at USD 1,055 with the same variant ID, and Compare marks it saved | Pass | `*-10-saved-after-reload` |
| TP-05 | Budget USD 1,000 re-run (PATCH + new run): “1 of 4”, only Value has an enabled Select, and the three missing cards show the Over cap chip. The Interest-led reason cites USD 1,115 | Pass | `*-11-compare-cap-1000` |
| TP-09 | Keyboard only: Tab to the step-free radio group, use the arrow keys to choose Off, Shift+Tab to the budget and type 1200, Tab to Make my plans and press Enter. After completion, Tab (16 presses) to the Flexible/Comfort Select and press Enter → Saved, and focus stays on the button | Pass after fix 2 below | `*-01-keyboard-selected` |
| All | Zero uncaught page errors and zero unexpected console errors. Expected HTTP logs (422 horizon, 404 no selection yet) are counted separately. No horizontal overflow at 1280 or 390 | Pass | — |

## Bugs found by this journey (fixed in their own commits)

1. **Replay miss for every browser-submitted worked case** (`crates/adapters`). The UI sends `preferred` in toggle order (`slow_pace, museum`). The replay key hashed the list as given, while the recorded input was `[museum, slow_pace]`. The UI therefore always got `model.outcome = unavailable` and fell back. Fix: `ProposeCandidatesInput::new` sorts and dedups `required`, `preferred` and `interests` (they are sets). Existing replay hashes are unchanged. Unit test added.
2. **Compare stayed empty after a network blip at completion** (`apps/web/src/App.tsx`). The post-completion variants fetch retried only on `pending`, so a `NetworkError` was never retried. Fix: bounded retry on network errors too.
3. **Keyboard focus lost on Select** (`apps/web/src/components/Compare.tsx`). The button was `disabled` while saving, which moves focus to `<body>`. Fix: `aria-disabled` plus a click guard.

## Notes

* Chrome's offline emulation does not close an already-open EventSource. The offline step therefore also drops the open stream from the page's side (close + `error` event), as a lost network would. The real server-side cut is the API-restart test.
* At cap USD 1,000 the model input differs (budget 100000). No replay is recorded for it, so that run shows `unavailable` with “Deterministic fallback used”. The spec only requires the replay hit for the USD 1,200 case.
