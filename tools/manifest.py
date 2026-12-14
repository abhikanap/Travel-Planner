#!/usr/bin/env python3
"""Fixture manifest, digest and integrity checker for `fixtures/nyc/v1` (stdlib only).

    python3 tools/manifest.py --write            # fill sources content_sha256, manifest files + digest,
                                                 # and the fixture digest/entry hashes in the release
    python3 tools/manifest.py --check            # exit 1 on any integrity or worked-case problem
    python3 tools/manifest.py --check --dir /path/to/copy --no-registry

Digest rule: sha256 over the UTF-8 text of sorted lines "<relative/path>  <sha256>\\n" for every
file under the fixture directory except manifest.json.

Source content_sha256 rule: sha256 of the canonical JSON (sorted keys, compact separators) of the
list of records (from every fixture file other than sources.json and manifest.json) whose
`source_id` equals the source id, ordered by (file path, record id).
"""
from __future__ import annotations

import argparse
import hashlib
import itertools
import json
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_DIR = ROOT / "fixtures" / "nyc" / "v1"
DEFAULT_REGISTRY = ROOT / "registry"
RELEASE = "releases/nyc-local-v1.json"

MANIFEST_HEAD = {"id": "nyc-offers/v1", "clock": "2026-12-13T15:00:00-05:00",
                 "timezone": "America/New_York", "currency": "USD"}
ARRAY_FILES = ["sources.json", "offers.json", "places.json", "routes.json", "clauses.json",
               "notices.json", "forecast.json", "contacts.json"]
REQUIRED_FILES = ARRAY_FILES  # manifest.json is checked separately

ENUMS = {
    "offer.kind": {"transport", "lodging", "meals", "admissions", "transfers", "mandatory_fee", "hold"},
    "offer.price_label": {"quote", "estimate", "refundable_hold"},
    "place.category": {"museum", "restaurant", "show", "outdoor", "theme_park", "occasion"},
    "place.setting": {"indoor", "outdoor", "mixed"},
    "place.reservation": {"required", "not_required", "unknown"},
    "route.mode": {"subway", "walk", "car", "ferry", "bus", "air"},
}
OFFER_FIELDS = ["id", "version", "provider", "kind", "title", "party_total_minor", "currency", "price_label",
                "checked_at", "expires_at", "local_zone", "supplier_url", "included_in_cash", "parent_offer_id",
                "terms_version_id", "dates", "party", "attributes", "source_id"]
PLACE_FIELDS = ["id", "name", "borough", "category", "setting", "duration_min", "reservation", "cost_basis",
                "cost_minor", "step_free", "dietary", "pet_friendly", "opening", "timed_entry", "lat", "lon",
                "review_based", "photo", "maps_query", "source_id"]
ROUTE_FIELDS = ["id", "from_place", "to_place", "mode", "minutes", "step_free", "available", "source_id"]
CLAUSE_FIELDS = ["id", "offer_id", "offer_version", "source_version_id", "section", "text", "kind",
                 "cutoff_local", "cutoff_zone", "penalty_before_minor", "penalty_after_minor", "currency",
                 "conflict_group"]
SOURCE_FIELDS = ["id", "uri", "publisher", "captured_at", "effective_from", "effective_to", "rights",
                 "content_sha256", "locator"]
BOROUGHS = {"Manhattan", "Brooklyn", "Queens", "Bronx", "Staten Island"}

