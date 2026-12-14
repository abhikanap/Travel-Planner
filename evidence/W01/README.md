# W01 · Contracts evidence

Captured 2026-12-13 in the `wp/W01` worktree with uv 0.8.22. All commands run from `contracts/`.

| File | Command | What it proves |
| --- | --- | --- |
| `validate.log` | `uv run python validate.py` (exit 0) | 14 schemas pass the draft 2020-12 metaschema; every `$ref` in `schemas/` and `openapi.yaml` resolves; all 14 `/api/v1` operations from docs/contracts.md are present; 41/41 examples behave as declared (28 valid pass schema + semantic checks, 13 invalid are rejected for the declared reason, e.g. `trip-brief__ends_2027_07_01` → `outside_horizon@dates.end`, `trip-brief__both_fixed_and_flexible` → schema `oneOf` + `conflicting_dates@dates`); horizon for 2026-12-13 is 2027-06-30. |
| `pytest.log` | `uv run pytest -q` (exit 0) | 17 tests pass: January trip accepted, 2027-07-01 rejected with `outside_horizon` on `dates.end`, 2027-06-30 accepted, conflicting dates rejected, missing origin without `local_only` rejected, D01 for five dates across all quarters, flexible windows, past start, nested brief enforcement, worked totals 99500/102500/105500/111500 with a 10000 hold outside cash, cap-1000 value-only coverage, policy 17:59 → 0 / 18:00 → 32000 / std → unknown, and the full validator run. |
| `negative-control.log` | `uv run python validate.py` on a scratch copy with three deliberate breaks (exit 1) | The validator really fails: a broken OpenAPI `$ref`, a wrong `cash_total_minor` in a valid example, and an "invalid" brief moved back inside the horizon are each reported. The repository copy was not modified. |
