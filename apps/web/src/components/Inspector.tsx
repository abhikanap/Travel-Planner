import { useEffect, useMemo, useState } from 'react';
import type { ConnectionState } from '../api/stream';
import {
  STAGE_TITLES,
  announce,
  deriveStages,
  latestAnnounceable,
  orderedEvents,
  terminalOf,
  type StageStatus,
  type StageView,
  type Timeline,
} from '../api/timeline';
import { formatClock, formatDurationMs, humanize } from '../lib/format';

interface Props {
  runId: string | null;
  timeline: Timeline;
  connection: ConnectionState;
  onCancel?: () => void;
  onRetry?: () => void;
  plansFound?: number | null;
}

const ICON: Record<StageStatus, { glyph: string; text: string }> = {
  pending: { glyph: '○', text: 'Waiting' },
  active: { glyph: '◐', text: 'In progress' },
  passed: { glyph: '✓', text: 'Passed' },
  failed: { glyph: '✕', text: 'Failed' },
  stopped: { glyph: '■', text: 'Stopped' },
};

function countsText(c: Record<string, number> | null | undefined): string {
  if (!c) return '';
  return Object.entries(c).map(([k, v]) => `${v} ${k.replace(/_/g, ' ')}`).join(' · ');
}

export function connectionText(c: ConnectionState): string {
  const last = c.lastEventAt ? `last event ${formatClock(c.lastEventAt)}` : 'no events yet';
  switch (c.mode) {
    case 'connecting': return `Connecting · ${last}`;
    case 'live': return `Live · ${last}`;
    case 'polling': return `Updating · ${last}`;
    case 'reconnecting': return `Reconnecting · ${last}`;
    case 'closed': return `Up to date · ${last}`;
  }
}

