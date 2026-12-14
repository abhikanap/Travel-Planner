"""W01 contract validator for Travel Planner.

Run from this directory:  uv run python validate.py

Checks, exiting nonzero on any failure:
  1. every schema in schemas/ is a valid draft 2020-12 schema;
  2. openapi.yaml parses, is OpenAPI 3.1, covers every /api/v1 operation in
     docs/contracts.md, and every $ref (internal or into schemas/) resolves;
  3. every example examples/{valid,invalid}/<schema>__<case>.json is checked
     against schemas/<schema>.schema.json: valid ones must pass schema and
     semantic checks; invalid ones must be rejected as declared in
     examples/expected.json;
  4. semantic rules a schema cannot express: check_brief (horizon D01, range,
     conflicting dates, origin) and check_variants_result (label coverage,
     cash/hold totals, distinctness).
"""

from __future__ import annotations

import json
import sys
from datetime import date
from pathlib import Path
from typing import Any

import yaml
from jsonschema import Draft202012Validator, FormatChecker
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

HERE = Path(__file__).resolve().parent
SCHEMAS = HERE / "schemas"
EXAMPLES = HERE / "examples"
OPENAPI = HERE / "openapi.yaml"

FIXTURE_TODAY = "2026-12-13"  # 2026-12-13T15:00:00-05:00, America/New_York
SUPPORTED_DESTINATIONS = {"nyc": "USD"}
LABELS = ("value", "balanced", "flexible_comfort", "interest_led")

# (method, path) pairs from docs/contracts.md "API surface", relative to /api/v1.
REQUIRED_OPERATIONS = [
    ("post", "/trips"),
    ("get", "/trips/{trip_id}"),
    ("patch", "/trips/{trip_id}"),
    ("delete", "/trips/{trip_id}"),
    ("post", "/trips/{trip_id}/runs"),
    ("get", "/runs/{run_id}"),
    ("get", "/runs/{run_id}/events"),
    ("get", "/runs/{run_id}/stream"),
    ("post", "/runs/{run_id}/cancel"),
    ("get", "/runs/{run_id}/variants"),
    ("put", "/trips/{trip_id}/selection"),
    ("get", "/trips/{trip_id}/selection"),
    ("post", "/runs/{run_id}/policy-answers"),
    ("get", "/trips/{trip_id}/export"),
]


# --------------------------------------------------------------------------
# Semantic checks
# --------------------------------------------------------------------------

def _err(code: str, field: str | None, message: str, retryable: bool = False) -> dict:
    return {"code": code, "field": field, "retryable": retryable, "message": message}


def envelope(errors: list[dict]) -> dict | None:
    """Wire envelope for a list of error items (None when there are none)."""
    if not errors:
        return None
    return {"error": errors[0]} if len(errors) == 1 else {"errors": errors}


def horizon_last_day(today: date) -> date:
    """D01: last day of the second quarter following today's quarter."""
    q = (today.month - 1) // 3 + 2  # zero-based quarter index, two ahead
    year = today.year + q // 4
    end_month = (q % 4) * 3 + 3
    next_first = date(year + 1, 1, 1) if end_month == 12 else date(year, end_month + 1, 1)
    return date.fromordinal(next_first.toordinal() - 1)


def _date(value: Any) -> date | None:
    try:
        return date.fromisoformat(value) if isinstance(value, str) else None
    except ValueError:
        return None


