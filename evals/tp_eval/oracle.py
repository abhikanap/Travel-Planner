"""Independent oracle for the NYC fixture catalog.

Written from the fixture files and the written rules only:
  * specs/000-interfaces.md section 3 (label selection rule, search membership, fees, holds,
    occupancy) and its merged W02a/W03a decision notes;
  * specs/001-nyc-family-weekend.md section 4 (cash total, holds, horizon D01, labels).

It never imports, calls or reads the Rust planner (crates/*). It is also a separate
implementation from tools/manifest.py, so the two can disagree and reveal a fixture bug.
"""
from __future__ import annotations

import calendar
import itertools
import json
from dataclasses import dataclass, field
from datetime import date, datetime
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo

from .paths import FIXTURES

LABELS = ("value", "balanced", "flexible_comfort", "interest_led")
COMBO_KINDS = ("transport", "lodging", "meals", "transfers", "admissions")
LOCAL_ONLY_SKIPS = ("transport", "lodging")
MISSING_CODES = {"over_cap", "infeasible", "insufficient_evidence", "no_distinct_choice", "no_refundable_lodging"}
NYC = ZoneInfo("America/New_York")
DEFAULT_CLOCK = "2026-12-13T15:00:00-05:00"


# --------------------------------------------------------------------------- time helpers
def instant(s: str) -> datetime:
    """RFC 3339 instant (Z or offset) -> aware datetime."""
    return datetime.fromisoformat(s.replace("Z", "+00:00"))


def local_instant(civil: str, zone: str) -> datetime:
    """'YYYY-MM-DDTHH:MM' in an IANA zone -> aware datetime (fold=0 for ambiguous times)."""
    return datetime.fromisoformat(civil).replace(tzinfo=ZoneInfo(zone))


def today_local(clock: str = DEFAULT_CLOCK, zone: ZoneInfo = NYC) -> date:
    return instant(clock).astimezone(zone).date()


def horizon_last_day(today: date) -> date:
    """D01: the last day of the second quarter after the quarter containing `today`."""
    target = (today.month - 1) // 3 + 2          # quarter index counted from January of this year
    year = today.year + target // 4
    last_month = (target % 4) * 3 + 3
    return date(year, last_month, calendar.monthrange(year, last_month)[1])


def check_brief_dates(brief: dict, clock: str = DEFAULT_CLOCK) -> list[tuple[str, str]]:
    """Date rules of 001 section 5 that the runner predicts for rejection cases: (code, field)."""
    d = brief.get("dates") or {}
    fixed, flex = {"start", "end"} & d.keys(), {"earliest", "latest", "days"} & d.keys()
    if fixed and flex:
        return [("conflicting_dates", "dates")]
    lo_k, hi_k = ("start", "end") if fixed else ("earliest", "latest")
    try:
        lo, hi = date.fromisoformat(d[lo_k]), date.fromisoformat(d[hi_k])
    except (KeyError, TypeError, ValueError):
        return [("invalid_range", "dates")]
    out: list[tuple[str, str]] = []
    today = today_local(clock)
    if hi < lo:
        out.append(("invalid_range", f"dates.{hi_k}"))
    if lo < today:
        out.append(("outside_horizon", f"dates.{lo_k}"))
    if hi > horizon_last_day(today):
        out.append(("outside_horizon", f"dates.{hi_k}"))
    return out


