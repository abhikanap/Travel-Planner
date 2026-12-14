// Shared helpers for the real-stack journey (W05a).
import { expect, type APIRequestContext, type Locator, type Page, type TestInfo } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { resolve } from 'node:path';

export const SHOTS = resolve(import.meta.dirname, '../../evidence/W05a/screenshots');
mkdirSync(SHOTS, { recursive: true });

export interface ApiEvent {
  run_id: string;
  seq: number;
  kind: string;
  stage: string | null;
  attempt: number | null;
  tool?: string | null;
  outcome?: string | null;
}

export interface Delivery { via: 'sse' | 'poll'; seq: number; kind: string; stage: string | null; run_id: string }

/**
 * Records every lifecycle event the page's own code receives, over SSE and over the JSON
 * replay/poll endpoint, without changing what the app sees. The UI reducer keeps the first
 * event per seq, so the de-duplicated union is the UI's event list.
 */
export const RECORDER = `(() => {
  const open = new Set();
  const rec = {
    deliveries: [], streamsOpened: 0, streamErrors: 0, dropped: 0,
    lastRaw: null,
    // Duplicate delivery: replay the last received stream message on every open stream.
    injectDuplicate() {
      let n = 0;
      for (const es of open) { if (es.readyState !== 2 && rec.lastRaw) { es.dispatchEvent(new MessageEvent(rec.lastRaw.type, { data: rec.lastRaw.data, lastEventId: rec.lastRaw.id })); n += 1; } }
      return n;
    },
    // Simulate a lost network on the live stream: close it and fire the error the browser would.
    dropStreams() {
      let n = 0;
      for (const es of open) { if (es.readyState !== 2) { es.close(); es.dispatchEvent(new Event('error')); n += 1; } }
      rec.dropped += n;
      return n;
    },
  };
  window.__tpE2E = rec;
  const kinds = ['run_event','run_queued','stage_started','stage_finished','tool_finished','run_completed','run_failed','run_canceled','message'];
  const Orig = window.EventSource;
  if (Orig) {
    class Recording extends Orig {
      constructor(url, init) {
        super(url, init);
        rec.streamsOpened += 1;
        open.add(this);
        const seen = new WeakSet();
        const on = (m) => {
          if (seen.has(m)) return; seen.add(m);
          rec.lastRaw = { type: m.type, data: m.data, id: m.lastEventId };
          try { const e = JSON.parse(m.data); rec.deliveries.push({ via: 'sse', seq: e.seq, kind: e.kind, stage: e.stage, run_id: e.run_id }); } catch {}
        };
        for (const k of kinds) this.addEventListener(k, on);
        this.addEventListener('error', () => { rec.streamErrors += 1; });
      }
    }
    window.EventSource = Recording;
  }
  const origFetch = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const res = await origFetch(input, init);
    try {
      const url = typeof input === 'string' ? input : input.url;
      if (/\\/runs\\/[^/]+\\/events/.test(url) && res.ok) {
        // Read the copy before handing the response over: the app aborts its signal right after
        // ingesting a terminal page, which would cancel a lazily read clone.
        const page = JSON.parse(await res.clone().text());
        for (const e of page.events ?? []) rec.deliveries.push({ via: 'poll', seq: e.seq, kind: e.kind, stage: e.stage, run_id: e.run_id });
      }
    } catch {}
    return res;
  };
})();`;

/** Uncaught page errors (must be zero) and console errors that are not expected HTTP statuses. */
export function watchErrors(page: Page) {
  const pageErrors: string[] = [];
  const consoleErrors: string[] = [];
  const expectedHttp: string[] = [];
  page.on('pageerror', (e) => pageErrors.push(String(e)));
  page.on('console', (m) => {
    if (m.type() !== 'error') return;
    const t = m.text();
    // Chrome logs each non-2xx fetch and each dropped stream; 422/404/409 are part of the journey.
    if (/Failed to load resource: the server responded with a status of (404|409|412|422|503)/.test(t) || /EventSource|ERR_INTERNET_DISCONNECTED|net::ERR_/.test(t) || /Failed to load resource/.test(t)) expectedHttp.push(t);
    else consoleErrors.push(t);
  });
  return { pageErrors, consoleErrors, expectedHttp };
}

export function shooter(page: Page, info: TestInfo) {
  const width = page.viewportSize()?.width ?? 0;
  let n = 0;
  return async (target: Locator | null, name: string) => {
    n += 1;
    const file = resolve(SHOTS, `${width}-${String(n).padStart(2, '0')}-${name}.png`);
    if (target) {
      await target.scrollIntoViewIfNeeded();
      await page.waitForTimeout(500); // entrance animations
      await target.screenshot({ path: file, animations: 'disabled' });
    } else {
      await page.screenshot({ path: file, fullPage: false, animations: 'disabled' });
    }
    await info.attach(name, { path: file, contentType: 'image/png' });
    return file;
  };
}

