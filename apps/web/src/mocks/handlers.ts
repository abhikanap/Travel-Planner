import { http, HttpResponse, delay } from 'msw';
import type { ErrorBody, Selection, SelectionRequest, Trip, TripBrief } from '../api/types';
import { answerPolicy, buildResult, eventScript, HORIZON_LAST_DAY, TODAY_LOCAL } from './data';
import { readDb, writeDb, type MockRun } from './db';

const B = '/api/v1';
const DATE = /^\d{4}-\d{2}-\d{2}$/;
const err = (status: number, code: string, field: string | null, message?: string, extra: Partial<ErrorBody> = {}) =>
  HttpResponse.json({ error: { code, field, retryable: false, ...(message ? { message } : {}), ...extra } }, { status });

/** Semantic brief checks in contract order: destination, origin, dates, party, budget (001 §5). */
export function validateBrief(b: Partial<TripBrief>): ErrorBody[] {
  const out: ErrorBody[] = [];
  const add = (code: string, field: string, message: string) => out.push({ code, field, retryable: false, message });
  if (b.destination !== 'nyc') add('unsupported_destination', 'destination', 'Only nyc is supported in Phase 1A.');
  if (!b.local_only && !b.origin) add('missing_origin', 'origin', 'Enter an origin or choose Local-only trip.');
  else if (!b.local_only && b.origin && !/^[A-Z]{3}$/.test(b.origin)) add('invalid_request', 'origin', 'Use a three-letter airport or city code.');
  const d = (b.dates ?? {}) as Record<string, unknown>;
  const fixed = 'start' in d || 'end' in d;
  const flex = 'earliest' in d || 'latest' in d || 'days' in d;
  if (fixed && flex) add('conflicting_dates', 'dates', 'Use fixed or flexible dates, not both.');
  else if (fixed) {
    const s = String(d.start ?? ''), e = String(d.end ?? '');
    if (!DATE.test(s)) add('invalid_request', 'dates.start', 'Enter a start date.');
    else if (s < TODAY_LOCAL) add('outside_horizon', 'dates.start', 'Start date is before today in New York.');
    if (!DATE.test(e)) add('invalid_request', 'dates.end', 'Enter an end date.');
    else if (DATE.test(s) && e < s) add('invalid_range', 'dates.end', 'End date is before start date.');
    else if (e > HORIZON_LAST_DAY) add('outside_horizon', 'dates.end', `Last eligible day is ${HORIZON_LAST_DAY}.`);
  } else if (flex) {
    const s = String(d.earliest ?? ''), e = String(d.latest ?? ''), n = Number(d.days);
    if (!DATE.test(s)) add('invalid_request', 'dates.earliest', 'Enter the earliest date.');
    else if (s < TODAY_LOCAL) add('outside_horizon', 'dates.earliest', 'Earliest date is before today in New York.');
    if (!DATE.test(e)) add('invalid_request', 'dates.latest', 'Enter the latest date.');
    else if (DATE.test(s) && e < s) add('invalid_range', 'dates.latest', 'Latest date is before earliest date.');
    else if (e > HORIZON_LAST_DAY) add('outside_horizon', 'dates.latest', `Last eligible day is ${HORIZON_LAST_DAY}.`);
    else if (DATE.test(s) && DATE.test(e)) {
      const span = (Date.parse(e) - Date.parse(s)) / 86400000 + 1;
      if (!Number.isInteger(n) || n < 1 || n > span) add('invalid_range', 'dates.days', 'Trip length does not fit the window.');
    }
  } else add('invalid_request', 'dates', 'Enter dates.');
  const p = b.party;
  if (!p || !Number.isInteger(p.adults) || p.adults < 1) add('inconsistent_party', 'party.adults', 'At least one adult travels.');
  else if (!Number.isInteger(p.rooms) || (p.rooms < 1 && !b.local_only) || p.rooms > p.adults) add('inconsistent_party', 'party.rooms', 'Rooms must be between 1 and the number of adults.');
  if (!b.budget || !Number.isInteger(b.budget.minor) || b.budget.minor < 1) add('invalid_budget', 'budget.minor', 'Enter a positive cash cap.');
  else if (b.budget.currency !== 'USD') add('invalid_budget', 'budget.currency', 'NYC prices are in USD.');
  return out;
}

const reject = (errors: ErrorBody[]) =>
  HttpResponse.json(errors.length === 1 ? { error: errors[0] } : { errors }, { status: 422 });