# ---- 000 section 3 worked case ---------------------------------------------------------------
WORKED_DATES = {"start": "2027-01-16", "end": "2027-01-17"}
WORKED_PARTY = {"adults": 2, "children": 1, "rooms": 1}
WORKED_OFFERS = {
    "off-air-bos-jfk": ("transport", 45000, {"depart_local": "2027-01-16T06:00", "arrive_local": "2027-01-16T07:30",
                                             "airport": "JFK"}),
    "off-hotel-std": ("lodging", 26000, {"refundable": None}),
    "off-hotel-flex": ("lodging", 32000, {"refundable": True, "comfort": 4}),
    "off-hold-flex": ("hold", 10000, {}),
    "off-meals-family": ("meals", 15000, {}),
    "off-transfer-subway": ("transfers", 6000, {"transfer_minutes": 90}),
    "off-transfer-car": ("transfers", 9000, {"transfer_minutes": 40}),
    "off-adm-museum": ("admissions", 7500, {"interest_score": 1, "place_id": "pl-museum-main"}),
    "off-adm-museum-program": ("admissions", 19500, {"interest_score": 2, "place_id": "pl-museum-main"}),
}
WORKED_CLAUSE = {
    "id": "cl-hotel-flex-cancel", "offer_id": "off-hotel-flex", "section": "Cancellation · refundable room",
    "text": "Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night charge "
            "is retained.",
    "cutoff_local": "2027-01-15T18:00", "cutoff_zone": "America/New_York", "penalty_before_minor": 0,
    "penalty_after_minor": 32000, "currency": "USD", "kind": "cancellation",
}
EXPECTED_LABELS = {"value": 99500, "balanced": 102500, "flexible_comfort": 105500, "interest_led": 111500}
LABEL_ORDER = ["value", "balanced", "flexible_comfort", "interest_led"]
COMBO_KINDS = ["transport", "lodging", "meals", "transfers", "admissions"]
SUPPLIER_PREFIX = "https://suppliers.example/"


# ---------------------------------------------------------------------------------- helpers
def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def canonical(obj) -> bytes:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def list_files(d: Path) -> list[str]:
    return sorted(p.relative_to(d).as_posix() for p in d.rglob("*")
                  if p.is_file() and p.name != "manifest.json" and not p.name.startswith("."))


def file_hashes(d: Path) -> dict[str, str]:
    return {rel: sha256_bytes((d / rel).read_bytes()) for rel in list_files(d)}


def digest_of(files: dict[str, str]) -> str:
    return sha256_bytes("".join(f"{k}  {files[k]}\n" for k in sorted(files)).encode("utf-8"))


def load(d: Path, rel: str):
    return json.loads((d / rel).read_text(encoding="utf-8"))


def records_by_file(d: Path) -> dict[str, list[dict]]:
    """Every record that may carry a source_id, keyed by relative file path (sources/manifest excluded)."""
    out: dict[str, list[dict]] = {}
    for rel in list_files(d):
        if not rel.endswith(".json") or rel in ("sources.json",):
            continue
        data = load(d, rel)
        if isinstance(data, list):
            out[rel] = [r for r in data if isinstance(r, dict)]
        elif isinstance(data, dict) and rel.startswith("revisions/"):
            recs = [data] + list(data.get("offers", [])) + list(data.get("clauses", []))
            out[rel] = recs
    return out


def source_content_hashes(d: Path) -> dict[str, str]:
    grouped: dict[str, list] = {}
    for rel, recs in sorted(records_by_file(d).items()):
        for r in sorted(recs, key=lambda x: str(x.get("id"))):
            sid = r.get("source_id")
            if sid:
                grouped.setdefault(sid, []).append(r)
    return {sid: sha256_bytes(canonical(recs)) for sid, recs in grouped.items()}


def ts(s: str) -> float:
    return datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()


