# Operations

Everything here runs locally. Every command below is a target in the root `Makefile`, and each one was checked with `make -n <target>`. The Makefile puts `/opt/homebrew/bin` and `~/.local/bin` on `PATH` and uses `bash`.

## Prerequisites

| Tool | Needed by |
| --- | --- |
| Docker with Compose v2 | `db`, `stack-*`, `test-db`, `dev-*`, `e2e-recovery` |
| Rust stable toolchain | `test`, `test-rust`, `test-db`, `migrate`, `seed-nyc`, `dev-*` |
| Node.js 24+ and npm | `web`, `web-test`, `web-mock`, `e2e`, the docs site |
| uv (Python 3.11+) | `test-contracts`, `eval-*` |
| `python3` | `fixtures`, `fixtures-check` (standard library only) |
| Google Chrome | `e2e` (Playwright uses the installed Chrome, `channel: 'chrome'`) |
| Codex CLI, signed in | Only `dev-codex` and `eval-codex` |

## Make targets

### Full stack in containers

| Target | What it runs |
| --- | --- |
| `make stack-up` | `docker compose -p $(TP_PROJECT) up -d --build --wait`, then `ps`. Builds the image `travel-planner:$(TP_IMAGE_TAG)` and starts `db`, the one-shot `migrate` (migrations and the idempotent NYC seed), `api` (UI and API on `127.0.0.1:$(TP_APP_PORT)`, health check `/readyz`) and a fixture `worker` |
| `make stack-down` | `docker compose -p $(TP_PROJECT) down -v`. Stops the stack and **deletes its database volume** |
| `make e2e` | `cd e2e && npm ci && npx playwright test` against the running stack, at 1280 and 390 px |
| `make e2e-recovery` | `e2e/recovery.sh $(TP_PROJECT)`: SIGKILLs the worker mid-run and asserts the run completes on attempt 2 |

### Host development

| Target | What it runs |
| --- | --- |
| `make db` | Starts the Compose PostgreSQL and waits for its health check |
| `make db-down` | `docker compose down` (keeps the volume) |
| `make migrate` | `tp-admin migrate` |
| `make seed-nyc` | `tp-admin seed fixtures/nyc/v1` (migrates first, idempotent) |
| `make dev-api` | Starts `db`, then `TP_MIGRATE_ON_START=1 cargo run -p tp-api` on `127.0.0.1:8080`. Serves `apps/web/dist` if it has been built |
| `make dev-fixture` | Starts `db`, seeds, then runs `tp-worker` with `MODEL_PROVIDER=fixture TP_STAGE_DELAY_MS=500` |
| `make dev-codex` | Starts `db`, seeds, then runs `tp-worker` with `MODEL_PROVIDER=local-codex`. Stop any other worker first |
| `make web` | `cd apps/web && npm ci && npm run build` produces `apps/web/dist` |
| `make web-mock` | UI against a mock API built from the contract examples, at `http://127.0.0.1:5180` |

A typical host session: run `make web` once, then `make dev-api` in one terminal and `make dev-fixture` in another, and open `http://127.0.0.1:8080`. For hot reload, `cd apps/web && npm run dev` serves on port 5173 and proxies `/api` to `127.0.0.1:8080`.

### Checks

| Target | What it runs |
| --- | --- |
| `make test` | `test-rust` + `test-contracts` (start the database first with `make db`) |
| `make test-rust` | `cargo test --workspace`. The Makefile always exports `DATABASE_URL`, so the store, worker and API integration tests connect to `127.0.0.1:$(TP_DB_PORT)` and **fail if no database is listening**. Run `make db` first, or use `make test-db`. Run `cargo test --workspace` with `DATABASE_URL` unset to skip them |
| `make test-db` | Starts `db`, then `TP_REQUIRE_DB=1 cargo test --workspace` (a skipped database test becomes a failure) |
| `make test-contracts` | `cd contracts && uv run python validate.py && uv run pytest -q` |
| `make fixtures` | Regenerates `fixtures/nyc/v1` from `fixtures/nyc/generate_v1.py` and rewrites the manifest hashes. Never hand-edit the JSON |
| `make fixtures-check` | `tools/manifest.py --check`: digests, references and worked-case totals |
| `make web-test` | Vitest (`npm test -- --run`) and `tsc --noEmit` |
| `make eval-nyc` | Eval self-tests (pytest), offline oracle checks, then the dev split against `127.0.0.1:8080` with 50 latency repeats. Report goes to `evidence/W06a/run-fixture` |
| `make eval-gold` | Gold-candidate split against `127.0.0.1:8080`. Report goes to `evidence/W06a/run-fixture-gold-candidate` |
| `make eval-codex` | Dev split against a host worker started with `make dev-codex`: 3 repeats, 600 s deadline per run |

