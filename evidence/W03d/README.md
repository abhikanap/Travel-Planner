# W03d · Traveler web UI — evidence

App: `apps/web` (React 19 + TypeScript 5.9 + Vite 8, native CSS, MSW 2 mock). All output below is real command output from this worktree on 2026-12-13.

| File | What it proves |
| --- | --- |
| `npm-ci.log` | `npm ci` installs from the committed `package-lock.json` (exact pinned versions, 0 vulnerabilities). |
| `vitest.log` | `npm test -- --run`: 8 files, 32 tests pass — reducer (dedupe, out-of-order, gap/cursor, foreign run, retries grouped, terminal), stream fallback (polling, gap fill, reconnecting state), money and local-time formatting, TP-03 offer sort order, Compare (4 totals; cap 1000 → Value only, 3 over-cap reasons, disabled select, edit-budget action), policy rendering (18:00 → USD 320 with quote/section/cutoff, 17:59 → USD 0, std rate → Unknown, needs_input), brief error mapping (contract `error__several_fields.json`, flexible/indexed paths) and the form with the MSW node server (422 `outside_horizon` next to “Depart” via `aria-describedby`, entries kept; missing origin → Local-only), itinerary headers, image fallback, offer table labels/expiry/supplier links. |
| `tsc.log` | `npx tsc --noEmit` exits 0 (strict mode). |
| `build.log` | `npm run build` (tsc + vite build) succeeds; output `apps/web/dist`, base `/`; the mock code and MSW worker are not in `dist`. |
| `screenshots-report.json` | Checks recorded by `apps/web/scripts/screenshots.mjs` during the mock journey at 1280 px and 390 px: 422 field error + retained entry, keyboard expand of the active stage and focus kept on it while events arrive, connection label, four totals, policy 18:00 amount, itinerary headers, Flexible/Comfort still selected after a real page reload, cap 1000 reasons, no horizontal overflow (`scrollWidth == innerWidth`), reduced motion disables animation, no page errors (expected non-2xx fetch logs listed separately). |
| `screenshots/01-brief-*.png` | Trip brief form (worked case defaults). |
| `screenshots/02-brief-error-*.png` | End date 2027-07-01 → `outside_horizon` shown beside the field and in the error summary; entries retained. |
| `screenshots/03-inspector-mid-run-*.png` | “How this plan is being made” mid-run: research active (elapsed), expanded tool rows incl. a `retrying` provider call, progress line, “Updating · last event HH:MM:SS” (stream refused by the mock → polling fallback). |
| `screenshots/04-compare-cap-1200-*.png` | Four plans USD 995 / 1,025 / 1,055 / 1,115; “Refundable hold USD 100 — not in cash total”. |
| `screenshots/05-offers-*.png` | TP-03 offer table: one row per offer, sorted, Quote/Estimate/Refundable hold badges, local expiry with zone, supplier links. |
| `screenshots/06-policy-1800-*.png` | Fine print Q&A: Fri 18:00 → USD 320, quoted clause, section, local cutoff. |
| `screenshots/07-itinerary-*.png` | TP-04 day tables (Local time / Planned item / Duration), buffer and rest rows, Open in Maps links, illustrations. |
| `screenshots/08-saved-plan-after-reload-*.png` | Saved Flexible/Comfort revision 1 after a full page reload and “Reload saved plan” (GET selection snapshot). |
| `screenshots/09-compare-cap-1000-*.png` | After “Update brief and re-run” with USD 1,000 (PATCH If-Match + new run): Value only; three over-cap reasons with “Edit budget and re-run”; select disabled. |

Reproduce:

```bash
cd apps/web
npm ci && npm test -- --run && npx tsc --noEmit && npm run build
npm run dev:mock -- --port 5199 --strictPort --host 127.0.0.1 &   # MSW worked case
node scripts/screenshots.mjs                                       # uses system Chrome via playwright-core
```
