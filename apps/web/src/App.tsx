import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ApiError, NetworkError, api, type TripHandle } from './api/client';
import { orderedEvents, terminalOf } from './api/timeline';
import type { Selection, Variant, VariantsResponse } from './api/types';
import { useRunStream } from './api/useRunStream';
import { Compare } from './components/Compare';
import { Inspector } from './components/Inspector';
import { Itinerary } from './components/Itinerary';
import { OfferTable } from './components/OfferTable';
import { PolicyQA } from './components/PolicyQA';
import { SavedPlan } from './components/SavedPlan';
import { TripBriefForm } from './components/TripBriefForm';
import { DEFAULT_FORM, mapBriefErrors, toWire, type BriefForm, type MappedErrors } from './lib/brief';
import { majorToMinor } from './lib/format';

interface Session { tripId: string | null; etag: string | null; revision: number; runId: string | null; budgetMinor: number | null }
const SESSION_KEY = 'tp.session.v1';
const FORM_KEY = 'tp.brief.v1';
const NO_ERRORS: MappedErrors = { fields: {}, form: [] };

function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

const NAV = [
  ['brief', 'Trip brief'],
  ['status', 'How it’s made'],
  ['compare', 'Compare'],
  ['offers', 'Offers'],
  ['itinerary', 'Itinerary'],
  ['fineprint', 'Fine print'],
  ['saved', 'Saved plan'],
] as const;

