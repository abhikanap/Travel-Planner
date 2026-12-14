"""Offline self-checks: oracle vs frozen case expectations, scenario files and contract examples.

No server is contacted. Used by `python -m tp_eval --offline` and mirrored by the pytest suite.
"""
from __future__ import annotations

import copy
import json
from datetime import date
from pathlib import Path

from . import checks
from . import oracle as orc
from .cases import Case, load_cases, load_suite
from .paths import EXAMPLES, FIXTURES


def _ex(name: str) -> dict:
    return json.loads((EXAMPLES / "valid" / f"{name}.json").read_text())


def mutations(result: dict) -> dict[str, dict]:
    """Corrupted copies of a valid VariantsResult, each of which checks.py must reject."""
    out = {}
    m = copy.deepcopy(result)
    m["variants"][0]["cash_total_minor"] += 100
    out["total_off_by_100"] = m
    m = copy.deepcopy(result)
    rows = m["variants"][0]["days"][0]["rows"]
    rows[1]["start_utc"], rows[1]["start_local"] = rows[0]["start_utc"], rows[0]["start_local"]
    rows[1]["duration_min"] += rows[0]["duration_min"]
    out["overlapping_rows"] = m
    m = copy.deepcopy(result)
    dup = copy.deepcopy(m["variants"][0])
    dup["label"], dup["rank"] = m["variants"][1]["label"], 2
    m["variants"][1] = dup
    out["duplicate_variant"] = m
    m = copy.deepcopy(result)
    m["variants"][0]["days"][0]["rows"][0]["duration_min"] += 5
    out["duration_not_utc_delta"] = m
    m = copy.deepcopy(result)
    v = m["variants"][2]
    hold = next(ln for ln in v["cost_lines"] if ln["type"] == "hold")
    hold["included_in_cash"] = True
    v["cash_total_minor"] += hold["party_total_minor"]
    out["hold_in_cash"] = m
    m = copy.deepcopy(result)
    m["missing_labels"] = [{"label": "interest_led", "reason_code": "over_cap", "reason": "x"}]
    out["label_twice"] = m
    m = copy.deepcopy(result)
    ln = m["variants"][0]["cost_lines"][0]
    ln["party_total_minor"] *= 3
    m["variants"][0]["cash_total_minor"] += 2 * (ln["party_total_minor"] // 3)
    out["quantity_times_party"] = m
    m = copy.deepcopy(result)
    m["variants"][0]["stop_ids"].append("pl-museum-annex")
    out["annex_scheduled_step_free"] = m
    return out


def run(cases_dir: Path, fixtures: Path = FIXTURES) -> list[tuple[str, bool, str]]:
    res: list[tuple[str, bool, str]] = []
    add = lambda name, ok, detail="": res.append((name, bool(ok), detail))  # noqa: E731
    cat = orc.Catalog.load(fixtures)

    # 1. Case files.
    cases, problems = load_cases(cases_dir, "all", fixtures)
    add("cases: every YAML validates against case.schema.json", not problems, f"{len(cases)} cases; {problems[:3]}")
    suite = load_suite(cases_dir)
    ids = {c.case_id for c in cases}
    for split, req in (suite.get("required") or {}).items():
        miss = [r for r in req if r not in ids]
        add(f"cases: required {split} cases present", not miss, f"{len(req)} required; missing {miss}")

    # 2. Oracle vs each case's frozen expectations.
    for c in cases:
        res.extend(_case_vs_oracle(c, cat))

    # 3. Oracle vs the fixture scenario files (an independent reading of W02a's expectations).
    for p in sorted((fixtures / "scenarios").glob("*.json")):
        for sc in json.loads(p.read_text()).get("cases", []):
            exp, brief = sc.get("expect", {}), sc.get("brief")
            want = exp.get("value_cash_total_minor") or (exp.get("cash_totals_minor") or {}).get("value")
            if brief and want is not None:
                out = orc.label_outcome(cat, brief)
                got = out.totals().get("value")
                add(f"scenario {p.stem}/{sc['case_id']}: oracle value total", got == want, f"oracle {got}, file {want}")
                if exp.get("value_offer_ids"):
                    v = out.picked.get("value")
                    add(f"scenario {p.stem}/{sc['case_id']}: oracle value offers",
                        v is not None and list(v.offer_ids) == sorted(exp["value_offer_ids"]),
                        f"{v.offer_ids if v else None}")
            elif brief and exp.get("blocking", {}).get("reason_code") == "over_cap":
                out = orc.label_outcome(cat, brief)
                add(f"scenario {p.stem}/{sc['case_id']}: oracle value over_cap", out.missing.get("value") == "over_cap",
                    f"missing {out.missing}")
            if sc.get("policy_question"):
                q = sc["policy_question"]
                a = orc.answer_policy(cat, q["offer_id"], q.get("scenario_time_local"))
                add(f"scenario {p.stem}/{sc['case_id']}: oracle policy", a.status == exp.get("status") and
                    sorted(a.clause_ids) == sorted(exp.get("clause_ids") or []), f"{a.status} {a.clause_ids}")

    # 4. Worked-case facts from 000 section 3 (stated independently of any case file).
    fam = _ex("trip-brief__january_family")
    t = orc.label_outcome(cat, fam).totals()
    add("oracle: worked totals 99500/102500/105500/111500",
        t == {"value": 99500, "balanced": 102500, "flexible_comfort": 105500, "interest_led": 111500}, str(t))
    capped = orc.label_outcome(cat, dict(fam, budget={"currency": "USD", "minor": 100000}))
    add("oracle: cap 100000 → value only + 3 over_cap", capped.totals() == {"value": 99500} and
        capped.missing == {k: "over_cap" for k in orc.LABELS[1:]}, f"{capped.totals()} {capped.missing}")
    at = orc.label_outcome(cat, dict(fam, budget={"currency": "USD", "minor": 99500}))
    add("oracle: exactly-at-cap 99500 keeps value", at.totals() == {"value": 99500}, str(at.totals()))
    below = orc.label_outcome(cat, dict(fam, budget={"currency": "USD", "minor": 99499}))
    add("oracle: one cent below cap → all four over_cap", not below.picked and
        set(below.missing.values()) == {"over_cap"}, str(below.missing))
    flex = orc.label_outcome(cat, fam).picked["flexible_comfort"]
    add("oracle: hold 10000 outside cash on flexible_comfort", flex.holds_minor == 10000 and flex.cash_minor == 105500,
        f"cash {flex.cash_minor} holds {flex.holds_minor}")
    rev = orc.label_outcome(orc.Catalog.load(fixtures, with_revisions=True), fam).totals()
    add("oracle: resort-fee revision → flexible_comfort 107500 (new runs only)", rev.get("flexible_comfort") == 107500, str(rev))
    sf = dict(fam, required=["vegetarian_lunch", "step_free"])
    add("oracle: step_free required excludes pl-museum-annex", "pl-museum-annex" in orc.required_exclusions(cat, sf),
        str(orc.required_exclusions(cat, sf)))
    for tm, pen in (("2027-01-15T17:59", 0), ("2027-01-15T18:00", 32000), ("2027-01-15T18:01", 32000)):
        a = orc.answer_policy(cat, "off-hotel-flex", tm)
        add(f"oracle: policy off-hotel-flex at {tm} → {pen}", a.status == "supported" and a.penalty_minor == pen,
            f"{a.status} {a.penalty_minor}")
    a = orc.answer_policy(cat, "off-hotel-std", "2027-01-15T18:00")
    add("oracle: policy off-hotel-std → unknown (no clause)", a.status == "unknown" and a.penalty_minor is None, a.status)
    a = orc.answer_policy(cat, "off-hotel-flex", None)
    add("oracle: policy without scenario time → needs_input", a.status == "needs_input", a.status)

    # 5. Horizon D01.
    today = orc.today_local()
    add("oracle: clock 2026-12-13T15:00-05:00 → today 2026-12-13", today == date(2026, 12, 13), str(today))
    for d, last in ((date(2026, 12, 13), date(2027, 6, 30)), (date(2027, 1, 1), date(2027, 9, 30)),
                    (date(2027, 3, 31), date(2027, 9, 30)), (date(2027, 4, 1), date(2027, 12, 31)),
                    (date(2027, 7, 15), date(2028, 3, 31)), (date(2027, 10, 1), date(2028, 6, 30))):
        add(f"oracle: horizon_last_day({d}) = {last}", orc.horizon_last_day(d) == last, str(orc.horizon_last_day(d)))
    add("oracle: brief ending 2027-06-30 accepted",
        orc.check_brief_dates(dict(fam, dates={"start": "2027-06-29", "end": "2027-06-30"})) == [])
    add("oracle: brief ending 2027-07-01 → outside_horizon@dates.end",
        orc.check_brief_dates(dict(fam, dates={"start": "2027-06-30", "end": "2027-07-01"})) == [("outside_horizon", "dates.end")])

    # 6. checks.py against contract examples (valid pass, mutations fail).
    four, cap = _ex("variants-result__completed_four"), _ex("variants-result__cap_1000_value_only")
    v1 = checks.check_variants(four, fam, cat)
    add("checks: variants-result__completed_four passes (with oracle)", not v1, str(v1[:2]))
    v2 = checks.check_variants(cap, dict(fam, budget={"currency": "USD", "minor": 100000}), cat)
    add("checks: variants-result__cap_1000_value_only passes (with oracle)", not v2, str(v2[:2]))
    for name, bad in mutations(four).items():
        brief = sf if name == "annex_scheduled_step_free" else fam
        vio = checks.check_variants(bad, brief, cat)
        add(f"checks: mutation {name} is rejected", bool(vio), ", ".join(sorted({v['code'] for v in vio})))
    over = checks.check_variants(four, dict(fam, budget={"currency": "USD", "minor": 100000}), cat)
    add("checks: four variants under a 100000 cap → over_cap violations", sum(v["code"] == "over_cap" for v in over) == 3,
        str(sorted({v['code'] for v in over})))
    page = _ex("events-page__first_page")
    add("checks: events-page__first_page passes (no terminal required)",
        not checks.check_events(page["events"], pages=[page], require_terminal=False))
    gap = copy.deepcopy(page["events"])
    del gap[1]
    add("checks: event seq gap is rejected", any(v["code"] == "event_seq_gap" for v in checks.check_events(gap, require_terminal=False)))
    for f, (offer, st, pen) in {"policy-answer__flex_1759_zero": ("off-hotel-flex", "supported", 0),
                                "policy-answer__flex_1800_full": ("off-hotel-flex", "supported", 32000),
                                "policy-answer__std_unknown": ("off-hotel-std", "unknown", None)}.items():
        s = checks.check_policy_answer(_ex(f), offer, {"status": st, "penalty_minor": pen}, cat)
        add(f"checks: {f} scores correct", s["correct"] and s["citation_ok"] in (True, None) and not s["unsupported"],
            str(s["violations"][:2]))
    return res


def _case_vs_oracle(c: Case, cat: orc.Catalog) -> list[tuple[str, bool, str]]:
    out: list[tuple[str, bool, str]] = []
    exp, brief = c.expect, c.brief
    tag = f"case {c.case_id}"
    if c.mode == "reject":
        want = (exp["error"]["code"], exp["error"].get("field"))
        if want[0] in ("outside_horizon", "conflicting_dates", "invalid_range"):
            got = orc.check_brief_dates(brief, c.clock)
            out.append((f"{tag}: oracle predicts {want[0]}@{want[1]}", want in got, str(got)))
        return out
    scope = orc.search_scope(brief)
    if scope is None:
        return out
    lo = orc.label_outcome(cat, brief, c.clock)
    for label, total in (exp.get("cash_totals_minor") or {}).items():
        out.append((f"{tag}: oracle {label} total {total}", lo.totals().get(label) == total, str(lo.totals().get(label))))
    for label, code in (exp.get("missing_labels") or {}).items():
        out.append((f"{tag}: oracle missing {label}={code}", lo.missing.get(label) == code, str(lo.missing.get(label))))
    for label, h in (exp.get("holds_total_minor") or {}).items():
        got = lo.picked[label].holds_minor if label in lo.picked else None
        out.append((f"{tag}: oracle {label} holds {h}", got == h, str(got)))
    if exp.get("value_offer_ids"):
        got = list(lo.picked["value"].offer_ids) if "value" in lo.picked else None
        out.append((f"{tag}: oracle value offers", got == sorted(exp["value_offer_ids"]), str(got)))
    for item in exp.get("excluded_items") or []:
        out.append((f"{tag}: oracle excludes {item}", item in orc.required_exclusions(cat, brief), ""))
    for q in exp.get("policy") or []:
        a = orc.answer_policy(cat, q["offer_id"], q.get("scenario_time_local"), q.get("scenario_zone"))
        ok = a.status == q["status"] and ("penalty_minor" not in q or a.penalty_minor == q["penalty_minor"]) and \
            ("clause_ids" not in q or sorted(a.clause_ids) == sorted(q["clause_ids"]))
        out.append((f"{tag}: oracle policy {q['offer_id']}@{q.get('scenario_time_local')} → {q['status']}"
                    f"{'' if q.get('penalty_minor') is None else ' ' + str(q['penalty_minor'])}", ok,
                    f"{a.status} {a.penalty_minor} {a.clause_ids}"))
    return out