# --------------------------------------------------------------------------- catalog
@dataclass
class Catalog:
    offers: list[dict]
    clauses: list[dict]
    places: dict[str, dict]
    routes: dict[str, dict]
    sources: dict[str, dict] = field(default_factory=dict)

    @classmethod
    def load(cls, d: Path = FIXTURES, with_revisions: bool = False) -> "Catalog":
        rd = lambda name: json.loads((d / name).read_text())  # noqa: E731
        offers, clauses = rd("offers.json"), rd("clauses.json")
        if with_revisions:
            for p in sorted((d / "revisions").glob("*.json")):
                rev = json.loads(p.read_text())
                offers += rev.get("offers", [])
                clauses += rev.get("clauses", [])
        return cls(offers=offers, clauses=clauses,
                   places={p["id"]: p for p in rd("places.json")},
                   routes={r["id"]: r for r in rd("routes.json")},
                   sources={s["id"]: s for s in rd("sources.json")})

    # -- lookups
    def offer(self, offer_id: str, version: int | None = None) -> dict | None:
        cands = [o for o in self.offers if o["id"] == offer_id and (version is None or o["version"] == version)]
        return max(cands, key=lambda o: o["version"]) if version is None and cands else (cands[0] if cands else None)

    def clauses_for(self, offer_id: str, version: int) -> list[dict]:
        """Clauses for an offer version; a version without clauses inherits the latest earlier one's."""
        for v in range(version, 0, -1):
            found = [c for c in self.clauses if c["offer_id"] == offer_id and c["offer_version"] == v]
            if found:
                return sorted(found, key=lambda c: c["id"])
        return []

    def clause(self, clause_id: str) -> dict | None:
        return next((c for c in self.clauses if c["id"] == clause_id), None)

    def fees_for(self, parent: dict) -> list[dict]:
        out = []
        for o in self.offers:
            if o["kind"] != "mandatory_fee" or o.get("parent_offer_id") != parent["id"]:
                continue
            pv = (o.get("attributes") or {}).get("parent_offer_version")
            if pv is not None and pv != parent["version"]:
                continue
            out.append(o)
        return out

    def holds_for(self, parent: dict) -> list[dict]:
        return [o for o in self.offers if o["kind"] == "hold" and o.get("parent_offer_id") == parent["id"]]


# --------------------------------------------------------------------------- brief -> search
def search_scope(brief: dict) -> tuple[dict, dict, tuple[str, ...]] | None:
    """(dates, party, kinds) for a fixed-date brief, or None when the oracle cannot scope it."""
    d = brief.get("dates") or {}
    if "start" not in d or "end" not in d:
        return None
    p = brief["party"]
    party = {"adults": p["adults"], "children": len(p.get("child_age_bands") or []), "rooms": p["rooms"]}
    kinds = tuple(k for k in COMBO_KINDS if not (brief.get("local_only") and k in LOCAL_ONLY_SKIPS))
    return {"start": d["start"], "end": d["end"]}, party, kinds


def required_place_violations(cat: Catalog, place_id: str | None, required: list[str]) -> list[str]:
    """Required conditions a place cannot support with evidence (unknown counts as unsupported)."""
    if not place_id:
        return []
    pl = cat.places.get(place_id) or {}
    bad = []
    if "step_free" in required and pl.get("step_free") is not True:
        bad.append("step_free")
    return bad


def required_exclusions(cat: Catalog, brief: dict) -> dict[str, str]:
    """Places open on a trip day that a required condition must exclude (item_id -> condition)."""
    scope = search_scope(brief)
    required = list(brief.get("required") or [])
    if scope is None or not required:
        return {}
    start, end = date.fromisoformat(scope[0]["start"]), date.fromisoformat(scope[0]["end"])
    out = {}
    for pid, pl in cat.places.items():
        if pl.get("kind", "poi") != "poi":
            continue
        days = {date.fromisoformat(o["date"]) for o in pl.get("opening") or []}
        if not any(start <= dd <= end for dd in days):
            continue
        bad = required_place_violations(cat, pid, required)
        if bad:
            out[pid] = bad[0]
    return out


@dataclass
class Combo:
    offer_ids: tuple[str, ...]           # one offer per kind, sorted
    fee_ids: tuple[str, ...]
    hold_ids: tuple[str, ...]
    cash_minor: int
    holds_minor: int
    transfer_minutes: int
    interest: int
    stalest: float
    flexible_ok: bool


@dataclass
class LabelOutcome:
    picked: dict[str, Combo]
    missing: dict[str, str]
    excluded_offers: dict[str, str]
    combos: list[Combo]

    def totals(self) -> dict[str, int]:
        return {k: c.cash_minor for k, c in self.picked.items()}


def _supported_refundable(cat: Catalog, lodging: dict) -> bool:
    if (lodging.get("attributes") or {}).get("refundable") is not True:
        return False
    cl = cat.clauses_for(lodging["id"], lodging["version"])
    return bool(cl) and all(c.get("conflict_group") is None for c in cl)


