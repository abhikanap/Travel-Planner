"""Contract and hard-constraint checks over public API payloads.

Every function takes plain JSON (as returned over HTTP) and returns a list of violations
`{"code", "path", "message"}`; an empty list means the payload passed. Ideas reused from
contracts/validate.py::check_variants_result, extended with schedule, cap, required-condition,
quantity and event-stream checks. The oracle (fixture recomputation) is optional so the
structural checks also run on the illustrative contract examples.
"""
from __future__ import annotations

import json
from datetime import datetime
from functools import lru_cache
from typing import Any
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

from jsonschema import Draft202012Validator, FormatChecker
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

from . import oracle as orc
from .paths import SCHEMAS

LABELS = orc.LABELS
TERMINAL_EVENTS = {"run_completed", "run_failed", "run_canceled"}


def V(code: str, path: str, message: str) -> dict:
    return {"code": code, "path": path, "message": message}


# --------------------------------------------------------------------------- schemas
@lru_cache(maxsize=1)
def _book() -> tuple[dict[str, dict], Registry]:
    schemas, resources = {}, []
    for p in sorted(SCHEMAS.glob("*.schema.json")):
        doc = json.loads(p.read_text())
        schemas[p.name.removesuffix(".schema.json")] = doc
        resources.append((doc["$id"], Resource.from_contents(doc, default_specification=DRAFT202012)))
    return schemas, Registry().with_resources(resources)


def schema_errors(name: str, instance: Any, path: str = "") -> list[dict]:
    schemas, registry = _book()
    v = Draft202012Validator(schemas[name], registry=registry, format_checker=FormatChecker())
    return [V("schema_invalid", f"{path}{'/'.join(map(str, e.path))}", f"{name}: {e.message[:200]}")
            for e in sorted(v.iter_errors(instance), key=lambda e: list(e.path))]


# --------------------------------------------------------------------------- helpers
def _ts(s: str) -> datetime:
    return datetime.fromisoformat(s.replace("Z", "+00:00"))


def _local_to_utc(civil: str, zone: str) -> datetime | None:
    try:
        return datetime.fromisoformat(civil).replace(tzinfo=ZoneInfo(zone))
    except (ValueError, ZoneInfoNotFoundError, TypeError):
        return None


# --------------------------------------------------------------------------- variants
def check_variants(result: dict, brief: dict | None = None, cat: orc.Catalog | None = None) -> list[dict]:
    """Hard-constraint validity over every published variant of one VariantsResult."""
    out = schema_errors("variants-result", result)
    if not isinstance(result, dict):
        return out
    variants = result.get("variants") or []
    if not isinstance(variants, list) or not all(isinstance(v, dict) for v in variants):
        return out  # too malformed for semantic checks; the schema errors say why
    present = [v.get("label") for v in variants]
    missing = result.get("missing_labels") or []
    if sorted(present + [m.get("label") for m in missing]) != sorted(LABELS):
        out.append(V("label_coverage", "missing_labels", f"present {present} + missing must be each label once"))
    for i, m in enumerate(missing):
        if not (m.get("reason") or "").strip() or m.get("reason_code") not in orc.MISSING_CODES:
            out.append(V("missing_label_reason", f"missing_labels[{i}]", f"needs a reason and a known reason_code: {m}"))
    if present != [lab for lab in LABELS if lab in present]:
        out.append(V("label_order", "variants", "variants must follow the stable label order"))
    if [v.get("rank") for v in variants] != list(range(1, len(variants) + 1)):
        out.append(V("rank_order", "variants", "ranks must be 1..n in label order"))
    if len({v.get("variant_id") for v in variants}) != len(variants):
        out.append(V("duplicate_variant_id", "variants", "variant IDs must be unique"))
    for a in range(len(variants)):
        for b in range(a + 1, len(variants)):
            va, vb = variants[a], variants[b]
            if set(va.get("offer_ids") or []) == set(vb.get("offer_ids") or []) and \
                    set(va.get("stop_ids") or []) == set(vb.get("stop_ids") or []):
                out.append(V("not_distinct", f"variants[{b}]", f"same offers and stops as variants[{a}]"))
    cap = ((brief or {}).get("budget") or {}).get("minor")
    required = list((brief or {}).get("required") or [])
    for i, v in enumerate(variants):
        out += check_variant(v, f"variants[{i}]", cap=cap, required=required, cat=cat)
    return out