The eval targets point at port 8080. For a stack on another port, run the runner directly, for example `cd evals && uv run python -m tp_eval --base-url http://127.0.0.1:8090 --split gold-candidate --out /tmp/eval-gold`. See [evaluation](evaluation.md).

## Environment variables

Each name below was checked against the code. Defaults are the values used when the variable is unset.

### Make and Compose

| Variable | Default | Read by | Purpose |
| --- | --- | --- | --- |
| `TP_PROJECT` | `travel-planner` | Makefile | Compose project name (`-p`) |
| `TP_APP_PORT` | `8080` | Makefile, `compose.yaml`, `e2e`, `recovery.sh` | Host port for `api` (bound to `127.0.0.1`) |
| `TP_DB_PORT` | `55432` | Makefile, `compose.yaml` | Host port for PostgreSQL (bound to `127.0.0.1`) |
| `TP_IMAGE_TAG` | `$(TP_PROJECT)` via make, `local` with plain `docker compose` | `compose.yaml` | Image tag, so parallel stacks never run each other's build |
| `DATABASE_URL` | `postgres://tp:tp-local-only@127.0.0.1:$(TP_DB_PORT)/travel_planner` (Makefile) | `tp-api`, `tp-worker`, `tp-admin`, tests | Required by all three binaries. Inside Compose it is `…@db:5432/…` |
| `TP_REQUIRE_DB` | unset | Rust integration tests | `1` turns "skipped, no database" into a failure |

### `tp-api`

| Variable | Default | Purpose |
| --- | --- | --- |
| `TP_API_ADDR` | `127.0.0.1:8080` | Listen address. Compose sets `0.0.0.0:8080` inside the container, which logs a single-owner non-loopback warning. The host port stays loopback only |
| `TP_WEB_DIST` | `apps/web/dist` (image: `/app/apps/web/dist`) | Static UI directory. If it has no `index.html`, only the API is served |
| `TP_FIXTURES_DIR` | `fixtures/nyc/v1` (image: `/app/fixtures/nyc/v1`) | Catalog used for brief checks and policy answers |
| `TP_FIXTURE_CLOCK` | `2026-12-13T15:00:00-05:00` | Frozen clock. Its local date is "today" for the horizon |
| `TP_MIGRATE_ON_START` | `0` | `1` applies migrations at start-up |
| `TP_MAX_STREAMS` | `64` | Concurrent SSE streams allowed |
| `RUST_LOG` | `info,tower_http=info,sqlx=warn` | Log filter |

### `tp-worker`

| Variable | Default | Purpose |
| --- | --- | --- |
| `MODEL_PROVIDER` | `fixture` | `fixture` (replay) or `local-codex` |
| `TP_MODEL_REPLAY_DIR` | `fixtures/model-replay/nyc-v1` (image: `/app/fixtures/model-replay/nyc-v1`) | Replay entries for `fixture`, and the target directory for `TP_RECORD_REPLAY` |
| `TP_FIXTURES_DIR` | `fixtures/nyc/v1` | Catalog |
| `TP_FIXTURE_CLOCK` | `2026-12-13T15:00:00-05:00` | Frozen clock |
| `TP_STAGE_DELAY_MS` | `0` in the binary, `400` in Compose, `500` in `make dev-fixture` | Pause after each `stage_started`, so you can watch the stages |
| `TP_LEASE_MS` | `60000` | Lease length |
| `TP_HEARTBEAT_MS` | `15000` | Heartbeat interval |
| `TP_DEADLINE_MS` | `300000` | Overall deadline from the first claim |
| `TP_MODEL_TIMEOUT_MS` | `10000` (fixture), `180000` (local-codex) | Per-call model timeout |
| `TP_POLL_MS` | `500` | Idle wait between empty claims |
| `TP_WORKER_ID` | `worker-<pid>` (Compose: `compose-worker`) | Stored as `run.lease_owner` |
| `TP_RECORD_REPLAY` | unset | `1` writes successful live `propose_candidates` replies as replay entries |
| `TP_LOG_FORMAT` | text | `json` for JSON logs |

