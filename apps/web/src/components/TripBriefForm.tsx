import { useId, useRef, type FormEvent, type ReactNode, type RefObject } from 'react';
import type { ChildAgeBand, ConditionKey } from '../api/types';
import { AGE_BANDS, CONDITIONS, type BriefForm, type FieldId, type MappedErrors, type Priority } from '../lib/brief';

interface Props {
  value: BriefForm;
  onChange: (next: BriefForm) => void;
  onSubmit: () => void;
  busy: boolean;
  errors: MappedErrors;
  hasTrip: boolean;
  budgetRef?: RefObject<HTMLInputElement | null>;
  summaryRef?: RefObject<HTMLDivElement | null>;
}

const FIELD_LABEL: Record<FieldId, string> = {
  destination: 'Destination',
  origin: 'Origin',
  start: 'Start date',
  end: 'End date',
  earliest: 'Earliest start',
  latest: 'Latest end',
  days: 'Trip length',
  adults: 'Adults',
  children: 'Children',
  rooms: 'Rooms',
  budget: 'Total budget',
};

export function TripBriefForm({ value, onChange, onSubmit, busy, errors, hasTrip, budgetRef, summaryRef }: Props) {
  const uid = useId();
  const idOf = (f: FieldId) => `${uid}-${f}`;
  const errId = (f: FieldId) => `${uid}-${f}-err`;
  const localSummary = useRef<HTMLDivElement>(null);
  const sumRef = summaryRef ?? localSummary;

  const set = <K extends keyof BriefForm>(k: K, v: BriefForm[K]) => onChange({ ...value, [k]: v });
  const fieldProps = (f: FieldId, hint?: string) => {
    const err = errors.fields[f];
    const describedBy = [err ? errId(f) : null, hint ?? null].filter(Boolean).join(' ') || undefined;
    return { id: idOf(f), 'aria-invalid': err ? (true as const) : undefined, 'aria-describedby': describedBy };
  };
  const errorText = (f: FieldId): ReactNode =>
    errors.fields[f] ? (
      <p className="field-error" id={errId(f)}>
        <span aria-hidden="true">⚠ </span>
        {errors.fields[f]}
      </p>
    ) : null;

  const submit = (e: FormEvent) => {
    e.preventDefault();
    onSubmit();
  };
  const fieldErrorList = Object.entries(errors.fields) as [FieldId, string][];
  const anyErrors = fieldErrorList.length > 0 || errors.form.length > 0;

  return (
    <form className="brief" onSubmit={submit} noValidate aria-describedby={anyErrors ? `${uid}-summary` : undefined}>
      {anyErrors && (
        <div className="error-summary" role="alert" id={`${uid}-summary`} tabIndex={-1} ref={sumRef}>
          <h3>Please check {fieldErrorList.length + errors.form.length === 1 ? 'this field' : 'these fields'}</h3>
          <ul>
            {fieldErrorList.map(([f, msg]) => (
              <li key={f}>
                <a href={`#${idOf(f)}`} onClick={(e) => { e.preventDefault(); document.getElementById(idOf(f))?.focus(); }}>
                  {FIELD_LABEL[f]}: {msg}
                </a>
              </li>
            ))}
            {errors.form.map((m) => <li key={m}>{m}</li>)}
          </ul>
        </div>
      )}

      <fieldset className="group">
        <legend>Where</legend>
        <div className="row">
          <div className="field">
            <label htmlFor={idOf('destination')}>Destination</label>
            <input {...fieldProps('destination', `${uid}-dest-hint`)} value="New York City" readOnly />
            <p className="hint" id={`${uid}-dest-hint`}>Phase 1A plans New York City only.</p>
            {errorText('destination')}
          </div>
          <div className="field">
            <label htmlFor={idOf('origin')}>Travelling from</label>
            <input
              {...fieldProps('origin', `${uid}-origin-hint`)}
              value={value.localOnly ? '' : value.origin}
              disabled={value.localOnly}
              placeholder={value.localOnly ? 'Not needed for a local-only trip' : 'Airport or city, e.g. BOS'}
              autoComplete="off"
              onChange={(e) => set('origin', e.target.value)}
            />
            <p className="hint" id={`${uid}-origin-hint`}>Leave blank only for a local-only trip.</p>
            {errorText('origin')}
            <label className="check">
              <input type="checkbox" checked={value.localOnly} onChange={(e) => set('localOnly', e.target.checked)} />
              Local-only trip
            </label>
          </div>
        </div>
      </fieldset>

      <fieldset className="group">
        <legend>When</legend>
        <div className="segmented" role="radiogroup" aria-label="Date type">
          {(['fixed', 'flexible'] as const).map((m) => (
            <label key={m} className={value.dateMode === m ? 'on' : ''}>
              <input type="radio" name={`${uid}-datemode`} value={m} checked={value.dateMode === m} onChange={() => set('dateMode', m)} />
              {m === 'fixed' ? 'Fixed dates' : 'Flexible dates'}
            </label>
          ))}
        </div>
        {value.dateMode === 'fixed' ? (
          <div className="row">
            <div className="field">
              <label htmlFor={idOf('start')}>Arrive</label>
              <input type="date" {...fieldProps('start')} value={value.start} onChange={(e) => set('start', e.target.value)} />
              {errorText('start')}
            </div>
            <div className="field">
              <label htmlFor={idOf('end')}>Depart</label>
              <input type="date" {...fieldProps('end', `${uid}-end-hint`)} value={value.end} onChange={(e) => set('end', e.target.value)} />
              <p className="hint" id={`${uid}-end-hint`}>Trip days include arrival and departure. New York time.</p>
              {errorText('end')}
            </div>
          </div>
        ) : (
          <div className="row">
            <div className="field">
              <label htmlFor={idOf('earliest')}>Earliest start</label>
              <input type="date" {...fieldProps('earliest')} value={value.earliest} onChange={(e) => set('earliest', e.target.value)} />
              {errorText('earliest')}
            </div>
            <div className="field">
              <label htmlFor={idOf('latest')}>Latest end</label>
              <input type="date" {...fieldProps('latest')} value={value.latest} onChange={(e) => set('latest', e.target.value)} />
              {errorText('latest')}
            </div>
            <div className="field narrow">
              <label htmlFor={idOf('days')}>Trip length (days)</label>
              <input type="number" min={1} inputMode="numeric" {...fieldProps('days')} value={value.days} onChange={(e) => set('days', e.target.value)} />
              {errorText('days')}
            </div>
          </div>
        )}
      </fieldset>

      <fieldset className="group">
        <legend>Who</legend>
        <div className="row">
          <div className="field narrow">
            <label htmlFor={idOf('adults')}>Adults</label>
            <input type="number" min={1} inputMode="numeric" {...fieldProps('adults')} value={value.adults} onChange={(e) => set('adults', e.target.value)} />
            {errorText('adults')}
          </div>
          <div className="field narrow">
            <label htmlFor={idOf('rooms')}>Rooms</label>
            <input type="number" min={1} inputMode="numeric" {...fieldProps('rooms')} value={value.rooms} onChange={(e) => set('rooms', e.target.value)} />
            {errorText('rooms')}
          </div>
        </div>
        <div className="field" role="group" aria-labelledby={`${uid}-children-label`} aria-describedby={errors.fields.children ? errId('children') : undefined}>
          <span className="label" id={`${uid}-children-label`}>Children (age band each)</span>
          <ul className="children">
            {value.children.map((band, i) => (
              <li key={i}>
                <select
                  id={i === 0 ? idOf('children') : `${uid}-child-${i}`}
                  aria-label={`Child ${i + 1} age band`}
                  value={band}
                  onChange={(e) => set('children', value.children.map((b, j) => (j === i ? (e.target.value as ChildAgeBand) : b)))}
                >
                  {AGE_BANDS.map((b) => <option key={b} value={b}>{b} years</option>)}
                </select>
                <button type="button" className="btn ghost small" onClick={() => set('children', value.children.filter((_, j) => j !== i))}>
                  Remove<span className="sr-only"> child {i + 1}</span>
                </button>
              </li>
            ))}
          </ul>
          <button type="button" className="btn ghost small" onClick={() => set('children', [...value.children, '6-12'])}>+ Add child</button>
          {errorText('children')}
        </div>
      </fieldset>

      <fieldset className="group">
        <legend>Budget</legend>
        <div className="field narrow">
          <label htmlFor={idOf('budget')}>Total cash cap (USD, whole party)</label>
          <div className="money-input">
            <span aria-hidden="true">USD</span>
            <input
              ref={budgetRef}
              type="number"
              min={1}
              step={1}
              inputMode="numeric"
              {...fieldProps('budget', `${uid}-budget-hint`)}
              value={value.budget}
              onChange={(e) => set('budget', e.target.value)}
            />
          </div>
          <p className="hint" id={`${uid}-budget-hint`}>Refundable holds are shown separately and never count toward the cap.</p>
          {errorText('budget')}
        </div>
      </fieldset>

      <fieldset className="group">
        <legend>Conditions and interests</legend>
        <p className="hint">Required: a plan that cannot verify it excludes the item. Preferred: missed items appear as trade-offs.</p>
        <div className="conditions">
          {CONDITIONS.map((c) => (
            <ConditionToggle key={c.key} name={`${uid}-${c.key}`} label={c.label} value={value.conditions[c.key]}
              onChange={(p) => set('conditions', { ...value.conditions, [c.key as ConditionKey]: p })} />
          ))}
        </div>
      </fieldset>

      <div className="actions">
        <button type="submit" className="btn primary" disabled={busy} aria-busy={busy || undefined}>
          {busy ? 'Starting…' : hasTrip ? 'Update brief and re-run' : 'Make my plans'}
        </button>
      </div>
    </form>
  );
}

function ConditionToggle({ name, label, value, onChange }: { name: string; label: string; value: Priority; onChange: (p: Priority) => void }) {
  return (
    <fieldset className="condition">
      <legend>{label}</legend>
      <div className="segmented small">
        {(['off', 'preferred', 'required'] as const).map((p) => (
          <label key={p} className={value === p ? `on ${p}` : ''}>
            <input type="radio" name={name} value={p} checked={value === p} onChange={() => onChange(p)} />
            {p === 'off' ? 'Off' : p === 'preferred' ? 'Preferred' : 'Required'}
          </label>
        ))}
      </div>
    </fieldset>
  );
}
