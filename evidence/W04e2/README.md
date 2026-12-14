# W04e2 evidence: dated ticket sessions

Change: `crates/domain/src/sessions.rs` (new), a small anchor edit in `crates/domain/src/schedule.rs`, tests in `crates/domain/tests/sessions.rs`, `xfail:` removed from `evals/cases/gold-bx-weekend.yaml`, note in `specs/000-interfaces.md`.

| File | What it proves |
|---|---|
| `cargo-test-sessions.log` | The 6 new tests pass: gold weekend (value 105500 with orchid Sunday 11:00-12:15, balanced 110000 with wildlife Sunday 10:00-13:00), second-day session, session outside the trip, unreachable session, undated admission unchanged, worked weekend unchanged (99500/102500/105500/111500, also on the fixture catalog). |
| `cargo-test-workspace.log` | `cargo test --workspace`: 186 passed, 0 failed. |
| `clippy.log` | `cargo clippy --workspace --all-targets -- -D warnings` is clean. |
| `manifest-check.log` | `python3 tools/manifest.py --check`: 0 errors. |
| `stack-up.log`, `stack-down.log` | Real stack (`TP_PROJECT=tp-w04e2`, app port 8122, db port 55482) built, healthy, then removed. |
| `eval-gold.log`, `eval-gold/` | gold-candidate split against the real stack: 23 pass, 2 xfail (gold-mn-theater, gold-si-step-free: other packets); `gold-bx-weekend` PASS; all gates pass. |
| `eval-dev.log`, `eval-dev/` | dev split: 9/9 pass, all gates pass. |

Byte-identical check (not saved as a file): every one of the 26 fixture scenario briefs plus the in-code worked case was planned before and after the change and the serialized `PlanOutcome`s diffed; only `gold-bx-weekend` changed.
