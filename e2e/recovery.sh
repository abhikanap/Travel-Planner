#!/usr/bin/env bash
# W05a · Container crash recovery against the real Compose stack.
#
# 1. Recreate the worker with a large stage delay and a short lease (so recovery is quick).
# 2. Submit the worked brief over HTTP and wait until the run is mid-pipeline.
# 3. SIGKILL the worker container (`docker compose kill worker`), check the run is still
#    `running` on attempt 1 (the dead worker's lease is still held), then `start worker`.
# 4. Assert: the run completes on attempt 2, exactly one run_completed, gapless seqs, attempt-2
#    events exist, totals unchanged.
# 5. Recreate the worker with the stack defaults again.
#
# Usage: TP_APP_PORT=8090 TP_DB_PORT=55431 e2e/recovery.sh  [project, default tp-w05a]
set -euo pipefail
export PATH=/opt/homebrew/bin:$HOME/.local/bin:$PATH

PROJECT=${1:-${TP_COMPOSE_PROJECT:-tp-w05a}}
PORT=${TP_APP_PORT:-8080}
BASE="http://127.0.0.1:${PORT}/api/v1"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
DC=(docker compose -f "$ROOT/compose.yaml" -p "$PROJECT")
DELAY_MS=${TP_RECOVERY_STAGE_DELAY_MS:-4000}
LEASE_MS=${TP_RECOVERY_LEASE_MS:-6000}
HEARTBEAT_MS=${TP_RECOVERY_HEARTBEAT_MS:-2000}

ts() { date -u +%H:%M:%S; }
log() { echo "[$(ts)] $*"; }
fail() { echo "[$(ts)] FAIL: $*"; exit 1; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1], {'d': d}))" "$1"; }

restore() {
  log "restoring the worker with stack defaults"
  "${DC[@]}" up -d --no-deps --wait worker >/dev/null 2>&1 || true
}
trap restore EXIT

log "project=$PROJECT base=$BASE stage_delay=${DELAY_MS}ms lease=${LEASE_MS}ms heartbeat=${HEARTBEAT_MS}ms"
TP_STAGE_DELAY_MS=$DELAY_MS TP_LEASE_MS=$LEASE_MS TP_HEARTBEAT_MS=$HEARTBEAT_MS \
  "${DC[@]}" up -d --no-deps --wait worker
log "worker env: $(docker inspect "${PROJECT}-worker-1" --format '{{range .Config.Env}}{{println .}}{{end}}' | grep -E '^TP_(STAGE_DELAY|LEASE|HEARTBEAT)_MS=' | tr '\n' ' ')"

BRIEF='{"destination":"nyc","origin":"BOS","local_only":false,"dates":{"start":"2027-01-16","end":"2027-01-17"},"party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},"budget":{"currency":"USD","minor":120000},"required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]}'
TRIP=$(curl -fsS -X POST "$BASE/trips" -H 'Content-Type: application/json' -d "$BRIEF")
TRIP_ID=$(echo "$TRIP" | json "d['trip_id']")
REV=$(echo "$TRIP" | json "d['revision']")
RUN=$(curl -fsS -X POST "$BASE/trips/$TRIP_ID/runs" -H 'Content-Type: application/json' \
  -H "Idempotency-Key: recovery-$(date +%s)-$RANDOM" -d "{\"trip_revision\":$REV}")
RUN_ID=$(echo "$RUN" | json "d['run_id']")
log "trip=$TRIP_ID run=$RUN_ID state=$(echo "$RUN" | json "d['state']")"

# Wait until the run is mid-pipeline (past research), then kill the worker.
for _ in $(seq 1 120); do
  S=$(curl -fsS "$BASE/runs/$RUN_ID")
  STAGE=$(echo "$S" | json "d['stage']")
  STATE=$(echo "$S" | json "d['state']")
  [[ "$STATE" == running && "$STAGE" =~ ^(eligibility|scheduling|model_proposal)$ ]] && break
  sleep 0.25