### Local Codex adapter (`MODEL_PROVIDER=local-codex`)

| Variable | Default | Purpose |
| --- | --- | --- |
| `TP_CODEX_BIN` | `codex` on `PATH`, else the desktop app's bundled binary | CLI executable |
| `TP_CODEX_PROFILE` | `notebook` if `$CODEX_HOME/notebook.config.toml` exists, else none | `-p <profile>` passed to the CLI. `none` disables it. The adapter only checks that the file exists and never reads it |
| `CODEX_HOME` | `~/.codex` | Where the profile check looks |
| `CODEX_MODEL` | the CLI's configured default | First model to try |
| `CODEX_MODEL_FALLBACKS` | `gpt-6-sol` | Comma-separated models tried in order when the provider refuses the previous one for this sign-in |
| `TP_CODEX_MAX_PROMPT_BYTES`, `TP_CODEX_MAX_OUTPUT_BYTES` | `65536` each | Size caps |

The API-key variables listed in `KEY_VARS` (`crates/adapters/src/codex.rs`, starting with `OPENAI_API_KEY` and `CODEX_API_KEY`) are removed from the child's environment, so calls always use the CLI's own sign-in.

### Test and recovery tooling

| Variable | Default | Purpose |
| --- | --- | --- |
| `TP_COMPOSE_PROJECT` | set by `make e2e` from `TP_PROJECT` | Project the Playwright API-restart test acts on |
| `TP_RECOVERY_STAGE_DELAY_MS`, `TP_RECOVERY_LEASE_MS`, `TP_RECOVERY_HEARTBEAT_MS` | `4000`, `6000`, `2000` | Worker settings used during `e2e/recovery.sh` |
| `VITE_MOCK` | unset | `1` makes the UI use the mock API (`make web-mock`) |

`.env.example` also lists `DATA_MODE` and `RELEASE_MANIFEST`. No code reads them yet; they are reserved for connected data modes (**Proposed**).

## Running parallel stacks

Each stack needs its own Compose project, app port and database port. `make` derives the image tag from the project name, so two stacks never share a build:

```sh
make stack-up   TP_PROJECT=tp-a TP_APP_PORT=8090 TP_DB_PORT=55431
make stack-up   TP_PROJECT=tp-b TP_APP_PORT=8091 TP_DB_PORT=55433
make e2e        TP_PROJECT=tp-a TP_APP_PORT=8090
make stack-down TP_PROJECT=tp-a
```

Without make: `TP_APP_PORT=8090 TP_DB_PORT=55431 TP_IMAGE_TAG=tp-a docker compose -p tp-a up -d --build --wait`. For a database only (for example for `make test-db` in a second checkout), run `TP_DB_PORT=55441 docker compose -p tp-x up -d --wait db` and pass the same `TP_DB_PORT` to make.

## Local Codex profile

The Compose worker and a host worker would compete for the same queue, so run only one of them:

```sh
codex --version && codex login status        # prerequisites
docker compose -p travel-planner stop worker  # keep db + api running
make dev-codex                                # host worker, MODEL_PROVIDER=local-codex
# plan trips at http://127.0.0.1:8080, then Ctrl-C (twice releases an in-flight lease)
docker compose -p travel-planner start worker
```

For a stack on non-default ports, pass the same `TP_PROJECT` and `TP_DB_PORT`. `make eval-codex` runs the dev split against this worker. If the CLI is not signed in, or every model is refused, runs still complete with deterministic plans, `fallback: true` and a model outcome other than `ok`.

## Recovery test

`make e2e-recovery` (`e2e/recovery.sh`):

