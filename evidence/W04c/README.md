# W04c evidence: multi-stop day chains

The goal was to make `evals/cases/gold-bk-veg-lunch.yaml` pass (its `xfail` line is now removed) without breaking `gold-bk-veg-dinner` or the worked NYC weekend.

Stack: `TP_PROJECT=tp-w04c TP_APP_PORT=8103 TP_DB_PORT=55463 make stack-up`. The image was built from this worktree; the log is in `stack-up.log`. Afterwards `make stack-down` ran (`stack-down.log`).

| Run | Command (from `evals/`) | Result |
|---|---|---|
| gold-candidate | `uv run python -m tp_eval --base-url http://127.0.0.1:8103 --cases cases --split gold-candidate --out ../evidence/W04c/eval-gold` | 8 pass, 2 xfail (gold-bx-step-free, gold-si-ferry-buffer, owned by W04b/W04a). **gold-bk-veg-lunch PASS**, gold-bk-veg-dinner PASS. All gates PASS. `eval-gold.log`, `eval-gold/` |
| dev | same with `--split dev --out ../evidence/W04c/eval-dev` | 9/9 pass, all gates PASS. `eval-dev.log`, `eval-dev/` |

Local checks:
- `cargo test --workspace`: 168 passed, 1 ignored.
- `tp-domain`: 65 tests, including 5 new ones in `tests/multistop.rs` and 2 path unit tests in `src/paths.rs`.
- Worked totals are unchanged at 99500/102500/105500/111500.
- `python3 tools/manifest.py --check`: 0 errors.
- `evals` pytest: 48 passed.

Gold lunch day (value variant, 2027-03-13):

```
11:00-11:50 Meal   Vegetarian lunch · Sprout & Stone Cafe
11:50-12:05 Buffer ; 12:05-12:15 Travel walk to Greenmeadow Park (rt-bk-veg-park-walk)
12:15-13:45 Visit  Greenmeadow Park (outdoor is preferred, so it is a visit, not a pass-through)
13:45-14:15 Rest   Unscheduled rest · Greenmeadow Park
16:25-16:40 Buffer ; 16:40-17:00 Travel train to Riverside Lantern Walk (rt-bk-park-lantern-subway)
17:00-18:00 Visit  Riverside Lantern Walk
```