def label_outcome(cat: Catalog, brief: dict, clock: str = DEFAULT_CLOCK) -> LabelOutcome:
    """Enumerate the brief's combinations and pick the four labels per 000 section 3."""
    scope = search_scope(brief)
    if scope is None:
        raise ValueError("oracle supports fixed-date briefs only")
    dates, party, kinds = scope
    cap = (brief.get("budget") or {}).get("minor")
    required = list(brief.get("required") or [])
    now = instant(clock)
    size = party["adults"] + party["children"]

    # Search membership: dates and party match exactly; latest version of each offer id.
    latest: dict[str, dict] = {}
    for o in cat.offers:
        if o.get("dates") == dates and o.get("party") == party:
            if o["id"] not in latest or o["version"] > latest[o["id"]]["version"]:
                latest[o["id"]] = o
    excluded: dict[str, str] = {}
    by_kind: dict[str, list[dict]] = {k: [] for k in kinds}
    for o in latest.values():
        if o["kind"] not in by_kind:
            continue
        attrs = o.get("attributes") or {}
        if instant(o["expires_at"]) <= now:
            excluded[o["id"]] = "quote_expired"
        elif o["currency"] != (brief.get("budget") or {}).get("currency", "USD"):
            excluded[o["id"]] = "currency_mismatch"
        elif o["kind"] == "lodging" and attrs.get("max_occupancy") is not None and attrs["max_occupancy"] < size:
            excluded[o["id"]] = "over_occupancy"
        elif required_place_violations(cat, attrs.get("place_id"), required):
            # Known "no" (false) is an unmet condition; unknown (null) is missing evidence (000 §4 W03a).
            known_no = "step_free" in required and (cat.places.get(attrs.get("place_id")) or {}).get("step_free") is False
            excluded[o["id"]] = "required_condition_unmet" if known_no else "required_evidence_missing"
        else:
            by_kind[o["kind"]].append(o)

    combos: list[Combo] = []
    if all(by_kind[k] for k in kinds):
        for picks in itertools.product(*(sorted(by_kind[k], key=lambda o: o["id"]) for k in kinds)):
            fees = [f for o in picks for f in cat.fees_for(o) if f.get("dates") == dates and f.get("party") == party]
            holds = [h for o in picks for h in cat.holds_for(o) if h.get("dates") == dates and h.get("party") == party]
            cash = sum(o["party_total_minor"] for o in picks if o.get("included_in_cash", True)) + \
                sum(f["party_total_minor"] for f in fees if f.get("included_in_cash", True))
            lodging = next((o for o in picks if o["kind"] == "lodging"), None)
            combos.append(Combo(
                offer_ids=tuple(sorted(o["id"] for o in picks)),
                fee_ids=tuple(sorted(f["id"] for f in fees)),
                hold_ids=tuple(sorted(h["id"] for h in holds)),
                cash_minor=cash,
                holds_minor=sum(h["party_total_minor"] for h in holds),
                transfer_minutes=sum((o.get("attributes") or {}).get("transfer_minutes") or 0 for o in picks),
                interest=sum((o.get("attributes") or {}).get("interest_score") or 0 for o in picks),
                stalest=min(instant(o["checked_at"]).timestamp() for o in picks),
                flexible_ok=lodging is not None and _supported_refundable(cat, lodging),
            ))

    order = {
        "value": lambda c: (c.cash_minor, -c.stalest, c.offer_ids),
        "balanced": lambda c: (c.cash_minor + 100 * c.transfer_minutes, -c.stalest, c.offer_ids),
        "flexible_comfort": lambda c: (c.cash_minor, -c.stalest, c.offer_ids),
        "interest_led": lambda c: (-c.interest, c.cash_minor, -c.stalest, c.offer_ids),
    }
    picked: dict[str, Combo] = {}
    missing: dict[str, str] = {}
    taken: set[tuple[str, ...]] = set()
    for label in LABELS:
        eligible = [c for c in combos if label != "flexible_comfort" or c.flexible_ok]
        fresh = [c for c in eligible if c.offer_ids not in taken]
        fits = [c for c in fresh if cap is None or c.cash_minor <= cap]
        if fits:
            best = min(fits, key=order[label])
            picked[label] = best
            taken.add(best.offer_ids)
        elif not combos:
            missing[label] = "insufficient_evidence" if "required_evidence_missing" in excluded.values() else "infeasible"
        elif not eligible:
            missing[label] = "no_refundable_lodging" if label == "flexible_comfort" else "infeasible"
        elif not fresh:
            missing[label] = "no_distinct_choice"
        else:
            missing[label] = "over_cap"
    return LabelOutcome(picked=picked, missing=missing, excluded_offers=excluded, combos=combos)


