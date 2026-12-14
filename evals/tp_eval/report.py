"""Gates, JSON report and Markdown summary."""
from __future__ import annotations

import hashlib
import json
import subprocess
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from . import ORACLE_VERSION, __version__
from .paths import RELEASE, REPO
from .runner import CaseResult

P95_TARGET_MS = 5000


def git_revision() -> str:
    try:
        rev = subprocess.run(["git", "rev-parse", "--short=12", "HEAD"], cwd=REPO, capture_output=True,
                             text=True, check=True).stdout.strip()
        dirty = subprocess.run(["git", "status", "--porcelain", "--", "."], cwd=REPO, capture_output=True,
                               text=True).stdout.strip()
        return rev + ("-dirty" if dirty else "")
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def release_info() -> dict:
    raw = RELEASE.read_bytes()
    doc = json.loads(raw)
    return {"id": f"{doc['id']}@{doc['version']}", "file": str(RELEASE.relative_to(REPO)),
            "sha256": hashlib.sha256(raw).hexdigest(), "fixtures_digest": doc["fixtures"]["digest"],
            "dataset": doc["fixtures"]["dataset"], "status": doc.get("status"), "clock": doc.get("clock")}


def _gate(name: str, num: int, den: int, passed: bool, detail: str, mandatory: bool = True, threshold: str = "") -> dict:
    return {"name": name, "mandatory": mandatory, "numerator": num, "denominator": den,
            "threshold": threshold, "passed": passed, "detail": detail}


def compute_gates(results: list[CaseResult], missing_required: list[str], latency: dict | None,
                  required_total: int | None = None) -> list[dict]:
    gates = []
    # 1. Hard-constraint validity over every published variant and event stream (xfail cases included).
    hard = [(r.case.case_id, v) for r in results for v in r.violations]
    n_var = sum(r.variants_checked for r in results)
    n_ev = sum(r.event_streams_checked for r in results)
    gates.append(_gate("hard_constraint_validity", len(hard), n_var, not hard,
                       f"{len(hard)} violation(s) over {n_var} published variants and {n_ev} event streams "
                       f"(incl. response-schema checks)", threshold="0 violations"))
    # 2. Feasible/infeasible classification: dev split, non-xfail (gold-candidate reported separately).
    for split, mandatory in (("dev", True), ("gold-candidate", False)):
        fe = [(r, a) for r in results if r.case.split == split and not r.case.is_xfail
              for a in r.assertions if a.gate == "feasible_classification"]
        errs = [r for r in results if r.case.split == split and not r.case.is_xfail and r.error
                and "feasible" in r.case.expect]
        ok = sum(1 for _, a in fe if a.passed)
        den = len(fe) + len(errs)
        name = "feasible_classification" + ("" if split == "dev" else "_gold_candidate")
        if den == 0:
            continue  # split not in this run
        gates.append(_gate(name, ok, den, den > 0 and ok == den,
                           f"{ok}/{den} {split} cases classified as expected (non-xfail; errors count as wrong)",
                           mandatory=mandatory, threshold="all"))
    # 3. Policy correctness on critical cases, and zero unsupported answers anywhere.
    crit = [a for r in results if r.case.data.get("critical") and not r.case.is_xfail
            for a in r.assertions if a.gate == "policy_correctness"]
    unsupported = sum(1 for r in results for p in r.policy if p["unsupported"])
    ok = sum(1 for a in crit if a.passed)
    gates.append(_gate("policy_correctness", ok, len(crit), ok == len(crit) and unsupported == 0,
                       f"{ok}/{len(crit)} critical policy assertions correct; {unsupported} unsupported answer(s) overall",
                       threshold="all critical correct, 0 unsupported"))
    # 4. Citation linkage for every supported policy answer.
    cit = [p["citation_ok"] for r in results for p in r.policy if p["citation_ok"] is not None]
    gates.append(_gate("citation_linkage", sum(cit), len(cit), all(cit),
                       f"{sum(cit)}/{len(cit)} supported answers cite an existing clause of the offer "
                       f"(section, verbatim quote, cutoff)", threshold="100%"))
    # 5. Comparable cheapest (advisory until the gold set is frozen).
    cc = [a for r in results for a in r.assertions if a.gate == "comparable_cheapest"]
    gates.append(_gate("comparable_cheapest", sum(a.passed for a in cc), len(cc), all(a.passed for a in cc),
                       "value variant total equals the oracle's enumerated minimum", mandatory=False, threshold="100%"))
    # 6. Runner errors and missing required cases.
    errors = [r.case.case_id for r in results if r.error and not r.case.is_xfail]
    gates.append(_gate("no_runner_errors", len(errors), len(results), not errors,
                       f"errors: {errors}" if errors else "no setup/timeout errors in non-xfail cases"))
    req_n = required_total if required_total is not None else len(missing_required)
    gates.append(_gate("required_cases_present", req_n - len(missing_required), req_n, not missing_required,
                       f"missing: {missing_required}" if missing_required else "all required cases present"))
    if latency and latency.get("n"):
        gates.append(_gate("latency_p95", int(latency["p95_ms"]), latency["n"], latency["p95_ms"] <= P95_TARGET_MS,
                           f"p95 {latency['p95_ms']} ms over {latency['n']} warm runs (median {latency['median_ms']} ms)",
                           mandatory=False, threshold=f"p95 <= {P95_TARGET_MS} ms (doc target is over 50 runs)"))
    return gates


