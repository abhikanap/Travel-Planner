# W06a evidence: Python evaluation runner

All output is real command output, captured on 2026-12-13 on this machine (macOS, Apple silicon).
Stack: `wp/W06a` with main merged (W02c worker and W03b API included). Own database `docker compose -p tp-w06a`
on port 55461, `tp-admin migrate` + `seed fixtures/nyc/v1`, `tp-api` on `127.0.0.1:18086`,
`tp-worker` with `MODEL_PROVIDER=fixture` (default stage delay 0, poll 500 ms). Torn down afterwards.

| File | Command (run from `evals/`) | What it shows |
| --- | --- | --- |
| `pytest.log` | `uv run pytest -q` | 48 passed. Oracle tests (worked totals, holds, cap 100000 / 99500 / 99499, fee counted once, bag fees, revision 107500, step-free exclusion, policy 17:59/18:00 and zone conversion, unknown/conflict/needs_input, horizon D01). checks.py run on `contracts/examples/valid/*.json` (valid passes; mutated total, overlap, duplicate, duration, hold-in-cash, label twice, quantity ×3, step-free stop all fail). Runner tested against a fake API built from the examples. No server needed. |
| `offline.log` | `uv run python -m tp_eval --offline` | 95/95 self-checks. All 19 case files validate. The oracle reproduces every case expectation and every fixture-scenario total, independently of the Rust code and of `tools/manifest.py`. |
| `run-fixture.log`, `run-fixture/report.json`, `run-fixture/summary.md` | `uv run python -m tp_eval --base-url http://127.0.0.1:18086 --cases cases --split dev --repeat 50 --out ../evidence/W06a/run-fixture` | Live dev split: 9/9 pass, **exit 0**. Every mandatory gate passes. Hard constraints: 0 violations over 18 variants and 7 event streams. Feasibility 6/6, critical policy 6/6 with 0 unsupported answers, citations 2/2, required cases 9/9. Latency of the worked case over 50 warm runs: median 575 ms, p95 603 ms. |
| `run-fixture-gold-candidate.log`, `run-fixture-gold-candidate/` | same command with `--split gold-candidate --out ../evidence/W06a/run-fixture-gold-candidate` | 6 pass, 4 xfail (planner gaps, reasons in the case files), **exit 1**. Cause: one real hard-constraint violation, where `gold-bk-veg-dinner` publishes a plan with no dinner even though `vegetarian_dinner` is required. Gold-candidate feasibility on non-xfail cases is 5/5 (advisory). |

The report rows carry the case ID, requirements, mode, release `nyc-local@1` (with the sha256 of
`registry/releases/nyc-local-v1.json` and the fixtures digest), the code revision, the clock, expected,
actual, metric, the result, latency and a hashed trace ID. Run IDs are hashed, and briefs and prompts
are left out of the reports.