# ------------------------------------------------------------------------- label engine
def compute_labels(offers: list[dict], clauses: list[dict], cap: int | None,
                   dates=WORKED_DATES, party=WORKED_PARTY, kinds=COMBO_KINDS):
    """Independent implementation of the 000 section 3 label rule. Returns (picked, missing)."""
    clock = ts(MANIFEST_HEAD["clock"])
    pool = [o for o in offers if o.get("dates") == dates and o.get("party") == party
            and ts(o["expires_at"]) > clock]  # an expired quote never joins a search (quote_expired)
    fees: dict[str, int] = {}
    for o in pool:
        if o["kind"] == "mandatory_fee" and o.get("included_in_cash", True):
            fees[o["parent_offer_id"]] = fees.get(o["parent_offer_id"], 0) + o["party_total_minor"]
    by_kind = {k: sorted([o for o in pool if o["kind"] == k], key=lambda o: o["id"]) for k in kinds}
    if any(not v for v in by_kind.values()):
        return {}, {lbl: "no_candidate" for lbl in LABEL_ORDER}
    party_size = party["adults"] + party["children"]
    supported = {(c["offer_id"], c["offer_version"]) for c in clauses if c.get("conflict_group") is None}

    combos = []
    for combo in itertools.product(*(by_kind[k] for k in kinds)):
        lodging = combo[kinds.index("lodging")] if "lodging" in kinds else {}
        if lodging and lodging.get("attributes", {}).get("max_occupancy", party_size) < party_size:
            continue  # ineligible: room cannot hold the party
        cash = sum(o["party_total_minor"] + fees.get(o["id"], 0) for o in combo if o.get("included_in_cash", True))
        tmin = sum(o.get("attributes", {}).get("transfer_minutes", 0) or 0 for o in combo)
        interest = sum(o.get("attributes", {}).get("interest_score", 0) or 0 for o in combo)
        fresh = min(ts(o["checked_at"]) for o in combo)
        ids = tuple(sorted(o["id"] for o in combo))
        flex_ok = bool(lodging) and lodging.get("attributes", {}).get("refundable") is True and \
            (lodging["id"], lodging["version"]) in supported
        combos.append({"ids": ids, "cash": cash, "tmin": tmin, "interest": interest, "fresh": fresh,
                       "flex_ok": flex_ok})

    keys = {
        "value": lambda c: (c["cash"], -c["fresh"], c["ids"]),
        "balanced": lambda c: (c["cash"] + c["tmin"] * 100, -c["fresh"], c["ids"]),
        "flexible_comfort": lambda c: (c["cash"], -c["fresh"], c["ids"]),
        "interest_led": lambda c: (-c["interest"], c["cash"], -c["fresh"], c["ids"]),
    }
    picked: dict[str, dict] = {}
    missing: dict[str, str] = {}
    taken: set = set()
    for lbl in LABEL_ORDER:
        cands = [c for c in combos if c["ids"] not in taken and (lbl != "flexible_comfort" or c["flex_ok"])]
        within = [c for c in cands if cap is None or c["cash"] <= cap]
        if within:
            best = min(within, key=keys[lbl])
            picked[lbl] = best
            taken.add(best["ids"])
        else:
            missing[lbl] = "over_cap" if cands else "no_candidate"
    return picked, missing