function runStatus(r: MockRun, now = Date.now()) {
  const visible = visibleEvents(r, now);
  const last = visible[visible.length - 1];
  const done = last.kind === 'run_completed';
  const canceled = last.kind === 'run_canceled';
  const stage = [...visible].reverse().find((e) => e.kind === 'stage_started')?.stage ?? null;
  return {
    run_id: r.run_id,
    trip_id: r.trip_id,
    trip_revision: r.trip_revision,
    state: done ? 'completed' : canceled ? 'canceled' : visible.length > 1 ? 'running' : 'queued',
    stage,
    attempt: visible.length > 1 ? 1 : 0,
    last_event_seq: last.seq,
    error_code: null,
    result_url: done ? `${B}/runs/${r.run_id}/variants` : null,
    retry_after_ms: done || canceled ? null : 1000,
    created_at: new Date(r.created_at).toISOString(),
    finished_at: done || canceled ? last.at : null,
  };
}

/** Events whose scheduled offset has passed; a cancel appends run_canceled and stops the script. */
function visibleEvents(r: MockRun, now = Date.now()) {
  const all = eventScript(r.run_id, r.created_at, r.brief);
  const limit = r.canceled_at ?? now;
  const shown = all.filter((x) => r.created_at + x.offset <= limit).map((x) => x.event);
  if (r.canceled_at && shown[shown.length - 1]?.kind !== 'run_completed') {
    shown.push({ run_id: r.run_id, seq: shown.length + 1, version: 1, kind: 'run_canceled', stage: null, attempt: 1,
      at: new Date(r.canceled_at).toISOString(), duration_ms: null, outcome: 'canceled', counts: {}, reason_code: null, evidence_ids: [] });
  }
  return shown;
}

function newTrip(brief: TripBrief): Trip {
  const now = new Date().toISOString().replace(/\.\d+Z$/, 'Z');
  return { trip_id: crypto.randomUUID(), revision: 1, schema_version: 'trip-brief/1', brief, created_at: now, updated_at: now };
}

