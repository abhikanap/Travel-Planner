import { describe, expect, it } from 'vitest';
import { followRun, type ConnectionState } from '../api/stream';
import { orderedEvents, type Timeline } from '../api/timeline';
import type { EventPage } from '../api/types';
import { RUN, ev } from './fixtures';

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('followRun polling fallback', () => {
  it('falls back to polling, dedupes, fills gaps and stops at the terminal event', async () => {
    const calls: number[] = [];
    const pages: Record<number, EventPage> = {
      0: { events: [ev(1, 'run_queued'), ev(2, 'stage_started', { stage: 'brief' }), ev(4, 'stage_started', { stage: 'research' })], next_after: 4 },
      2: { events: [ev(3, 'stage_finished', { stage: 'brief', outcome: 'passed' }), ev(4, 'stage_started', { stage: 'research' })], next_after: 4 },
      4: { events: [ev(4, 'stage_started', { stage: 'research' }), ev(5, 'run_completed', { outcome: 'completed' })], next_after: 5 },
    };
    let last: Timeline | null = null;
    const modes: ConnectionState['mode'][] = [];
    const stop = followRun(RUN, {
      eventSourceFactory: null, // no EventSource → polling
      fetchPage: async (_id, after) => { calls.push(after); return pages[after] ?? { events: [], next_after: after }; },
      sleep: async () => { await tick(); },
      onTimeline: (t) => { last = t; },
      onConnection: (c) => modes.push(c.mode),
    });
    for (let i = 0; i < 20 && !(last && orderedEvents(last).length === 5); i++) await tick();
    stop();
    expect(orderedEvents(last!).map((e) => e.seq)).toEqual([1, 2, 3, 4, 5]);
    expect(calls).toContain(2); // gap after seq 2 fetched from the contiguous cursor
    expect(modes[modes.length - 1]).toBe('closed');
  });

  it('shows reconnecting when the stream errors and resumes from the last accepted seq', async () => {
    const handlers: { onerror?: () => void } = {};
    const fake = { close() {}, addEventListener() {}, set onerror(f: () => void) { handlers.onerror = f; }, set onopen(_f: unknown) {}, set onmessage(_f: unknown) {} };
    const modes: string[] = [];
    const afters: number[] = [];
    const stop = followRun(RUN, {
      eventSourceFactory: () => fake as unknown as EventSource,
      fetchPage: async (_id, after) => { afters.push(after); throw new Error('offline'); },
      sleep: () => new Promise(() => {}), // park after the first poll
      onTimeline: () => {},
      onConnection: (c) => modes.push(c.mode),
    });
    handlers.onerror!();
    await tick(); await tick();
    stop();
    expect(modes).toContain('reconnecting');
    expect(afters[0]).toBe(0);
  });
});
