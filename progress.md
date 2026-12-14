# 📓 Travel Planner progress

**Current phase:** ✅ **Phase 1A complete (2026-12-14).** The local NYC family planner runs end to end in containers: live stages, four labelled plans with minute-by-minute schedules (multi-stop paths, ferry departures, step-free legs, evening shows, dated tickets), grounded cancellation answers, select/reload and crash recovery. All 25 gold-candidate trips and 9 dev cases pass; 198 Rust tests pass. Code is public at [abhikanap/Travel-Planner](https://github.com/abhikanap/Travel-Planner) and the documentation site is live at https://abhikanap.github.io/Travel-Planner/. Evidence: [W04e final verification](evidence/W04e/final/README.md). Next phase (not started): reviewer sign-off to freeze the gold set, then W07 · Connected NYC.

## 🤖 Agent build run · started 2026-12-13

The folder is now a local git repository (`main`). Each agent takes one small packet in its own git worktree on branch `wp/<id>`, and the integrator (Claude) merges each branch, re-runs its checks and records the result here. The shared seams (crate stubs, Compose database, interface brief) are in [specs/000-interfaces.md](specs/000-interfaces.md). Evidence for each packet lives in `evidence/<id>/`.

| Wave | Packet | Scope (small, mergeable) | DB port | State | Evidence |
| --- | --- | --- | --- | --- | --- |
| 0 | S0 · Scaffold | git init, Cargo workspace + 5 crate stubs, `compose.yaml` db, Makefile, interface spec | — | ✅ Merged `93f0a73` | `cargo build` OK |
| 1 | W01 · Contracts | Feature spec 001, OpenAPI, JSON Schemas, valid/invalid examples, validator | — | ✅ Merged | [evidence/W01](evidence/W01/README.md) · 41/41 examples, 18 pytest pass on main |
| 1 | W02a · Fixtures | NYC seed catalog (worked case + five boroughs), registry manifests, digest tool | — | ✅ Merged | [evidence/W02a](evidence/W02a/README.md) · check 0 errors, negative tests fail as designed |
| 1 | W03a · Domain | Rust horizon, brief validation, planner (4 labels), schedule, policy resolver + tests | — | ✅ Merged | [evidence/W03a](evidence/W03a/README.md) · 56 tests; real-fixture totals and policy cutoff match |
| 1 | W02b · Store | SQL migrations, seed loader, trips/runs/events/selection in Postgres container | 55411 | ✅ Merged | [evidence/W02b](evidence/W02b/README.md) · 19 tests pass on main (fresh container) |
| 2 | W02c · Worker | Leases, heartbeats, fenced commit, sweeper, planning pipeline + crash recovery | 55421 | ✅ Merged | [evidence/W02c](evidence/W02c/README.md) · 25 tests; crash recovery; live Codex run ok |
| 2 | W03b · API | Axum endpoints, SSE stream + replay, idempotency, owner scoping | 55422 | ✅ Merged | [evidence/W03b](evidence/W03b/README.md) · 18 tests, schema-checked responses, curl transcript |
| 2 | W03c · Model | `ModelPort` fixture replay + local Codex adapter, live synthetic inference | — | ✅ Merged | [evidence/W03c](evidence/W03c/README.md) · 38 tests; live Codex run gpt-6-sol 7.9 s, schema-valid |
| 2 | W03d · Web | React traveler UI: brief, live timeline, compare, policy Q&A, select/reload | — | ✅ Merged | [evidence/W03d](evidence/W03d/README.md) · 32 Vitest, tsc, build; 18 screenshots |
| 3 | W05a · E2E | Docker images, full-stack Compose, Playwright journey + screenshots | 55431 | ✅ Merged | [evidence/W05a](evidence/W05a/README.md) · 5 pass / 1 skip by design; SIGKILL recovery passes; 3 bugs fixed |
| 3 | W06a · Eval | Python pytest HTTP runner, dev cases and gate report | 55432 | ✅ Merged | [evidence/W06a](evidence/W06a/README.md) · 48 pytest, 95 offline checks; dev 9/9 on main; gold 7 pass + 3 xfail |
| 4 | W04a · Ferry | Scheduled ferry departures + boarding buffer; `departure_buffer_missed`; closes gold-si-ferry-buffer | 55461 | ✅ Merged | [evidence/W04a](evidence/W04a/README.md) · 5 new tests; gold-si-ferry-buffer passes; dev 9/9 |
| 4 | W04b · Access | Unavailable routes never used; required step-free legs; `accessible_leg_unavailable`; closes gold-bx-step-free | 55462 | ✅ Merged | [evidence/W04b](evidence/W04b/README.md) · 6 new tests; gold-bx-step-free passes; dev 9/9 |
| 4 | W04c · Paths | Multi-stop day paths through intermediate places; closes gold-bk-veg-lunch | 55463 | ✅ Merged | [evidence/W04c](evidence/W04c/README.md) · 5 new tests; gold-bk-veg-lunch passes; dev 9/9 |
| 4 | W04d · Gold breadth | 15 new gold-candidate trips (10 → 25), hand-derived expectations, feature coverage table | 55464 | ✅ Merged | [evidence/W04d](evidence/W04d/README.md) · 15 new trips (25 total); coverage table; 4 gaps found, 1 already closed by W04a |
| 5 | W04e1 · Evening | Timed entries may run past the default 20:00 day end; closes gold-mn-theater | 55481 | ✅ Merged | [evidence/W04e1](evidence/W04e1/README.md) · 5 new tests; gold-mn-theater passes; dev 9/9 |
| 5 | W04e2 · Sessions | Dated ticket sessions placed on their date and time; closes gold-bx-weekend | 55482 | ✅ Merged | [evidence/W04e2](evidence/W04e2/README.md) · 6 new tests; gold-bx-weekend passes; dev 9/9 |
| 5 | W04e3 · Conditions | Known-false condition → infeasible, unknown → insufficient evidence; closes gold-si-step-free | 55483 | ✅ Merged | [evidence/W04e3](evidence/W04e3/README.md) · 7 new tests; gold-si-step-free passes; dev 9/9 |
| 5 | W07d · Docs | README, architecture, operations, evaluation and the rest of docs/ as built; docs-site build | — | ✅ Merged | [evidence/W07d](evidence/W07d/README.md) · README + 8 docs pages as built; site 11 pages, links resolve |

## 🕒 Agent timeline · 2026-12-13 (local time)

Newest entries at the bottom. **Start** is the time an agent was launched, **Update** is an in-flight check of its worktree, **End** is when its report arrived, and **Merged** is when the integrator merged it into `main` and re-ran its checks.

| Time | Packet | Event | Detail |
| --- | --- | --- | --- |
| 16:12 | S0 | Start | `git init`, baseline commit `51a72ba` of the handbook |
| 16:14 | S0 | End · Merged | Scaffold `93f0a73`: workspace + 5 crate stubs build, Compose db, Makefile, [interface spec](specs/000-interfaces.md) |
| 16:15 | W01 · Contracts | Start | Worktree `wp/W01` |
| 16:15 | W02a · Fixtures | Start | Worktree `wp/W02a` |
| 16:15 | W03a · Domain | Start | Worktree `wp/W03a` |
| 16:15 | W02b · Store | Start | Worktree `wp/W02b`, own Postgres container on port 55411 |
| 16:17 | W03c · Model | Start | Worktree `wp/W03c` (started early, depends only on the `ModelPort` seam) |
| 16:17 | W03d · Web | Start | Worktree `wp/W03d` (started early, uses a mock API) |
| 16:21 | all | Update | W02b: migrations, `db`/`error` modules. W03a: `horizon`, `money`, `time` modules. W03c: prompts, schemas, canonical hashing. W01: `contracts/` drafted. W03d: `apps/web` scaffolded. W02a: still reading the design (no files yet) |
| 16:25 | W02a · Fixtures | End | Report: 15 fixture files, generator, `tools/manifest.py` checker (label totals 99500/102500/105500/111500 recomputed independently), registry providers/prompts/dataset/release, 5 borough scenarios + 11 cases; negative tests fail as expected |
| 16:26 | W02a · Fixtures | Merged | Merged into `main`; `make fixtures-check` 0 errors on main; generate + manifest write reproduces committed files byte for byte. Added `make fixtures`/`fixtures-check`; 000 §3 records the additions. Gaps: points (TP-10) and pet rules not seeded; 11 of 25 eval cases |
| 16:26 | W01 · Contracts | End | Report: spec 001, OpenAPI 3.1 with 14 operations, 14 JSON Schemas, 28 valid + 13 invalid examples, validator with semantic horizon check; 17 pytest pass; negative control fails as designed |
| 16:27 | W01 · Contracts | Merged | Merged into `main`. Validator: 14 schemas, 337 refs resolve, 41/41 examples; pytest 18 pass on main. Integrator decision: `rooms: 0` only for local-only trips (fixtures used it), added test. `make test-contracts` added; deviations folded into 000. Domain and web agents told to merge main and align |
| 16:28 | W02b · Store | End | Report: migration 0001 (14 tables, lease/result checks, composite FKs), seed loader, tp_store CRUD + idempotent runs + gapless event seq, `tp-admin` bin; 19 tests pass; real fixtures seed twice with identical counts |
| 16:29 | W02b · Store | Merged | Merged into `main`; re-ran on a fresh container (port 55400): 4 unit + 15 integration pass with `TP_REQUIRE_DB=1`; NYC fixtures seed (16 sources, 25 places, 43 routes, 36 offers). Added `make migrate`, `seed-nyc`, `test-db` |
| 16:29 | W03c · Model | End | Report: `ModelPort` fixture replay + `LocalCodex` adapter (process-group kill on timeout, model fallback). **Live Codex inference worked**: gpt-6-sol (default model refused for ChatGPT sign-in), propose 7.9 s, explain 4.8 s; all 4 labels matched the deterministic rule; replays recorded; 38 tests pass |
| 16:30 | W03c · Model | Merged | Merged into `main` (Cargo.lock conflict resolved by regeneration). 38 adapter tests pass on main; store tests still green. Open item: isolate the Codex child from user MCP servers/hooks before live excerpts |
| 16:31 | W02c · Worker | Start | Worktree `wp/W02c`, Postgres port 55421. Starts on jobs/leases; pulls in the domain crate when W03a merges |
| 16:31 | W03b · API | Start | Worktree `wp/W03b`, Postgres port 55422. Endpoints + SSE against merged store/contracts; pulls in the domain crate when W03a merges |
| 16:31 | W03a · Domain | Update | Has merged main; all 10 modules written (brief, catalog, horizon, money, planner, policy, schedule, time, wire, testkit); finishing tests |
| 16:37 | W03a · Domain | End | Report: horizon, brief validation matching the contract, catalog loader, 4-label planner, schedule builder, policy resolver; 56 tests (incl. 96 proptest cases); on real fixtures: 99500/102500/105500/111500, cap → value only, resort fee 107500, 17:59 → 0 / 18:00 → 32000, day rows match the product excerpt; 8/8 outputs pass the W01 schemas |
| 16:38 | W03a · Domain | Merged | Merged into `main` (Cargo.lock regenerated). Whole workspace on main: **113 tests pass, 0 fail** (domain 56, adapters 38, store 19 against the container). Integrator caught a seam mismatch: domain candidate IDs are hashes, replays used readable IDs; worker told to build model input from domain candidates and re-record the replay live. Worker and API told to merge main |
| 16:39 | W03d · Web | Update | UI is ready to look at in mock mode: 32 Vitest tests and the build pass in its worktree, 18 screenshots taken (9 screens × 1280/390 px). Mock preview served at http://127.0.0.1:5180 for user review |
| 16:40 | W03d · Web | End | Report: React UI for TP-01..06, 09, 13 aligned to the W01 contract (mocks serve the contract examples); SSE with polling fallback, seq-keyed reducer; keyboard + 390 px; 32 Vitest, tsc and build pass; journey screenshots at 2 widths |
| 16:41 | W03d · Web | Merged | Merged into `main`: 32 Vitest, tsc and build pass on main. Integrator fix: the contract examples had a 180-min airport buffer (spec is 120; domain already gives 120) — corrected in 3 examples, contract checks still pass. Added `make web`, `web-test`, `web-mock`; preview moved to main |
| 16:48 | W03b · API | End | Report: all 14 contract operations + healthz/readyz, SSE with Last-Event-ID replay + tail + heartbeat, idempotency, owner scoping, request/response schema validation at runtime; 18 tests pass; curl transcript against a live stack |
| 16:48 | W02c · Worker | End | Report: fenced jobs layer (claim/heartbeat/fenced append+commit/requeue/sweep, 13 tests), `tp-worker` 7-stage pipeline with model proposal + fallback, crash recovery; 12 worker tests; **live local Codex run → 4 variants, model ok (gpt-6-sol)**; replay re-recorded from real domain candidates, stable hash |
| 16:54 | W06a · Eval | Start | Worktree `wp/W06a` (started early, 16:42): independent Python oracle + HTTP runner + cases; runs against the stack once worker/API merge |
| 16:54 | W02c + W03b | Merged | Both merged into `main` (Cargo.lock regenerated). **Workspace: 158 tests pass, 0 fail** against Postgres. Integrator fix: API now unpacks the worker's `<span>/<tool>` so `tool_finished` events carry real tool names |
| 16:54 | Integration | Update | **First real end-to-end run** on host (Postgres container + tp-api + fixture tp-worker): live stages, 20 gapless events, replay hit (model ok), 99500/102500/105500/111500, cap → value + 3 over_cap, policy 0 / 32000 / unknown. [evidence/integration](evidence/integration/README.md) |
| 16:54 | Integration | Fix | Bug found on the real stack: Interest-led over-cap reason quoted USD 1,025 (cheapest over-cap plan) instead of USD 1,115 (the plan its rule picks). Fixed in `planner.rs` + regression assertion; 56 domain tests pass; re-verified on the live stack. Real UI available at http://127.0.0.1:8080 |
| 16:55 | W05a · E2E | Blocked | Agent launch failed twice with "Tool permission request failed: AbortError: Stream closed". Brief is written; retry on the next turn. Real-stack review UI stays up at http://127.0.0.1:8080 meanwhile |
| 17:11 | Session | Restart | Previous Claude session ended: eval agent (W06a) and the review servers stopped. W06a had WIP commits + uncommitted runner edits and was resumed with its context. Review stack restarted at http://127.0.0.1:8080 (readyz 200) |
| 17:11 | W05a · E2E | Start | Third launch succeeded; worktree created by hand at `.claude/worktrees/w05a` on `wp/W05a` (the automatic worktree failed because the session now starts outside the repo). Compose project `tp-w05a`, ports 8090/55431 |
| 17:11 | Integration | Fix | Removed the stale readable-ID Codex replay; adapter replay test now rebuilds its request from the pipeline-recorded replay. OpenAPI wording: missing Idempotency-Key → 422 (matches API). Workspace re-run: 158 pass, 0 fail |
| 17:11 | W06a · Eval | End | Report: independent Python oracle (never calls Rust), contract HTTP client, hard-constraint checks, gates, JSON/Markdown report; 19 cases (9 dev, 10 gold-candidate, 4 xfail with reasons); 48 pytest + 95 offline self-checks; dev 9/9 pass, p95 603 ms over 50 runs. **Found a real planner bug:** required vegetarian dinner silently dropped (gold-bk-veg-dinner) |
| 17:16 | W06a · Eval | Merged | Merged into `main`. On main: 48 pytest, 95/95 offline self-checks; dev split against the live stack 9/9, all mandatory gates pass (exit 0). Added `make eval-nyc`, `eval-gold`, `eval-codex` |
| 17:16 | Integration | Fix | Planner bug from the eval (required vegetarian dinner silently dropped): schedule now places a dinner when asked; a required one with no evidenced place makes the plan infeasible, a preferred one becomes a trade-off. 2 regression tests (58 domain tests pass). Gold split: 7 pass, 3 xfail, 0 hard-constraint violations (was 1) |
| 17:35 | W05a · E2E | End | Report: one 153 MB image (non-root, tini), Compose migrate/api/worker; Playwright on the real stack at 1280+390 px: 5 pass, 1 skip by design, 0 fail (TP-01/03/04/05/06/09/13); worker SIGKILL recovery passes (attempt 2, one run_completed). **Found 3 bugs**: replay key order-sensitive (browser runs always fell back), result not reloaded after a blip at completion, focus lost on Select while saving — each fixed in its own commit |
| 17:46 | W05a · E2E | Merged | Merged into `main` (Makefile conflict: kept both sides). Added `make stack-up`, `stack-down`, `e2e`, `e2e-recovery` |
| 17:46 | Integration | Fix | First container run failed one eval case: the shared cargo cache in the Dockerfile shipped a binary from an earlier checkout (cargo trusts mtimes). Dockerfile now refreshes workspace source mtimes before building; rebuilt image passes |
| 17:46 | Integration | Final | **All green on one build of main:** 161 Rust tests, 32 web tests, contracts 41/41 + 18, fixtures 0 errors; containers: Playwright 5 pass / 1 skip by design, SIGKILL recovery on attempt 2, eval dev 9/9 (all mandatory gates), gold 7 pass + 3 xfail, 0 violations. Operations guide updated with real commands. [Final verification](evidence/integration/final/README.md) |
| 19:09 | W04a | Start | Ferry departures and boarding buffers (`departure_buffer_missed`); new `transit.rs`; closes xfail gold-si-ferry-buffer; stack tp-w04a :8101 |
| 19:09 | W04b | Start | Route availability and step-free legs (`accessible_leg_unavailable`); new `access.rs`; closes xfail gold-bx-step-free; stack tp-w04b :8102 |
| 19:09 | W04c | Start | Multi-stop day paths (café → park → lantern); new `paths.rs`; closes xfail gold-bk-veg-lunch; stack tp-w04c :8103 |
| 19:09 | W04d | Start | Gold breadth: 10 → 25 gold-candidate trips across five boroughs, data and cases only, expectations derived by hand; stack tp-w04d :8104 |
| 19:17 | W04b | End | Report: `access.rs` leg rule (unavailable never used; required step-free only `step_free==true`; first stop needs a qualifying approach leg); `accessible_leg_unavailable` with route+place; preferred → trade-off. 167 Rust tests; gold 8 pass + 2 xfail; dev 9/9 |
| 19:18 | W04b | Merged | Merged into `main`; re-ran on main: 167 passed / 0 failed / 1 ignored, fixtures-check 0 errors. Integrator note: blocking reason travels as a parsed schedule-failure string — candidate for a typed error later |
| 19:18 | W04a | End | Report: `transit.rs` departure rule (next crossing ≥ boarding buffer after terminal arrival; boarding row; return crossing after last stop); `departure_buffer_missed` with route/bus/place refs and 16:20/16:55/16:50 arithmetic. 166 Rust tests; gold 8 pass + 2 xfail; dev 9/9 |
| 19:19 | W04a | Merged | Merged into `main` after W04b; spec note conflict resolved (both notes kept); re-ran on main: 172 passed / 0 failed / 1 ignored |
| 19:19 | W04c | End | Report: `paths.rs` shortest ≤3-leg chain when no direct route (every leg through `Ctx::route`, so W04b rule applies); lunch-first then travel to the anchor; pass-through place becomes a visit only if asked; required lunch never dropped. 168 Rust tests; gold 8 pass + 2 xfail; dev 9/9 |
| 19:25 | W04c | Merged | Merged into `main`; resolved `try_hop` and anchor-block conflicts with W04a/W04b (lunch-first only when the anchor is not behind a ferry); fixed a `Route` test literal for the new fields |
| 19:25 | Integrator | Fix | One shared `Blocking` type replaces W04a/W04b's two string encodings; per-project image tag (`TP_IMAGE_TAG`) so parallel stacks never share a build; dropped unused `tokio-stream` |
| 19:25 | W04 | Verified | Merged `main` on stack tp-w04main :8110: 180 Rust tests pass; **gold 10/10, 0 xfail**; dev 9/9; Playwright 5 pass / 1 skip; fixtures 0 errors — [evidence/W04/merge](evidence/W04/merge/README.md) |
| 19:28 | W04d | End | Report: 15 new gold-candidate trips (25 total, 5 per borough), expectations hand-derived; on its own stack gold 18 pass + 7 xfail, dev 9/9; 4 new planner gaps (evening shows, dated tickets, flexible dates + ferry, known not-step-free) |
| 19:33 | W04d | Merged | Merged into `main` without conflicts; 180 Rust tests, fixtures 0 errors. gold-si-flex-dates already passes with W04a (XPASS) → xfail removed |
| 19:33 | W04 | Final | Main on stack tp-w04main :8110: **gold 25 trips — 22 pass, 3 xfail, 0 fail**; dev 9/9; pytest 48, offline 158/158; Playwright 5 pass / 1 skip — [evidence/W04/final](evidence/W04/final/README.md) |
| 19:45 | W04e1 | Start | Evening timed entries: the day end comes from the data, not a fixed 20:00; closes gold-mn-theater; stack tp-w04e1 :8121 |
| 19:45 | W04e2 | Start | Dated ticket sessions: an admission with `session_local` is placed on that date and time; closes gold-bx-weekend; stack tp-w04e2 :8122 |
| 19:45 | W04e3 | Start | Known-false condition → `required_condition_unmet` → infeasible (unknown stays insufficient evidence); closes gold-si-step-free; stack tp-w04e3 :8123 |
| 19:45 | W07d | Start | In-depth docs as built: new README, architecture, operations, evaluation, contracts, lifecycle, delivery, evidence index, docs-site build; public-repo clean |
| 19:53 | W04e3 | End | Report: known-false condition on every candidate of a required kind → `required_condition_unmet` block, labels infeasible; any unknown → insufficient evidence; exclusion reasons name the condition. 187 Rust tests; gold 23 pass + 2 xfail; dev 9/9 |
| 19:54 | W04e3 | Merged | Merged into `main` without conflicts; re-ran on main: 187 passed / 0 failed / 1 ignored, fixtures 0 errors |
| 19:54 | W04e2 | End | Report: new `sessions.rs` reads `session_local`; the visit is pinned to that date and time; outside the trip or unreachable → unschedulable. All 26 scenarios diffed before/after: only gold-bx-weekend changed. 186 Rust tests; gold 23 pass + 2 xfail; dev 9/9 |
| 19:55 | W04e2 | Merged | Merged into `main` without conflicts; re-ran on main: 193 passed / 0 failed / 1 ignored, fixtures 0 errors |
| 19:55 | W04e1 | End | Report: new `schedule/evening.rs`; a timed stop may run past 20:00 if it and the trip back to lodging end by 23:00 (buffer + travel rows drawn); theater 19:00–21:30, walk back 21:45–21:57. 185 Rust tests; gold 23 pass + 2 xfail; dev 9/9 |
| 20:00 | W04e1 | Merged | Merged into `main` after W04e2/W04e3; resolved anchor failure reasons; evening tests now move the ticket's dated session with the show (W04e2 makes sessions win); 198 passed / 0 failed / 1 ignored |
| 20:00 | W04e | Final | Main on stack tp-w04main :8110: **gold 25/25, 0 xfail**; dev 9/9; pytest 48, offline 158/158; Playwright 5 pass / 1 skip; clippy -D warnings clean — [evidence/W04e/final](evidence/W04e/final/README.md) |
| 20:03 | W07d | End | Report: new README (quick start, repo map, 8 steps, worked example, screenshots); architecture, operations, evaluation, contracts, lifecycle, product, delivery, evidence rewritten from the code; docs-site 11 pages, Mermaid renders at 1280/390 px; flagged LICENSE, course refs, evidence paths, `make test` needs a db |
| 20:05 | W07d | Merged | Merged into `main`; integrator filled the README status, marked W04e/docs done, added the MIT LICENSE, made course-specific wording generic (Ideation, Codex adapter comment and key list, spec rule), `make test` now starts the db, scrubbed absolute local paths from 36 evidence logs; docs-site builds 11 pages, all links resolve |
| 20:31 | Integrator | Docs | House-style docs site in `website/` (astro-docs-site skill): night transit-map hero with living route lines, route sigils, taxi-yellow theme from the traveler UI, sidebar + TOC + prev/next, dark mode, 404; replaces `docs-site/`; GitHub Pages workflow with link check; 11 pages, 0 broken links / 0 missing anchors; fixed a living-ui reduced-motion selector bug in the skill |
| 20:42 | Integrator | Complete | **Phase 1A complete.** 18 agent packets merged; gold 25/25, dev 9/9, 198 Rust tests; public repo and docs site live (https://abhikanap.github.io/Travel-Planner/). Remaining human step: reviewer sign-off on the 25 gold trips |

## Work board

| Packet | State | Exit evidence or next action |
| --- | --- | --- |
| W00 · Ideation and docs | Complete | Handbook updated with four variants, TP-13, the Kartify-inspired lifecycle walkthrough and architecture comparisons. Verification runs are logged below. |
| W01 · Contract baseline | Complete | [Spec 001](specs/001-nyc-family-weekend.md), [OpenAPI](contracts/openapi.yaml), schemas, examples; `make test-contracts` |
| W02 · Local foundation | Complete | Migrations, idempotent seed, fenced leases and sweeper; worker SIGKILL recovery passes in containers ([W02b](evidence/W02b/README.md), [W02c](evidence/W02c/README.md)) |
| W03 · Local NYC slice | Complete | 995/1,025/1,055/1,115, cap → Value only, policy 0/320/Unknown, select + reload, live SSE stages; live local Codex inference passed schema checks (gpt-6-sol) ([integration](evidence/integration/final/README.md)) |
| W04–W06 · NYC breadth, UI and evaluation | Complete | W04a–d and W04e1–3 merged: multi-stop paths, ferry departures, step-free and unavailable legs, evening shows, dated tickets, known-unmet conditions; 25 gold-candidate trips (5 per borough) all pass, dev 9/9, Playwright journey and SIGKILL recovery pass ([W04e final](evidence/W04e/final/README.md)). Open for a human: reviewer sign-off to freeze the gold set |
| W07d · Docs and publishing | Complete | README and docs rewritten as built ([W07d](evidence/W07d/README.md)); public repo [abhikanap/Travel-Planner](https://github.com/abhikanap/Travel-Planner); docs site https://abhikanap.github.io/Travel-Planner/ deployed by `.github/workflows/docs-site.yml` |
| W07 · Connected NYC | Planned | Establish provider access, rights, expiry and failure behavior |
| W08 · Hosted NYC | Planned | Verify hosted credentials, isolation, recovery and release economics |
| W09–W10 · Europe and export | Planned | Validate two destination packs and traveler-reviewed printable itinerary |

## Decisions to revisit

| ID | Proposed working default | Owner / decision point |
| --- | --- | --- |
| D01 | Calendar horizon includes the current partial quarter and the next two complete quarters | Product owner before fixing public date behavior in W01 |
| D02 | First release compares and links to suppliers. Transactions occur at the supplier | Product owner before W03 interaction design |
| D03 | Local model execution uses the existing ChatGPT-authenticated CLI. Hosted worker uses separately provisioned Responses API. **Verified locally 2026-12-13:** the configured default model is refused for ChatGPT sign-in; adapter falls back to `gpt-6-sol` (propose 7.9 s, explain 4.8 s). Codex child isolation from user MCP servers/hooks is still open | Engineering at W03 and W08, respectively |
| D04 | First flight/stay vendors, rights, currencies and live search service remain open | Data owner at W07; locate sandbox inventory, fees, terms and retention rights |
| D05 | Initial hosted target is a container PaaS with managed PostgreSQL. Region, spend ceilings, retention and recovery objectives pending | Operator before W08 staging |
| D06 | Rome is the first proposed Italian city. Export includes a user-reviewed itinerary and confirmation status | Product owner at W09; review sample output with a traveler |
| D08 | Four comparison slots take precedence over the three-slot TP-05 draft. Interest-led is the proposed fourth label. The original two totals are retained. | Product owner can refine label and ranking before W01 |
| D07 | Release gates, latency targets and comparison search caps are proposed design values. **Measured fixture baseline 2026-12-13:** p95 603 ms over 50 warm runs on the host with no stage delay (W06a); 3.4 s in containers with the deliberate 400 ms per-stage delay | Evaluation owner at W06; approve the baseline and the delay setting for demos |

## Change history

| Date | Change | Evidence and outstanding work |
| --- | --- | --- |
| 2026-12-13 | Revised the [vision](Ideation.md) around NYC, budget variants, personal constraints and future Europe/Schengen export. | The [product specification](docs/product.md) initially introduced twelve traceable requirements and a worked family trip. |
| 2026-12-13 | Defined the Rust/JS/Python stack, local Codex boundary, async job protocol, databases, registries and provider modes. | [Architecture](docs/architecture.md), [contracts](docs/contracts.md) and [travel data](docs/evidence.md). Local status reported CLI 0.160.0 with ChatGPT sign-in. Live inference and hosted entitlement remain unverified. |
| 2026-12-13 | Defined independent evaluation, a phased implementation backlog, release gates and local-to-hosted migration. | [Evaluation](docs/evaluation.md), [agent handoff](docs/delivery.md) and [operations](docs/operations.md). Application tests and evaluation scores await implementation. |
| 2026-12-13 | Added a static Astro reader for the canonical Markdown, Mermaid diagrams and a reduced-motion-aware animated overview inspired by Kartify’s workflow illustrations. | The production handbook passed desktop and mobile browser checks. |
| 2026-12-13 | Revised TP-02–TP-12 with the requested UI labels and edge cases. Expanded the family case to Value, Balanced, Flexible/Comfort and Interest-led. | Updated product, architecture, contracts, delivery, evaluation and ideation. TP-05 now targets up to four distinct affordable plans with a reason for each missing label. |
| 2026-12-13 | Added TP-13, an eight-stage learning map, a synthetic handbook playback and a proposed owner-scoped live event stream with replay. | Based on Kartify’s live chat callback, completed-turn inspector and lifecycle cards. W03 will connect the real planner worker. [Execution lifecycle](docs/lifecycle.md) |
| 2026-12-13 | Compared stack alternatives by layer, including choices used in Kartify, and documented the evidence that would justify changing each decision. | [Architecture decisions](docs/architecture.md) and hosted streaming checks in [operations](docs/operations.md). |
| 2026-12-13 | Implemented Phase 1A with ten parallel agent packets (W01, W02a–c, W03a–d, W05a, W06a), each in its own worktree and merged by the integrator. | Rust workspace (domain, store, adapters, api, worker), React UI, Python eval, Docker/Compose, Playwright. Integrator fixes during merges: event tool names, over-cap reason uses the label's own rule, required dinner never dropped, example airport buffer 120 min, stale-image Dockerfile cache. [Final verification](evidence/integration/final/README.md). |
| 2026-12-13 | W04 · NYC breadth with seven more agent packets (W04a–d, W04e1–3): the six planner gaps found by evaluation closed, gold set grown from 10 to 25 trips. | Gold 25/25, dev 9/9, 198 Rust tests, Playwright pass — [W04/final](evidence/W04/final/README.md), [W04e/final](evidence/W04e/final/README.md). Gold set awaits reviewer sign-off. |
| 2026-12-13 | W07d rewrote the README and docs as built; published the code to the public GitHub repository as a scrubbed snapshot (no local paths or course references). | Fresh clone: fixtures 0 errors, 18 contract tests, 198 Rust tests pass. |
| 2026-12-14 | Docs site moved to the house-style Astro site in `website/` and deployed to GitHub Pages; repository description, homepage and topics set. Phase 1A marked complete. | 11 pages, 0 broken links / 0 missing anchors; two clean Pages deploys. |

## Verification record · December 13, 2026

| Check | Observed result |
| --- | --- |
| `cd docs-site && npm run build` | Ten static pages generated from the Markdown sources |
| Local document and build checks | Markdown links, example JSON, SVG XML and 156 local page/asset references resolved |
| Headless Chrome against the production preview | All ten routes passed at 1280 px and 390 px. Seven Mermaid diagrams rendered at each width, the overview SVG loaded, active navigation matched each page, and no page overflow or JavaScript error was observed |
| Lifecycle playback | Play, pause, next step, replay and reset passed at both widths. The published fixture step includes all four totals. Live worker streaming is specified for W03. |
| `codex --version` and `codex login status` | CLI and local login confirmed. A synthetic inference, application fixtures, databases, production credentials and runtime evaluation are future packet deliverables |

For each packet, append date, packet/requirement IDs, changed artifacts, verification command and result, blockers or decisions, and the next actionable packet. Distinguish design completion, implemented behavior and measured results. Revise [Ideation.md](Ideation.md) when a decision changes scope or user-visible behavior.