done
log "before kill: state=$STATE stage=$STAGE attempt=$(echo "$S" | json "d['attempt']") last_event_seq=$(echo "$S" | json "d['last_event_seq']")"
[[ "$STATE" == running ]] || fail "run never reached a mid-pipeline stage"

log "docker compose kill worker"
"${DC[@]}" kill worker
sleep 1
log "worker container: $(docker inspect "${PROJECT}-worker-1" --format '{{.State.Status}} exit={{.State.ExitCode}} restarting={{.State.Restarting}}')"
S=$(curl -fsS "$BASE/runs/$RUN_ID")
log "after kill: state=$(echo "$S" | json "d['state']") stage=$(echo "$S" | json "d['stage']") attempt=$(echo "$S" | json "d['attempt']") last_event_seq=$(echo "$S" | json "d['last_event_seq']")"
[[ $(echo "$S" | json "d['state']") == running ]] || fail "run should still be running (lease held by the dead worker)"
[[ $(echo "$S" | json "d['attempt']") == 1 ]] || fail "attempt should still be 1"

log "docker compose start worker"
"${DC[@]}" start worker

for _ in $(seq 1 240); do
  S=$(curl -fsS "$BASE/runs/$RUN_ID")
  STATE=$(echo "$S" | json "d['state']")
  [[ "$STATE" =~ ^(completed|failed|canceled)$ ]] && break
  sleep 0.5
done
log "final: $(echo "$S" | json "' '.join(f'{k}={d[k]}' for k in ('state','stage','attempt','last_event_seq','error_code'))")"
[[ "$STATE" == completed ]] || fail "run did not complete (state=$STATE)"
[[ $(echo "$S" | json "d['attempt']") == 2 ]] || fail "expected attempt 2"

EVENTS=$(curl -fsS "$BASE/runs/$RUN_ID/events?after=0")
echo "$EVENTS" | python3 -c '
import json, sys
d = json.load(sys.stdin)
ev = d["events"]
print("  seq kind            stage           attempt outcome")
for e in ev:
    print(f"  {e['"'"'seq'"'"']:>3} {e['"'"'kind'"'"']:<15} {str(e['"'"'stage'"'"']):<15} {str(e['"'"'attempt'"'"']):>7} {e.get('"'"'outcome'"'"')}")
seqs = [e["seq"] for e in ev]
done = [e for e in ev if e["kind"] == "run_completed"]
a2 = [e for e in ev if e.get("attempt") == 2]
checks = {
    "gapless seqs from 1": seqs == list(range(1, len(seqs) + 1)),
    "exactly one run_completed": len(done) == 1,
    "run_completed on attempt 2": bool(done) and done[0]["attempt"] == 2,
    "attempt-2 events present": len(a2) > 0,
    "no terminal before the end": all(e["kind"] not in ("run_failed", "run_canceled") for e in ev),
}
for k, v in checks.items():
    print(("PASS " if v else "FAIL ") + k)
sys.exit(0 if all(checks.values()) else 1)
' || fail "event history checks"

V=$(curl -fsS "$BASE/runs/$RUN_ID/variants")
TOTALS=$(echo "$V" | json "' / '.join(str(v['cash_total_minor']) for v in d['variants'])")
log "totals after recovery: $TOTALS  model=$(echo "$V" | json "d['model']['outcome']")"
[[ "$TOTALS" == "99500 / 102500 / 105500 / 111500" ]] || fail "totals changed"
log "worker log (recovery window):"
"${DC[@]}" logs --no-log-prefix --since 2m worker 2>&1 | grep -E "lease acquired|sweeper|attempt finished|published|worker started|requeue" | sed 's/^/  /' | tail -12
log "PASS: run $RUN_ID recovered after SIGKILL; completed on attempt 2 with exactly one run_completed"
