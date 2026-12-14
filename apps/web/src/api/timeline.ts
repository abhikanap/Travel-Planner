import { STAGES, type RunEvent, type Stage } from './types';

/**
 * Reducer state for one run's lifecycle events, keyed by seq.
 * Each event is applied once; `cursor` is the highest seq such that 1..cursor are all present,
 * which is the resume point for polling and the value the stream treats as "last accepted".
 */
export interface Timeline {
  runId: string | null;
  bySeq: Record<number, RunEvent>;
  cursor: number;
  maxSeq: number;
}

export const emptyTimeline = (runId: string | null = null): Timeline => ({ runId, bySeq: {}, cursor: 0, maxSeq: 0 });

export function applyEvents(state: Timeline, events: RunEvent[]): Timeline {
  let changed = false;
  const bySeq = { ...state.bySeq };
  let maxSeq = state.maxSeq;
  for (const e of events) {
    if (!e || typeof e.seq !== 'number' || e.seq < 1) continue;
    if (state.runId && e.run_id !== state.runId) continue; // foreign run: ignore
    if (bySeq[e.seq]) continue; // duplicate: already applied once
    bySeq[e.seq] = e;
    if (e.seq > maxSeq) maxSeq = e.seq;
    changed = true;
  }
  if (!changed) return state;
  let cursor = state.cursor;
  while (bySeq[cursor + 1]) cursor += 1;
  return { runId: state.runId, bySeq, cursor, maxSeq };
}

/** Sequence numbers known to be missing (between the contiguous cursor and the highest seen). */
export function missingSeqs(state: Timeline): number[] {
  const out: number[] = [];
  for (let s = state.cursor + 1; s < state.maxSeq; s++) if (!state.bySeq[s]) out.push(s);
  return out;
}

export function hasGap(state: Timeline): boolean {
  return state.maxSeq > state.cursor;
}

/** Events in seq order (only the contiguous prefix is shown to avoid presenting out-of-order history). */
export function orderedEvents(state: Timeline, contiguousOnly = true): RunEvent[] {
  const limit = contiguousOnly ? state.cursor : state.maxSeq;
  const out: RunEvent[] = [];
  for (let s = 1; s <= limit; s++) if (state.bySeq[s]) out.push(state.bySeq[s]);
  return out;
}

export type TerminalState = 'completed' | 'failed' | 'canceled';

export function terminalOf(events: RunEvent[]): { state: TerminalState; event: RunEvent } | null {
  for (let i = events.length - 1; i >= 0; i--) {
    const e = events[i];
    if (e.kind === 'run_completed') return { state: 'completed', event: e };
    if (e.kind === 'run_failed') return { state: 'failed', event: e };
    if (e.kind === 'run_canceled') return { state: 'canceled', event: e };
  }
  return null;
}

export function isTerminal(state: Timeline): boolean {
  return terminalOf(orderedEvents(state)) !== null;
}

// Contract outcomes: passed | failed | partial | retrying | skipped | fallback | canceled | completed.
const FAILURE = /fail|error|timeout|reject|interrupt|retry|throttl|unavailable|cancel/i;
export const isFailureOutcome = (o: string | null | undefined) => !!o && FAILURE.test(o);

export type StageStatus = 'pending' | 'active' | 'passed' | 'failed' | 'stopped';

export interface ToolView {
  name: string;
  tries: RunEvent[];
  outcome: string | null;
  durationMs: number | null;
}

export interface AttemptView {
  attempt: number;
  status: StageStatus;
  started: RunEvent | null;
  finished: RunEvent | null;
  tools: ToolView[];
}

export interface StageView {
  stage: Stage;
  status: StageStatus;
  attempts: AttemptView[];
  current: AttemptView | null;
  /** Earlier attempts that did not finish successfully (retries grouped under this stage). */
  retries: AttemptView[];
  startedAt: string | null;
  finishedAt: string | null;
  durationMs: number | null;
  counts: Record<string, number> | null;
  reasonCode: string | null;
  outcome: string | null;
  evidenceIds: string[];
}

