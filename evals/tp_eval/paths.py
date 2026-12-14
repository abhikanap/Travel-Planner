"""Repository paths. The runner may be started from the repo root or from evals/."""
from __future__ import annotations

from pathlib import Path

EVALS = Path(__file__).resolve().parent.parent
REPO = EVALS.parent
CONTRACTS = REPO / "contracts"
SCHEMAS = CONTRACTS / "schemas"
EXAMPLES = CONTRACTS / "examples"
FIXTURES = REPO / "fixtures" / "nyc" / "v1"
RELEASE = REPO / "registry" / "releases" / "nyc-local-v1.json"
CASES = EVALS / "cases"
CASE_SCHEMA = EVALS / "tp_eval" / "case.schema.json"
EVIDENCE = REPO / "evidence" / "W06a"


def resolve(p: str | Path) -> Path:
    """Resolve a user path: absolute as given; else the cwd if it exists there; else the repo root
    when the path (or its parent) exists there; else the cwd."""
    path = Path(p)
    if path.is_absolute():
        return path
    if path.exists():
        return path.resolve()
    alt = REPO / path
    if alt.exists() or alt.parent.exists():
        return alt
    return path.resolve()