export function Inspector({ runId, timeline, connection, onCancel, onRetry, plansFound }: Props) {
  const events = useMemo(() => orderedEvents(timeline), [timeline]);
  const stages = useMemo(() => deriveStages(events), [events]);
  const terminal = terminalOf(events);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [now, setNow] = useState(() => Date.now());

  const running = !!runId && !terminal;
  useEffect(() => {
    if (!running) return;
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, [running]);

  const announcement = announce(latestAnnounceable(events));
  const first = events[0];
  const last = events[events.length - 1];
  const totalMs = first ? (terminal ? Date.parse(terminal.event.at) : Math.max(now, Date.parse(last.at))) - Date.parse(first.at) : null;
  const done = stages.filter((s) => s.status === 'passed').length;
  const pct = terminal?.state === 'completed' ? 100 : Math.round((done / stages.length) * 100);
  const state = terminal?.state ?? (events.length ? (stages.some((s) => s.status !== 'pending') ? 'running' : 'queued') : 'waiting');

  if (!runId) {
    return <p className="empty">Submit the trip brief to start a planning run. Each stage appears here as it happens.</p>;
  }

  return (
    <div className="inspector">
      <div className="inspector-head">
        <div>
          <span className={`pill state-${state}`}>{humanize(state)}</span>
          <span className="muted mono" title={runId}> run {runId.slice(0, 8)}</span>
        </div>
        <div className="inspector-meta">
          <span>{terminal ? 'Took' : 'Elapsed'} <strong>{formatDurationMs(totalMs)}</strong></span>
          <span className={`conn conn-${connection.mode}`}>{connectionText(connection)}</span>
          {running && onCancel && <button type="button" className="btn ghost small" onClick={onCancel}>Cancel run</button>}
        </div>
      </div>

      <div className={`progress ${running ? 'is-running' : ''} ${terminal ? `is-${terminal.state}` : ''}`}
        role="progressbar" aria-label="Planning progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
        <span style={{ width: `${pct}%` }} />
      </div>

      <p className="sr-only" aria-live="polite" aria-atomic="true">{announcement}</p>

      <ol className="stages">
        {stages.map((s, i) => (
          <StageRow key={s.stage} s={s} index={i} now={now} open={!!open[s.stage]}
            onToggle={() => setOpen((o) => ({ ...o, [s.stage]: !o[s.stage] }))} />
        ))}
      </ol>

      {terminal && (
        <div className={`terminal terminal-${terminal.state}`}>
          {terminal.state === 'completed' && (
            <p><strong>Completed.</strong> {plansFound != null ? `${plansFound} of 4 plans found. ` : ''}<a href="#compare">Compare plans</a></p>
          )}
          {terminal.state === 'failed' && (
            <p><strong>Planning failed</strong>{terminal.event.reason_code ? ` · ${humanize(terminal.event.reason_code)}` : ''}. Completed stages are kept.{' '}
              {onRetry && <button type="button" className="btn small" onClick={onRetry}>Try again</button>}</p>
          )}
          {terminal.state === 'canceled' && <p><strong>Canceled.</strong> Edit the brief to start a new run.</p>}
        </div>
      )}
    </div>
  );
}

function StageRow({ s, index, now, open, onToggle }: { s: StageView; index: number; now: number; open: boolean; onToggle: () => void }) {
  const icon = ICON[s.status];
  const panelId = `stage-panel-${s.stage}`;
  let timing = '';
  if (s.status === 'active' && s.startedAt) timing = `elapsed ${formatDurationMs(now - Date.parse(s.startedAt))}`;
  else if (s.durationMs != null) timing = formatDurationMs(s.durationMs);
  const counts = countsText(s.counts);
  const toolCount = s.current?.tools.length ?? 0;
  const expandable = s.status !== 'pending';
  return (
    <li className={`stage stage-${s.status}`} data-stage={s.stage} style={{ ['--i' as string]: index }}>
      <button type="button" className="stage-toggle" aria-expanded={expandable ? open : undefined} aria-controls={expandable ? panelId : undefined}
        onClick={onToggle} disabled={!expandable} aria-disabled={!expandable || undefined}>
        <span className="stage-icon" aria-hidden="true">{icon.glyph}</span>
        <span className="stage-title">{STAGE_TITLES[s.stage]}<span className="sr-only">, {icon.text}</span></span>
        <span className="stage-meta">
          {timing && <span>{timing}</span>}
          {counts && <span>{counts}</span>}
          {s.reasonCode && <span className="chip">{humanize(s.reasonCode)}</span>}
          {s.retries.length > 0 && <span className="chip warn">{s.retries.length} retr{s.retries.length === 1 ? 'y' : 'ies'}</span>}
          {toolCount > 0 && <span className="muted">{toolCount} tool{toolCount === 1 ? '' : 's'}</span>}
        </span>
        {expandable && <span className="chev" aria-hidden="true">{open ? '▾' : '▸'}</span>}
      </button>
      {expandable && open && (
        <div className="stage-panel" id={panelId}>
          <dl className="kv">
            <dt>Outcome</dt><dd>{s.outcome ?? icon.text}</dd>
            {s.startedAt && (<><dt>Started</dt><dd>{formatClock(s.startedAt)}</dd></>)}
            {s.finishedAt && (<><dt>Finished</dt><dd>{formatClock(s.finishedAt)}</dd></>)}
            {s.reasonCode && (<><dt>Reason</dt><dd className="mono">{s.reasonCode}</dd></>)}
            {s.evidenceIds.length > 0 && (<><dt>Evidence</dt><dd className="mono">{s.evidenceIds.join(', ')}</dd></>)}
          </dl>
          {s.attempts.map((a) => (
            <div key={a.attempt} className="attempt">
              {s.attempts.length > 1 && (
                <p className="attempt-title">Attempt {a.attempt} · {ICON[a.status].text}{a.finished?.reason_code ? ` · ${humanize(a.finished.reason_code)}` : ''}</p>
              )}
              {a.tools.length > 0 ? (
                <ul className="tools">
                  {a.tools.map((t) => (
                    <li key={t.name}>
                      <span className="mono">{t.name}</span>
                      <span>{t.outcome ?? 'done'}</span>
                      {t.durationMs != null && <span className="muted">{formatDurationMs(t.durationMs)}</span>}
                      {countsText(t.tries[t.tries.length - 1].counts) && <span className="muted">{countsText(t.tries[t.tries.length - 1].counts)}</span>}
                      {t.tries.length > 1 && (
                        <span className="chip warn">{t.tries.length} tries: {t.tries.map((x) => x.outcome ?? '?').join(' → ')}</span>
                      )}
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="muted small">No tool calls recorded for this stage.</p>
              )}
            </div>
          ))}
        </div>
      )}
    </li>
  );
}