def build_report(results: list[CaseResult], *, mode: str, base_url: str, split: str, clock: str,
                 missing_required: list[str], load_problems: list[str], latency: dict | None,
                 suite: dict, started: str, required_total: int | None = None) -> dict:
    rel, rev = release_info(), git_revision()
    gates = compute_gates(results, missing_required, latency, required_total)
    rows, cases = [], []
    for r in results:
        c = r.case
        base = {"case_id": c.case_id, "requirements": c.requirements, "mode": mode, "case_mode": c.mode,
                "release": rel["id"], "release_digest": rel["sha256"], "fixtures_digest": rel["fixtures_digest"],
                "code_revision": rev, "clock": c.clock, "latency_ms": r.latency_ms, "usage": None,
                "trace_ids": r.trace_ids()}
        for a in r.assertions:
            rows.append(dict(base, metric=a.metric, expected=a.expected, actual=a.actual,
                             result="error" if a.metric == "runner" else ("pass" if a.passed else "fail"),
                             advisory=a.advisory))
        for v in r.violations:
            rows.append(dict(base, metric=f"hard:{v['code']}", expected="no violation", actual=f"{v['path']}: {v['message']}",
                             result="fail", advisory=False))
        cases.append({"case_id": c.case_id, "split": c.split, "requirements": c.requirements, "case_mode": c.mode,
                      "borough": c.data.get("borough"), "critical": bool(c.data.get("critical")),
                      "outcome": r.outcome, "xfail_reason": c.data.get("xfail"), "error": r.error,
                      "latency_ms": r.latency_ms, "variants_checked": r.variants_checked,
                      "violations": len(r.violations), "failed_metrics": [a.metric for a in r.assertions
                                                                           if not a.passed and not a.advisory],
                      "model": r.model, "trace_ids": r.trace_ids()})
    outcomes: dict[str, int] = {}
    for c in cases:
        outcomes[c["outcome"]] = outcomes.get(c["outcome"], 0) + 1
    by_split: dict[str, int] = {}
    for c in cases:
        by_split[c["split"]] = by_split.get(c["split"], 0) + 1
    mandatory_failed = [g["name"] for g in gates if g["mandatory"] and not g["passed"]]
    return {
        "schema": "tp-eval-report/1", "runner_version": __version__, "oracle_version": ORACLE_VERSION,
        "started_at": started, "finished_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "mode": mode, "base_url": base_url, "split": split, "clock": clock, "release": rel, "code_revision": rev,
        "denominators": {"cases": len(cases), "by_split": by_split, "by_outcome": outcomes,
                         "rows": len(rows), "gold_target": suite.get("gold_target", 25),
                         "gold_candidates_available": suite.get("_gold_candidates_available")},
        "load_problems": load_problems, "missing_required": missing_required,
        "gates": gates, "mandatory_failed": mandatory_failed, "latency": latency,
        "cases": cases, "rows": rows,
        "exit_code": 1 if (mandatory_failed or load_problems) else 0,
    }


