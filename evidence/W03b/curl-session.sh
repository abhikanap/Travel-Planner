#!/bin/bash
# curl transcript against a running tp-api (127.0.0.1:18080) and a migrated + seeded DB.
B=http://127.0.0.1:18080
run() { echo; echo "\$ $*"; eval "$@"; echo; }
BRIEF='{"destination":"nyc","origin":"BOS","local_only":false,"dates":{"start":"2027-01-16","end":"2027-01-17"},"party":{"adults":2,"child_age_bands":["6-12"],"rooms":1},"budget":{"currency":"USD","minor":120000},"required":["vegetarian_lunch"],"preferred":["museum","slow_pace"],"interests":["museum"]}'
echo "# tp-api curl session $(date -u +%Y-%m-%dT%H:%M:%SZ)"
run "curl -s $B/healthz"
run "curl -s $B/readyz"
echo; echo "## create trip"
OUT=$(curl -s -i -X POST $B/api/v1/trips -H 'content-type: application/json' -d "$BRIEF")
echo "\$ curl -s -i -X POST $B/api/v1/trips -d '<worked-case brief>'"; echo "$OUT"
TRIP=$(echo "$OUT" | tail -1 | python3 -c 'import json,sys;print(json.load(sys.stdin)["trip_id"])')
echo; echo "## create run twice with the same Idempotency-Key (same run id)"
run "curl -s -i -X POST $B/api/v1/trips/$TRIP/runs -H 'Idempotency-Key: demo-key-0001' -H 'content-type: application/json' -d '{\"trip_revision\":1}'"
OUT=$(curl -s -X POST $B/api/v1/trips/$TRIP/runs -H 'Idempotency-Key: demo-key-0001' -H 'content-type: application/json' -d '{"trip_revision":1}')
echo "\$ curl -s -X POST $B/api/v1/trips/$TRIP/runs -H 'Idempotency-Key: demo-key-0001' -d '{\"trip_revision\":1}'"; echo "$OUT"
RUN=$(echo "$OUT" | python3 -c 'import json,sys;print(json.load(sys.stdin)["run_id"])')
echo; echo "## same key, changed body -> 409"
run "curl -s -i -X POST $B/api/v1/trips/$TRIP/runs -H 'Idempotency-Key: demo-key-0001' -H 'content-type: application/json' -d '{\"trip_revision\":2}'"
echo; echo "## events page"
run "curl -s '$B/api/v1/runs/$RUN/events?after=0&limit=100'"
echo; echo "## SSE replay of the queued event (curl -N, cut after 3 s since the run is still queued)"
run "curl -s -N --max-time 3 -H 'Accept: text/event-stream' $B/api/v1/runs/$RUN/stream"
echo; echo "## variants while queued -> 409 pending"
run "curl -s -i $B/api/v1/runs/$RUN/variants"
echo; echo "## policy answer at 18:00 (and 17:59, and the standard rate with no clause)"
run "curl -s -X POST $B/api/v1/runs/$RUN/policy-answers -H 'content-type: application/json' -d '{\"offer_id\":\"off-hotel-flex\",\"question\":\"What would it cost to cancel on Friday?\",\"scenario_time_local\":\"2027-01-15T18:00\",\"scenario_zone\":\"America/New_York\"}'"
run "curl -s -X POST $B/api/v1/runs/$RUN/policy-answers -H 'content-type: application/json' -d '{\"offer_id\":\"off-hotel-flex\",\"question\":\"What would it cost to cancel on Friday?\",\"scenario_time_local\":\"2027-01-15T17:59\"}'"
run "curl -s -X POST $B/api/v1/runs/$RUN/policy-answers -H 'content-type: application/json' -d '{\"offer_id\":\"off-hotel-std\",\"question\":\"Can I cancel?\",\"scenario_time_local\":\"2027-01-15T17:59\"}'"
echo; echo "## brief ending 2027-07-01 -> 422 outside_horizon@dates.end"
JULY=$(echo "$BRIEF" | sed 's/"end":"2027-01-17"/"end":"2027-07-01"/')
run "curl -s -i -X POST $B/api/v1/trips -H 'content-type: application/json' -d '$JULY'"
echo; echo "## PATCH without If-Match -> 428; stale -> 412"
run "curl -s -i -X PATCH $B/api/v1/trips/$TRIP -H 'content-type: application/merge-patch+json' -d '{\"origin\":\"JFK\"}'"
run "curl -s -i -X PATCH $B/api/v1/trips/$TRIP -H 'If-Match: \"9\"' -H 'content-type: application/merge-patch+json' -d '{\"origin\":\"JFK\"}'"
echo; echo "## cancel (idempotent) then SSE replays through the terminal event and closes"
run "curl -s -X POST $B/api/v1/runs/$RUN/cancel"
run "curl -s -N --max-time 5 -H 'Last-Event-ID: 0' $B/api/v1/runs/$RUN/stream"
run "curl -s -o /dev/null -w '%{http_code}\n' $B/api/v1/trips/$TRIP/export"
