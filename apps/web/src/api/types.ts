// Wire shapes from specs/000-interfaces.md §4 (snake_case JSON, money in minor units).

export type Currency = string; // ISO 4217, "USD" for Phase 1A

export interface FixedDates { start: string; end: string }
export interface FlexibleDates { earliest: string; latest: string; days: number }
export type TripDates = FixedDates | FlexibleDates;

export type ChildAgeBand = '0-1' | '2-5' | '6-12' | '13-17';

export interface Party { adults: number; child_age_bands: ChildAgeBand[]; rooms: number }
export interface Budget { currency: Currency; minor: number }

export type ConditionKey =
  | 'step_free'
  | 'vegetarian_lunch'
  | 'slow_pace'
  | 'museum'
  | 'broadway'
  | 'outdoors';

export interface TripBrief {
  destination: 'nyc';
  origin: string | null;
  local_only: boolean;
  dates: TripDates;
  party: Party;
  budget: Budget;
  required: ConditionKey[];
  preferred: ConditionKey[];
  interests: ConditionKey[];
}

/** Trip resource: POST /trips 201, GET and PATCH /trips/{id} 200. ETag header = quoted revision. */
export interface Trip {
  trip_id: string;
  revision: number;
  schema_version: 'trip-brief/1';
  brief: TripBrief;
  created_at: string;
  updated_at: string;
}
export type TripPatch = Partial<TripBrief>;

export type ErrorCode =
  | 'outside_horizon'
  | 'invalid_range'
  | 'conflicting_dates'
  | 'unsupported_destination'
  | 'missing_origin'
  | 'inconsistent_party'
  | 'invalid_budget'
  | 'stale_revision'
  | 'idempotency_conflict'
  | 'not_found'
  | 'pending'
  | 'invalid_request'
  | 'history_expired'
  | 'offer_expired'
  | 'model_unavailable'
  | 'not_implemented';

export interface ErrorBody {
  code: ErrorCode | string;
  field: string | null;
  retryable: boolean;
  message?: string;
  retry_after_ms?: number;
  summary_url?: string;
}
export type ErrorEnvelope = { error: ErrorBody } | { errors: ErrorBody[] };

export type RunState = 'queued' | 'running' | 'completed' | 'failed' | 'canceled';

export const STAGES = [
  'brief',
  'research',
  'eligibility',
  'scheduling',
  'model_proposal',
  'validation',
  'publication',
] as const;
export type Stage = (typeof STAGES)[number];

export interface RunStatus {
  run_id: string;
  trip_id: string;
  state: RunState;
  stage: Stage | null;
  attempt: number;
  last_event_seq: number;
  error_code: string | null;
  result_url: string | null;
  trip_revision?: number;
  retry_after_ms?: number | null;
  created_at?: string;
  finished_at?: string | null;
  history_expired?: boolean;
}

export type EventKind =
  | 'run_queued'
  | 'stage_started'
  | 'stage_finished'
  | 'tool_finished'
  | 'run_completed'
  | 'run_failed'
  | 'run_canceled';

export interface RunEvent {
  run_id: string;
  seq: number;
  version: number;
  kind: EventKind;
  stage: Stage | null;
  attempt: number;
  at: string;
  duration_ms?: number | null;
  outcome?: EventOutcome | null;
  counts?: Record<string, number> | null;
  reason_code?: string | null;
  evidence_ids?: string[];
  span_id?: string | null;
  parent_span?: string | null;
  /** Public tool name for tool_finished, e.g. offers.search. */
  tool?: string | null;
}

export type EventOutcome = 'passed' | 'failed' | 'partial' | 'retrying' | 'skipped' | 'fallback' | 'canceled' | 'completed';

export interface EventPage { events: RunEvent[]; next_after: number; terminal?: boolean }

export type VariantLabel = 'value' | 'balanced' | 'flexible_comfort' | 'interest_led';
export const LABEL_ORDER: VariantLabel[] = ['value', 'balanced', 'flexible_comfort', 'interest_led'];

export type PriceLabel = 'quote' | 'estimate' | 'refundable_hold';
export type CostType =
  | 'transport'
  | 'lodging'
  | 'meals'
  | 'admissions'
  | 'transfers'
  | 'mandatory_fee'
  | 'hold';

export interface CostLine {
  line_id: string;
  offer_id: string;
  type: CostType;
  title: string;
  party_total_minor: number;
  currency: Currency;
  price_label: PriceLabel;
  checked_at: string;
  expires_at: string | null;
  local_zone: string;
  supplier_url: string | null;
  included_in_cash: boolean;
  parent_line_id: string | null;
  offer_version?: number;
}

export type DayRowKind = 'visit' | 'meal' | 'travel' | 'buffer' | 'rest';

export interface DayRow {
  start_local: string;
  end_local: string;
  timezone: string;
  start_utc: string;
  end_utc: string;
  duration_min: number;
  kind: DayRowKind;
  title: string;
  ref_id: string | null;
  source_id: string | null;
  maps_url: string | null;
}

export interface Day { date: string; borough: string; rows: DayRow[] }

export interface Variant {
  variant_id: string;
  label: VariantLabel;
  rank: number;
  cash_total_minor: number;
  holds_total_minor: number;
  currency: Currency;
  offer_ids: string[];
  stop_ids: string[];
  cost_lines: CostLine[];
  days: Day[];
  tradeoffs: { key: string; text: string }[];
  exclusions: { item_id: string; reason: string; reason_code?: string }[];
  fallback: boolean;
}

export type MissingReason = 'over_cap' | 'infeasible' | 'insufficient_evidence' | 'no_distinct_choice' | 'no_refundable_lodging';
export interface MissingLabel { label: VariantLabel; reason_code: MissingReason; reason: string }
export type ModelOutcome = 'ok' | 'timeout' | 'throttled' | 'unavailable' | 'refused' | 'invalid_output' | 'abstained' | 'not_called';

export interface VariantsResponse {
  run_id: string;
  variants: Variant[];
  missing_labels: MissingLabel[];
  warnings: { code: string; message: string; item_id?: string }[];
  model: { profile: 'fixture' | 'local-codex' | 'hosted'; outcome: ModelOutcome; model_id: string | null };
}

export interface SelectionRequest { run_id: string; variant_id: string; expected_revision: number }
/** PUT returns the four required fields; GET adds saved_at, the saved variant snapshot and expired_offer_ids. */
export interface Selection {
  trip_id: string;
  run_id: string;
  variant_id: string;
  revision: number;
  saved_at?: string;
  variant?: Variant;
  expired_offer_ids?: string[];
}

export interface PolicyQuestion {
  offer_id: string;
  question: string;
  offer_version?: number;
  /** Optional; omitted for a time-dependent question → needs_input. */
  scenario_time_local?: string | null;
  scenario_zone?: string;
}

export type PolicyStatus = 'supported' | 'unknown' | 'conflict' | 'needs_input';

export interface PolicyAnswer {
  status: PolicyStatus;
  display: string;
  penalty_minor: number | null;
  currency: Currency | null;
  cutoff_local: string | null;
  cutoff_zone: string | null;
  section: string | null;
  quote: string | null;
  clause_ids: string[];
  /** Stable snake_case reason code (e.g. no_terms_for_rate); localized by the client. */
  reason: string | null;
  missing_inputs?: ('scenario_time_local' | 'rate_class' | 'offer_version')[];
}
