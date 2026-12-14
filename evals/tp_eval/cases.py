"""Load and schema-validate case YAML files; resolve each case's TripBrief."""
from __future__ import annotations

import copy
import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import yaml
from jsonschema import Draft202012Validator, FormatChecker

from .paths import CASE_SCHEMA, FIXTURES

INPUTS_FILE = "inputs.yaml"
SUITE_FILE = "suite.yaml"


class CaseError(Exception):
    pass


@dataclass
class Case:
    data: dict
    path: Path
    brief: dict

    def __getattr__(self, name: str) -> Any:  # case.case_id, case.split, ...
        try:
            return self.data[name]
        except KeyError as exc:
            raise AttributeError(name) from exc

    @property
    def expect(self) -> dict:
        return self.data.get("expect", {})

    @property
    def is_xfail(self) -> bool:
        return bool(self.data.get("xfail"))

    @property
    def is_required(self) -> bool:
        return self.data.get("required", True)


def deep_merge(base: dict, patch: dict) -> dict:
    out = copy.deepcopy(base)
    for k, v in patch.items():
        if isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = deep_merge(out[k], v)
        else:
            out[k] = copy.deepcopy(v)
    return out


def scenario_case(ref: str, fixtures: Path = FIXTURES) -> dict:
    """'scenario:<file stem>/<case_id>' -> the scenario case record from fixtures/nyc/v1/scenarios."""
    stem, _, cid = ref.removeprefix("scenario:").partition("/")
    doc = json.loads((fixtures / "scenarios" / f"{stem}.json").read_text())
    for cs in doc.get("cases", []):
        if cs.get("case_id") == cid:
            return dict(cs, borough=doc.get("borough"))
    raise CaseError(f"unknown scenario case {ref!r}")


def resolve_brief(data: dict, inputs: dict[str, dict], fixtures: Path = FIXTURES) -> dict:
    if "brief" in data:
        base = data["brief"]
    else:
        ref = data["input_ref"]
        if ref.startswith("scenario:"):
            sc = scenario_case(ref, fixtures)
            if "brief" not in sc:
                raise CaseError(f"{ref} has no brief")
            base = sc["brief"]
        elif ref in inputs:
            base = inputs[ref]
        else:
            raise CaseError(f"unknown input_ref {ref!r}")
    return deep_merge(base, data.get("brief_patch") or {})


def _validator() -> Draft202012Validator:
    schema = json.loads(CASE_SCHEMA.read_text())
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema, format_checker=FormatChecker())


def load_suite(cases_dir: Path) -> dict:
    p = cases_dir / SUITE_FILE
    return yaml.safe_load(p.read_text()) if p.exists() else {}


def load_cases(cases_dir: Path, split: str = "all", fixtures: Path = FIXTURES) -> tuple[list[Case], list[str]]:
    """Return (cases in the split, problems). Every YAML file is validated even outside the split."""
    problems: list[str] = []
    inputs_path = cases_dir / INPUTS_FILE
    inputs = yaml.safe_load(inputs_path.read_text()) if inputs_path.exists() else {}
    validator = _validator()
    cases: list[Case] = []
    seen: set[str] = set()
    for p in sorted(cases_dir.glob("*.yaml")):
        if p.name in (INPUTS_FILE, SUITE_FILE):
            continue
        try:
            docs = [d for d in yaml.safe_load_all(p.read_text()) if d is not None]
        except yaml.YAMLError as exc:
            problems.append(f"{p.name}: YAML error {exc}")
            continue
        for d in docs:
            errs = sorted(validator.iter_errors(d), key=lambda e: list(e.path))
            cid = d.get("case_id", "?") if isinstance(d, dict) else "?"
            if errs:
                problems += [f"{p.name}:{cid}: schema {list(e.path)} {e.message[:160]}" for e in errs]
                continue
            if cid in seen:
                problems.append(f"{p.name}:{cid}: duplicate case_id")
                continue
            seen.add(cid)
            try:
                brief = resolve_brief(d, inputs, fixtures)
            except (CaseError, OSError, KeyError) as exc:
                problems.append(f"{p.name}:{cid}: {exc}")
                continue
            if split == "all" or d["split"] == split:
                cases.append(Case(data=d, path=p, brief=brief))
    return cases, problems