def check_brief(brief: dict, today: str = FIXTURE_TODAY) -> list[dict]:
    """Semantic checks for a TripBrief. Returns error items (empty = accepted).

    Wrap with envelope() for the HTTP 422 body. Field paths match the API.
    """
    errors: list[dict] = []
    today_d = date.fromisoformat(today)
    last = horizon_last_day(today_d)

    dest = brief.get("destination")
    if dest not in SUPPORTED_DESTINATIONS:
        errors.append(_err("unsupported_destination", "destination", f"Destination {dest!r} is not supported yet."))

    if not brief.get("local_only", False) and not brief.get("origin"):
        errors.append(_err("missing_origin", "origin", "Enter an origin or choose Local-only trip."))

    dates = brief.get("dates") if isinstance(brief.get("dates"), dict) else {}
    fixed_keys, flex_keys = {"start", "end"}, {"earliest", "latest", "days"}
    has_fixed, has_flex = bool(fixed_keys & dates.keys()), bool(flex_keys & dates.keys())
    if has_fixed and has_flex:
        errors.append(_err("conflicting_dates", "dates", "Give fixed dates or a flexible window, not both."))
    elif not has_fixed and not has_flex:
        errors.append(_err("invalid_range", "dates", "Give fixed dates or a flexible window."))
    else:
        if has_fixed:
            lo_f, hi_f = "start", "end"
        else:
            lo_f, hi_f = "earliest", "latest"
        lo, hi = _date(dates.get(lo_f)), _date(dates.get(hi_f))
        if lo is None or hi is None:
            bad = lo_f if lo is None else hi_f
            errors.append(_err("invalid_range", f"dates.{bad}", "Use a calendar date YYYY-MM-DD."))
        else:
            if hi < lo:
                errors.append(_err("invalid_range", f"dates.{hi_f}", f"{hi_f} is before {lo_f}."))
            if lo < today_d:
                errors.append(_err("outside_horizon", f"dates.{lo_f}", f"Trips must start on or after {today_d}."))
            if hi > last:
                errors.append(_err("outside_horizon", f"dates.{hi_f}", f"Trips must end by {last}."))
            if has_flex and hi >= lo:
                days = dates.get("days")
                if not isinstance(days, int) or days < 1 or days > (hi - lo).days + 1:
                    errors.append(_err("invalid_range", "dates.days", "Trip length must fit inside the window."))

    party = brief.get("party") if isinstance(brief.get("party"), dict) else {}
    adults, rooms = party.get("adults"), party.get("rooms")
    if not isinstance(adults, int) or adults < 1:
        errors.append(_err("inconsistent_party", "party.adults", "At least one adult must travel."))
    elif not isinstance(rooms, int) or rooms < 0 or rooms > adults:
        errors.append(_err("inconsistent_party", "party.rooms", "Each room needs at least one adult."))
    elif rooms == 0 and not brief.get("local_only"):
        # Decision 2026-12-13 (integrator): zero rooms only for a local-only day trip.
        errors.append(_err("inconsistent_party", "party.rooms", "A trip with an overnight stay needs at least one room."))

    budget = brief.get("budget") if isinstance(brief.get("budget"), dict) else {}
    minor = budget.get("minor")
    if not isinstance(minor, int) or isinstance(minor, bool) or minor < 1:
        errors.append(_err("invalid_budget", "budget.minor", "Budget must be a positive amount."))
    elif dest in SUPPORTED_DESTINATIONS and budget.get("currency") != SUPPORTED_DESTINATIONS[dest]:
        errors.append(_err("invalid_budget", "budget.currency", f"Use {SUPPORTED_DESTINATIONS[dest]} for this destination."))
    return errors


def check_variants_result(result: dict) -> list[dict]:
    """Cross-field rules for a VariantsResult that JSON Schema cannot express."""
    errors: list[dict] = []
    variants = result.get("variants", [])
    present = [v.get("label") for v in variants]
    missing = [m.get("label") for m in result.get("missing_labels", [])]
    if sorted(present + missing) != sorted(LABELS):
        errors.append(_err("label_coverage", "missing_labels", "Present plus missing labels must be each of the four labels exactly once."))
    if present != [lab for lab in LABELS if lab in present]:
        errors.append(_err("label_order", "variants", "Variants must follow the stable label order."))
    ranks = [v.get("rank") for v in variants]
    if ranks != list(range(1, len(variants) + 1)):
        errors.append(_err("rank_order", "variants", "Ranks must be 1..n in label order."))
    if len({v.get("variant_id") for v in variants}) != len(variants):
        errors.append(_err("duplicate_variant_id", "variants", "Variant IDs must be unique."))
    for i, v in enumerate(variants):
        path = f"variants[{i}]"
        lines = v.get("cost_lines", [])
        if any(ln.get("type") == "hold" and ln.get("included_in_cash") for ln in lines):
            errors.append(_err("hold_in_cash", f"{path}.cost_lines", "Holds never count in the cash total."))
        cash = sum(ln["party_total_minor"] for ln in lines if ln.get("included_in_cash"))
        holds = sum(ln["party_total_minor"] for ln in lines if ln.get("type") == "hold")
        if cash != v.get("cash_total_minor"):
            errors.append(_err("cash_total_mismatch", f"{path}.cash_total_minor", f"Lines sum to {cash}."))
        if holds != v.get("holds_total_minor"):
            errors.append(_err("holds_total_mismatch", f"{path}.holds_total_minor", f"Holds sum to {holds}."))
        if any(ln.get("currency") != v.get("currency") for ln in lines):
            errors.append(_err("mixed_currency", f"{path}.cost_lines", "All lines use the variant currency."))
        if {ln.get("offer_id") for ln in lines} != set(v.get("offer_ids", [])):
            errors.append(_err("offer_ids_mismatch", f"{path}.offer_ids", "offer_ids must equal the cost lines' offers."))
        keys = [(ln["party_total_minor"], -_ts(ln["checked_at"]), ln["offer_id"]) for ln in lines]
        if keys != sorted(keys):
            errors.append(_err("cost_line_order", f"{path}.cost_lines", "Sort by total asc, checked_at desc, offer_id asc."))
        for d, day in enumerate(v.get("days", [])):
            for r, row in enumerate(day.get("rows", [])):
                mins = (_ts(row["end_utc"]) - _ts(row["start_utc"])) // 60
                if mins != row.get("duration_min") or mins < 0:
                    errors.append(_err("duration_mismatch", f"{path}.days[{d}].rows[{r}]", "duration_min must equal end_utc - start_utc."))
    for a in range(len(variants)):
        for b in range(a + 1, len(variants)):
            va, vb = variants[a], variants[b]
            if set(va.get("offer_ids", [])) == set(vb.get("offer_ids", [])) and set(va.get("stop_ids", [])) == set(vb.get("stop_ids", [])):
                errors.append(_err("not_distinct", f"variants[{b}]", f"Same offers and stops as variants[{a}]."))
    return errors