function groupTools(events: RunEvent[]): ToolView[] {
  const map = new Map<string, RunEvent[]>();
  for (const e of events) {
    const name = e.tool ?? e.parent_span ?? e.reason_code ?? `tool ${e.seq}`;
    const list = map.get(name) ?? [];
    list.push(e);
    map.set(name, list);
  }
  return [...map.entries()].map(([name, tries]) => {
    const last = tries[tries.length - 1];
    return { name, tries, outcome: last.outcome ?? null, durationMs: last.duration_ms ?? null };
  });
}

/** Derive the inspector rows (one per stage, in pipeline order) from ordered events. */
export function deriveStages(events: RunEvent[]): StageView[] {
  const terminal = terminalOf(events);
  return STAGES.map((stage) => {
    const own = events.filter((e) => e.stage === stage && e.kind !== 'run_queued' && !e.kind.startsWith('run_'));
    const attemptNos = [...new Set(own.map((e) => e.attempt))].sort((a, b) => a - b);
    const attempts: AttemptView[] = attemptNos.map((n) => {
      const evs = own.filter((e) => e.attempt === n);
      const started = evs.find((e) => e.kind === 'stage_started') ?? null;
      const finished = evs.find((e) => e.kind === 'stage_finished') ?? null;
      let status: StageStatus;
      if (finished) status = isFailureOutcome(finished.outcome) ? 'failed' : 'passed';
      else if (started || evs.length) status = terminal ? 'stopped' : 'active';
      else status = 'pending';
      return { attempt: n, status, started, finished, tools: groupTools(evs.filter((e) => e.kind === 'tool_finished')) };
    });
    // A later attempt supersedes earlier ones; an earlier attempt that was not finished is "stopped".
    for (let i = 0; i < attempts.length - 1; i++) if (attempts[i].status === 'active') attempts[i].status = 'stopped';
    const current = attempts[attempts.length - 1] ?? null;
    const retries = attempts.slice(0, -1);
    const fin = current?.finished ?? null;
    return {
      stage,
      status: current?.status ?? 'pending',
      attempts,
      current,
      retries,
      startedAt: attempts[0]?.started?.at ?? current?.tools[0]?.tries[0]?.at ?? null,
      finishedAt: fin?.at ?? null,
      durationMs: fin?.duration_ms ?? null,
      counts: fin?.counts ?? null,
      reasonCode: fin?.reason_code ?? null,
      outcome: fin?.outcome ?? null,
      evidenceIds: [...new Set(own.flatMap((e) => e.evidence_ids ?? []))],
    };
  });
}

export const STAGE_TITLES: Record<Stage, string> = {
  brief: 'Brief checked',
  research: 'Research',
  eligibility: 'Eligibility',
  scheduling: 'Scheduling',
  model_proposal: 'Model proposal',
  validation: 'Validation',
  publication: 'Publication',
};

/** One short sentence for the polite live region. */
export function announce(e: RunEvent | undefined): string {
  if (!e) return '';
  const title = e.stage ? STAGE_TITLES[e.stage] : 'Run';
  switch (e.kind) {
    case 'run_queued':
      return 'Plan request queued.';
    case 'stage_started':
      return `${title} started${e.attempt > 1 ? `, attempt ${e.attempt}` : ''}.`;
    case 'stage_finished':
      return `${title} finished: ${e.outcome ?? 'done'}.`;
    case 'run_completed':
      return 'Planning completed. Plans are ready to compare.';
    case 'run_failed':
      return `Planning failed${e.reason_code ? `: ${e.reason_code.replace(/_/g, ' ')}` : ''}.`;
    case 'run_canceled':
      return 'Planning canceled.';
    default:
      return '';
  }
}

/** Latest event that deserves an announcement (stage transitions and terminal events only). */
export function latestAnnounceable(events: RunEvent[]): RunEvent | undefined {
  for (let i = events.length - 1; i >= 0; i--) if (events[i].kind !== 'tool_finished') return events[i];
  return undefined;
}
