# Ops · local container stack

One OCI image (`travel-planner:<TP_IMAGE_TAG>`, built from the root `Dockerfile`; `make` sets the tag to the Compose project name, so parallel stacks never share a build, and plain `docker compose` uses `local`) carries all three binaries, the traveler UI bundle, the NYC fixtures, the registry and the SQL migrations. The Compose command picks the binary:

| Service | Command | Role |
| --- | --- | --- |
| `db` | `postgres:17-alpine` | Named volume `tp-db`. Port `127.0.0.1:${TP_DB_PORT:-55432}` |
| `migrate` | `tp-admin migrate && tp-admin seed fixtures/nyc/v1` | One-shot. Runs after `db` is healthy. The seed is idempotent |
| `api` | `tp-api` | Serves `/api/v1`, SSE and the UI on `127.0.0.1:${TP_APP_PORT:-8080}`. Healthcheck is `GET /readyz` (SQL + schema) |
| `worker` | `tp-worker` | `MODEL_PROVIDER=fixture` replay. `TP_STAGE_DELAY_MS` defaults to 400 so you can watch the stages |

`api` and `worker` start only after `migrate` exits with status 0. Exposed ports bind to loopback. The image runs as the non-root user `tp` (uid 10001). `tini` runs as PID 1 and forwards SIGTERM. The stack needs no model or provider keys.

## Start, use, stop

```sh
make stack-up                    # docker compose up -d --build --wait, then ps
open http://127.0.0.1:8080       # traveler UI
make e2e                         # Playwright journey at 1280 and 390 px (system Chrome)
make e2e-recovery                # SIGKILL the worker mid-run; completes on attempt 2
make stack-down                  # docker compose down -v (deletes the database volume)
```

To run a second stack beside the first (for example from another checkout), set a project and the two ports:

```sh
make stack-up TP_PROJECT=tp-b TP_APP_PORT=8090 TP_DB_PORT=55431
# equivalent: TP_APP_PORT=8090 TP_DB_PORT=55431 TP_IMAGE_TAG=tp-b docker compose -p tp-b up -d --build --wait
```

Worker knobs, read from the shell when the container is created: `TP_STAGE_DELAY_MS` (default 400), `TP_LEASE_MS` (60000) and `TP_HEARTBEAT_MS` (15000). `e2e/recovery.sh` recreates the worker with a 4 s stage delay and a 6 s lease, then restores the defaults when it exits.

## Local-Codex profile (host worker)

The Compose worker and a host worker would compete for the same queue, so run only one of them.

```sh
codex --version && codex login status           # prerequisites; never print ~/.codex/auth.json
docker compose -p <project> stop worker          # keep db + api (+ UI) running in Compose
make dev-codex TP_DB_PORT=<db port>              # host tp-worker with MODEL_PROVIDER=local-codex
# … plan trips in the UI at http://127.0.0.1:<app port> …
# Ctrl-C the host worker (twice releases an in-flight lease), then:
docker compose -p <project> start worker         # back to the fixture profile
```

`make dev-codex` connects to the Compose database through its loopback port. The worker records the resolved model in each run. If the CLI is not signed in, the run publishes deterministic plans with `fallback: true` and a model outcome other than `ok`.

## Image notes

* Build stages: `rust:1-bookworm` (BuildKit cache mounts for the cargo registry, git and `target/`) → `node:24-bookworm-slim` (`npm ci && npm run build`; the type check reads `contracts/examples`) → `debian:bookworm-slim` runtime with `ca-certificates`, `curl` (healthcheck) and `tini`.
* `.dockerignore` keeps `target/`, `node_modules/`, `.claude/`, `evidence/`, `docs/`, `docs-site/`, `e2e/` and `.env*` out of the build context.
* Runtime paths are set with environment variables: `TP_WEB_DIST=/app/apps/web/dist`, `TP_FIXTURES_DIR=/app/fixtures/nyc/v1` and `TP_MODEL_REPLAY_DIR=/app/fixtures/model-replay/nyc-v1`.
* `TP_API_ADDR=0.0.0.0:8080` inside the container, so `tp-api` logs its single-owner non-loopback warning. The host port is still loopback only.

The full list of make targets, environment variables and troubleshooting steps is in [docs/operations.md](../docs/operations.md).