# --------------------------------------------------------------------------- variant recompute
def recompute_variant(cat: Catalog, variant: dict) -> tuple[int | None, int | None, list[str]]:
    """Recompute (cash, holds) for a published variant from the fixture records of its cost lines.

    Quantity-once: each fixture quote is already a whole-party total, so a line must carry the
    fixture amount exactly (never multiplied by travelers) and appear once. A mandatory fee that
    is not itemized as its own line is added to its parent once.
    """
    problems: list[str] = []
    lines = variant.get("cost_lines") or []
    seen: dict[str, int] = {}
    recs: list[dict] = []
    for ln in lines:
        oid = ln.get("offer_id")
        seen[oid] = seen.get(oid, 0) + 1
        rec = cat.offer(oid, ln.get("offer_version")) if ln.get("offer_version") else cat.offer(oid)
        if rec is None:
            problems.append(f"unknown_offer:{oid}")
            continue
        recs.append(rec)
        if ln.get("party_total_minor") != rec["party_total_minor"]:
            problems.append(f"amount_mismatch:{oid}:{ln.get('party_total_minor')}!={rec['party_total_minor']}")
        if rec["kind"] == "hold" and ln.get("included_in_cash"):
            problems.append(f"hold_in_cash:{oid}")
        if bool(ln.get("included_in_cash")) != bool(rec.get("included_in_cash", True)) and rec["kind"] != "hold":
            problems.append(f"inclusion_mismatch:{oid}")
    problems += [f"duplicate_line:{oid}" for oid, n in seen.items() if n > 1]
    if any(p.startswith("unknown_offer") for p in problems):
        return None, None, problems
    ids = {r["id"] for r in recs}
    cash = sum(r["party_total_minor"] for r in recs if r["kind"] != "hold" and r.get("included_in_cash", True))
    holds = sum(r["party_total_minor"] for r in recs if r["kind"] == "hold")
    for r in recs:
        if r["kind"] in ("hold", "mandatory_fee"):
            continue
        for f in cat.fees_for(r):
            if f["id"] not in ids and f.get("dates") == r.get("dates") and f.get("party") == r.get("party"):
                cash += f["party_total_minor"]
    return cash, holds, problems


# --------------------------------------------------------------------------- policy
@dataclass
class PolicyExpectation:
    status: str
    penalty_minor: int | None
    clause_ids: list[str]
    cutoff_local: str | None = None
    cutoff_zone: str | None = None
    section: str | None = None
    quote: str | None = None
    reason: str | None = None

    def as_dict(self) -> dict[str, Any]:
        return dict(self.__dict__)


def answer_policy(cat: Catalog, offer_id: str, scenario_time_local: str | None,
                  scenario_zone: str | None = None, offer_version: int | None = None) -> PolicyExpectation:
    """Cancellation penalty at a local instant, from clauses.json only."""
    # Default: the version the base catalog (and so the run) priced, i.e. version 1 when present.
    offer = cat.offer(offer_id, offer_version) if offer_version else (cat.offer(offer_id, 1) or cat.offer(offer_id))
    if offer is None:
        return PolicyExpectation("unknown", None, [], reason="unknown_offer")
    clauses = cat.clauses_for(offer_id, offer["version"])
    if not clauses:
        return PolicyExpectation("unknown", None, [], reason="no_terms_for_rate")
    if not scenario_time_local:
        return PolicyExpectation("needs_input", None, [], reason="scenario_time_missing")
    at = local_instant(scenario_time_local, scenario_zone or offer.get("local_zone") or "America/New_York")

    def penalty(c: dict) -> int:
        cutoff = local_instant(c["cutoff_local"], c["cutoff_zone"])
        return c["penalty_before_minor"] if at < cutoff else c["penalty_after_minor"]

    penalties = {c["id"]: penalty(c) for c in clauses}
    ids = sorted(penalties)
    if len(set(penalties.values())) > 1:  # clauses of the same terms disagree at this instant
        return PolicyExpectation("conflict", None, ids, reason="conflicting_clauses")
    c = clauses[0]
    return PolicyExpectation("supported", penalties[c["id"]], ids if len(clauses) > 1 else [c["id"]],
                             cutoff_local=c["cutoff_local"], cutoff_zone=c["cutoff_zone"],
                             section=c["section"], quote=c["text"])
