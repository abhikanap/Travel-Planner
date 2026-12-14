import copy
import json
import re

import httpx
import pytest

from tp_eval import oracle as orc
from tp_eval.paths import CASES, EXAMPLES


def ex(name: str) -> dict:
    return json.loads((EXAMPLES / "valid" / f"{name}.json").read_text())


@pytest.fixture(scope="session")
def cat() -> orc.Catalog:
    return orc.Catalog.load()


@pytest.fixture
def family() -> dict:
    return ex("trip-brief__january_family")


@pytest.fixture
def four() -> dict:
    return ex("variants-result__completed_four")


@pytest.fixture
def cases_dir():
    return CASES


def completed_events() -> list[dict]:
    events = ex("events-page__first_page")["events"]
    done = copy.deepcopy(events[1])
    done.update(seq=4, kind="run_completed", stage="publication", outcome="completed",
                span_id="sp-run-1", counts={"feasible_variants": 4})
    return events + [done]


class FakeApi:
    """Answers the contract with contracts/examples/valid/*.json (worked case, cap 120000)."""

    def __init__(self, variants: dict | None = None, events: list[dict] | None = None):
        self.variants = variants or ex("variants-result__completed_four")
        self.events = events if events is not None else completed_events()
        self.keys: dict[str, str] = {}
        self.selection_rev = 0

    def __call__(self, req: httpx.Request) -> httpx.Response:
        p, m = req.url.path, req.method
        j = lambda body, status=200: httpx.Response(status, json=body)  # noqa: E731
        if p == "/healthz":
            return httpx.Response(200, text="ok")
        if m == "POST" and p == "/api/v1/trips":
            brief = json.loads(req.content)
            if brief["dates"].get("end", "") > "2027-06-30":
                return j(ex("error__outside_horizon"), 422)
            return j(dict(ex("trip__created"), brief=brief), 201)
        if m == "POST" and p.endswith("/runs"):
            key = req.headers.get("Idempotency-Key")
            body = req.content.decode()
            if key in self.keys and self.keys[key] != body:
                return j(ex("error__idempotency_conflict"), 409)
            self.keys[key] = body
            return j(ex("run-status__queued"), 202)
        if m == "GET" and re.fullmatch(r"/api/v1/runs/[^/]+", p):
            return j(ex("run-status__completed"))
        if m == "GET" and p.endswith("/events"):
            after = int(req.url.params.get("after", 0))
            batch = [e for e in self.events if e["seq"] > after]
            return j({"events": batch, "next_after": batch[-1]["seq"] if batch else after})
        if m == "GET" and p.endswith("/variants"):
            return j(self.variants)
        if m == "POST" and p.endswith("/policy-answers"):
            q = json.loads(req.content)
            if q["offer_id"] == "off-hotel-std":
                return j(ex("policy-answer__std_unknown"))
            name = "flex_1759_zero" if q.get("scenario_time_local") == "2027-01-15T17:59" else "flex_1800_full"
            return j(ex(f"policy-answer__{name}"))
        if m == "PUT" and p.endswith("/selection"):
            q = json.loads(req.content)
            if q["expected_revision"] != self.selection_rev:
                return j({"error": {"code": "stale_revision", "field": "expected_revision", "retryable": False}}, 409)
            self.selection_rev += 1
            return j(dict(ex("selection-response__saved"), revision=self.selection_rev))
        if m == "GET" and p.endswith("/selection"):
            return j(dict(ex("selection-response__reload"), revision=self.selection_rev))
        return j({"error": {"code": "not_found", "field": None, "retryable": False}}, 404)


@pytest.fixture
def fake_api():
    return FakeApi