def _ts(instant: str) -> int:
    from datetime import datetime
    return int(datetime.fromisoformat(instant.replace("Z", "+00:00")).timestamp())


SEMANTIC = {"trip-brief": check_brief, "variants-result": check_variants_result}


# --------------------------------------------------------------------------
# Schema loading
# --------------------------------------------------------------------------

def load_schemas() -> tuple[dict[str, dict], Registry]:
    schemas: dict[str, dict] = {}
    resources = []
    for p in sorted(SCHEMAS.glob("*.schema.json")):
        doc = json.loads(p.read_text())
        schemas[p.name.removesuffix(".schema.json")] = doc
        resources.append((doc["$id"], Resource.from_contents(doc, default_specification=DRAFT202012)))
    return schemas, Registry().with_resources(resources)


def validator_for(name: str, schemas: dict, registry: Registry) -> Draft202012Validator:
    return Draft202012Validator(schemas[name], registry=registry, format_checker=FormatChecker())


# --------------------------------------------------------------------------
# OpenAPI checks
# --------------------------------------------------------------------------

def _pointer(doc: Any, fragment: str) -> Any:
    node = doc
    if fragment in ("", "/"):
        return node
    for part in fragment.lstrip("/").split("/"):
        part = part.replace("~1", "/").replace("~0", "~")
        node = node[int(part)] if isinstance(node, list) else node[part]
    return node


def _walk_refs(node: Any):
    if isinstance(node, dict):
        for k, v in node.items():
            if k == "$ref" and isinstance(v, str):
                yield v
            else:
                yield from _walk_refs(v)
    elif isinstance(node, list):
        for item in node:
            yield from _walk_refs(item)


def _walk_key(node: Any, key: str):
    if isinstance(node, dict):
        for k, v in node.items():
            if k == key and isinstance(v, str):
                yield v
            else:
                yield from _walk_key(v, key)
    elif isinstance(node, list):
        for item in node:
            yield from _walk_key(item, key)


def check_refs(start: Path, failures: list[str]) -> int:
    """Resolve every $ref reachable from start (file-relative). Returns count resolved."""
    seen_files: set[Path] = set()
    queue = [start]
    count = 0
    cache: dict[Path, Any] = {}

    def load(p: Path) -> Any:
        if p not in cache:
            text = p.read_text()
            cache[p] = yaml.safe_load(text) if p.suffix in (".yaml", ".yml") else json.loads(text)
        return cache[p]

    while queue:
        f = queue.pop()
        if f in seen_files:
            continue
        seen_files.add(f)
        doc = load(f)
        for ref in _walk_refs(doc):
            target_part, _, frag = ref.partition("#")
            if target_part.startswith("http"):
                # Absolute $id-style refs map onto schemas/ by file name.
                target = SCHEMAS / target_part.rsplit("/", 1)[-1]
            elif target_part:
                target = (f.parent / target_part).resolve()
            else:
                target = f
            try:
                _pointer(load(target), frag)
                count += 1
            except (OSError, KeyError, IndexError, ValueError, TypeError) as exc:
                failures.append(f"unresolved $ref {ref!r} in {f.relative_to(HERE)}: {exc!r}")
                continue
            if target != f:
                queue.append(target)
    return count


