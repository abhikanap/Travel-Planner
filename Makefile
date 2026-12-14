# Targets from docs/operations.md. Packets fill in the bodies; keep target names stable.
SHELL := /bin/bash
export PATH := /opt/homebrew/bin:$(HOME)/.local/bin:$(PATH)
TP_DB_PORT ?= 55432
export TP_DB_PORT
export DATABASE_URL ?= postgres://tp:tp-local-only@127.0.0.1:$(TP_DB_PORT)/travel_planner

.PHONY: fixtures fixtures-check db db-down migrate seed-nyc dev-fixture dev-codex test test-rust test-contracts eval-nyc eval-codex e2e

db:            ## start PostgreSQL container and wait for health
	docker compose up -d --wait db
db-down:
	docker compose down
test-rust: db   ## store/worker/api tests need the Compose database
	cargo test --workspace
test: test-rust test-contracts
fixtures:      ## regenerate NYC fixtures deterministically and refresh manifest hashes
	python3 fixtures/nyc/generate_v1.py && python3 tools/manifest.py --write
fixtures-check: ## verify digests, references and worked-case label totals
	python3 tools/manifest.py --check
test-contracts: ## JSON Schema/OpenAPI checks, examples and semantic brief rules
	cd contracts && uv run python validate.py && uv run pytest -q
migrate:       ## apply SQL migrations
	cargo run -q -p tp-store --bin tp-admin -- migrate
seed-nyc:      ## migrate + seed NYC fixtures (idempotent)
	cargo run -q -p tp-store --bin tp-admin -- seed fixtures/nyc/v1
test-db:       ## store/worker/api integration tests against the Compose database
	docker compose up -d --wait db && TP_REQUIRE_DB=1 cargo test --workspace
web:           ## build the traveler UI into apps/web/dist (served by tp-api)
	cd apps/web && npm ci && npm run build
web-test:      ## Vitest + type check for the traveler UI
	cd apps/web && npm test -- --run && npx tsc --noEmit
web-mock:      ## UI with the contract-example mock API at http://127.0.0.1:5180
	cd apps/web && VITE_MOCK=1 npx vite --host 127.0.0.1 --port 5180 --strictPort
dev-api:       ## tp-api on 127.0.0.1:8080 (migrates on start, serves apps/web/dist)
	docker compose up -d --wait db && TP_MIGRATE_ON_START=1 cargo run -p tp-api
dev-fixture:   ## worker (fixture model replay) against the Compose db
	docker compose up -d --wait db && cargo run -q -p tp-store --bin tp-admin -- seed fixtures/nyc/v1 && MODEL_PROVIDER=fixture TP_STAGE_DELAY_MS=500 cargo run -p tp-worker
dev-codex:     ## host worker with the local Codex model (stop dev-fixture first)
	docker compose up -d --wait db && cargo run -q -p tp-store --bin tp-admin -- seed fixtures/nyc/v1 && MODEL_PROVIDER=local-codex cargo run -p tp-worker
eval-nyc:      ## eval runner (dev split) against the running fixture stack on :8080
	cd evals && uv run pytest -q && uv run python -m tp_eval --offline && uv run python -m tp_eval --base-url http://127.0.0.1:8080 --cases cases --split dev --repeat 50 --out ../evidence/W06a/run-fixture
eval-gold:     ## gold-candidate split (planner-gap report; xfail cases carry reasons)
	cd evals && uv run python -m tp_eval --base-url http://127.0.0.1:8080 --cases cases --split gold-candidate --out ../evidence/W06a/run-fixture-gold-candidate
eval-codex:    ## opt-in: same cases against a host worker started with MODEL_PROVIDER=local-codex (make dev-codex)
	cd evals && uv run python -m tp_eval --base-url http://127.0.0.1:8080 --cases cases --split dev --mode local-codex --repeat 3 --deadline 600 --out ../evidence/W06a/run-local-codex

# ---- Full-stack containers + browser journey (W05a). Parallel stacks: TP_APP_PORT/TP_DB_PORT + TP_PROJECT.
TP_PROJECT ?= travel-planner
TP_APP_PORT ?= 8080
export TP_APP_PORT
# Each Compose project builds its own image tag, so parallel stacks never run each other's code.
TP_IMAGE_TAG ?= $(TP_PROJECT)
export TP_IMAGE_TAG
.PHONY: stack-up stack-down e2e-recovery docs docs-dev
docs:          ## build the documentation site (website/dist) and check every link and anchor
	cd website && npm ci --no-audit --no-fund && npm run build && npm run check-links
docs-dev:      ## preview the documentation site at http://localhost:4321/
	cd website && npm ci --no-audit --no-fund && npm run dev
stack-up:      ## build the image and start db, migrate+seed, api (UI at http://127.0.0.1:$(TP_APP_PORT)) and fixture worker
	docker compose -p $(TP_PROJECT) up -d --build --wait && docker compose -p $(TP_PROJECT) ps
stack-down:    ## stop the stack and delete its database volume
	docker compose -p $(TP_PROJECT) down -v
e2e:           ## Playwright journey (system Chrome) against the running stack, 1280 + 390 px
	cd e2e && npm ci --no-audit --no-fund && TP_COMPOSE_PROJECT=$(TP_PROJECT) npx playwright test
e2e-recovery:  ## SIGKILL the worker mid-run and assert completion on attempt 2
	e2e/recovery.sh $(TP_PROJECT)
