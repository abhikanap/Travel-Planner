import { describe, expect, it } from 'vitest';
import { applyEvents, deriveStages, emptyTimeline, hasGap, isTerminal, missingSeqs, orderedEvents, announce } from '../api/timeline';
import { RUN, ev } from './fixtures';

describe('event reducer keyed by seq', () => {
  it('applies each event once (duplicates dropped)', () => {
    let t = emptyTimeline(RUN);
    t = applyEvents(t, [ev(1, 'run_queued'), ev(2, 'stage_started', { stage: 'brief' })]);
    const again = applyEvents(t, [ev(2, 'stage_started', { stage: 'brief' }), ev(1, 'run_queued')]);
    expect(again).toBe(t); // unchanged reference: nothing applied
    expect(orderedEvents(again).map((e) => e.seq)).toEqual([1, 2]);
  });

  it('orders out-of-order delivery by seq', () => {
    const t = applyEvents(emptyTimeline(RUN), [ev(3, 'stage_finished', { stage: 'brief', outcome: 'passed' }), ev(1, 'run_queued'), ev(2, 'stage_started', { stage: 'brief' })]);
    expect(orderedEvents(t).map((e) => e.seq)).toEqual([1, 2, 3]);
    expect(t.cursor).toBe(3);
  });

  it('detects gaps and keeps the cursor at the last contiguous seq', () => {
    let t = applyEvents(emptyTimeline(RUN), [ev(1, 'run_queued'), ev(2, 'stage_started', { stage: 'brief' }), ev(5, 'stage_started', { stage: 'research' })]);
    expect(hasGap(t)).toBe(true);
    expect(missingSeqs(t)).toEqual([3, 4]);
    expect(t.cursor).toBe(2);
    expect(orderedEvents(t).map((e) => e.seq)).toEqual([1, 2]); // never show history past a hole
    t = applyEvents(t, [ev(3, 'stage_finished', { stage: 'brief', outcome: 'passed' }), ev(4, 'stage_started', { stage: 'research' })]);
    expect(hasGap(t)).toBe(false);
    expect(t.cursor).toBe(5);
  });

  it('ignores events of another run', () => {
    const t = applyEvents(emptyTimeline(RUN), [{ ...ev(1, 'run_queued'), run_id: 'other' }]);
    expect(t.cursor).toBe(0);
  });

  it('derives stage rows, groups tool retries and later attempts under the stage', () => {
    const t = applyEvents(emptyTimeline(RUN), [
      ev(1, 'run_queued', { attempt: 0 }),
      ev(2, 'stage_started', { stage: 'research' }),
      ev(3, 'tool_finished', { stage: 'research', tool: 'policies.fetch', outcome: 'retrying', reason_code: 'provider_timeout' }),
      ev(4, 'tool_finished', { stage: 'research', tool: 'policies.fetch', outcome: 'passed' }),
      ev(5, 'stage_started', { stage: 'research', attempt: 2 }),
      ev(6, 'stage_finished', { stage: 'research', attempt: 2, outcome: 'passed', duration_ms: 900, counts: { offers: 9 } }),
      ev(7, 'stage_started', { stage: 'eligibility', attempt: 2 }),
    ]);
    const stages = deriveStages(orderedEvents(t));
    const research = stages.find((s) => s.stage === 'research')!;
    expect(research.status).toBe('passed');
    expect(research.retries).toHaveLength(1);
    expect(research.retries[0].status).toBe('stopped');
    expect(research.attempts[0].tools[0].tries.map((x) => x.outcome)).toEqual(['retrying', 'passed']);
    expect(research.counts).toEqual({ offers: 9 });
    expect(stages.find((s) => s.stage === 'eligibility')!.status).toBe('active');
    expect(stages.find((s) => s.stage === 'publication')!.status).toBe('pending');
    expect(isTerminal(t)).toBe(false);
  });

  it('recognises terminal events and announces transitions', () => {
    const t = applyEvents(emptyTimeline(RUN), [ev(1, 'run_queued'), ev(2, 'run_completed', { outcome: 'completed' })]);
    expect(isTerminal(t)).toBe(true);
    expect(announce(ev(3, 'stage_started', { stage: 'model_proposal' }))).toBe('Model proposal started.');
  });
});