export const handlers = [
  http.post(`${B}/trips`, async ({ request }) => {
    const brief = (await request.json()) as TripBrief;
    const errors = validateBrief(brief);
    if (errors.length) return reject(errors);
    const db = readDb();
    const trip = newTrip(brief);
    db.trips[trip.trip_id] = trip;
    writeDb(db);
    return HttpResponse.json(trip, { status: 201, headers: { ETag: `"${trip.revision}"`, Location: `${B}/trips/${trip.trip_id}` } });
  }),

  http.get(`${B}/trips/:id`, ({ params }) => {
    const t = readDb().trips[String(params.id)];
    return t ? HttpResponse.json(t, { headers: { ETag: `"${t.revision}"` } }) : err(404, 'not_found', null);
  }),

  http.patch(`${B}/trips/:id`, async ({ params, request }) => {
    const db = readDb();
    const t = db.trips[String(params.id)];
    if (!t) return err(404, 'not_found', null);
    const ifMatch = request.headers.get('If-Match');
    if (!ifMatch) return err(428, 'invalid_request', 'If-Match', 'If-Match header is required.');
    if (ifMatch !== `"${t.revision}"`) return err(412, 'stale_revision', 'If-Match', 'The trip has a newer revision.');
    const patch = (await request.json()) as Partial<TripBrief>;
    const merged = { ...t.brief, ...patch } as TripBrief;
    const errors = validateBrief(merged);
    if (errors.length) return reject(errors);
    const next: Trip = { ...t, brief: merged, revision: t.revision + 1, updated_at: new Date().toISOString().replace(/\.\d+Z$/, 'Z') };
    db.trips[t.trip_id] = next;
    writeDb(db);
    return HttpResponse.json(next, { headers: { ETag: `"${next.revision}"` } });
  }),

  http.post(`${B}/trips/:id/runs`, async ({ params, request }) => {
    const db = readDb();
    const t = db.trips[String(params.id)];
    if (!t) return err(404, 'not_found', null);
    const key = request.headers.get('Idempotency-Key');
    if (!key || key.length < 8) return err(400, 'invalid_request', 'Idempotency-Key', 'Idempotency-Key header is required.');
    const text = await request.text();
    const body = JSON.parse(text || '{}') as { trip_revision?: number };
    const existing = Object.values(db.runs).find((r) => r.key === key && r.trip_id === t.trip_id);
    if (existing) {
      if (existing.body !== text) return err(409, 'idempotency_conflict', 'Idempotency-Key', 'Same key, different body.');
      return HttpResponse.json(runStatus(existing), { status: 202, headers: { Location: `${B}/runs/${existing.run_id}` } });
    }
    if (body.trip_revision !== t.revision) return err(409, 'stale_revision', 'trip_revision', 'Trip revision is not current.');
    const run: MockRun = { run_id: crypto.randomUUID(), trip_id: t.trip_id, trip_revision: t.revision, brief: t.brief, created_at: Date.now(), canceled_at: null, key, body: text };
    db.runs[run.run_id] = run;
    writeDb(db);
    return HttpResponse.json(runStatus(run), { status: 202, headers: { Location: `${B}/runs/${run.run_id}` } });
  }),

  http.get(`${B}/runs/:id`, ({ params }) => {
    const r = readDb().runs[String(params.id)];
    return r ? HttpResponse.json(runStatus(r)) : err(404, 'not_found', null);
  }),

  http.get(`${B}/runs/:id/events`, async ({ params, request }) => {
    const r = readDb().runs[String(params.id)];
    if (!r) return err(404, 'not_found', null);
    const url = new URL(request.url);
    const after = Number(url.searchParams.get('after') ?? 0);
    const limit = Math.min(Number(url.searchParams.get('limit') ?? 100), 100);
    await delay(60);
    const all = visibleEvents(r);
    const events = all.filter((e) => e.seq > after).slice(0, limit);
    const last = all[all.length - 1];
    return HttpResponse.json({
      events,
      next_after: events.length ? events[events.length - 1].seq : after,
      terminal: ['run_completed', 'run_failed', 'run_canceled'].includes(last.kind),
    });
  }),

  // MSW's EventSource support is limited; refuse the stream so the client falls back to polling.
  http.get(`${B}/runs/:id/stream`, () => new HttpResponse(null, { status: 503 })),

  http.post(`${B}/runs/:id/cancel`, ({ params }) => {
    const db = readDb();
    const r = db.runs[String(params.id)];
    if (!r) return err(404, 'not_found', null);
    const st = runStatus(r);
    if (st.state !== 'completed' && st.state !== 'canceled') {
      r.canceled_at = Date.now();
      writeDb(db);
    }
    return HttpResponse.json(runStatus(r));
  }),

  http.get(`${B}/runs/:id/variants`, ({ params }) => {
    const r = readDb().runs[String(params.id)];
    if (!r) return err(404, 'not_found', null);
    const st = runStatus(r);
    if (st.state !== 'completed') return HttpResponse.json({ error: { code: 'pending', field: null, retryable: st.state !== 'canceled', retry_after_ms: 1000 } }, { status: 409 });
    return HttpResponse.json(buildResult(r.run_id, r.brief));
  }),

  http.put(`${B}/trips/:id/selection`, async ({ params, request }) => {
    const db = readDb();
    const t = db.trips[String(params.id)];
    if (!t) return err(404, 'not_found', null);
    const body = (await request.json()) as SelectionRequest;
    const current = db.selections[t.trip_id];
    if ((current?.revision ?? 0) !== body.expected_revision) return err(409, 'stale_revision', 'expected_revision', 'The saved selection has a newer revision.');
    const run = db.runs[body.run_id];
    if (!run || run.trip_id !== t.trip_id) return err(422, 'invalid_request', 'run_id', 'Run belongs to another trip.');
    const result = buildResult(run.run_id, run.brief);
    const variant = result.variants.find((v) => v.variant_id === body.variant_id);
    if (!variant) return err(422, 'invalid_request', 'variant_id', 'Variant not in run.');
    if (variant.cash_total_minor > t.brief.budget.minor) return err(422, 'invalid_request', 'variant_id', 'Variant is over the cash cap.');
    const sel: Selection = {
      trip_id: t.trip_id, run_id: run.run_id, variant_id: variant.variant_id, revision: (current?.revision ?? 0) + 1,
      saved_at: new Date().toISOString().replace(/\.\d+Z$/, 'Z'), variant, expired_offer_ids: [],
    };
    db.selections[t.trip_id] = sel;
    writeDb(db);
    const { trip_id, run_id, variant_id, revision } = sel;
    return HttpResponse.json({ trip_id, run_id, variant_id, revision });
  }),

  http.get(`${B}/trips/:id/selection`, ({ params }) => {
    const db = readDb();
    if (!db.trips[String(params.id)]) return err(404, 'not_found', null);
    const sel = db.selections[String(params.id)];
    return sel ? HttpResponse.json(sel) : err(404, 'not_found', null, 'Nothing selected yet.');
  }),

  http.post(`${B}/runs/:id/policy-answers`, async ({ params, request }) => {
    const r = readDb().runs[String(params.id)];
    if (!r) return err(404, 'not_found', null);
    const q = (await request.json()) as { offer_id?: string; question?: string; scenario_time_local?: string | null };
    if (!q.offer_id || !q.question) return err(422, 'invalid_request', q.offer_id ? 'question' : 'offer_id', 'offer_id and question are required.');
    await delay(150);
    return HttpResponse.json(answerPolicy(q.offer_id, q.scenario_time_local));
  }),
];
