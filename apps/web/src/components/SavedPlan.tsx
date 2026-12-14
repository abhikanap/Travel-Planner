import type { Selection, Variant } from '../api/types';
import { COST_TYPE_TEXT, VARIANT_LABEL_TEXT, formatClock, formatInstantInZone, formatMoney } from '../lib/format';

interface Props {
  selection: Selection | null;
  variant: Variant | null;
  reloadedAt: string | null;
  error: string | null;
  busy: boolean;
  onReload: () => void;
}

export function SavedPlan({ selection, variant, reloadedAt, error, busy, onReload }: Props) {
  return (
    <div className="saved">
      {error && <p className="field-error" role="alert">{error}</p>}
      {selection ? (
        <article className="card saved-card">
          <header>
            <h3>{variant ? VARIANT_LABEL_TEXT[variant.label] : 'Saved plan'}</h3>
            <span className="pill state-completed">Revision {selection.revision}</span>
          </header>
          {variant && <p className="total">{formatMoney(variant.cash_total_minor, variant.currency)}</p>}
          {variant && variant.holds_total_minor > 0 && (
            <p className="hold">Refundable hold {formatMoney(variant.holds_total_minor, variant.currency)} — not in cash total</p>
          )}
          {selection.expired_offer_ids && selection.expired_offer_ids.length > 0 && (
            <p className="field-error">Quotes expired since saving: <span className="mono">{selection.expired_offer_ids.join(', ')}</span>. Re-run to refresh prices; this saved snapshot keeps its original amounts.</p>
          )}
          <dl className="kv">
            {selection.saved_at && (<><dt>Saved</dt><dd>{formatInstantInZone(selection.saved_at, 'America/New_York')}</dd></>)}
            <dt>Variant</dt><dd className="mono">{selection.variant_id}</dd>
            <dt>Run</dt><dd className="mono">{selection.run_id}</dd>
            <dt>Trip</dt><dd className="mono">{selection.trip_id}</dd>
          </dl>
          {variant && (
            <>
              <h4>Bookings to make</h4>
              <ul className="bookings">
                {variant.cost_lines.map((l) => (
                  <li key={l.line_id}>
                    <span>{COST_TYPE_TEXT[l.type]} · {l.title}{selection.expired_offer_ids?.includes(l.offer_id) ? ' · quote expired' : ''}</span>
                    <span className="muted">{formatMoney(l.party_total_minor, l.currency)}{!l.included_in_cash ? ' (hold)' : ''}</span>
                    {l.supplier_url && <a href={l.supplier_url} target="_blank" rel="noopener noreferrer" aria-label={`Book ${l.title} with supplier (opens in a new tab)`}>Book ↗</a>}
                  </li>
                ))}
              </ul>
            </>
          )}
        </article>
      ) : (
        <p className="empty">Nothing saved yet. Choose a plan in Compare and select it.</p>
      )}
      <div className="actions">
        <button type="button" className="btn" onClick={onReload} disabled={busy}>{busy ? 'Reloading…' : 'Reload saved plan'}</button>
        {reloadedAt && <span className="muted small" role="status">Reloaded from the server at {formatClock(reloadedAt)}.</span>}
      </div>
    </div>
  );
}
