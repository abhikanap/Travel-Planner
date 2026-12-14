"""HTTP client for the Travel Planner contract (contracts/openapi.yaml), /api/v1 only."""
from __future__ import annotations

import time
import uuid
from dataclasses import dataclass, field
from typing import Any

import httpx

TERMINAL_STATES = {"completed", "failed", "canceled"}


@dataclass
class Resp:
    status: int
    body: Any
    headers: dict[str, str]
    ms: float

    @property
    def ok(self) -> bool:
        return 200 <= self.status < 300

    @property
    def error_code(self) -> str | None:
        b = self.body if isinstance(self.body, dict) else {}
        if "error" in b:
            return b["error"].get("code")
        if b.get("errors"):
            return b["errors"][0].get("code")
        return None

    def error_fields(self) -> list[tuple[str, str | None]]:
        b = self.body if isinstance(self.body, dict) else {}
        items = [b["error"]] if "error" in b else list(b.get("errors") or [])
        return [(i.get("code"), i.get("field")) for i in items]


class ApiError(Exception):
    def __init__(self, what: str, resp: Resp | None = None):
        super().__init__(f"{what}: HTTP {resp.status} {resp.body!r}"[:500] if resp else what)
        self.resp = resp


@dataclass
class Client:
    base_url: str
    timeout: float = 30.0
    trace: list[dict] = field(default_factory=list)   # method, path, status, ms (for the report)
    transport: httpx.BaseTransport | None = None       # tests inject httpx.MockTransport

    def __post_init__(self) -> None:
        self.http = httpx.Client(base_url=self.base_url.rstrip("/"), timeout=self.timeout, transport=self.transport)

    def close(self) -> None:
        self.http.close()

    # ------------------------------------------------------------------ plumbing
    def request(self, method: str, path: str, **kw: Any) -> Resp:
        t0 = time.perf_counter()
        r = self.http.request(method, "/api/v1" + path, **kw)
        ms = (time.perf_counter() - t0) * 1000
        try:
            body = r.json() if r.content else None
        except ValueError:
            body = r.text
        self.trace.append({"method": method, "path": path, "status": r.status_code, "ms": round(ms, 1)})
        return Resp(r.status_code, body, dict(r.headers), ms)

    def healthy(self) -> bool:
        try:
            return self.http.get("/healthz", timeout=3).status_code == 200
        except httpx.HTTPError:
            return False

    # ------------------------------------------------------------------ trips
    def create_trip(self, brief: dict) -> Resp:
        return self.request("POST", "/trips", json=brief)

    def get_trip(self, trip_id: str) -> Resp:
        return self.request("GET", f"/trips/{trip_id}")

    def delete_trip(self, trip_id: str) -> Resp:
        return self.request("DELETE", f"/trips/{trip_id}")

    # ------------------------------------------------------------------ runs
    def create_run(self, trip_id: str, trip_revision: int = 1, key: str | None = None) -> tuple[Resp, str]:
        key = key or f"eval-{uuid.uuid4().hex}"
        r = self.request("POST", f"/trips/{trip_id}/runs", json={"trip_revision": trip_revision},
                         headers={"Idempotency-Key": key})
        return r, key

    def get_run(self, run_id: str) -> Resp:
        return self.request("GET", f"/runs/{run_id}")

    def wait_run(self, run_id: str, deadline_s: float = 60.0, interval_s: float = 0.1) -> Resp:
        """Poll GET /runs/{id} until a terminal state or the deadline (raises TimeoutError)."""
        end = time.monotonic() + deadline_s
        while True:
            r = self.get_run(run_id)
            if not r.ok:
                raise ApiError("GET run", r)
            if r.body.get("state") in TERMINAL_STATES:
                return r
            if time.monotonic() >= end:
                raise TimeoutError(f"run {run_id} still {r.body.get('state')} after {deadline_s}s")
            time.sleep(min(interval_s, max(end - time.monotonic(), 0.01)))

    def events(self, run_id: str, limit: int = 100) -> tuple[list[dict], list[Resp]]:
        """Page through GET /runs/{id}/events until an empty page; returns (events, pages)."""
        out: list[dict] = []
        pages: list[Resp] = []
        after = 0
        for _ in range(1000):
            r = self.request("GET", f"/runs/{run_id}/events", params={"after": after, "limit": limit})
            if not r.ok:
                raise ApiError("GET events", r)
            pages.append(r)
            batch = r.body.get("events") or []
            out += batch
            nxt = r.body.get("next_after")
            if not batch or nxt is None or nxt <= after:
                break
            after = nxt
        return out, pages

    def variants(self, run_id: str) -> Resp:
        return self.request("GET", f"/runs/{run_id}/variants")

    def cancel(self, run_id: str) -> Resp:
        return self.request("POST", f"/runs/{run_id}/cancel")

    def policy_answer(self, run_id: str, question: dict) -> Resp:
        return self.request("POST", f"/runs/{run_id}/policy-answers", json=question)

    # ------------------------------------------------------------------ selection
    def put_selection(self, trip_id: str, run_id: str, variant_id: str, expected_revision: int) -> Resp:
        return self.request("PUT", f"/trips/{trip_id}/selection",
                            json={"run_id": run_id, "variant_id": variant_id, "expected_revision": expected_revision})

    def get_selection(self, trip_id: str) -> Resp:
        return self.request("GET", f"/trips/{trip_id}/selection")

    def reload_selection(self, trip_id: str) -> Resp:
        """Reload over a fresh connection (a new browser tab in the same local session)."""
        fresh = Client(self.base_url, self.timeout, self.trace, self.transport)
        try:
            return fresh.get_selection(trip_id)
        finally:
            fresh.close()
