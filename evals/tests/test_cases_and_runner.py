"""Case files, offline self-checks, and the HTTP runner against a fake API built from examples."""
import httpx

from tp_eval import report, selfcheck
from tp_eval.cases import load_cases, load_suite
from tp_eval.client import Client
from tp_eval.runner import run_case, summarize


def test_all_case_files_validate(cases_dir):
    cases, problems = load_cases(cases_dir, "all")
    assert problems == []
    ids = {c.case_id for c in cases}
    suite = load_suite(cases_dir)
    for split, req in suite["required"].items():
        assert set(req) <= ids, split
    assert {c.data.get("borough") for c in cases if c.split == "gold-candidate"} == \
        {"Manhattan", "Brooklyn", "Queens", "Bronx", "Staten Island"}
    assert suite["gold_target"] == 25


def test_offline_selfchecks_pass(cases_dir):
    failed = [(n, d) for n, ok, d in selfcheck.run(cases_dir) if not ok]
    assert failed == []


def _client(api):
    return Client("http://fake", transport=httpx.MockTransport(api))


def _case(cases_dir, cid):
    cases, _ = load_cases(cases_dir, "all")
    return next(c for c in cases if c.case_id == cid)


def test_runner_worked_case_against_fake_api(cat, cases_dir, fake_api):
    res = run_case(_client(fake_api()), _case(cases_dir, "dev-family-cutoff"), cat, 5)
    assert res.error is None, res.error
    assert res.violations == []
    assert res.outcome == "pass", [a.as_dict() for a in res.assertions if not a.passed]
    assert res.variants_checked == 4 and len(res.policy) == 3
    assert all(p["correct"] for p in res.policy)


def test_runner_detects_bad_total(cat, cases_dir, fake_api):
    from tests.conftest import ex
    v = ex("variants-result__completed_four")
    v["variants"][1]["cash_total_minor"] = 100000
    res = run_case(_client(fake_api(variants=v)), _case(cases_dir, "dev-family-cutoff"), cat, 5)
    assert res.outcome == "fail"
    assert any(x["code"] == "cash_total_mismatch" for x in res.violations)
    assert any(a.metric == "cash_total.balanced" and not a.passed for a in res.assertions)


def test_runner_reject_idempotency_select(cat, cases_dir, fake_api):
    api = fake_api()
    for cid in ("dev-horizon-reject", "dev-idempotency", "dev-select-reload"):
        res = run_case(_client(api), _case(cases_dir, cid), cat, 5)
        assert res.outcome == "pass", (cid, res.error, [a.as_dict() for a in res.assertions if not a.passed])


def test_runner_error_and_gates(cat, cases_dir, fake_api):
    def down(req):
        raise httpx.ConnectError("refused")
    res = run_case(_client(down), _case(cases_dir, "dev-family-cutoff"), cat, 1)
    assert res.outcome == "error"
    gates = {g["name"]: g for g in report.compute_gates([res], ["dev-select-reload"], None)}
    assert not gates["no_runner_errors"]["passed"] and not gates["required_cases_present"]["passed"]
    assert not gates["feasible_classification"]["passed"]


def test_report_rows_and_markdown(cat, cases_dir, fake_api):
    res = run_case(_client(fake_api()), _case(cases_dir, "dev-family-cutoff"), cat, 5)
    rep = report.build_report([res], mode="fixture", base_url="http://fake", split="dev", clock="2026-12-13T15:00:00-05:00",
                              missing_required=[], load_problems=[], latency=summarize([10.0, 20.0, 30.0]),
                              suite=load_suite(cases_dir), started="t0")
    row = rep["rows"][0]
    for k in ("case_id", "requirements", "mode", "release_digest", "code_revision", "clock", "expected", "actual",
              "metric", "result", "latency_ms"):
        assert k in row
    assert rep["release"]["fixtures_digest"]
    assert rep["exit_code"] == 0, rep["mandatory_failed"]
    assert "## Gates" in report.markdown(rep)


def test_latency_summary():
    s = summarize([float(x) for x in range(1, 21)])
    assert (s["n"], s["median_ms"], s["p95_ms"]) == (20, 10.5, 19.0)