# ------------------------------------------------------------------------------- checks
class Checker:
    def __init__(self, d: Path, registry: Path | None):
        self.d, self.registry = d, registry
        self.errors: list[str] = []
        self.notes: list[str] = []

    def err(self, msg: str):
        self.errors.append(msg)

    def run(self) -> int:
        d = self.d
        for rel in REQUIRED_FILES + ["manifest.json"]:
            if not (d / rel).is_file():
                self.err(f"missing required file {rel}")
        if self.errors:
            return self.report()
        try:
            data = {rel: load(d, rel) for rel in ARRAY_FILES}
            manifest = load(d, "manifest.json")
        except json.JSONDecodeError as e:
            self.err(f"invalid JSON: {e}")
            return self.report()
        for rel, v in data.items():
            if not isinstance(v, list):
                self.err(f"{rel} must be a JSON array")
        if self.errors:
            return self.report()

        self.check_manifest(manifest)
        sources = {s["id"]: s for s in data["sources.json"]}
        self.check_duplicates(data)
        self.check_fields(data)
        self.check_sources(data["sources.json"])
        offers = data["offers.json"]
        revisions = {rel: load(d, rel) for rel in list_files(d) if rel.startswith("revisions/")}
        scenarios = {rel: load(d, rel) for rel in list_files(d) if rel.startswith("scenarios/")}
        self.check_references(data, sources, revisions, scenarios)
        self.check_worked_case(data)
        self.check_labels(offers, data["clauses.json"], revisions)
        self.check_breadth(data, scenarios)
        self.check_scenario_totals(offers, data["clauses.json"], scenarios)
        self.check_weather(data)
        if self.registry is not None:
            self.check_registry(manifest)
        return self.report()

    # -- manifest/digest
    def check_manifest(self, manifest: dict):
        for k, v in MANIFEST_HEAD.items():
            if manifest.get(k) != v:
                self.err(f"manifest.{k} = {manifest.get(k)!r}, expected {v!r}")
        actual = file_hashes(self.d)
        listed = manifest.get("files", {})
        for rel in sorted(set(actual) | set(listed)):
            if rel not in listed:
                self.err(f"file not in manifest: {rel}")
            elif rel not in actual:
                self.err(f"manifest lists missing file: {rel}")
            elif listed[rel] != actual[rel]:
                self.err(f"sha256 mismatch: {rel} manifest={listed[rel][:12]}... actual={actual[rel][:12]}...")
        dg = digest_of(actual)
        if manifest.get("digest") != dg:
            self.err(f"digest mismatch: manifest={manifest.get('digest')} actual={dg}")
        self.notes.append(f"files hashed: {len(actual)}; digest {dg}")

    def check_duplicates(self, data):
        seen: dict[str, str] = {}
        for rel in ARRAY_FILES:
            for r in data[rel]:
                rid = r.get("id")
                if not rid:
                    self.err(f"{rel}: record without id: {str(r)[:60]}")
                    continue
                if rid in seen:
                    self.err(f"duplicate id {rid!r} in {rel} (first in {seen[rid]})")
                seen[rid] = rel
        self.all_ids = set(seen)

    def check_fields(self, data):
        def need(rel, rec, fields):
            for f in fields:
                if f not in rec:
                    self.err(f"{rel}:{rec.get('id')}: missing field {f!r}")
        for o in data["offers.json"]:
            need("offers.json", o, OFFER_FIELDS)
            self.enum("offer.kind", o.get("kind"), o)
            self.enum("offer.price_label", o.get("price_label"), o)
            if not str(o.get("supplier_url", "")).startswith(SUPPLIER_PREFIX):
                self.err(f"offers.json:{o['id']}: supplier_url must start with {SUPPLIER_PREFIX}")
            if o.get("currency") != "USD" or not isinstance(o.get("party_total_minor"), int):
                self.err(f"offers.json:{o['id']}: money must be integer minor units in USD")
            if o.get("kind") in ("hold", "mandatory_fee") and not o.get("parent_offer_id"):
                self.err(f"offers.json:{o['id']}: {o['kind']} needs parent_offer_id")
            if o.get("kind") == "hold" and (o.get("included_in_cash") or o.get("price_label") != "refundable_hold"):
                self.err(f"offers.json:{o['id']}: holds are refundable_hold and never included_in_cash")
            if ts(o["expires_at"]) <= ts(MANIFEST_HEAD["clock"]):
                # A deliberate expired-quote counterexample must say so and must have been checked before expiry.
                if (o.get("attributes") or {}).get("expired_fixture") is not True:
                    self.err(f"offers.json:{o['id']}: expires_at not after fixture clock")
                elif ts(o["checked_at"]) >= ts(o["expires_at"]):
                    self.err(f"offers.json:{o['id']}: expired fixture must be checked before it expired")
        for p in data["places.json"]:
            need("places.json", p, PLACE_FIELDS)
            if p.get("kind", "poi") == "poi":
                self.enum("place.category", p.get("category"), p)
            elif p.get("category") is not None:
                self.err(f"places.json:{p['id']}: non-poi place must have category null")
            self.enum("place.setting", p.get("setting"), p)
            self.enum("place.reservation", p.get("reservation"), p)
            if p.get("step_free") not in (True, False, None):
                self.err(f"places.json:{p['id']}: step_free must be true/false/null")
            if p.get("borough") not in BOROUGHS:
                self.err(f"places.json:{p['id']}: unknown borough {p.get('borough')!r}")
            ph = p.get("photo")
            if ph is not None:
                for f in ("file", "credit", "alt", "licence"):
                    if not ph.get(f):
                        self.err(f"places.json:{p['id']}: photo.{f} required")
                if ph.get("file") and not (self.d / ph["file"]).is_file():
                    self.err(f"places.json:{p['id']}: photo file missing: {ph['file']}")
        for r in data["routes.json"]:
            need("routes.json", r, ROUTE_FIELDS)
            self.enum("route.mode", r.get("mode"), r)
        for c in data["clauses.json"]:
            need("clauses.json", c, CLAUSE_FIELDS)
        for s in data["sources.json"]:
            need("sources.json", s, SOURCE_FIELDS)
            if s.get("rights") != "project-authored":
                self.err(f"sources.json:{s['id']}: rights must be project-authored")
            if not str(s.get("uri", "")).startswith(SUPPLIER_PREFIX):
                self.err(f"sources.json:{s['id']}: uri must be synthetic ({SUPPLIER_PREFIX}...)")

    def enum(self, name, value, rec):
        if value not in ENUMS[name]:
            self.err(f"{rec.get('id')}: {name} {value!r} not in {sorted(ENUMS[name])}")

    def check_sources(self, sources):
        actual = source_content_hashes(self.d)
        for s in sources:
            want = actual.get(s["id"])
            if want is None:
                self.err(f"sources.json:{s['id']}: no record cites this source")
            elif s.get("content_sha256") != want:
                self.err(f"sources.json:{s['id']}: content_sha256 stale (run --write)")

    # -- referential integrity
    def check_references(self, data, sources, revisions, scenarios):
        offers = {o["id"] for o in data["offers.json"]}
        places = {p["id"] for p in data["places.json"]}
        routes = {r["id"] for r in data["routes.json"]}
        feeds = {n["id"] for n in data["notices.json"] if n.get("type") == "feed"}
        rev_offers = {o["id"] for rv in revisions.values() for o in rv.get("offers", [])}

        def src_ref(where, sid):
            if sid not in sources:
                self.err(f"{where}: unknown source_id {sid!r}")

        for rel in ARRAY_FILES[1:]:
            for r in data[rel]:
                src_ref(f"{rel}:{r.get('id')}", r.get("source_id"))
        for o in data["offers.json"]:
            w = f"offers.json:{o['id']}"
            if o.get("parent_offer_id") and o["parent_offer_id"] not in offers:
                self.err(f"{w}: dangling parent_offer_id {o['parent_offer_id']!r}")
            if o.get("terms_version_id"):
                src_ref(f"{w} terms_version_id", o["terms_version_id"])
            a = o.get("attributes", {})
            if a.get("place_id") and a["place_id"] not in places:
                self.err(f"{w}: dangling place_id {a['place_id']!r}")
            for rid in a.get("route_ids", []):
                if rid not in routes:
                    self.err(f"{w}: dangling route_id {rid!r}")
        for r in data["routes.json"]:
            for f in ("from_place", "to_place"):
                if r.get(f) not in places:
                    self.err(f"routes.json:{r['id']}: dangling {f} {r.get(f)!r}")
        for p in data["places.json"]:
            if p.get("weather_alternative") and p["weather_alternative"] not in places:
                self.err(f"places.json:{p['id']}: dangling weather_alternative")
        for c in data["clauses.json"]:
            if c.get("offer_id") not in offers:
                self.err(f"clauses.json:{c['id']}: dangling offer_id {c.get('offer_id')!r}")
            src_ref(f"clauses.json:{c['id']} source_version_id", c.get("source_version_id"))
        groups: dict[str, int] = {}
        for c in data["clauses.json"]:
            if c.get("conflict_group"):
                groups[c["conflict_group"]] = groups.get(c["conflict_group"], 0) + 1
        for g, n in groups.items():
            if n < 2:
                self.err(f"conflict_group {g!r} has only {n} clause")
        for n in data["notices.json"]:
            if n.get("type") == "notice" and n.get("feed_id") not in feeds:
                self.err(f"notices.json:{n['id']}: dangling feed_id")
        for rel, rv in revisions.items():
            src_ref(rel, rv.get("source_id"))
            for o in rv.get("offers", []):
                src_ref(f"{rel}:{o['id']}", o.get("source_id"))
                if o.get("parent_offer_id") and o["parent_offer_id"] not in offers | rev_offers:
                    self.err(f"{rel}:{o['id']}: dangling parent_offer_id")
                if o.get("terms_version_id"):
                    src_ref(f"{rel}:{o['id']} terms_version_id", o["terms_version_id"])
            for c in rv.get("clauses", []):
                if c.get("offer_id") not in offers | rev_offers:
                    self.err(f"{rel}:{c['id']}: dangling offer_id")
                src_ref(f"{rel}:{c['id']}", c.get("source_version_id"))
        # scenarios: every id-shaped string in expectations must resolve
        case_ids: set = set()
        known = self.all_ids | rev_offers
        for rel, sc in scenarios.items():
            if sc.get("start_place") and sc["start_place"] not in places:
                self.err(f"{rel}: dangling start_place")
            for cs in sc.get("cases", []):
                cid = cs.get("case_id")
                if cid in case_ids:
                    self.err(f"{rel}: duplicate case_id {cid!r}")
                case_ids.add(cid)
                for ref in _id_strings(cs.get("expect", {})) | _id_strings(cs.get("policy_question", {})):
                    if ref not in known:
                        self.err(f"{rel}:{cid}: unknown reference {ref!r}")

    # -- 000 section 3
    def check_worked_case(self, data):
        offers = {o["id"]: o for o in data["offers.json"]}
        for oid, (kind, total, attrs) in WORKED_OFFERS.items():
            o = offers.get(oid)
            if o is None:
                self.err(f"worked case: offer {oid} missing")
                continue
            if o["kind"] != kind or o["party_total_minor"] != total:
                self.err(f"worked case drift: {oid} kind={o['kind']} total={o['party_total_minor']}, "
                         f"expected {kind}/{total}")
            if o["dates"] != WORKED_DATES or o["party"] != WORKED_PARTY or o["version"] != 1:
                self.err(f"worked case drift: {oid} dates/party/version")
            for k, v in attrs.items():
                if k not in o["attributes"] or o["attributes"][k] != v:
                    self.err(f"worked case drift: {oid}.attributes.{k}={o['attributes'].get(k)!r}, expected {v!r}")
        hold = offers.get("off-hold-flex", {})
        if hold.get("price_label") != "refundable_hold" or hold.get("included_in_cash") is not False \
                or hold.get("parent_offer_id") != "off-hotel-flex":
            self.err("worked case drift: off-hold-flex must be refundable_hold, excluded, parent off-hotel-flex")
        if offers.get("off-meals-family", {}).get("price_label") != "estimate":
            self.err("worked case drift: off-meals-family must be an estimate")
        rt = offers.get("off-air-bos-jfk", {}).get("attributes", {})
        if rt.get("return_depart_local") != "2027-01-17T18:00":
            self.err("worked case drift: off-air-bos-jfk return departure must be 2027-01-17T18:00")
        clauses = {c["id"]: c for c in data["clauses.json"]}
        cl = clauses.get("cl-hotel-flex-cancel")
        if cl is None:
            self.err("worked case: clause cl-hotel-flex-cancel missing")
        else:
            for k, v in WORKED_CLAUSE.items():
                if cl.get(k) != v:
                    self.err(f"worked case drift: cl-hotel-flex-cancel.{k}={cl.get(k)!r}")
            if cl.get("conflict_group") is not None:
                self.err("worked case drift: cl-hotel-flex-cancel must not be in a conflict group")
        if any(c["offer_id"] == "off-hotel-std" for c in data["clauses.json"]):
            self.err("worked case drift: off-hotel-std must have no clause (policy -> unknown)")
        places = {p["id"]: p for p in data["places.json"]}
        mm, ann = places.get("pl-museum-main"), places.get("pl-museum-annex")
        if not mm or mm.get("borough") != "Manhattan" or mm.get("step_free") is not True \
                or mm.get("timed_entry") != "09:30" or mm.get("duration_min") != 60:
            self.err("worked case drift: pl-museum-main must be Manhattan, step_free true, timed 09:30, 60 min")
        if not ann or "step_free" not in ann or ann["step_free"] is not None:
            self.err("worked case drift: pl-museum-annex must have step_free null")
        routes = {r["id"]: r for r in data["routes.json"]}
        leg = routes.get("rt-museum-lunch-subway", {})
        lunch = places.get("pl-lunch-veg", {})
        rest = places.get("pl-rest-plaza", {})
        if leg.get("minutes") != 20 or leg.get("buffer_min") != 15 or leg.get("to_place") != "pl-lunch-veg":
            self.err("day excerpt drift: rt-museum-lunch-subway must be 20 min with 15-min buffer to pl-lunch-veg")
        if lunch.get("duration_min") != 45 or "vegetarian" not in (lunch.get("dietary") or []):
            self.err("day excerpt drift: pl-lunch-veg must be vegetarian, 45 min")
        if rest.get("duration_min") != 30:
            self.err("day excerpt drift: pl-rest-plaza must be 30 min")
        for rid, mins in [("rt-jfk-hotel-subway", 45), ("rt-hotel-jfk-subway", 45),
                          ("rt-jfk-hotel-car", 20), ("rt-hotel-jfk-car", 20)]:
            if routes.get(rid, {}).get("minutes") != mins:
                self.err(f"transfer drift: {rid} must be {mins} min (round trips 90 vs 40)")

    def check_labels(self, offers, clauses, revisions):
        picked, missing = compute_labels(offers, clauses, cap=120000)
        got = {k: v["cash"] for k, v in picked.items()}
        self.notes.append("labels @cap 120000: " + ", ".join(f"{k}={got.get(k)}" for k in LABEL_ORDER))
        if got != EXPECTED_LABELS:
            self.err(f"label totals {got} != expected {EXPECTED_LABELS}")
        picked, missing = compute_labels(offers, clauses, cap=100000)
        got = {k: v["cash"] for k, v in picked.items()}
        self.notes.append(f"labels @cap 100000: {got} missing={missing}")
        if got != {"value": 99500} or missing != {k: "over_cap" for k in LABEL_ORDER[1:]}:
            self.err(f"cap 100000 must leave only value (others over_cap); got {got} {missing}")
        rv = revisions.get("revisions/off-hotel-flex-v2.json")
        if rv is None:
            self.err("missing revisions/off-hotel-flex-v2.json (resort-fee revision case)")
            return
        replaced = {r["offer_id"] for r in rv.get("replaces", [])}
        offers2 = [o for o in offers if o["id"] not in replaced] + rv.get("offers", [])
        clauses2 = clauses + rv.get("clauses", [])
        picked, _ = compute_labels(offers2, clauses2, cap=120000)
        got = {k: v["cash"] for k, v in picked.items()}
        self.notes.append(f"labels after resort-fee revision: {got}")
        want = dict(EXPECTED_LABELS, flexible_comfort=107500)
        if got != want:
            self.err(f"revision label totals {got} != {want}")

    def check_breadth(self, data, scenarios):
        pois = [p for p in data["places.json"] if p.get("kind", "poi") == "poi"]
        cats = {p["category"] for p in pois}
        if cats != ENUMS["place.category"]:
            self.err(f"categories missing: {sorted(ENUMS['place.category'] - cats)}")
        for b in sorted(BOROUGHS):
            n = sum(1 for p in pois if p["borough"] == b)
            if n < 2:
                self.err(f"borough {b} has {n} places (< 2)")
        have = {sc.get("borough") for sc in scenarios.values()}
        if have != BOROUGHS:
            self.err(f"scenario boroughs missing: {sorted(BOROUGHS - have)}")
        for rel, sc in scenarios.items():
            outcomes = {cs.get("expect", {}).get("feasible") for cs in sc.get("cases", [])
                        if "feasible" in cs.get("expect", {})}
            if outcomes != {True, False}:
                self.err(f"{rel}: needs one feasible and one infeasible case")

    def check_scenario_totals(self, offers, clauses, scenarios):
        """Recompute each scenario's expected value total (or over_cap) with the same label engine."""
        for rel, sc in sorted(scenarios.items()):
            for cs in sc.get("cases", []):
                b, exp = cs.get("brief"), cs.get("expect", {})
                if not b or "start" not in b.get("dates", {}):
                    continue
                party = {"adults": b["party"]["adults"], "children": len(b["party"].get("child_age_bands", [])),
                         "rooms": b["party"]["rooms"]}
                dates = {"start": b["dates"]["start"], "end": b["dates"]["end"]}
                kinds = [k for k in COMBO_KINDS if not (b.get("local_only") and k in ("transport", "lodging"))]
                picked, missing = compute_labels(offers, clauses, b["budget"]["minor"], dates, party, kinds)
                want = exp.get("value_cash_total_minor") or exp.get("cash_totals_minor", {}).get("value")
                got = picked.get("value", {}).get("cash")
                if want is not None:
                    if got != want:
                        self.err(f"{rel}:{cs['case_id']}: value total {got} != expected {want}")
                    ids = exp.get("value_offer_ids")
                    if ids and got is not None and sorted(ids) != list(picked["value"]["ids"]):
                        self.err(f"{rel}:{cs['case_id']}: value offers {picked['value']['ids']} != {sorted(ids)}")
                    self.notes.append(f"{cs['case_id']}: value={got}")
                elif exp.get("blocking", {}).get("reason_code") == "over_cap":
                    if missing.get("value") != "over_cap":
                        self.err(f"{rel}:{cs['case_id']}: expected value over_cap, got {got} {missing}")
                    self.notes.append(f"{cs['case_id']}: value over_cap as expected")

    def check_weather(self, data):
        daily = sorted(f["date"] for f in data["forecast.json"] if f.get("type") == "daily")
        if not daily or daily[0] != "2026-12-13" or daily[-1] != "2026-12-20" or len(daily) != 8:
            self.err(f"forecast must cover 2026-12-13..2026-12-20 only (got {daily[:1]}..{daily[-1:]})")
        statuses = {n.get("status") for n in data["notices.json"]}
        for s in ("active", "expired", "never_succeeded"):
            if s not in statuses:
                self.err(f"notices.json: missing a {s!r} case")

    def check_registry(self, manifest):
        rel = self.registry / RELEASE
        if not rel.is_file():
            self.err(f"registry release missing: {rel}")
            return
        release = json.loads(rel.read_text(encoding="utf-8"))
        if release.get("fixtures", {}).get("digest") != manifest.get("digest"):
            self.err("release fixture digest != manifest digest (run --write)")
        named = set()
        for e in release.get("entries", []):
            p = self.registry / e["path"]
            named.add(e["path"])
            if not p.is_file():
                self.err(f"release entry missing file: {e['path']}")
                continue
            if sha256_bytes(p.read_bytes()) != e.get("sha256"):
                self.err(f"release entry sha256 mismatch: {e['path']}")
            text = p.read_text(encoding="utf-8")
            if f"id: {e['id']}" not in text and f'"id": "{e["id"]}"' not in text:
                self.err(f"release entry id {e['id']!r} not found in {e['path']}")
        on_disk = {p.relative_to(self.registry).as_posix() for p in self.registry.rglob("*.yaml")}
        for p in sorted(on_disk - named):
            self.err(f"registry entry not named by release: {p}")

    def report(self) -> int:
        for n in self.notes:
            print(f"note: {n}")
        for e in self.errors:
            print(f"ERROR: {e}", file=sys.stderr)
        print(f"{'FAIL' if self.errors else 'OK'}: {len(self.errors)} error(s) in {self.d}")
        return 1 if self.errors else 0


