# W03c evidence · Model port: fixture replay + local Codex adapter

Recorded 2026-12-13 on the operator laptop (macOS, cargo 1.100, `codex-cli 0.160.0`, ChatGPT sign-in). All inference inputs are synthetic worked-case data (specs/000-interfaces.md §3).

| File | Command | What it proves |
| --- | --- | --- |
| `cargo-test.log` | `cargo test -p tp-adapters 2>&1 \| tee …` | 38 tests pass, 1 ignored (the live test): 23 unit (canonical hash, schema validator and strict-schema check, task specs, evidence-ID checks, replay record/hit/miss/tamper, error classification, worked-case totals 99500/102500/105500/111500), 13 fake-CLI tests (`fake_codex.rs`: success + argv/stdin/temp-dir cleanup, timeout kills the process group, exit 1 → Unavailable, 429 → Throttled, refused default model → one fallback then cached, all models refused → Unavailable, bad JSON / schema mismatch / no final message → InvalidOutput, refusal prose → Refused, output and prompt caps, invented candidate ID rejected, missing binary), 1 env test (`MODEL_PROVIDER` + `TP_CODEX_BIN`, API-key variables stripped from the child), 1 test that the checked-in replays hit the worked-case requests and pass the evidence checks. |
| `live-codex.log` | `TP_RECORD_REPLAY=1 cargo test -p tp-adapters -- --ignored live_ --nocapture` | One real local Codex run: CLI version (matches the tested pin), sign-in method line only, resolved model `gpt-6-sol`, latency per call (propose 7887 ms, explain 4786 ms, probe 6406 ms), both outputs validated in Rust, and record mode writing the two replay files. The workspace-level "unused workspace dependency" manifest warnings (root `Cargo.toml`, not this crate) were filtered out of this log with `grep -v`; nothing else was removed. |
| `clippy.log` | `cargo clippy -p tp-adapters --all-targets -- -D warnings` | Clean (exit 0). The only warnings are the root manifest's unused workspace dependencies, owned by the integrator. |

## Live result

- The configured default model is refused for the ChatGPT sign-in ("not supported when using Codex with a ChatGPT account", seen in a manual probe before the run). The adapter retried once with `-m gpt-6-sol` from `CODEX_MODEL_FALLBACKS` and cached that choice for the process. The 6.4 s probe includes that refused attempt.
- `propose_candidates`: all four labels agree with the deterministic selection rule (value `cand-std-subway-museum`, balanced `cand-std-car-museum`, flexible_comfort `cand-flex-subway-museum`, interest_led `cand-std-subway-program`). The model did not pick the over-cap candidate `cand-flex-car-program`.
- `explain_clause` at 2027-01-15T17:59: `supported`, cites only `cl-hotel-flex-cancel`, quotes the cutoff.

## Replays produced

`fixtures/model-replay/nyc-v1/propose_candidates-a401f89497247aeb.json` and `explain_clause-83785f8e3c6db8d3.json` hold the live outputs with their full input, `input_hash`, model, CLI version, prompt digest, latency and timestamp. The loader re-hashes `input` and re-validates `output` against the schema, so an edited fixture fails to load.

No credentials were read or printed: the adapter never opens `~/.codex/auth.json` or any config file (it only checks that `notebook.config.toml` exists, to pass `-p notebook`), and `codex login status` output is reduced to its "Logged in using …" line.
