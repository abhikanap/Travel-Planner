import type { ChildAgeBand, ConditionKey, ErrorBody, TripBrief } from '../api/types';
import { majorToMinor } from './format';

export type Priority = 'off' | 'preferred' | 'required';

export interface BriefForm {
  origin: string;
  localOnly: boolean;
  dateMode: 'fixed' | 'flexible';
  start: string;
  end: string;
  earliest: string;
  latest: string;
  days: string;
  adults: string;
  children: ChildAgeBand[];
  rooms: string;
  budget: string;
  conditions: Record<ConditionKey, Priority>;
}

export const CONDITIONS: { key: ConditionKey; label: string; interest: boolean }[] = [
  { key: 'step_free', label: 'Step-free access', interest: false },
  { key: 'vegetarian_lunch', label: 'Vegetarian lunch', interest: false },
  { key: 'slow_pace', label: 'Slow pace', interest: false },
  { key: 'museum', label: 'Museum', interest: true },
  { key: 'broadway', label: 'Broadway show', interest: true },
  { key: 'outdoors', label: 'Outdoors', interest: true },
];

export const AGE_BANDS: ChildAgeBand[] = ['0-1', '2-5', '6-12', '13-17'];

/** The worked case (docs/product.md): BOS → NYC, 16–17 Jan 2027, 2 adults + child 6–12, USD 1,200 cap. */
export const DEFAULT_FORM: BriefForm = {
  origin: 'BOS',
  localOnly: false,
  dateMode: 'fixed',
  start: '2027-01-16',
  end: '2027-01-17',
  earliest: '2027-01-15',
  latest: '2027-01-24',
  days: '2',
  adults: '2',
  children: ['6-12'],
  rooms: '1',
  budget: '1200',
  conditions: {
    step_free: 'required',
    vegetarian_lunch: 'required',
    slow_pace: 'preferred',
    museum: 'preferred',
    broadway: 'off',
    outdoors: 'off',
  },
};

const int = (s: string) => (s.trim() === '' ? NaN : Math.trunc(Number(s)));

export function toWire(f: BriefForm): TripBrief {
  const required = CONDITIONS.filter((c) => f.conditions[c.key] === 'required').map((c) => c.key);
  const preferred = CONDITIONS.filter((c) => f.conditions[c.key] === 'preferred').map((c) => c.key);
  const interests = CONDITIONS.filter((c) => c.interest && f.conditions[c.key] !== 'off').map((c) => c.key);
  return {
    destination: 'nyc',
    origin: f.localOnly ? null : f.origin.trim().toUpperCase() || null,
    local_only: f.localOnly,
    dates:
      f.dateMode === 'fixed'
        ? { start: f.start, end: f.end }
        : { earliest: f.earliest, latest: f.latest, days: int(f.days) },
    party: { adults: int(f.adults), child_age_bands: [...f.children], rooms: int(f.rooms) },
    budget: { currency: 'USD', minor: majorToMinor(f.budget) ?? NaN },
    required,
    preferred,
    interests,
  };
}

export type FieldId =
  | 'destination'
  | 'origin'
  | 'start'
  | 'end'
  | 'earliest'
  | 'latest'
  | 'days'
  | 'adults'
  | 'children'
  | 'rooms'
  | 'budget';

/** Wire field path (e.g. "dates.end", "party.child_age_bands[0]") → form control. */
export function fieldFor(path: string | null, mode: BriefForm['dateMode']): FieldId | null {
  if (!path) return null;
  const p = path.replace(/\[\d+\]$/, '');
  const table: Record<string, FieldId> = {
    destination: 'destination',
    origin: 'origin',
    local_only: 'origin',
    'dates.start': 'start',
    'dates.end': 'end',
    'dates.earliest': 'earliest',
    'dates.latest': 'latest',
    'dates.days': 'days',
    dates: mode === 'fixed' ? 'start' : 'earliest',
    party: 'adults',
    'party.adults': 'adults',
    'party.rooms': 'rooms',
    'party.child_age_bands': 'children',
    budget: 'budget',
    'budget.minor': 'budget',
    'budget.currency': 'budget',
  };
  return table[p] ?? null;
}

/** Client wording keyed by stable error code; the server message is a fallback for unknown codes. */
export const ERROR_TEXT: Record<string, string> = {
  outside_horizon: 'This date is outside the planning horizon. The last eligible day is the end of the second following quarter, New York time.',
  invalid_range: 'The end date must be on or after the start date.',
  conflicting_dates: 'Use either fixed dates or a flexible window, not both.',
  unsupported_destination: 'Only New York City is supported in this release.',
  missing_origin: 'Enter where you are travelling from, or tick “Local-only trip”.',
  inconsistent_party: 'Check the party: at least one adult, and no more rooms than travelers.',
  invalid_budget: 'Enter a total budget greater than zero.',
  stale_revision: 'This trip changed elsewhere. Reload and try again.',
  invalid_request: 'Some details could not be read. Check the highlighted field.',
};

export function messageFor(e: ErrorBody): string {
  return ERROR_TEXT[e.code] ?? e.message ?? e.code.replace(/_/g, ' ');
}

export interface MappedErrors {
  fields: Partial<Record<FieldId, string>>;
  form: string[];
}

export function mapBriefErrors(errors: ErrorBody[], mode: BriefForm['dateMode']): MappedErrors {
  const out: MappedErrors = { fields: {}, form: [] };
  for (const e of errors) {
    const id = fieldFor(e.field, mode);
    const msg = messageFor(e);
    if (id && !out.fields[id]) out.fields[id] = msg;
    else if (!id) out.form.push(msg);
  }
  return out;
}
