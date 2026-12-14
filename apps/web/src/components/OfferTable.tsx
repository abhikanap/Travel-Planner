import type { CostLine, Variant } from '../api/types';
import { COST_TYPE_TEXT, PRICE_LABEL_TEXT, formatInstantInZone, formatMoney } from '../lib/format';
import { collectOffers, sortOffers, splitVerified } from '../lib/offers';

export function OfferTable({ variants }: { variants: Variant[] }) {
  const { verified, unverified } = splitVerified(sortOffers(collectOffers(variants)));
  return (
    <div>
      <OffersTableView rows={verified} caption="Offers across these plans, one row per offer, sorted by party total" />
      {unverified.length > 0 && (
        <>
          <h3 className="sub">Unverified offers</h3>
          <p className="hint">Missing an expiry or supplier handoff, so not bookable from here.</p>
          <OffersTableView rows={unverified} caption="Unverified offers" />
        </>
      )}
    </div>
  );
}

export function OffersTableView({ rows, caption }: { rows: CostLine[]; caption: string }) {
  return (
    <table className="data offers">
      <caption className="sr-only">{caption}</caption>
      <thead>
        <tr><th scope="col">Type</th><th scope="col">Offer</th><th scope="col" className="num">Party total</th><th scope="col">Price label</th><th scope="col">Expires (local)</th><th scope="col">Supplier</th></tr>
      </thead>
      <tbody>
        {rows.map((l) => (
          <tr key={l.offer_id} data-offer={l.offer_id}>
            <td data-label="Type">{COST_TYPE_TEXT[l.type] ?? l.type}</td>
            <td data-label="Offer">
              <span className="offer-title">{l.title}</span>
              <span className="muted small mono"> {l.offer_id} · checked {formatInstantInZone(l.checked_at, l.local_zone)}</span>
            </td>
            <td data-label="Party total" className="num">
              {formatMoney(l.party_total_minor, l.currency)}
              {!l.included_in_cash && <span className="small muted block">not in cash total</span>}
            </td>
            <td data-label="Price label"><span className={`badge price-${l.price_label}`}>{PRICE_LABEL_TEXT[l.price_label]}</span></td>
            <td data-label="Expires (local)">
              {l.expires_at ? (
                <>
                  {l.price_label === 'estimate' && <span className="small muted block">Review by (estimate expiry)</span>}
                  {formatInstantInZone(l.expires_at, l.local_zone)}
                  <span className="small muted block">{l.local_zone}</span>
                </>
              ) : <span className="muted">No expiry given</span>}
            </td>
            <td data-label="Supplier">
              {l.supplier_url ? (
                <a href={l.supplier_url} target="_blank" rel="noopener noreferrer" aria-label={`Open supplier page for ${l.title} (opens in a new tab)`}>
                  Open supplier ↗
                </a>
              ) : <span className="muted">No handoff</span>}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
