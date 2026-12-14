"""pytest suite for the W01 contracts: semantic horizon checks and schema seams."""

import copy
import json
from datetime import date

import pytest

import validate as v

EX = v.EXAMPLES


def load(kind: str, name: str) -> dict:
    return json.loads((EX / kind / f"{name}.json").read_text())


@pytest.fixture(scope="module")
def reg():
    return v.load_schemas()


def schema_ok(reg, name, instance) -> bool:
    schemas, registry = reg
    return v.validator_for(name, schemas, registry).is_valid(instance)


def codes(errors):
    return {(e["code"], e["field"]) for e in errors}


JANUARY = load("valid", "trip-brief__january_family")


def test_january_trip_accepted(reg):
    assert schema_ok(reg, "trip-brief", JANUARY)
    assert v.check_brief(JANUARY, today="2026-12-13") == []
    assert v.envelope(v.check_brief(JANUARY)) is None


def test_2027_07_01_rejected_outside_horizon_on_dates_end(reg):
    brief = copy.deepcopy(JANUARY)
    brief["dates"] = {"start": "2027-06-30", "end": "2027-07-01"}
    assert schema_ok(reg, "trip-brief", brief)  # schema alone cannot know "today"
    errors = v.check_brief(brief, today="2026-12-13")
    assert codes(errors) == {("outside_horizon", "dates.end")}
    env = v.envelope(errors)
    assert env["error"]["code"] == "outside_horizon" and env["error"]["retryable"] is False
    assert schema_ok(reg, "error", env)


def test_2027_06_30_accepted():
    brief = copy.deepcopy(JANUARY)
    brief["dates"] = {"start": "2027-06-29", "end": "2027-06-30"}
    assert v.check_brief(brief, today="2026-12-13") == []


def test_conflicting_dates_rejected(reg):
    brief = load("invalid", "trip-brief__both_fixed_and_flexible")
    assert not schema_ok(reg, "trip-brief", brief)
    assert ("conflicting_dates", "dates") in codes(v.check_brief(brief))


def test_missing_origin_without_local_only_rejected(reg):
    brief = copy.deepcopy(JANUARY)
    brief.pop("origin")
    assert codes(v.check_brief(brief)) == {("missing_origin", "origin")}
    brief["local_only"] = True
    assert v.check_brief(brief) == []
    brief["local_only"] = False
    brief["origin"] = None
    assert codes(v.check_brief(brief)) == {("missing_origin", "origin")}


@pytest.mark.parametrize(
    "today,last",
    [("2026-12-13", "2027-06-30"), ("2026-01-01", "2026-09-30"), ("2026-04-01", "2026-12-31"),
     ("2026-07-15", "2027-03-31"), ("2026-10-01", "2027-06-30")],
)
def test_horizon_last_day_d01(today, last):
    assert v.horizon_last_day(date.fromisoformat(today)) == date.fromisoformat(last)


def test_end_before_start_and_flexible_window():
    brief = copy.deepcopy(JANUARY)
    brief["dates"] = {"start": "2027-01-17", "end": "2027-01-16"}
    assert ("invalid_range", "dates.end") in codes(v.check_brief(brief))
    brief["dates"] = {"earliest": "2027-02-01", "latest": "2027-02-02", "days": 3}
    assert codes(v.check_brief(brief)) == {("invalid_range", "dates.days")}
    brief["dates"] = {"earliest": "2027-06-01", "latest": "2027-07-01", "days": 2}
    assert codes(v.check_brief(brief)) == {("outside_horizon", "dates.latest")}


def test_past_start_rejected():
    brief = copy.deepcopy(JANUARY)
    brief["dates"] = {"start": "2026-12-12", "end": "2026-12-14"}
    assert codes(v.check_brief(brief)) == {("outside_horizon", "dates.start")}


def test_trip_resource_enforces_nested_brief(reg):
    trip = load("valid", "trip__created")
    assert schema_ok(reg, "trip", trip)
    trip["brief"]["party"]["adults"] = 0
    assert not schema_ok(reg, "trip", trip)


def test_worked_case_totals_and_hold(reg):
    result = load("valid", "variants-result__completed_four")
    assert [x["cash_total_minor"] for x in result["variants"]] == [99500, 102500, 105500, 111500]
    flex = result["variants"][2]
    assert flex["holds_total_minor"] == 10000
    hold = [ln for ln in flex["cost_lines"] if ln["type"] == "hold"]
    assert hold and hold[0]["included_in_cash"] is False
    assert v.check_variants_result(result) == []


def test_cap_1000_only_value(reg):
    result = load("valid", "variants-result__cap_1000_value_only")
    assert [x["label"] for x in result["variants"]] == ["value"]
    assert sorted(m["label"] for m in result["missing_labels"]) == ["balanced", "flexible_comfort", "interest_led"]
    assert {m["reason_code"] for m in result["missing_labels"]} == {"over_cap"}
    dup = copy.deepcopy(result)
    dup["missing_labels"].pop()
    assert ("label_coverage", "missing_labels") in codes(v.check_variants_result(dup))


def test_policy_cutoff_examples(reg):
    a = load("valid", "policy-answer__flex_1759_zero")
    b = load("valid", "policy-answer__flex_1800_full")
    u = load("valid", "policy-answer__std_unknown")
    assert (a["penalty_minor"], b["penalty_minor"]) == (0, 32000)
    assert a["cutoff_local"] == b["cutoff_local"] == "2027-01-15T18:00"
    assert u["status"] == "unknown" and u["display"] == "Unknown" and u["penalty_minor"] is None


def test_full_validator_passes():
    assert v.main() == 0


def test_zero_rooms_only_for_local_only():
    base = {"destination": "nyc", "origin": None, "local_only": True,
            "dates": {"start": "2027-01-16", "end": "2027-01-16"},
            "party": {"adults": 2, "child_age_bands": [], "rooms": 0},
            "budget": {"currency": "USD", "minor": 20000}}
    assert v.check_brief(base) == []
    overnight = dict(base, origin="BOS", local_only=False)
    codes = [(e["code"], e["field"]) for e in v.check_brief(overnight)]
    assert ("inconsistent_party", "party.rooms") in codes