def _fmt(v: Any) -> str:
    s = json.dumps(v, ensure_ascii=False) if not isinstance(v, str) else v
    return (s[:90] + "…") if len(s) > 90 else s


def markdown(rep: dict) -> str:
    d = rep["denominators"]
    lines = [f"# Travel Planner evaluation · {rep['mode']} · split `{rep['split']}`", "",
             f"- Base URL: `{rep['base_url']}` · clock `{rep['clock']}`",
             f"- Release `{rep['release']['id']}` sha256 `{rep['release']['sha256'][:16]}…`, fixtures digest "
             f"`{rep['release']['fixtures_digest'][:16]}…` · code `{rep['code_revision']}`",
             f"- Runner {rep['runner_version']} · oracle {rep['oracle_version']} · {rep['started_at']} → {rep['finished_at']}",
             f"- Cases: **{d['cases']}** ({', '.join(f'{k} {v}' for k, v in sorted(d['by_split'].items()))}); "
             f"outcomes: {', '.join(f'{k} {v}' for k, v in sorted(d['by_outcome'].items()))}",
             f"- Held-out gold target {d['gold_target']} trips; gold candidates available: "
             f"{d.get('gold_candidates_available')}", "",
             f"**Exit code {rep['exit_code']}**" + (f" — mandatory gates failed: {', '.join(rep['mandatory_failed'])}"
                                                 if rep["mandatory_failed"] else " — all mandatory gates passed"), "",
             "## Gates", "", "| Gate | Mandatory | Result | n/N | Threshold | Detail |", "| --- | --- | --- | --- | --- | --- |"]
    for g in rep["gates"]:
        lines.append(f"| {g['name']} | {'yes' if g['mandatory'] else 'advisory'} | {'PASS' if g['passed'] else 'FAIL'} "
                     f"| {g['numerator']}/{g['denominator']} | {g['threshold']} | {g['detail']} |")
    if rep.get("latency"):
        lt = rep["latency"]
        lines += ["", "## Latency (worked case, warm)", "",
                  f"n={lt.get('n')} median={lt.get('median_ms')} ms p95={lt.get('p95_ms')} ms "
                  f"min={lt.get('min_ms')} max={lt.get('max_ms')} errors={len(lt.get('errors') or [])}"]
    lines += ["", "## Cases", "", "| Case | Split | Mode | Reqs | Outcome | Latency ms | Failed metrics / note |",
              "| --- | --- | --- | --- | --- | --- | --- |"]
    for c in rep["cases"]:
        note = ", ".join(c["failed_metrics"]) or ""
        if c["violations"]:
            note += f" {c['violations']} hard violation(s)"
        if c["xfail_reason"]:
            note += f" (xfail: {c['xfail_reason']})"
        if c["error"]:
            note += f" ERROR {c['error'][:120]}"
        lines.append(f"| {c['case_id']} | {c['split']} | {c['case_mode']} | {', '.join(c['requirements'])} | "
                     f"{c['outcome']} | {c['latency_ms']} | {note.strip()} |")
    fails = [r for r in rep["rows"] if r["result"] != "pass"]
    if fails:
        lines += ["", "## Failed or advisory rows", "", "| Case | Metric | Expected | Actual | Result |",
                  "| --- | --- | --- | --- | --- |"]
        for r in fails[:200]:
            lines.append(f"| {r['case_id']} | {r['metric']} | {_fmt(r['expected'])} | {_fmt(r['actual'])} | "
                         f"{r['result']}{' (advisory)' if r.get('advisory') else ''} |")
    if rep["load_problems"]:
        lines += ["", "## Case load problems", ""] + [f"- {p}" for p in rep["load_problems"]]
    return "\n".join(lines) + "\n"


def write(rep: dict, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    (out / "report.json").write_text(json.dumps(rep, indent=2, ensure_ascii=False) + "\n")
    (out / "summary.md").write_text(markdown(rep))
