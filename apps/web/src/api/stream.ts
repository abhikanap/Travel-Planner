import { API_BASE, api } from './client';
import { applyEvents, emptyTimeline, hasGap, isTerminal, orderedEvents, type Timeline } from './timeline';
import type { EventPage, RunEvent } from './types';

export type ConnectionMode = 'connecting' | 'live' | 'polling' | 'reconnecting' | 'closed';
export interface ConnectionState { mode: ConnectionMode; lastEventAt: string | null }

export interface FollowOptions {
  onTimeline: (t: Timeline) => void;
  onConnection?: (c: ConnectionState) => void;
  /** Start from an already-reduced timeline (resume after refresh); defaults to seq 0. */
  initial?: Timeline;
  fetchPage?: (runId: string, after: number, signal: AbortSignal) => Promise<EventPage>;
  eventSourceFactory?: ((url: string) => EventSource) | null;
  sleep?: (ms: number, signal: AbortSignal) => Promise<void>;
  pollMinMs?: number;
  pollMaxMs?: number;
}

// The contract names every SSE message `event: run_event`; kind names are accepted defensively.
const EVENT_KINDS = ['run_event', 'run_queued', 'stage_started', 'stage_finished', 'tool_finished', 'run_completed', 'run_failed', 'run_canceled'];

const defaultSleep = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const t = setTimeout(resolve, ms);
    signal.addEventListener('abort', () => {
      clearTimeout(t);
      resolve();
    }, { once: true });
  });

/**
 * Follow a run: SSE first (`/runs/{id}/stream`, browser sends Last-Event-ID on its own retry),
 * falling back to cursor polling of `/events?after=N` with backoff to 5 s. Events are reduced
 * by seq (duplicates dropped); gaps trigger page fetches from the contiguous cursor.
 * Returns a stop function.
 */
export function followRun(runId: string, opts: FollowOptions): () => void {
  const controller = new AbortController();
  const { signal } = controller;
  const fetchPage = opts.fetchPage ?? ((id, after, s) => api.listEvents(id, after, s));
  const factory =
    opts.eventSourceFactory === undefined
      ? typeof EventSource !== 'undefined'
        ? (url: string) => new EventSource(url)
        : null
      : opts.eventSourceFactory;
  const sleep = opts.sleep ?? defaultSleep;
  const pollMin = opts.pollMinMs ?? 1000;
  const pollMax = opts.pollMaxMs ?? 5000;

  let timeline = opts.initial && opts.initial.runId === runId ? opts.initial : emptyTimeline(runId);
  let es: EventSource | null = null;
  let polling = false;
  let filling = false;
  let conn: ConnectionState = { mode: 'connecting', lastEventAt: lastAt(timeline) };

  function lastAt(t: Timeline): string | null {
    const evs = orderedEvents(t, false);
    return evs.length ? evs[evs.length - 1].at : null;
  }

  function setMode(mode: ConnectionMode) {
    const next = { mode, lastEventAt: lastAt(timeline) };
    if (next.mode !== conn.mode || next.lastEventAt !== conn.lastEventAt) {
      conn = next;
      opts.onConnection?.(conn);
    }
  }

  function finish() {
    es?.close();
    es = null;
    setMode('closed');
    controller.abort();
  }

  function ingest(events: RunEvent[]): boolean {
    const next = applyEvents(timeline, events);
    if (next === timeline) return false;
    timeline = next;
    opts.onTimeline(timeline);
    setMode(conn.mode);
    if (isTerminal(timeline)) finish();
    else if (hasGap(timeline)) void fillGap();
    return true;
  }

  async function fillGap() {
    if (filling || signal.aborted) return;
    filling = true;
    try {
      while (hasGap(timeline) && !signal.aborted) {
        const before = timeline.cursor;
        const page = await fetchPage(runId, timeline.cursor, signal);
        ingest(page.events);
        if (timeline.cursor === before) break; // server has not committed the gap yet; retry later
      }
    } catch {
      /* the polling loop or the next stream message will retry */
    } finally {
      filling = false;
    }
  }

  async function pollLoop() {
    if (polling) return;
    polling = true;
    let delay = pollMin;
    while (!signal.aborted) {
      try {
        const page = await fetchPage(runId, timeline.cursor, signal);
        if (signal.aborted) break;
        const got = ingest(page.events);
        if (signal.aborted) break;
        setMode('polling');
        if (got && page.events.length >= 100) continue; // full page: fetch the next one now
        delay = got ? pollMin : Math.min(Math.round(delay * 1.5), pollMax);
      } catch (err) {
        if (signal.aborted) break;
        setMode('reconnecting');
        delay = Math.min(delay * 2, pollMax);
        void err;
      }
      await sleep(delay, signal);
    }
    polling = false;
  }

  function parse(raw: string, lastEventId: string): RunEvent | null {
    try {
      const e = JSON.parse(raw) as RunEvent;
      if (typeof e.seq !== 'number' && lastEventId) e.seq = Number(lastEventId);
      return e;
    } catch {
      return null;
    }
  }

  function openStream() {
    if (!factory) {
      void pollLoop();
      return;
    }
    const url = `${API_BASE}/runs/${encodeURIComponent(runId)}/stream?after=${timeline.cursor}`;
    try {
      es = factory(url);
    } catch {
      void pollLoop();
      return;
    }
    const onMsg = (m: MessageEvent) => {
      const e = parse(String(m.data), m.lastEventId);
      if (e) ingest([e]);
    };
    es.onopen = () => setMode('live');
    es.onmessage = onMsg;
    for (const k of EVENT_KINDS) es.addEventListener(k, onMsg as EventListener);
    es.onerror = () => {
      if (signal.aborted) return;
      // Show "Reconnecting · last event …" and resume from the last accepted seq by polling.
      es?.close();
      es = null;
      setMode('reconnecting');
      void pollLoop();
    };
  }

  opts.onTimeline(timeline);
  opts.onConnection?.(conn);
  if (isTerminal(timeline)) finish();
  else openStream();

  return () => {
    es?.close();
    es = null;
    controller.abort();
  };
}
