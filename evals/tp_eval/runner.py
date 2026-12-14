"""Run cases over HTTP, score them against the case expectations and the oracle."""
from __future__ import annotations

import hashlib
import statistics
import time
import traceback
from dataclasses import dataclass, field
from typing import Any

from . import checks
from . import oracle as orc
from .cases import Case, scenario_case
from .client import ApiError, Client, Resp

# Violation codes that describe the planner's published output (hard-constraint validity gate).
HARD_CODES_EXCLUDED = {"policy_status", "policy_penalty", "policy_clause_ids", "policy_cutoff"}


@dataclass
class Assertion:
    metric: str
    expected: Any
    actual: Any
    passed: bool
    gate: str | None = None        # which gate this assertion feeds
    advisory: bool = False         # reported, never fails the case

    def as_dict(self) -> dict:
        return dict(self.__dict__)


@dataclass
class CaseResult:
    case: Case
    assertions: list[Assertion] = field(default_factory=list)
    violations: list[dict] = field(default_factory=list)   # hard-constraint violations (published output)
    variants_checked: int = 0
    event_streams_checked: int = 0
    policy: list[dict] = field(default_factory=list)       # scored policy answers
    error: str | None = None
    latency_ms: float | None = None
    run_ids: list[str] = field(default_factory=list)
    model: dict | None = None

    def add(self, metric: str, expected: Any, actual: Any, passed: bool | None = None, **kw: Any) -> Assertion:
        a = Assertion(metric, expected, actual, (expected == actual) if passed is None else passed, **kw)
        self.assertions.append(a)
        return a

    @property
    def raw_outcome(self) -> str:
        if self.error:
            return "error"
        bad = [a for a in self.assertions if not a.passed and not a.advisory]
        return "fail" if bad or self.violations else "pass"

    @property
    def outcome(self) -> str:
        raw = self.raw_outcome
        if self.case.is_xfail:
            return {"pass": "xpass", "fail": "xfail", "error": "xfail"}[raw]
        return raw

    def trace_ids(self) -> list[str]:
        """Redacted trace IDs: a short hash of each run_id (no raw identifiers in reports)."""
        return [hashlib.sha256(r.encode()).hexdigest()[:12] for r in self.run_ids]


# --------------------------------------------------------------------------- helpers
def _expect_status(r: Resp, status: int, what: str) -> None:
    if r.status != status:
        raise ApiError(f"{what} expected HTTP {status}", r)


def _plan(cli: Client, res: CaseResult, brief: dict, deadline_s: float) -> tuple[str, str, dict, dict]:
    """Create trip + run, wait, page events, fetch variants. Returns (trip_id, run_id, status, variants)."""
    t0 = time.perf_counter()
    tr = cli.create_trip(brief)
    _expect_status(tr, 201, "create trip")
    res.violations += checks.schema_errors("trip", tr.body, "trip/")
    trip_id, rev = tr.body["trip_id"], tr.body.get("revision", 1)
    rr, _ = cli.create_run(trip_id, rev)
    _expect_status(rr, 202, "create run")
    res.violations += checks.schema_errors("run-status", rr.body, "run/")
    run_id = rr.body["run_id"]
    res.run_ids.append(run_id)
    st = cli.wait_run(run_id, deadline_s)
    res.violations += checks.schema_errors("run-status", st.body, "run/")
    vr = cli.variants(run_id) if st.body["state"] == "completed" else None
    res.latency_ms = round((time.perf_counter() - t0) * 1000, 1)
    events, pages = cli.events(run_id)
    res.event_streams_checked += 1
    res.violations += checks.check_events(events, run_id, [p.body for p in pages])
    res.violations += checks.terminal_matches_state(events, st.body["state"])
    res.add("run_state", "completed", st.body["state"])
    variants: dict = {}
    if vr is not None:
        if vr.status != 200:
            raise ApiError("GET variants", vr)
        variants = vr.body
        res.model = variants.get("model")
    return trip_id, run_id, st.body, variants