export async function apiEvents(request: APIRequestContext, runId: string): Promise<ApiEvent[]> {
  const out: ApiEvent[] = [];
  let after = 0;
  for (let i = 0; i < 50; i++) {
    const r = await request.get(`/api/v1/runs/${runId}/events?after=${after}`);
    expect(r.ok(), `GET events after=${after}`).toBeTruthy();
    const page = (await r.json()) as { events: ApiEvent[]; next_after: number | null };
    out.push(...page.events);
    if (!page.events.length || page.next_after == null || page.next_after === after) break;
    after = page.next_after;
  }
  return out;
}

export async function deliveries(page: Page, runId: string): Promise<Delivery[]> {
  const all = (await page.evaluate(() => (window as unknown as { __tpE2E: { deliveries: Delivery[] } }).__tpE2E.deliveries)) as Delivery[];
  return all.filter((d) => d.run_id === runId);
}

/** UI's event list = first delivery per seq (the reducer's rule), in seq order. */
export function uiEventList(ds: Delivery[]) {
  const bySeq = new Map<number, Delivery>();
  for (const d of ds) if (!bySeq.has(d.seq)) bySeq.set(d.seq, d);
  return [...bySeq.values()].sort((a, b) => a.seq - b.seq).map((d) => ({ seq: d.seq, kind: d.kind, stage: d.stage }));
}

/** Tab forward until `target` has focus (keyboard-only navigation). */
export async function tabTo(page: Page, target: Locator, max = 120) {
  for (let i = 0; i < max; i++) {
    if (await target.evaluate((el) => el === document.activeElement)) return i;
    await page.keyboard.press('Tab');
  }
  throw new Error(`could not reach ${target} with Tab`);
}

export const CONDITION_LABELS = {
  step_free: 'Step-free access',
  vegetarian_lunch: 'Vegetarian lunch',
  slow_pace: 'Slow pace',
  museum: 'Museum',
  broadway: 'Broadway show',
  outdoors: 'Outdoors',
} as const;

/** The worked brief (specs/000 §4), set explicitly because the UI defaults differ (step-free). */
export const WORKED = {
  origin: 'BOS', start: '2027-01-16', end: '2027-01-17', adults: '2', rooms: '1', budget: '1200',
  conditions: { step_free: 'Off', vegetarian_lunch: 'Required', slow_pace: 'Preferred', museum: 'Preferred', broadway: 'Off', outdoors: 'Off' },
} as const;

export async function setWorkedBrief(page: Page) {
  const brief = page.locator('#brief');
  const local = brief.getByLabel('Local-only trip');
  if (await local.isChecked()) await local.uncheck();
  await brief.getByLabel('Travelling from').fill(WORKED.origin);
  await brief.getByRole('radio', { name: 'Fixed dates' }).check();
  await brief.getByLabel('Arrive').fill(WORKED.start);
  await brief.getByLabel('Depart').fill(WORKED.end);
  await brief.getByLabel('Adults').fill(WORKED.adults);
  await brief.getByLabel('Rooms').fill(WORKED.rooms);
  // exactly one child, age band 6-12
  const removes = brief.getByRole('button', { name: /^Remove/ });
  while ((await removes.count()) > 0) await removes.first().click();
  await brief.getByRole('button', { name: '+ Add child' }).click();
  await brief.getByLabel('Child 1 age band').selectOption('6-12');
  await brief.getByLabel('Total cash cap (USD, whole party)').fill(WORKED.budget);
  for (const [key, value] of Object.entries(WORKED.conditions)) {
    const group = brief.getByRole('group', { name: CONDITION_LABELS[key as keyof typeof CONDITION_LABELS], exact: true });
    await group.getByRole('radio', { name: value, exact: true }).check();
  }
}

export async function freshPage(page: Page) {
  await page.addInitScript(RECORDER);
  await page.goto('/');
  await page.evaluate(() => { localStorage.clear(); sessionStorage.clear(); });
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Trip brief' })).toBeVisible();
}

export async function overflow(page: Page) {
  return page.evaluate(() => ({ scrollWidth: document.documentElement.scrollWidth, innerWidth: window.innerWidth }));
}

export const money = (s: string | null) => Number((s ?? '').replace(/[^0-9.]/g, ''));
