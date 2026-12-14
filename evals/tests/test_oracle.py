"""Oracle: worked totals, cap, policy boundaries, horizon (no server, no Rust)."""
from datetime import date

import pytest

from tp_eval import oracle as orc

WORKED = {"value": 99500, "balanced": 102500, "flexible_comfort": 105500, "interest_led": 111500}


def with_cap(brief, minor):
    return dict(brief, budget={"currency": "USD", "minor": minor})


def test_worked_totals(cat, family):
    out = orc.label_outcome(cat, family)
    assert out.totals() == WORKED
    assert out.missing == {}
    assert out.picked["value"].offer_ids == tuple(sorted(
        ["off-air-bos-jfk", "off-hotel-std", "off-meals-family", "off-transfer-subway", "off-adm-museum"]))
    assert out.picked["balanced"].offer_ids != out.picked["value"].offer_ids
    assert "off-adm-museum-program" in out.picked["interest_led"].offer_ids


def test_hold_outside_cash(cat, family):
    flex = orc.label_outcome(cat, family).picked["flexible_comfort"]
    assert flex.hold_ids == ("off-hold-flex",)
    assert (flex.cash_minor, flex.holds_minor) == (105500, 10000)


@pytest.mark.parametrize("cap,picked", [(100000, {"value": 99500}), (99500, {"value": 99500}), (99499, {})])
def test_cap_exclusions(cat, family, cap, picked):
    out = orc.label_outcome(cat, with_cap(family, cap))
    assert out.totals() == picked
    assert set(out.missing) == set(orc.LABELS) - set(picked)
    assert set(out.missing.values()) <= {"over_cap"}


def test_mandatory_fee_counted_once(cat):
    import json
    from tp_eval.paths import FIXTURES
    bx = json.loads((FIXTURES / "scenarios" / "bronx.json").read_text())["cases"][0]["brief"]
    out = orc.label_outcome(cat, bx)
    assert out.totals()["value"] == 22800                     # 9000 + 1800 + 11400 + fee 600, once
    assert out.picked["value"].fee_ids == ("off-bx-fee-reservation",)


def test_bag_fees_decide_cheapest(cat):
    import json
    from tp_eval.paths import FIXTURES
    qn = {c["case_id"]: c for c in json.loads((FIXTURES / "scenarios" / "queens.json").read_text())["cases"]}
    out = orc.label_outcome(cat, qn["gold-qn-bags"]["brief"])
    assert out.totals()["value"] == 90000 and "off-qn-air-std" in out.picked["value"].offer_ids
    assert out.excluded_offers.get("off-qn-hotel-small") == "over_occupancy"
    capped = orc.label_outcome(cat, qn["gold-qn-bags-cap"]["brief"])
    assert capped.missing["value"] == "over_cap"


def test_revision_affects_new_runs_only(cat, family):
    assert orc.label_outcome(orc.Catalog.load(with_revisions=True), family).totals()["flexible_comfort"] == 107500
    assert orc.label_outcome(cat, family).totals()["flexible_comfort"] == 105500


def test_step_free_required_excludes_annex(cat, family):
    brief = dict(family, required=["vegetarian_lunch", "step_free"])
    assert orc.required_exclusions(cat, brief)["pl-museum-annex"] == "step_free"
    assert "pl-museum-main" not in orc.required_exclusions(cat, brief)
    assert orc.required_exclusions(cat, family) == {}


@pytest.mark.parametrize("t,pen", [("2027-01-15T17:59", 0), ("2027-01-15T18:00", 32000), ("2027-01-16T09:00", 32000),
                                   ("2027-01-14T23:59", 0)])
def test_policy_cutoff_boundary(cat, t, pen):
    a = orc.answer_policy(cat, "off-hotel-flex", t, "America/New_York")
    assert (a.status, a.penalty_minor, a.clause_ids) == ("supported", pen, ["cl-hotel-flex-cancel"])
    assert a.section == "Cancellation · refundable room" and a.cutoff_local == "2027-01-15T18:00"


def test_policy_other_zone_is_converted(cat):
    # 15:00 in Los Angeles is 18:00 in New York: at the cutoff, so the charge applies.
    assert orc.answer_policy(cat, "off-hotel-flex", "2027-01-15T15:00", "America/Los_Angeles").penalty_minor == 32000
    assert orc.answer_policy(cat, "off-hotel-flex", "2027-01-15T14:59", "America/Los_Angeles").penalty_minor == 0


def test_policy_unknown_conflict_needs_input(cat):
    assert orc.answer_policy(cat, "off-hotel-std", "2027-01-15T18:00").status == "unknown"
    c = orc.answer_policy(cat, "off-qn-air-saver", "2027-02-10T12:00")
    assert c.status == "conflict" and c.penalty_minor is None
    assert c.clause_ids == ["cl-air-saver-24h", "cl-air-saver-nonrefundable"]
    assert orc.answer_policy(cat, "off-hotel-flex", None).status == "needs_input"
    assert orc.answer_policy(cat, "off-nope", "2027-01-15T18:00").reason == "unknown_offer"


@pytest.mark.parametrize("today,last", [
    (date(2026, 12, 13), date(2027, 6, 30)), (date(2026, 10, 1), date(2027, 6, 30)),
    (date(2027, 1, 1), date(2027, 9, 30)), (date(2027, 6, 30), date(2027, 12, 31)),
    (date(2027, 7, 1), date(2028, 3, 31)), (date(2027, 12, 31), date(2028, 6, 30)),
    (date(2028, 2, 29), date(2028, 9, 30))])
def test_horizon_last_day(today, last):
    assert orc.horizon_last_day(today) == last


def test_horizon_rejection_rules(family):
    assert orc.today_local() == date(2026, 12, 13)
    ok = dict(family, dates={"start": "2027-06-29", "end": "2027-06-30"})
    assert orc.check_brief_dates(ok) == []
    late = dict(family, dates={"start": "2027-06-30", "end": "2027-07-01"})
    assert orc.check_brief_dates(late) == [("outside_horizon", "dates.end")]
    past = dict(family, dates={"start": "2026-12-12", "end": "2026-12-14"})
    assert ("outside_horizon", "dates.start") in orc.check_brief_dates(past)
    both = dict(family, dates={"start": "2027-01-16", "end": "2027-01-17", "earliest": "2027-01-16"})
    assert orc.check_brief_dates(both) == [("conflicting_dates", "dates")]
    backwards = dict(family, dates={"start": "2027-01-17", "end": "2027-01-16"})
    assert orc.check_brief_dates(backwards) == [("invalid_range", "dates.end")]


def test_oracle_does_not_touch_rust():
    import tp_eval.oracle as mod
    src = open(mod.__file__).read()
    assert "crates/" not in src.replace("crates/*", "") and "subprocess" not in src