def _score_variants(res: CaseResult, brief: dict, variants: dict, cat: orc.Catalog) -> None:
    exp = res.case.expect
    vs = variants.get("variants") or []
    res.variants_checked += len(vs)
    res.violations += checks.check_variants(variants, brief, cat)
    by_label = {v["label"]: v for v in vs}
    missing = {m["label"]: m.get("reason_code") for m in variants.get("missing_labels") or []}
    if "feasible" in exp:
        res.add("feasible", exp["feasible"], bool(vs), gate="feasible_classification")
    for label, total in (exp.get("cash_totals_minor") or {}).items():
        res.add(f"cash_total.{label}", total, (by_label.get(label) or {}).get("cash_total_minor"))
    for label, total in (exp.get("holds_total_minor") or {}).items():
        res.add(f"holds_total.{label}", total, (by_label.get(label) or {}).get("holds_total_minor"))
    if "labels" in exp:
        res.add("labels", exp["labels"], [v["label"] for v in vs])
    for label, code in (exp.get("missing_labels") or {}).items():
        res.add(f"missing_label.{label}", code, missing.get(label))
    if "value_offer_ids" in exp:
        got = by_label.get("value", {}).get("offer_ids")
        # Itemized mandatory fees and holds may ride along as their own lines; compare the base picks.
        base = sorted(o for o in got or [] if (cat.offer(o) or {}).get("kind") not in ("mandatory_fee", "hold"))
        res.add("value_offer_ids", sorted(exp["value_offer_ids"]), base if got else None)
    for item in exp.get("excluded_items") or []:
        holders = [v["label"] for v in vs if item in {x.get("item_id") for x in v.get("exclusions") or []}]
        res.add(f"excluded.{item}", [v["label"] for v in vs], holders, passed=bool(vs) and len(holders) == len(vs))
        stops = [v["label"] for v in vs if item in (v.get("stop_ids") or [])]
        res.add(f"not_scheduled.{item}", [], stops)
    if exp.get("blocking") and not vs:
        codes = sorted({c for c in missing.values() if c} | {w.get("code") for w in variants.get("warnings") or []})
        want = exp["blocking"]["reason_code"]
        res.add("blocking_reason", want, codes, passed=want in codes, advisory=True)
    if exp.get("day_excerpt") and vs:
        want = [_norm_row(r) for r in exp["day_excerpt"]["rows"]]
        got = [_norm_row(r) for r in _excerpt(by_label.get("value") or vs[0], exp["day_excerpt"])]
        res.add("day_excerpt", want, got)
    # Comparable cheapest result: the value variant against the oracle's own enumeration.
    if orc.search_scope(brief) and vs and "value" in by_label:
        try:
            want = orc.label_outcome(cat, brief, res.case.clock).totals().get("value")
            res.add("comparable_cheapest", want, by_label["value"]["cash_total_minor"], gate="comparable_cheapest",
                    advisory=True)
        except ValueError:
            pass


def _norm_row(r: list) -> list:
    """The contract lets a buffer row carry ref_id null (contracts/examples); compare its time only."""
    r = list(r)
    if r[2] == "buffer":
        r[3] = "*"
    return r


def _excerpt(variant: dict, spec: dict) -> list:
    rows = next((d.get("rows") for d in variant.get("days") or [] if d.get("date") == spec["date"]), []) or []
    want_starts = {r[0] for r in spec["rows"]}
    got = [[r["start_local"][11:16], r["end_local"][11:16], r["kind"], r.get("ref_id"), r["duration_min"]] for r in rows]
    first = next((i for i, g in enumerate(got) if g[0] == spec["rows"][0][0]), None)
    return got[first:first + len(spec["rows"])] if first is not None else [g for g in got if g[0] in want_starts]


def _ask_policy(cli: Client, res: CaseResult, run_id: str, cat: orc.Catalog) -> None:
    for i, q in enumerate(res.case.expect.get("policy") or []):
        body = {"offer_id": q["offer_id"], "question": q.get("question", "What would it cost to cancel?")}
        if "scenario_time_local" in q:
            body["scenario_time_local"] = q["scenario_time_local"]
        if q.get("scenario_zone"):
            body["scenario_zone"] = q["scenario_zone"]
        r = cli.policy_answer(run_id, body)
        if r.status != 200:
            res.add(f"policy[{i}].http", 200, r.status, gate="policy_correctness")
            res.policy.append({"correct": False, "unsupported": False, "citation_ok": None, "violations": []})
            continue
        expected = {k: q[k] for k in ("status", "penalty_minor", "clause_ids", "cutoff_local") if k in q}
        scored = checks.check_policy_answer(r.body, q["offer_id"], expected, cat)
        res.policy.append(scored)
        label = f"policy[{i}] {q['offer_id']}@{q.get('scenario_time_local')}"
        res.add(label, expected, {k: r.body.get(k) for k in expected}, passed=scored["correct"], gate="policy_correctness")
        if scored["citation_ok"] is not None:
            res.add(f"{label}.citation", True, scored["citation_ok"], gate="citation_linkage")
        res.add(f"{label}.no_unsupported", False, scored["unsupported"], gate="policy_correctness")


