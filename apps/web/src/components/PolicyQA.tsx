import { useId, useState, type FormEvent } from 'react';
import { ApiError, api } from '../api/client';
import type { PolicyAnswer, Variant } from '../api/types';
import { COST_TYPE_TEXT, formatCivil, formatMoney, humanize } from '../lib/format';
import { collectOffers } from '../lib/offers';

const STATUS_TEXT = { supported: 'Supported', unknown: 'Unknown', conflict: 'Unknown', needs_input: 'Needs input' } as const;

/** Client wording for stable policy reason codes; unknown codes are humanized. */
export const POLICY_REASON_TEXT: Record<string, string> = {
  no_terms_for_rate: 'No cancellation terms are attached to this rate, so the cost cannot be stated.',
  no_terms_for_offer: 'No fare or rate rules were captured for this offer.',
  conflicting_terms: 'The captured terms contradict each other.',
  scenario_time_required: 'Enter when you would cancel (New York time).',
  rate_class_required: 'Choose which rate class applies.',
  at_or_after_cutoff: 'Your time is at or after the cutoff.',
  before_cutoff: 'Your time is before the cutoff.',
};
export const reasonText = (code: string) => POLICY_REASON_TEXT[code] ?? humanize(code);

export function PolicyQA({ runId, variants }: { runId: string; variants: Variant[] }) {
  const uid = useId();
  const offers = collectOffers(variants).filter((l) => l.type === 'lodging' || l.type === 'transport');
  const [offerId, setOfferId] = useState(offers.find((o) => o.included_in_cash && o.offer_id.includes('flex'))?.offer_id ?? offers[0]?.offer_id ?? '');
  const [question, setQuestion] = useState('What would it cost to cancel on Friday?');
  const [when, setWhen] = useState('2027-01-15T18:00');
  const [answer, setAnswer] = useState<PolicyAnswer | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function ask(e?: FormEvent, override?: string) {
    e?.preventDefault();
    const t = override ?? when;
    if (override) setWhen(override);
    setBusy(true);
    setError(null);
    try {
      setAnswer(await api.askPolicy(runId, { offer_id: offerId, question, scenario_time_local: t || null }));
    } catch (err) {
      setAnswer(null);
      setError(err instanceof ApiError ? `${err.status === 503 ? 'The answer service is unavailable right now.' : 'Could not answer.'} (${err.code})` : 'Network unavailable. Try again.');
    } finally {
      setBusy(false);
    }
  }

  if (!offers.length) return <p className="empty">No fares or rates to ask about yet.</p>;

  return (
    <div className="policy">
      <form className="policy-form" onSubmit={(e) => void ask(e)}>
        <div className="field">
          <label htmlFor={`${uid}-offer`}>Fare or rate</label>
          <select id={`${uid}-offer`} value={offerId} onChange={(e) => { setOfferId(e.target.value); setAnswer(null); }}>
            {offers.map((o) => (
              <option key={o.offer_id} value={o.offer_id}>
                {COST_TYPE_TEXT[o.type]} · {o.title} · {formatMoney(o.party_total_minor, o.currency)}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <label htmlFor={`${uid}-q`}>Your question</label>
          <textarea id={`${uid}-q`} rows={2} value={question} onChange={(e) => setQuestion(e.target.value)} />
        </div>
        <div className="field">
          <label htmlFor={`${uid}-when`}>When would you act? (New York time)</label>
          <input id={`${uid}-when`} type="datetime-local" value={when} onChange={(e) => setWhen(e.target.value)} aria-describedby={`${uid}-when-hint`} />
          <p className="hint" id={`${uid}-when-hint`}>Scenario time in America/New_York. Try one minute either side of a deadline.</p>
        </div>
        <div className="actions">
          <button type="submit" className="btn primary" disabled={busy || !offerId}>{busy ? 'Checking…' : 'Ask'}</button>
          <button type="button" className="btn ghost small" onClick={() => void ask(undefined, '2027-01-15T17:59')}>Try Fri 17:59</button>
          <button type="button" className="btn ghost small" onClick={() => void ask(undefined, '2027-01-15T18:00')}>Try Fri 18:00</button>
        </div>
      </form>
      <div aria-live="polite" className="policy-answer-region">
        {error && <p className="field-error" role="alert">{error}</p>}
        {answer && <PolicyAnswerView answer={answer} />}
      </div>
    </div>
  );
}

export function PolicyAnswerView({ answer }: { answer: PolicyAnswer }) {
  const unknown = answer.status === 'unknown' || answer.status === 'conflict';
  return (
    <article className={`card answer status-${answer.status}`}>
      <header>
        <span className={`pill ${answer.status === 'supported' ? 'state-completed' : unknown ? 'state-failed' : 'state-queued'}`}>{STATUS_TEXT[answer.status]}</span>
        {answer.penalty_minor != null && answer.currency && (
          <span className="answer-amount">{formatMoney(answer.penalty_minor, answer.currency)}</span>
        )}
      </header>
      <p className="answer-display">{answer.display}</p>
      {answer.quote && (
        <figure className="quote">
          <blockquote>{answer.quote}</blockquote>
          {answer.section && <figcaption>Section: <cite>{answer.section}</cite></figcaption>}
        </figure>
      )}
      {!answer.quote && answer.section && <p>Section: <cite>{answer.section}</cite></p>}
      {answer.cutoff_local && (
        <p className="deadline">Deadline: <strong>{formatCivil(answer.cutoff_local)}</strong> {answer.cutoff_zone === 'America/New_York' ? 'New York time' : ''} <span className="muted">({answer.cutoff_zone})</span></p>
      )}
      {(unknown || answer.status === 'needs_input') && answer.reason && (
        <p className="reason"><strong>{unknown ? 'Unknown' : 'Needs input'}:</strong> {reasonText(answer.reason)}{' '}
          <span className="muted mono small">({answer.reason})</span></p>
      )}
      {answer.status === 'supported' && answer.reason && <p className="muted small">{reasonText(answer.reason)}</p>}
      {answer.missing_inputs && answer.missing_inputs.length > 0 && (
        <p className="muted small">Missing: {answer.missing_inputs.map(humanize).join(', ')}</p>
      )}
      {answer.clause_ids.length > 0 && <p className="muted small mono">Clause {answer.clause_ids.join(', ')}</p>}
    </article>
  );
}
