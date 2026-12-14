# W04e1 evidence: evening timed entries

Change: `crates/domain/src/schedule/evening.rs` (new) lets a timed-entry stop run past the
default 20:00 day end when the stop plus the return to lodging end by 23:00, and draws the
return (buffer + travel rows). `gold-mn-theater` no longer carries `xfail`.

| File | What it proves |
|---|---|
| `evening-tests.log` | `crates/domain/tests/evening.rs`: 5/5 pass (theater totals 119700/123700, missing-label reasons, 19:00-21:30 show + 21:30-21:57 walk back; 23:00 boundary inclusive, 23:01 and 23:27 infeasible with the evening-limit reason; departure-day show infeasible; untimed stops end by 20:00 across every scenario; worked weekend 99500/102500/105500/111500) |
| `cargo-test.log` | `cargo test --workspace`: 31 test binaries, 185 passed, 0 failed |
| `clippy.log` | `cargo clippy --workspace --all-targets -- -D warnings` clean |
| `manifest-check.log` | `python3 tools/manifest.py --check`: 0 errors |
| `stack-up.log` / `stack-down.log` | real stack `tp-w04e1` (image `travel-planner:tp-w04e1` rebuilt from this branch, tp-domain compiled) on port 8121, then removed |
| `eval-gold.log`, `eval-gold/` | gold-candidate split against the real stack: 23 pass, 2 xfail (gold-bx-weekend, gold-si-step-free; other packets), 0 XPASS; `gold-mn-theater` PASS |
| `eval-dev.log`, `eval-dev/` | dev split: 9/9 pass |

Byte-identity: before committing, every scenario case in `fixtures/nyc/v1/scenarios/` plus the
worked weekend was planned with and without the change (temporary dump test, not kept); only
`gold-mn-theater` differed.