def check_openapi(failures: list[str]) -> str:
    try:
        spec = yaml.safe_load(OPENAPI.read_text())
    except (OSError, yaml.YAMLError) as exc:
        failures.append(f"openapi.yaml does not parse: {exc}")
        return "openapi: FAIL (parse)"
    if not str(spec.get("openapi", "")).startswith("3.1"):
        failures.append("openapi.yaml must declare openapi: 3.1.x")
    paths = spec.get("paths", {})
    op_ids: list[str] = []
    missing = []
    for method, path in REQUIRED_OPERATIONS:
        op = paths.get("/api/v1" + path, {}).get(method)
        if op is None:
            missing.append(f"{method.upper()} /api/v1{path}")
            continue
        op_ids.append(op.get("operationId", ""))
        if not op.get("responses"):
            failures.append(f"{method.upper()} {path}: no responses")
    for m in missing:
        failures.append(f"openapi.yaml missing operation {m}")
    if len(op_ids) != len(set(op_ids)) or "" in op_ids:
        failures.append("operationIds must be present and unique")
    n_refs = check_refs(OPENAPI, failures)
    for ext in _walk_key(spec, "externalValue"):
        if not (HERE / ext).is_file():
            failures.append(f"openapi.yaml externalValue {ext!r} does not exist")
    n_ops = sum(1 for p in paths.values() for k in p if k in {"get", "put", "post", "patch", "delete"})
    return f"openapi: {n_ops} operations ({len(REQUIRED_OPERATIONS) - len(missing)}/{len(REQUIRED_OPERATIONS)} required), {n_refs} $refs resolved"


# --------------------------------------------------------------------------
# Examples
# --------------------------------------------------------------------------

def check_examples(schemas: dict, registry: Registry, failures: list[str]) -> tuple[int, int]:
    expected = json.loads((EXAMPLES / "expected.json").read_text())
    passed = total = 0
    for kind in ("valid", "invalid"):
        for p in sorted((EXAMPLES / kind).glob("*.json")):
            total += 1
            stem = p.stem
            schema_name = stem.split("__", 1)[0]
            label = f"{kind}/{p.name}"
            if schema_name not in schemas or "__" not in stem:
                failures.append(f"{label}: name must be <schema>__<case>.json with a known schema")
                continue
            instance = json.loads(p.read_text())
            schema_errs = sorted(validator_for(schema_name, schemas, registry).iter_errors(instance), key=lambda e: list(e.path))
            sem = SEMANTIC.get(schema_name)
            sem_errs = sem(instance) if sem else []
            if kind == "valid":
                ok = not schema_errs and not sem_errs
                detail = "; ".join([f"schema {list(e.path)}: {e.message[:120]}" for e in schema_errs[:3]]
                                   + [f"semantic {e['code']} {e['field']}" for e in sem_errs])
            else:
                exp = expected.get(stem)
                if exp is None:
                    failures.append(f"{label}: no entry in examples/expected.json")
                    print(f"FAIL {label}: no expectation")
                    continue
                by = exp["rejected_by"]
                want_schema = by in ("schema", "both")
                want_sem = by in ("semantic", "both")
                sem_hit = any(e["code"] == exp.get("code") and e["field"] == exp.get("field") for e in sem_errs)
                ok = (bool(schema_errs) == want_schema) and (sem_hit if want_sem else True)
                detail = (f"expected {by} {exp.get('code', '')} {exp.get('field', '')}; got schema_errors={len(schema_errs)} "
                          f"semantic={[(e['code'], e['field']) for e in sem_errs]}")
            if ok:
                passed += 1
                why = ""
                if kind == "invalid":
                    first = schema_errs[0].message[:90] if schema_errs else ""
                    codes = ",".join(sorted({f"{e['code']}@{e['field']}" for e in sem_errs}))
                    why = f"  (rejected: {'schema: ' + first if first else ''}{' | ' if first and codes else ''}{codes})"
                print(f"PASS {label}{why}")
            else:
                failures.append(f"{label}: {detail}")
                print(f"FAIL {label}: {detail}")
    stale = set(expected) - {"$comment"} - {p.stem for p in (EXAMPLES / "invalid").glob("*.json")}
    for s in sorted(stale):
        failures.append(f"examples/expected.json names missing invalid example {s}")
    return passed, total


def main() -> int:
    failures: list[str] = []
    schemas, registry = load_schemas()
    for name, doc in schemas.items():
        try:
            Draft202012Validator.check_schema(doc)
        except Exception as exc:  # noqa: BLE001 - report any metaschema failure
            failures.append(f"schemas/{name}.schema.json is not a valid 2020-12 schema: {exc}")
    print(f"schemas: {len(schemas)} loaded, metaschema-checked")
    n_refs = sum(check_refs(p, failures) for p in sorted(SCHEMAS.glob("*.schema.json")))
    print(f"schemas: {n_refs} $ref resolutions across schemas/ (followed transitively)")
    print(check_openapi(failures))
    passed, total = check_examples(schemas, registry, failures)
    print(f"examples: {passed}/{total} behaved as declared")
    print(f"horizon: today {FIXTURE_TODAY} -> last eligible day {horizon_last_day(date.fromisoformat(FIXTURE_TODAY))}")
    if failures:
        print(f"\n{len(failures)} FAILURE(S):")
        for f in failures:
            print(f"  - {f}")
        return 1
    print("\nOK: all contract checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
