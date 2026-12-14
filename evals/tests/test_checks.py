"""checks.py against contract examples used as fake API responses: valid passes, mutations fail."""
import copy

import pytest

from tp_eval import checks, selfcheck
from tests.conftest import completed_events, ex


def codes(vio):
    return {v["code"] for v in vio}


def test_valid_examples_pass(cat, family, four):
    assert checks.check_variants(four, family, cat) == []
    cap = ex("variants-result__cap_1000_value_only")
    assert checks.check_variants(cap, dict(family, budget={"currency": "USD", "minor": 100000}), cat) == []


@pytest.mark.parametrize("name,expected", [
    ("total_off_by_100", {"cash_total_mismatch", "oracle_cash_mismatch"}),
    ("overlapping_rows", {"overlapping_rows"}),
    ("duplicate_variant", {"not_distinct", "duplicate_variant_id"}),
    ("duration_not_utc_delta", {"duration_mismatch"}),
    ("hold_in_cash", {"hold_in_cash"}),
    ("label_twice", {"label_coverage"}),
    ("quantity_times_party", {"fixture_mismatch"}),
])
def test_mutations_fail(cat, family, four, name, expected):
    vio = checks.check_variants(selfcheck.mutations(four)[name], family, cat)
    assert expected <= codes(vio), vio


def test_step_free_violation(cat, family, four):
    bad = selfcheck.mutations(four)["annex_scheduled_step_free"]
    vio = checks.check_variants(bad, dict(family, required=["vegetarian_lunch", "step_free"]), cat)
    assert "required_condition_violated" in codes(vio)
    # Without the requirement the same plan is acceptable on that axis.
    assert "required_condition_violated" not in codes(checks.check_variants(bad, family, cat))


def test_vegetarian_lunch_needs_evidence(cat, family, four):
    m = copy.deepcopy(four)
    for day in m["variants"][0]["days"]:
        for row in day["rows"]:
            if row["kind"] == "meal":
                row["ref_id"] = "pl-bk-hearth"          # dietary: null → no evidence
    vio = checks.check_variants(m, family, cat)
    assert any(v["code"] == "required_condition_violated" and "pl-bk-hearth" in v["message"] for v in vio)


def test_over_cap_variant(cat, family, four):
    vio = checks.check_variants(four, dict(family, budget={"currency": "USD", "minor": 100000}), cat)
    assert sum(v["code"] == "over_cap" for v in vio) == 3


def test_local_utc_disagreement(cat, family, four):
    m = copy.deepcopy(four)
    m["variants"][0]["days"][0]["rows"][0]["start_local"] = "2027-01-16T07:00"
    assert "local_utc_mismatch" in codes(checks.check_variants(m, family, cat))


def test_missing_label_needs_reason(cat, family):
    cap = ex("variants-result__cap_1000_value_only")
    cap["missing_labels"][0]["reason"] = ""
    assert "missing_label_reason" in codes(checks.check_variants(cap, dict(family, budget={"currency": "USD", "minor": 100000}), cat))


def test_schema_invalid_response(cat, family, four):
    m = copy.deepcopy(four)
    m["variants"][0]["prompt"] = "secret"
    assert "schema_invalid" in codes(checks.check_variants(m, family, cat))
    assert "schema_invalid" in codes(checks.check_variants(ex("variants-result__completed_four") | {"variants": "x"}))


def test_events_gapless_one_terminal():
    ev = completed_events()
    assert checks.check_events(ev, ev[0]["run_id"]) == []
    gap = [e for e in ev if e["seq"] != 2]
    assert "event_seq_gap" in codes(checks.check_events(gap))
    assert "terminal_count" in codes(checks.check_events(ev[:-1]))
    two = ev + [dict(copy.deepcopy(ev[-1]), seq=5)]
    assert {"terminal_count", "event_after_terminal"} <= codes(checks.check_events(two))
    leak = copy.deepcopy(ev)
    leak[1]["prompt"] = "raw prompt"
    assert "schema_invalid" in codes(checks.check_events(leak))
    assert checks.terminal_matches_state(ev, "completed") == []
    assert checks.terminal_matches_state(ev, "failed")


def test_policy_scoring(cat):
    ok = checks.check_policy_answer(ex("policy-answer__flex_1800_full"), "off-hotel-flex",
                                    {"status": "supported", "penalty_minor": 32000, "clause_ids": ["cl-hotel-flex-cancel"]}, cat)
    assert ok["correct"] and ok["citation_ok"] and not ok["unsupported"]
    wrong = checks.check_policy_answer(ex("policy-answer__flex_1759_zero"), "off-hotel-flex",
                                       {"status": "supported", "penalty_minor": 32000}, cat)
    assert not wrong["correct"]
    unsup = checks.check_policy_answer(ex("policy-answer__flex_1800_full"), "off-hotel-std", {"status": "unknown"}, cat)
    assert unsup["unsupported"] and not unsup["correct"] and unsup["citation_ok"] is False
    bad_quote = ex("policy-answer__flex_1800_full") | {"quote": "Full refund any time."}
    assert checks.check_policy_answer(bad_quote, "off-hotel-flex", {"status": "supported"}, cat)["citation_ok"] is False
