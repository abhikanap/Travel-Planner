# syntax=docker/dockerfile:1.7
# Travel Planner: one image, three entry points (tp-api, tp-worker, tp-admin).
# Build:  docker build -t travel-planner:local .
# Run:    docker run --rm travel-planner:local tp-admin migrate   (command picks the binary)

ARG RUST_IMAGE=rust:1-bookworm
ARG NODE_IMAGE=node:24-bookworm-slim
ARG RUNTIME_IMAGE=debian:bookworm-slim

# ---- Rust builder: release binaries, with registry/target cache mounts -------------------------
FROM ${RUST_IMAGE} AS rust-build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations
COPY contracts/schemas ./contracts/schemas
RUN --mount=type=cache,id=tp-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=tp-cargo-git,target=/usr/local/cargo/git \
    --mount=type=cache,id=tp-target,target=/src/target \
    # The target cache is shared across builds and cargo trusts mtimes: refresh our own
    # sources so workspace crates always recompile (deps stay cached). Without this a stale
    # binary from an earlier checkout can ship (seen 2026-12-13 with the dinner fix).
    find crates migrations contracts -type f -exec touch {} + \
 && cargo build --release --locked --bin tp-api --bin tp-worker --bin tp-admin \
 && mkdir -p /out \
 && cp target/release/tp-api target/release/tp-worker target/release/tp-admin /out/

# ---- Node builder: traveler UI bundle -----------------------------------------------------------
FROM ${NODE_IMAGE} AS web-build
# Keep the repo layout: the type check reads contract examples via ../../contracts.
WORKDIR /src/apps/web
COPY apps/web/package.json apps/web/package-lock.json ./
RUN --mount=type=cache,id=tp-npm,target=/root/.npm npm ci --no-audit --no-fund
COPY contracts/examples /src/contracts/examples
COPY apps/web ./
RUN npm run build

# ---- Runtime --------------------------------------------------------------------------------------
FROM ${RUNTIME_IMAGE} AS runtime
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl tini \
 && rm -rf /var/lib/apt/lists/* \
 && groupadd --system --gid 10001 tp \
 && useradd --system --uid 10001 --gid tp --home-dir /app --shell /usr/sbin/nologin tp
WORKDIR /app
COPY --from=rust-build /out/ /usr/local/bin/
COPY --from=web-build /src/apps/web/dist ./apps/web/dist
COPY fixtures ./fixtures
COPY registry ./registry
COPY migrations ./migrations
ENV TP_WEB_DIST=/app/apps/web/dist \
    TP_FIXTURES_DIR=/app/fixtures/nyc/v1 \
    TP_MODEL_REPLAY_DIR=/app/fixtures/model-replay/nyc-v1 \
    RUST_LOG=info
USER tp:tp
EXPOSE 8080
# tini reaps children and forwards SIGTERM so tp-api/tp-worker shut down cleanly.
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["tp-api"]
