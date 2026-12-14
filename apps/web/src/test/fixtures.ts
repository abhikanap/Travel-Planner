import type { RunEvent } from '../api/types';

export const RUN = '00000000-0000-4000-8000-000000000001';

export function ev(seq: number, kind: RunEvent['kind'], extra: Partial<RunEvent> = {}): RunEvent {
  return {
    run_id: RUN, seq, version: 1, kind, stage: null, attempt: 1,
    at: new Date(Date.UTC(2026, 11, 13, 20, 0, seq)).toISOString(),
    duration_ms: null, outcome: null, counts: {}, reason_code: null, evidence_ids: [], ...extra,
  };
}
