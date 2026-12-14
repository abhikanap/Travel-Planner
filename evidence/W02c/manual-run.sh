#!/usr/bin/env bash
# Reproduces evidence/W02c/manual-run.log. Run from the repo root.
set -uo pipefail
export PATH=/opt/homebrew/bin:$HOME/.local/bin:$PATH NO_COLOR=1
export DATABASE_URL=postgres://tp:tp-local-only@127.0.0.1:55421/travel_planner
filt() { grep -v "workspace dep\|^ *|\|-->\|^help\|^ *[0-9]* |\|= note\|^$\|manifest) generated"; }
q() { docker exec tp-w02c-db-1 psql -U tp -d travel_planner "$@"; }
echo "# manual run: fresh compose DB (project tp-w02c, port 55421), MODEL_PROVIDER=fixture, $(date -u +%FT%TZ)"
echo "\$ docker compose -p tp-w02c down -v && TP_DB_PORT=55421 docker compose -p tp-w02c up -d --wait db"
docker compose -p tp-w02c down -v 2>&1 | tail -1; TP_DB_PORT=55421 docker compose -p tp-w02c up -d --wait db 2>&1 | tail -1
echo "\$ cargo run -q -p tp-store --bin tp-admin -- seed fixtures/nyc/v1"
cargo run -q -p tp-store --bin tp-admin -- seed fixtures/nyc/v1 2>&1 | filt
for cap in 120000 100000; do
  echo; echo "########## worked brief, budget.minor=$cap"
  sed "s/120000/$cap/" evidence/W02c/worked-brief.json > "${TMPDIR:-/tmp}/tp-brief-$cap.json"
  echo "\$ tp-worker enqueue brief(cap=$cap)"
  OUT=$(cargo run -q -p tp-worker -- enqueue "${TMPDIR:-/tmp}/tp-brief-$cap.json" 2>/dev/null); echo "$OUT"
  RUN=$(echo "$OUT" | python3 -c "import json,sys;print(json.loads(sys.stdin.read())['run_id'])")
  echo "\$ MODEL_PROVIDER=fixture TP_WORKER_ID=w-manual TP_STAGE_DELAY_MS=100 tp-worker --once"
  MODEL_PROVIDER=fixture TP_WORKER_ID=w-manual TP_STAGE_DELAY_MS=100 cargo run -q -p tp-worker -- --once 2>&1 | filt
  echo "\$ psql: events, run, variants, evidence for run $RUN"
  q -c "SELECT seq, kind, stage, attempt, outcome, reason_code, duration_ms, parent_span, counts FROM run_event WHERE run_id='$RUN' ORDER BY seq" \
    -c "SELECT state, attempt, lease_token, lease_owner, finished_at IS NOT NULL AS finished FROM run WHERE id='$RUN'" \
    -c "SELECT jsonb_pretty(result) AS result FROM run WHERE id='$RUN'" \
    -c "SELECT rank, label, cash_total_minor, holds_total_minor, payload->>'fallback' AS fallback, jsonb_array_length(payload->'cost_lines') AS cost_lines FROM variant WHERE run_id='$RUN' ORDER BY rank" \
    -c "SELECT evidence_kind, count(*) FROM run_evidence WHERE run_id='$RUN' GROUP BY 1 ORDER BY 1"
done