# --------------------------------------------------------------------------- modes
def run_case(cli: Client, case: Case, cat: orc.Catalog, deadline_s: float) -> CaseResult:
    res = CaseResult(case)
    try:
        mode = case.mode
        if mode == "reject":
            t0 = time.perf_counter()
            r = cli.create_trip(case.brief)
            res.latency_ms = round((time.perf_counter() - t0) * 1000, 1)
            exp = case.expect["error"]
            res.add("http_status", exp["status"], r.status)
            if r.body is not None and not r.ok:
                res.violations += checks.schema_errors("error", r.body, "error/")
            fields = r.error_fields()
            res.add("error_code", exp["code"], r.error_code, passed=any(c == exp["code"] for c, _ in fields))
            if "field" in exp:
                res.add("error_field", exp["field"], [f for _, f in fields],
                        passed=(exp["code"], exp["field"]) in fields)
        elif mode in ("plan", "policy"):
            trip_id, run_id, st, variants = _plan(cli, res, case.brief, deadline_s)
            if variants:
                _score_variants(res, case.brief, variants, cat)
            _ask_policy(cli, res, run_id, cat)
        elif mode == "idempotency":
            t0 = time.perf_counter()
            tr = cli.create_trip(case.brief)
            _expect_status(tr, 201, "create trip")
            trip_id = tr.body["trip_id"]
            r1, key = cli.create_run(trip_id, 1)
            r2, _ = cli.create_run(trip_id, 1, key)
            _expect_status(r1, 202, "create run")
            res.run_ids.append(r1.body["run_id"])
            res.add("second_status", 202, r2.status)
            res.add("same_run_id", True, r1.body.get("run_id") == (r2.body or {}).get("run_id"))
            if case.expect.get("changed_body_conflict"):
                r3, _ = cli.create_run(trip_id, 2, key)
                res.add("changed_body_conflict", [409, "idempotency_conflict"], [r3.status, r3.error_code])
            st = cli.wait_run(r1.body["run_id"], deadline_s)
            res.latency_ms = round((time.perf_counter() - t0) * 1000, 1)
            events, pages = cli.events(r1.body["run_id"])
            res.event_streams_checked += 1
            res.violations += checks.check_events(events, r1.body["run_id"], [p.body for p in pages])
            res.add("one_run_queued", 1, sum(1 for e in events if e.get("kind") == "run_queued"))
            res.add("run_state", "completed", st.body["state"])
        elif mode == "select_reload":
            trip_id, run_id, st, variants = _plan(cli, res, case.brief, deadline_s)
            if variants:
                _score_variants(res, case.brief, variants, cat)
            label = case.data.get("select_label", "value")
            v = next((x for x in variants.get("variants") or [] if x["label"] == label), None)
            if v is None:
                raise ApiError(f"no {label} variant to select")
            p1 = cli.put_selection(trip_id, run_id, v["variant_id"], 0)
            res.add("put_selection", 200, p1.status)
            res.violations += checks.schema_errors("selection-response", p1.body, "selection/") if p1.ok else []
            g = cli.reload_selection(trip_id)
            res.add("reload_status", 200, g.status)
            if g.ok:
                res.violations += checks.schema_errors("selection-response", g.body, "selection/")
                res.add("selection_persists", [run_id, v["variant_id"], (p1.body or {}).get("revision")],
                        [g.body.get("run_id"), g.body.get("variant_id"), g.body.get("revision")])
                snap = g.body.get("variant") or {}
                if snap:
                    res.add("snapshot_cash_total", v["cash_total_minor"], snap.get("cash_total_minor"))
            if case.expect.get("stale_selection_rejected"):
                p2 = cli.put_selection(trip_id, run_id, v["variant_id"], 0)
                res.add("stale_selection_rejected", [409, "stale_revision"], [p2.status, p2.error_code])
        else:
            raise ValueError(f"unknown mode {mode}")
    except Exception as exc:  # noqa: BLE001 - every failure is reported as a case error
        res.error = f"{type(exc).__name__}: {exc}"
        res.add("runner", "no error", traceback.format_exception_only(type(exc), exc)[-1].strip()[:300], passed=False)
    return res


def latency_series(cli: Client, brief: dict, repeat: int, deadline_s: float) -> dict:
    """1 warm-up + `repeat` measured runs of one brief: POST /runs -> terminal state -> variants."""
    samples: list[float] = []
    errors: list[str] = []
    tr = cli.create_trip(brief)
    _expect_status(tr, 201, "create trip")
    trip_id = tr.body["trip_id"]
    for i in range(repeat + 1):
        try:
            t0 = time.perf_counter()
            rr, _ = cli.create_run(trip_id, tr.body.get("revision", 1))
            _expect_status(rr, 202, "create run")
            st = cli.wait_run(rr.body["run_id"], deadline_s, interval_s=0.02)
            if st.body["state"] != "completed":
                raise ApiError(f"run ended {st.body['state']}")
            _expect_status(cli.variants(rr.body["run_id"]), 200, "variants")
            ms = (time.perf_counter() - t0) * 1000
            if i > 0:
                samples.append(round(ms, 1))
        except Exception as exc:  # noqa: BLE001
            errors.append(f"{type(exc).__name__}: {exc}"[:300])
    return summarize(samples, errors)


def summarize(samples: list[float], errors: list[str] | None = None) -> dict:
    out: dict = {"n": len(samples), "errors": errors or [], "samples_ms": samples}
    if samples:
        s = sorted(samples)
        rank = max(1, -(-95 * len(s) // 100))  # nearest-rank p95
        out.update(median_ms=round(statistics.median(s), 1), p95_ms=s[rank - 1], min_ms=s[0], max_ms=s[-1])
    return out


__all__ = ["run_case", "latency_series", "summarize", "CaseResult", "scenario_case"]