1. Recreates the worker with a 4 s stage delay, a 6 s lease and a 2 s heartbeat.
2. Submits the worked brief and waits until the run is mid-pipeline.
3. `docker compose kill worker` (SIGKILL), then checks the run is still `running` on attempt 1, because the dead worker's lease has not expired yet.
4. Starts the worker again. The sweeper requeues the expired lease and attempt 2 claims the run.
5. Asserts the run is `completed` on attempt 2, events are gapless with exactly one `run_completed`, the attempt-1 stage is closed as `retrying`, and the totals are unchanged.
6. Restores the worker's default settings on exit.

## Image

One image built from the root `Dockerfile`, about 150 MB, carries `tp-api`, `tp-worker`, `tp-admin`, the UI bundle, the fixtures, the registry and the migrations. The Compose `command` picks the binary. It runs as the non-root user `tp` (uid 10001) with `tini` as PID 1. Build stages: `rust:1-bookworm` with BuildKit cache mounts, `node:24-bookworm-slim` for the UI, and a `debian:bookworm-slim` runtime. `.dockerignore` keeps `target/`, `node_modules/`, `evidence/`, `docs/`, `docs-site/`, `e2e/` and `.env*` out of the build context. More detail is in [ops/README.md](../ops/README.md).

## Documentation site

`website/` is an Astro site that renders every page in `docs/` under `/docs/<page>/`, with a landing page built from
`website/src/lib/site.ts` (copy, navigation, feature cards and stats). Links between docs pages become site routes;
links to other repository files (code, evidence, `progress.md`) point at the repository on GitHub.

| Command | What it does |
| --- | --- |
| `make docs-dev` | Local preview at http://localhost:4321/ |
| `make docs` | `astro check` + static build into `website/dist/`, then the link and anchor check |
| `cd website && npm run check-links` | After a build: every internal link and `#anchor` resolves |

Build variables: `SITE_BASE` (path prefix, default `/`; GitHub Pages uses `/Travel-Planner/`) and `DOCS_REPO_URL`
(where links to repository files point; defaults to this repository on GitHub).

[`.github/workflows/docs-site.yml`](../.github/workflows/docs-site.yml) builds, link-checks and deploys the site to
GitHub Pages on every push to `main` and on manual dispatch. The published site is
https://abhikanap.github.io/Travel-Planner/.

## Troubleshooting

| Symptom | Cause and fix |
| --- | --- |
| A container run behaves like older code, for example a fixed bug reappears | The shared cargo `target/` cache mount can keep a binary from an earlier checkout, because cargo trusts file mtimes. The Dockerfile now `touch`es workspace sources before `cargo build`. If you still suspect a stale image, rebuild without cache: `docker compose -p <project> build --no-cache`, then `make stack-up`. Use a distinct `TP_PROJECT` per checkout so the image tags differ |
| Cannot reach the app or database from another machine | By design: Compose binds ports to `127.0.0.1` only. Local mode has a single owner and no authentication. Do not expose it |
| `port is already allocated` on `stack-up` | Another stack uses the port. Pick other `TP_APP_PORT`/`TP_DB_PORT` values and a different `TP_PROJECT` |
| Plans show "Deterministic fallback used" with `model.outcome = unavailable` | In the `fixture` profile, no replay exists for this exact model input. Only the worked case at USD 1,200 is recorded, so a different budget or set of conditions falls back. This is expected. To record new replies, run a live worker with `TP_RECORD_REPLAY=1` |
| Live Codex: the configured model is refused for a ChatGPT sign-in | The adapter probes once per process and falls back to `CODEX_MODEL_FALLBACKS` (default `gpt-6-sol`). Set `CODEX_MODEL` or `CODEX_MODEL_FALLBACKS` to a model your account allows. The resolved model is recorded on each run (`model.model_id`) |
| A run stays `queued` | No worker is running against this database: check `docker compose -p <project> ps worker`, or start `make dev-fixture`. With two workers on one queue, the run may have been taken by the other one |
| A host worker and the Compose worker both run | Stop one: `docker compose -p <project> stop worker` |
| `make test-db` fails with "database required" | The database is not reachable on `TP_DB_PORT`. Run `make db` (or pass the port of the database you started) |
| `make e2e` cannot launch a browser | Playwright uses the installed Google Chrome. Install Chrome, or change `channel` in `e2e/playwright.config.ts` |
| `make stack-down` lost my trips | `down -v` deletes the volume on purpose. Use `docker compose -p <project> stop` to keep the data |