def _id_strings(obj) -> set:
    out = set()
    if isinstance(obj, dict):
        for k, v in obj.items():
            if isinstance(k, str) and k.startswith(("off-", "pl-", "rt-", "cl-")):
                out.add(k)
            out |= _id_strings(v)
    elif isinstance(obj, list):
        for v in obj:
            out |= _id_strings(v)
    elif isinstance(obj, str) and obj.startswith(("off-", "pl-", "rt-", "cl-")) and " " not in obj:
        out.add(obj)
    return out


# --------------------------------------------------------------------------------- write
def write(d: Path, registry: Path | None) -> None:
    sources = load(d, "sources.json")
    hashes = source_content_hashes(d)
    for s in sources:
        s["content_sha256"] = hashes.get(s["id"])
    (d / "sources.json").write_text(json.dumps(sources, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    files = file_hashes(d)
    manifest = dict(MANIFEST_HEAD, files=files, digest=digest_of(files))
    (d / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {d / 'manifest.json'}: {len(files)} files, digest {manifest['digest']}")
    if registry is not None and (registry / RELEASE).is_file():
        rp = registry / RELEASE
        release = json.loads(rp.read_text(encoding="utf-8"))
        release.setdefault("fixtures", {})["digest"] = manifest["digest"]
        for e in release.get("entries", []):
            p = registry / e["path"]
            if p.is_file():
                e["sha256"] = sha256_bytes(p.read_bytes())
        rp.write_text(json.dumps(release, indent=2) + "\n", encoding="utf-8")
        print(f"updated {rp}")


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--write", action="store_true")
    g.add_argument("--check", action="store_true")
    ap.add_argument("--dir", type=Path, default=DEFAULT_DIR, help="fixture directory (default fixtures/nyc/v1)")
    ap.add_argument("--registry", type=Path, default=DEFAULT_REGISTRY)
    ap.add_argument("--no-registry", action="store_true", help="skip registry release checks/updates")
    a = ap.parse_args(argv)
    reg = None if a.no_registry else a.registry
    d = a.dir.resolve()
    if a.write:
        write(d, reg)
        return 0
    return Checker(d, reg).run()


if __name__ == "__main__":
    sys.exit(main())