def check_variant(v: dict, path: str, cap: int | None = None, required: list[str] | None = None,
                  cat: orc.Catalog | None = None) -> list[dict]:
    out: list[dict] = []
    lines = v.get("cost_lines") or []
    cash = sum(ln.get("party_total_minor", 0) for ln in lines if ln.get("included_in_cash"))
    holds = sum(ln.get("party_total_minor", 0) for ln in lines if ln.get("type") == "hold")
    if cash != v.get("cash_total_minor"):
        out.append(V("cash_total_mismatch", f"{path}.cash_total_minor",
                     f"included lines sum to {cash}, variant says {v.get('cash_total_minor')}"))
    if holds != v.get("holds_total_minor"):
        out.append(V("holds_total_mismatch", f"{path}.holds_total_minor",
                     f"hold lines sum to {holds}, variant says {v.get('holds_total_minor')}"))
    for j, ln in enumerate(lines):
        if ln.get("type") == "hold" and (ln.get("included_in_cash") or ln.get("price_label") != "refundable_hold"):
            out.append(V("hold_in_cash", f"{path}.cost_lines[{j}]", "a hold is a refundable_hold outside cash"))
        if ln.get("currency") != v.get("currency"):
            out.append(V("mixed_currency", f"{path}.cost_lines[{j}]", "line currency differs from the variant"))
    ids = [ln.get("offer_id") for ln in lines]
    if len(ids) != len(set(ids)):
        out.append(V("quantity_twice", f"{path}.cost_lines", "an offer appears on more than one line"))
    if set(ids) != set(v.get("offer_ids") or []):
        out.append(V("offer_ids_mismatch", f"{path}.offer_ids", "offer_ids must equal the cost lines' offers"))
    line_ids = {ln.get("line_id") for ln in lines}
    for j, ln in enumerate(lines):
        if ln.get("parent_line_id") and ln["parent_line_id"] not in line_ids:
            out.append(V("dangling_parent_line", f"{path}.cost_lines[{j}]", f"parent {ln['parent_line_id']} absent"))
    if cap is not None and isinstance(v.get("cash_total_minor"), int) and v["cash_total_minor"] > cap:
        out.append(V("over_cap", f"{path}.cash_total_minor", f"{v['cash_total_minor']} > cap {cap}"))

    # Schedule: durations, local/UTC agreement, no overlap across the whole itinerary.
    rows = []
    for d, day in enumerate(v.get("days") or []):
        for r, row in enumerate(day.get("rows") or []):
            rp = f"{path}.days[{d}].rows[{r}]"
            try:
                s, e = _ts(row["start_utc"]), _ts(row["end_utc"])
            except (KeyError, TypeError, ValueError):
                out.append(V("bad_instant", rp, "start_utc/end_utc must be RFC 3339"))
                continue
            mins = int((e - s).total_seconds() // 60)
            if mins < 0 or mins != row.get("duration_min"):
                out.append(V("duration_mismatch", rp, f"end_utc - start_utc = {mins} min, row says {row.get('duration_min')}"))
            for side in ("start", "end"):
                loc = _local_to_utc(row.get(f"{side}_local", ""), row.get("timezone", ""))
                if loc is None or loc != (s if side == "start" else e):
                    out.append(V("local_utc_mismatch", rp, f"{side}_local in {row.get('timezone')} != {side}_utc"))
            rows.append((s, e, rp))
    rows.sort(key=lambda t: (t[0], t[1]))
    for (s1, e1, p1), (s2, e2, p2) in zip(rows, rows[1:]):
        if s2 < e1:
            out.append(V("overlapping_rows", p2, f"starts before {p1} ends"))

    # Required conditions and fixture recomputation (needs the oracle catalog).
    if cat is not None:
        for c in required or []:
            out += _required_condition(v, path, c, cat)
        rc, rh, problems = orc.recompute_variant(cat, v)
        for pr in problems:
            out.append(V("fixture_mismatch", f"{path}.cost_lines", pr))
        if rc is not None and rc != v.get("cash_total_minor"):
            out.append(V("oracle_cash_mismatch", f"{path}.cash_total_minor",
                         f"fixtures give {rc} (offer + mandatory fees once), variant says {v.get('cash_total_minor')}"))
        if rh is not None and rh != v.get("holds_total_minor"):
            out.append(V("oracle_holds_mismatch", f"{path}.holds_total_minor", f"fixtures give {rh}"))
    return out


def _stop_places(v: dict) -> list[tuple[str, str, str]]:
    """(place_id, kind, start_local) for stop_ids and for visit and meal rows."""
    seen = [(sid, "stop", "") for sid in v.get("stop_ids") or []]
    for day in v.get("days") or []:
        for row in day.get("rows") or []:
            if row.get("kind") in ("visit", "meal") and row.get("ref_id"):
                seen.append((row["ref_id"], row["kind"], row.get("start_local") or ""))
    return seen


def _meal_slot(start_local: str) -> str:
    hour = int(start_local[11:13]) if len(start_local) >= 13 else -1
    return "lunch" if 0 <= hour < 15 else ("dinner" if hour >= 17 else "other")


def _required_condition(v: dict, path: str, cond: str, cat: orc.Catalog) -> list[dict]:
    """Required conditions need evidence; unknown counts as unsupported (TP-02)."""
    out = []
    stops = _stop_places(v)
    if cond == "step_free":
        for pid, _, _ in stops:
            if pid in cat.places and cat.places[pid].get("step_free") is not True:
                out.append(V("required_condition_violated", f"{path}.stop_ids",
                             f"{pid} is in the plan but step-free access is {cat.places[pid].get('step_free')}"))
    elif cond in ("vegetarian_lunch", "vegetarian_dinner"):
        slot = cond.split("_")[1]
        meals = [pid for pid, kind, start in stops if kind == "meal" and pid in cat.places and _meal_slot(start) == slot]
        if not meals:
            out.append(V("required_condition_violated", f"{path}.days", f"{cond} required but no {slot} row is scheduled"))
        for pid in meals:
            if "vegetarian" not in (cat.places[pid].get("dietary") or []):
                out.append(V("required_condition_violated", f"{path}.days",
                             f"{slot} at {pid} has no vegetarian evidence while {cond} is required"))
    return out


# --------------------------------------------------------------------------- events
def check_events(events: list[dict], run_id: str | None = None, pages: list[dict] | None = None,
                 require_terminal: bool = True) -> list[dict]:
    """Gapless seq from 1, run_queued first, exactly one terminal event and nothing after it."""
    out: list[dict] = []
    for k, page in enumerate(pages or []):
        out += schema_errors("events-page", page, f"pages[{k}]/")
    if pages is None:
        for i, e in enumerate(events):
            out += schema_errors("run-event", e, f"events[{i}]/")
    seqs = [e.get("seq") for e in events]
    if seqs != list(range(1, len(events) + 1)):
        out.append(V("event_seq_gap", "events", f"seq must be 1..n without gaps, got {seqs[:40]}"))
    if events and events[0].get("kind") != "run_queued":
        out.append(V("first_event", "events[0]", f"first event must be run_queued, got {events[0].get('kind')}"))
    if run_id and any(e.get("run_id") != run_id for e in events):
        out.append(V("event_run_id", "events", "an event belongs to another run"))
    terminal = [i for i, e in enumerate(events) if e.get("kind") in TERMINAL_EVENTS]
    if require_terminal and len(terminal) != 1:
        out.append(V("terminal_count", "events", f"expected exactly one terminal event, got {len(terminal)}"))
    if terminal and terminal[0] != len(events) - 1:
        out.append(V("event_after_terminal", f"events[{terminal[0] + 1}]", "no event may follow a terminal event"))
    return out


def terminal_matches_state(events: list[dict], state: str) -> list[dict]:
    want = {"completed": "run_completed", "failed": "run_failed", "canceled": "run_canceled"}.get(state)
    last = events[-1].get("kind") if events else None
    return [] if last == want else [V("terminal_state_mismatch", "events", f"run state {state} but last event {last}")]


# --------------------------------------------------------------------------- policy
def check_policy_answer(answer: dict, offer_id: str, expected: dict, cat: orc.Catalog | None = None) -> dict:
    """Score one PolicyAnswer. Returns {correct, unsupported, citation_ok (None if n/a), violations}."""
    vio = schema_errors("policy-answer", answer)
    got = answer.get("status")
    correct = got == expected.get("status")
    if correct and "penalty_minor" in expected and answer.get("penalty_minor") != expected["penalty_minor"]:
        correct = False
        vio.append(V("policy_penalty", "penalty_minor", f"{answer.get('penalty_minor')} != {expected['penalty_minor']}"))
    if correct and expected.get("clause_ids") is not None and \
            sorted(answer.get("clause_ids") or []) != sorted(expected["clause_ids"]):
        correct = False
        vio.append(V("policy_clause_ids", "clause_ids", f"{answer.get('clause_ids')} != {expected['clause_ids']}"))
    if correct and expected.get("cutoff_local") and answer.get("cutoff_local") != expected["cutoff_local"]:
        correct = False
        vio.append(V("policy_cutoff", "cutoff_local", f"{answer.get('cutoff_local')} != {expected['cutoff_local']}"))
    if not correct and got != expected.get("status"):
        vio.append(V("policy_status", "status", f"{got} != {expected.get('status')}"))
    unsupported = got == "supported" and expected.get("status") != "supported"
    citation_ok = None
    if got == "supported" and cat is not None:
        citation_ok = True
        ids = answer.get("clause_ids") or []
        if not ids:
            citation_ok = False
            vio.append(V("citation_missing", "clause_ids", "a supported answer cites no clause"))
        for cid in ids:
            c = cat.clause(cid)
            if c is None or c["offer_id"] != offer_id:
                citation_ok = False
                vio.append(V("citation_unlinked", "clause_ids", f"{cid} is not a clause of {offer_id}"))
                continue
            if answer.get("section") != c["section"]:
                citation_ok = False
                vio.append(V("citation_section", "section", f"{answer.get('section')!r} != {c['section']!r}"))
            if not answer.get("quote") or answer["quote"] not in c["text"]:
                citation_ok = False
                vio.append(V("citation_quote", "quote", "quote is not a verbatim span of the cited clause"))
            if answer.get("cutoff_local") != c["cutoff_local"] or answer.get("cutoff_zone") != c["cutoff_zone"]:
                citation_ok = False
                vio.append(V("citation_cutoff", "cutoff_local", "cutoff differs from the cited clause"))
    return {"correct": correct and not [x for x in vio if x["code"] == "schema_invalid"],
            "unsupported": unsupported, "citation_ok": citation_ok, "violations": vio}
