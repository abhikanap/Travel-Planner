# W04e3 evidence: known unmet conditions vs missing evidence

Gap: `gold-si-step-free` reported `insufficient_evidence` although the only admission's place
(`pl-si-greenbelt`) has `step_free: false`. Now `infeasible`, blocking
`required_condition_unmet` with ref `pl-si-greenbelt`; xfail removed.

| File | What it proves |
|---|---|
| `cargo-test.log` | `cargo test --workspace`: 187 passed, 0 failed (includes 7 new tests in `crates/domain/tests/conditions.rs`) |
| `clippy.log` | `cargo clippy --workspace --all-targets -- -D warnings` clean |
| `manifest-check.log` | `python3 tools/manifest.py --check`: 0 errors |
| `stack-up.log` / `stack-down.log` | real stack (`TP_PROJECT=tp-w04e3`, app 8123, db 55483) built, started and removed |
| `eval-gold.log`, `eval-gold/` | gold-candidate split against the live stack: 23 pass, 2 xfail (`gold-bx-weekend`, `gold-mn-theater`, owned by other packets); `gold-si-step-free` PASS; all gates pass |
| `eval-dev.log`, `eval-dev/` | dev split: 9/9 pass, incl. `dev-family-step-free` and `dev-family-weekend` (99500/102500/105500/111500) |

Rule: every candidate of the empty required kind ruled out by a known-false condition →
`infeasible`; any ruled out by unknown evidence → `insufficient_evidence`. See the W04e3 note in
`specs/000-interfaces.md`.