export function App() {
  const [form, setForm] = useState<BriefForm>(() => load(FORM_KEY, DEFAULT_FORM));
  const [session, setSession] = useState<Session>(() =>
    load(SESSION_KEY, { tripId: null, etag: null, revision: 0, runId: null, budgetMinor: null }));
  const [errors, setErrors] = useState<MappedErrors>(NO_ERRORS);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState('');
  const [variants, setVariants] = useState<VariantsResponse | null>(null);
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [savedVariant, setSavedVariant] = useState<Variant | null>(null);
  const [saving, setSaving] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [reloadedAt, setReloadedAt] = useState<string | null>(null);
  const [reloading, setReloading] = useState(false);
  const budgetRef = useRef<HTMLInputElement>(null);
  const summaryRef = useRef<HTMLDivElement>(null);

  const { timeline, connection } = useRunStream(session.runId);
  const terminal = useMemo(() => terminalOf(orderedEvents(timeline)), [timeline]);

  useEffect(() => { localStorage.setItem(FORM_KEY, JSON.stringify(form)); }, [form]);
  useEffect(() => { localStorage.setItem(SESSION_KEY, JSON.stringify(session)); }, [session]);
  useEffect(() => { if (errors !== NO_ERRORS && (errors.form.length || Object.keys(errors.fields).length)) summaryRef.current?.focus(); }, [errors]);

  // Load the result once the run completes (also after a reload of a completed run).
  useEffect(() => {
    if (!session.runId || timeline.runId !== session.runId || terminal?.state !== 'completed') return;
    let alive = true;
    const runId = session.runId;
    const get = async (tries = 0): Promise<void> => {
      try {
        const data = await api.getVariants(runId);
        if (!alive) return;
        setVariants(data);
        setFocusedId((f) => (f && data.variants.some((v) => v.variant_id === f) ? f : data.variants[0]?.variant_id ?? null));
      } catch (err) {
        // Retry while the result is still being committed, and across a transient network drop
        // (the run can complete just as the connection blips; the compare view must still load).
        const transient = (err instanceof ApiError && err.code === 'pending') || err instanceof NetworkError;
        if (alive && transient && tries < 30) {
          await new Promise((r) => setTimeout(r, 1000));
          return get(tries + 1);
        }
      }
    };
    void get();
    return () => { alive = false; };
  }, [session.runId, timeline.runId, terminal?.state]);

  const resolveSavedVariant = useCallback(async (sel: Selection | null, current: VariantsResponse | null) => {
    if (!sel) return setSavedVariant(null);
    if (sel.variant) return setSavedVariant(sel.variant); // GET returns the saved snapshot
    const local = current?.run_id === sel.run_id ? current.variants.find((v) => v.variant_id === sel.variant_id) : undefined;
    if (local) return setSavedVariant(local);
    try {
      const other = await api.getVariants(sel.run_id);
      setSavedVariant(other.variants.find((v) => v.variant_id === sel.variant_id) ?? null);
    } catch {
      setSavedVariant(null);
    }
  }, []);

  const reloadSelection = useCallback(async (announceIt: boolean) => {
    if (!session.tripId) return;
    setReloading(true);
    setSaveError(null);
    try {
      const sel = await api.getSelection(session.tripId);
      setSelection(sel);
      if (announceIt) setReloadedAt(new Date().toISOString());
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) setSession((s) => ({ ...s, tripId: null, etag: null, revision: 0, runId: null }));
      else setSaveError('Could not reload the saved plan. Check your connection and try again.');
    } finally {
      setReloading(false);
    }
  }, [session.tripId]);

  useEffect(() => { void reloadSelection(false); }, [reloadSelection]);
  useEffect(() => { void resolveSavedVariant(selection, variants); }, [selection, variants, resolveSavedVariant]);

  async function submitBrief() {
    setBusy(true);
    setErrors(NO_ERRORS);
    const wire = toWire(form);
    try {
      let trip: TripHandle;
      if (session.tripId && session.etag) {
        try {
          trip = await api.patchTrip(session.tripId, session.etag, wire);
        } catch (err) {
          if (err instanceof ApiError && (err.status === 404 || err.status === 412)) trip = await api.createTrip(wire);
          else throw err;
        }
      } else {
        trip = await api.createTrip(wire);
      }
      const run = await api.createRun(trip.trip_id, trip.revision);
      setVariants(null);
      setFocusedId(null);
      setSession({ tripId: trip.trip_id, etag: trip.etag, revision: trip.revision, runId: run.run_id, budgetMinor: wire.budget.minor });
      setStatus('Planning started. Follow progress in “How this plan is being made”.');
      document.getElementById('status')?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'start' });
    } catch (err) {
      if (err instanceof ApiError) setErrors(mapBriefErrors(err.errors, form.dateMode));
      else if (err instanceof NetworkError) setErrors({ fields: {}, form: ['The planner is unreachable. Your entries are kept; try again.'] });
      else setErrors({ fields: {}, form: ['Something went wrong. Your entries are kept; try again.'] });
    } finally {
      setBusy(false);
    }
  }

  async function select(v: Variant) {
    if (!session.tripId || !variants) return;
    setSaving(v.variant_id);
    setSaveError(null);
    try {
      const sel = await api.putSelection(session.tripId, { run_id: variants.run_id, variant_id: v.variant_id, expected_revision: selection?.revision ?? 0 });
      setSelection({ ...sel, variant: v });
      setStatus(`Saved ${v.label.replace('_', ' ')} plan as revision ${sel.revision}.`);
    } catch (err) {
      if (err instanceof ApiError && err.isStale) {
        setSaveError('The saved plan changed elsewhere (stale revision). We reloaded the latest saved plan; choose again to replace it.');
        await reloadSelection(false);
      } else if (err instanceof ApiError && err.code === 'offer_expired') {
        setSaveError('A quote in this plan has expired. Re-run the brief to refresh prices, then select again.');
      } else if (err instanceof ApiError && err.code === 'invalid_request') {
        setSaveError('This plan cannot be saved (for example, it is over your cash cap). Edit the budget and re-run.');
      } else {
        setSaveError(err instanceof ApiError ? `Could not save (${err.code}).` : 'Could not save. Try again.');
      }
    } finally {
      setSaving(null);
    }
  }

  async function cancel() {
    if (!session.runId) return;
    try { await api.cancelRun(session.runId); } catch { /* the stream shows the terminal state */ }
  }

  function editBudget() {
    const el = budgetRef.current;
    el?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'center' });
    el?.focus({ preventScroll: true });
    el?.select();
  }

  const view = (v: Variant) => {
    setFocusedId(v.variant_id);
    document.getElementById('itinerary')?.scrollIntoView({ behavior: 'auto', block: 'start' });
  };

  const budgetMinor = session.budgetMinor ?? majorToMinor(form.budget);
  const ready = variants && session.runId;

  return (
    <>
      <a className="skip" href="#main">Skip to content</a>
      <header className="top">
        <div className="brand">
          <svg className="sigil" viewBox="0 0 40 40" aria-hidden="true">
            <path d="M6 32 L6 18 L12 18 L12 10 L18 10 L18 4 L22 4 L22 10 L28 10 L28 16 L34 16 L34 32 Z" />
            <circle cx="30" cy="9" r="3" />
          </svg>
          <div>
            <p className="eyebrow">Travel Planner</p>
            <h1>NYC family weekend</h1>
          </div>
          {import.meta.env.VITE_MOCK === '1' && <span className="pill mock" title="Mock Service Worker serves the worked case">Mock API</span>}
        </div>
        <nav aria-label="Sections">
          <ul>{NAV.map(([id, label]) => <li key={id}><a href={`#${id}`}>{label}</a></li>)}</ul>
        </nav>
      </header>
      <p className="sr-only" aria-live="polite">{status}</p>
      <main id="main">
        <section id="brief" className="panel" aria-labelledby="brief-h" style={{ ['--i' as string]: 0 }}>
          <h2 id="brief-h">Trip brief</h2>
          <TripBriefForm value={form} onChange={setForm} onSubmit={() => void submitBrief()} busy={busy} errors={errors}
            hasTrip={!!session.tripId} budgetRef={budgetRef} summaryRef={summaryRef} />
        </section>

        <section id="status" className="panel" aria-labelledby="status-h" style={{ ['--i' as string]: 1 }}>
          <h2 id="status-h">How this plan is being made</h2>
          <Inspector runId={session.runId} timeline={timeline} connection={connection} onCancel={() => void cancel()}
            onRetry={() => void submitBrief()} plansFound={variants?.variants.length ?? null} />
        </section>

        <section id="compare" className="panel" aria-labelledby="compare-h">
          <h2 id="compare-h">Compare plans</h2>
          {ready ? (
            <Compare data={variants} budgetMinor={budgetMinor} selection={selection} focusedId={focusedId} saving={saving}
              onSelect={(v) => void select(v)} onView={view} onEditBudget={editBudget} />
          ) : <p className="empty">Plans appear here when the run completes.</p>}
          {saveError && <p className="field-error" role="alert">{saveError}</p>}
        </section>

        <section id="offers" className="panel" aria-labelledby="offers-h">
          <h2 id="offers-h">Offers</h2>
          {ready ? <OfferTable variants={variants.variants} /> : <p className="empty">Offers appear with the plans.</p>}
        </section>

        <section id="itinerary" className="panel" aria-labelledby="itinerary-h">
          <h2 id="itinerary-h">Daily itinerary</h2>
          {ready ? <Itinerary variants={variants.variants} focusedId={focusedId} onFocus={setFocusedId} /> : <p className="empty">Each day appears as a timed table.</p>}
        </section>

        <section id="fineprint" className="panel" aria-labelledby="fineprint-h">
          <h2 id="fineprint-h">Fine print Q&amp;A</h2>
          {ready ? <PolicyQA runId={session.runId!} variants={variants.variants} /> : <p className="empty">Ask about a fare or rate once plans are ready.</p>}
        </section>

        <section id="saved" className="panel" aria-labelledby="saved-h">
          <h2 id="saved-h">Saved plan</h2>
          <SavedPlan selection={selection} variant={savedVariant} reloadedAt={reloadedAt} error={null} busy={reloading}
            onReload={() => void reloadSelection(true)} />
        </section>
      </main>
      <footer className="foot"><p>Fictional fixture offers · prices in USD for the whole party · times in New York.</p></footer>
    </>
  );
}
