# W04a evidence: ferry departures and boarding buffers

Gap: model `departures_local` / `boarding_buffer_min` so `evals/cases/gold-si-ferry-buffer.yaml` passes (its `xfail:` line is removed).

| Check | Command | Result |
| --- | --- | --- |
| Domain tests (new) | `cargo test -p tp-domain --test ferry` | 5 passed |
| Workspace tests | `cargo test --workspace` → `cargo-test.log` | 166 passed, 0 failed, 1 ignored |
| Worked weekend | part of the workspace run (`planner.rs`, `fixtures.rs`) | 99500 / 102500 / 105500 / 111500 unchanged |
| Fixture manifest | `python3 tools/manifest.py --check` → `manifest-check.log` | 0 errors |
| Eval runner self-tests | `cd evals && uv run pytest -q` | 48 passed |
| Stack | `TP_PROJECT=tp-w04a TP_APP_PORT=8101 TP_DB_PORT=55461 make stack-up` → `stack-up.log` | healthy (image built from this worktree, sha256:a5e3fbdd…) |
| Gold split | `uv run python -m tp_eval --base-url http://127.0.0.1:8101 --cases cases --split gold-candidate --out ../evidence/W04a/eval-gold` | 8 pass, 2 xfail (gold-bk-veg-lunch, gold-bx-step-free); `gold-si-ferry-buffer` pass incl. advisory `blocking_reason` = `departure_buffer_missed`; all gates pass |
| Dev split | `... --split dev --out ../evidence/W04a/eval-dev` | 9/9 pass, all gates pass |
| Teardown | `TP_PROJECT=tp-w04a make stack-down` → `stack-down.log` | done |

Gold case result (domain): infeasible, warning `departure_buffer_missed`, `item_id` `rt-si-ferry-return`, refs `rt-si-ferry-return, rt-si-greenbelt-terminal-bus, pl-si-greenbelt`, message "Greenbelt Ranger Trail (fictional) ends 16:20; bus to St. George Harbor Ferry Terminal (fictional) takes 35 min (16:55); the last return crossing departs 17:00 and needs a 10-min boarding buffer (by 16:50). Missed by 5 minutes; no later crossing."

Positive case `gold-si-museum` (value 13600, same offers): 09:50 boarding buffer, 10:00 `rt-si-ferry-out`, walk, museum 10:35-11:50, rest, walk, 12:50 boarding buffer, 13:00 `rt-si-ferry-return`.
