import { LABEL_ORDER, type MissingLabel, type Selection, type Variant, type VariantsResponse } from '../api/types';
import { VARIANT_LABEL_TEXT, formatMoney, humanize } from '../lib/format';
import { travelMinutes } from '../lib/offers';

interface Props {
  data: VariantsResponse;
  budgetMinor: number | null;
  selection: Selection | null;
  focusedId: string | null;
  saving: string | null;
  onSelect: (v: Variant) => void;
  onView: (v: Variant) => void;
  onEditBudget: () => void;
}

export function Compare({ data, budgetMinor, selection, focusedId, saving, onSelect, onView, onEditBudget }: Props) {
  const byLabel = new Map(data.variants.map((v) => [v.label, v]));
  const missing = new Map(data.missing_labels.map((m) => [m.label, m]));
  return (
    <div>
      <p className="compare-summary">
        <strong>{data.variants.length} of 4</strong> plans found
        {data.model && <span className="muted"> · model {data.model.profile} · {data.model.outcome}</span>}
      </p>
      {data.warnings.length > 0 && <ul className="warnings">{data.warnings.map((w, i) => <li key={`${w.code}-${i}`}>{w.message}</li>)}</ul>}
      <div className="cards">
        {LABEL_ORDER.map((label, i) => {
          const v = byLabel.get(label);
          if (v) return <VariantCard key={label} v={v} index={i} budgetMinor={budgetMinor} selection={selection}
            focused={focusedId === v.variant_id} saving={saving === v.variant_id} onSelect={onSelect} onView={onView} />;
          return <MissingCard key={label} label={label} m={missing.get(label)} index={i} onEditBudget={onEditBudget} />;
        })}
      </div>
    </div>
  );
}

function VariantCard({ v, index, budgetMinor, selection, focused, saving, onSelect, onView }: {
  v: Variant; index: number; budgetMinor: number | null; selection: Selection | null; focused: boolean; saving: boolean;
  onSelect: (v: Variant) => void; onView: (v: Variant) => void;
}) {
  const overCap = budgetMinor != null && v.cash_total_minor > budgetMinor;
  const selected = selection?.variant_id === v.variant_id;
  const reasonId = `cap-${v.variant_id}`;
  const travel = travelMinutes(v);
  const visits = v.days.flatMap((d) => d.rows).filter((r) => r.kind === 'visit' || r.kind === 'meal').length;
  return (
    <article className={`card variant label-${v.label} ${selected ? 'is-selected' : ''} ${focused ? 'is-focused' : ''}`}
      style={{ ['--i' as string]: index }} aria-labelledby={`h-${v.variant_id}`}>
      <header>
        <h3 id={`h-${v.variant_id}`}>{VARIANT_LABEL_TEXT[v.label]}</h3>
        {selected && <span className="pill state-completed">Saved · rev {selection?.revision}</span>}
      </header>
      <p className="total" data-testid={`total-${v.label}`}>{formatMoney(v.cash_total_minor, v.currency)}</p>
      <p className="muted small">Cash total for the whole party</p>
      {v.holds_total_minor > 0 && (
        <p className="hold">Refundable hold {formatMoney(v.holds_total_minor, v.currency)} — not in cash total</p>
      )}
      <ul className="stats">
        <li><span>{travel} min</span> travel</li>
        <li><span>{visits}</span> stops &amp; meals</li>
        <li><span>{v.offer_ids.length}</span> offers</li>
      </ul>
      <div className="tradeoffs">
        <h4>Trade-offs</h4>
        {v.tradeoffs.length ? <ul>{v.tradeoffs.map((t) => <li key={t.key}>{t.text}</li>)}</ul> : <p className="muted small">No missed preferences.</p>}
      </div>
      {v.exclusions.length > 0 && (
        <details className="exclusions">
          <summary>Excluded ({v.exclusions.length})</summary>
          <ul>{v.exclusions.map((x) => <li key={x.item_id}><span className="mono">{x.item_id}</span> — {x.reason}</li>)}</ul>
        </details>
      )}
      {v.fallback && <p className="chip warn">Deterministic fallback used</p>}
      {overCap && <p className="field-error" id={reasonId}>Over your cash cap of {formatMoney(budgetMinor!, v.currency)}.</p>}
      <div className="card-actions">
        {/* Not `disabled` while saving: disabling the focused button would drop keyboard focus to <body>. */}
        <button type="button" className="btn primary" disabled={overCap} aria-disabled={saving || undefined}
          aria-describedby={overCap ? reasonId : undefined}
          aria-pressed={selected} onClick={() => { if (!saving) onSelect(v); }}>
          {saving ? 'Saving…' : selected ? 'Selected' : 'Select this plan'}
        </button>
        <button type="button" className="btn ghost" onClick={() => onView(v)} aria-label={`View ${VARIANT_LABEL_TEXT[v.label]} itinerary`}>
          View itinerary
        </button>
      </div>
    </article>
  );
}

function MissingCard({ label, m, index, onEditBudget }: { label: Variant['label']; m?: MissingLabel; index: number; onEditBudget: () => void }) {
  const reasonId = `missing-${label}`;
  return (
    <article className={`card variant missing label-${label}`} style={{ ['--i' as string]: index }} aria-labelledby={`h-missing-${label}`}>
      <header><h3 id={`h-missing-${label}`}>{VARIANT_LABEL_TEXT[label]}</h3><span className="pill state-failed">Not available</span></header>
      <p className="reason" id={reasonId}>{m?.reason ?? 'No feasible plan for this label.'}</p>
      {m && <p className="chip">{humanize(m.reason_code)}</p>}
      <div className="card-actions">
        <button type="button" className="btn primary" disabled aria-describedby={reasonId}>Select this plan</button>
        {m?.reason_code === 'over_cap' && (
          <button type="button" className="btn" onClick={onEditBudget}>Edit budget and re-run</button>
        )}
      </div>
    </article>
  );
}
