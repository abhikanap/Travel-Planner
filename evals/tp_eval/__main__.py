"""CLI.

    uv run python -m tp_eval --offline
    uv run python -m tp_eval --base-url http://127.0.0.1:8080 --cases evals/cases --split dev \
        --out evidence/W06a/run-fixture [--mode fixture] [--repeat 20]

Exit 0 only when every mandatory gate passes, no non-xfail case errored, every required case
is present and every case file validates. --offline runs the oracle self-checks only.
"""
from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone

from . import oracle as orc
from . import report, selfcheck
from .cases import load_cases, load_suite
from .client import Client
from .paths import CASES, EVIDENCE, FIXTURES, REPO, resolve
from .runner import latency_series, run_case


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="tp_eval", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--base-url", default="http://127.0.0.1:8080")
    ap.add_argument("--cases", default=str(CASES))
    ap.add_argument("--split", default="dev", choices=["dev", "gold-candidate", "gold", "all"])
    ap.add_argument("--mode", default="fixture", help="profile label for the report: fixture | local-codex | hosted")
    ap.add_argument("--out", default=None, help="output directory (default evidence/W06a/run-<mode>)")
    ap.add_argument("--repeat", type=int, default=0, help="N warm runs of the latency case (plus one warm-up)")
    ap.add_argument("--latency-case", default="dev-family-cutoff")
    ap.add_argument("--deadline", type=float, default=60.0, help="seconds to wait for each run")
    ap.add_argument("--only", action="append", default=[], help="run only these case_ids (repeatable)")
    ap.add_argument("--offline", action="store_true", help="oracle self-checks only; no server")
    ap.add_argument("--fixtures", default=str(FIXTURES))
    a = ap.parse_args(argv)
    cases_dir, fixtures = resolve(a.cases), resolve(a.fixtures)

    if a.offline:
        return offline(cases_dir, fixtures, a.out)

    started = datetime.now(timezone.utc).isoformat(timespec="seconds")
    cases, problems = load_cases(cases_dir, a.split, fixtures)
    suite = load_suite(cases_dir)
    all_cases, _ = load_cases(cases_dir, "all", fixtures)
    suite["_gold_candidates_available"] = sum(1 for c in all_cases if c.split == "gold-candidate")
    splits = ["dev", "gold-candidate", "gold"] if a.split == "all" else [a.split]
    required = [r for s in splits for r in (suite.get("required") or {}).get(s, [])]
    present = {c.case_id for c in cases}
    missing_required = [r for r in required if r not in present]
    if a.only:
        cases = [c for c in cases if c.case_id in a.only]
        missing_required = [r for r in missing_required if r in a.only]
    out = resolve(a.out) if a.out else EVIDENCE / f"run-{a.mode}"
    cat = orc.Catalog.load(fixtures)

    cli = Client(a.base_url)
    if not cli.healthy():
        print(f"ERROR: {a.base_url}/healthz is not reachable; start the stack (make dev-fixture) first", file=sys.stderr)
        return 2
    results = []
    for c in cases:
        r = run_case(cli, c, cat, a.deadline)
        tag = r.outcome.upper()
        bad = [x.metric for x in r.assertions if not x.passed and not x.advisory]
        print(f"{tag:5} {c.case_id:34} {c.mode:13} {r.latency_ms or 0:8.1f} ms"
              f"{'  ' + ', '.join(bad)[:150] if bad else ''}{f'  [{len(r.violations)} hard]' if r.violations else ''}"
              f"{'  ' + r.error[:150] if r.error else ''}", flush=True)
        for v in r.violations[:5]:
            print(f"        hard {v['code']} {v['path']}: {v['message'][:150]}")
        results.append(r)
    latency = None
    if a.repeat > 0:
        lc = next((c for c in all_cases if c.case_id == a.latency_case), None)
        if lc is None:
            problems.append(f"latency case {a.latency_case} not found")
        else:
            latency = latency_series(cli, lc.brief, a.repeat, a.deadline)
            latency["case_id"] = lc.case_id
            print(f"latency {lc.case_id}: n={latency['n']} median={latency.get('median_ms')} ms "
                  f"p95={latency.get('p95_ms')} ms errors={len(latency['errors'])}")
    cli.close()
    rep = report.build_report(results, mode=a.mode, base_url=a.base_url, split=a.split, clock=orc.DEFAULT_CLOCK,
                              missing_required=missing_required, load_problems=problems, latency=latency,
                              suite=suite, started=started, required_total=len(required))
    report.write(rep, out)
    print()
    for g in rep["gates"]:
        print(f"gate {g['name']:32} {'PASS' if g['passed'] else 'FAIL'}{'' if g['mandatory'] else ' (advisory)'}  "
              f"{g['numerator']}/{g['denominator']}  {g['detail']}")
    shown = out.relative_to(REPO) if out.is_relative_to(REPO) else out
    print(f"\ncases {rep['denominators']['by_outcome']}  report: {shown / 'report.json'}  summary: {shown / 'summary.md'}")
    print(f"exit {rep['exit_code']}" + (f" (mandatory failed: {rep['mandatory_failed']})" if rep["mandatory_failed"] else ""))
    return rep["exit_code"]


def offline(cases_dir, fixtures, out_arg) -> int:
    results = selfcheck.run(cases_dir, fixtures)
    for name, ok, detail in results:
        print(f"{'PASS' if ok else 'FAIL'} {name}{'  — ' + detail if detail and not ok else ''}")
    failed = [r for r in results if not r[1]]
    cases, _ = load_cases(cases_dir, "all", fixtures)
    suite = load_suite(cases_dir)
    by = {}
    for c in cases:
        by[c.split] = by.get(c.split, 0) + 1
    gold = by.get("gold-candidate", 0) + by.get("gold", 0)
    print(f"\ncases: {len(cases)} ({', '.join(f'{k} {v}' for k, v in sorted(by.items()))}); "
          f"docs/evaluation.md asks for {suite.get('gold_target', 25)} held-out trips, {gold} gold candidates exist "
          f"({by.get('gold', 0)} frozen gold)")
    print(f"offline self-checks: {len(results) - len(failed)}/{len(results)} passed")
    if out_arg:
        out = resolve(out_arg)
        out.mkdir(parents=True, exist_ok=True)
        (out / "offline.json").write_text(json.dumps(
            {"checks": [{"name": n, "passed": ok, "detail": d} for n, ok, d in results],
             "passed": len(results) - len(failed), "total": len(results)}, indent=2) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
