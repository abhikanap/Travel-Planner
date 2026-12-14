// The worked acceptance case as wire objects. Payloads come straight from the W01 contract
// examples (contracts/examples/valid) so the mock matches the formal contract exactly.
import completedFour from '../../../../contracts/examples/valid/variants-result__completed_four.json';
import capValueOnly from '../../../../contracts/examples/valid/variants-result__cap_1000_value_only.json';
import flex1759 from '../../../../contracts/examples/valid/policy-answer__flex_1759_zero.json';
import flex1800 from '../../../../contracts/examples/valid/policy-answer__flex_1800_full.json';
import needsTime from '../../../../contracts/examples/valid/policy-answer__needs_time.json';
import stdUnknown from '../../../../contracts/examples/valid/policy-answer__std_unknown.json';
import type { MissingLabel, PolicyAnswer, RunEvent, TripBrief, Variant, VariantsResponse } from '../api/types';
import { VARIANT_LABEL_TEXT, formatMoney } from '../lib/format';

export const ZONE = 'America/New_York';
export const TODAY_LOCAL = '2026-12-13';
export const HORIZON_LAST_DAY = '2027-06-30';

export const COMPLETED_FOUR = completedFour as unknown as VariantsResponse;
export const CAP_1000 = capValueOnly as unknown as VariantsResponse;

/** Result for a run: the contract example for cap 120000 / 100000, otherwise filtered by cap. */
export function buildResult(runId: string, brief: TripBrief): VariantsResponse {
  const cap = brief.budget.minor;
  if (cap === 100000) return { ...CAP_1000, run_id: runId };
  const variants: Variant[] = [];
  const missing: MissingLabel[] = [];
  for (const v of COMPLETED_FOUR.variants) {
    if (v.cash_total_minor > cap) {
      missing.push({
        label: v.label,
        reason_code: 'over_cap',
        reason: `Cheapest ${VARIANT_LABEL_TEXT[v.label]} plan costs ${formatMoney(v.cash_total_minor)}, above the ${formatMoney(cap)} cap.`,
      });
    } else {
      variants.push({ ...v, rank: variants.length + 1 });
    }
  }
  return { ...COMPLETED_FOUR, run_id: runId, variants, missing_labels: missing };
}

/** Progressive event script (offset ms from run creation, event). Follows run-event.schema.json. */
export function eventScript(runId: string, createdAt: number, brief: TripBrief): { offset: number; event: RunEvent }[] {
  const result = buildResult(runId, brief);
  const n = result.variants.length;
  const stepFree = brief.required.includes('step_free');
  type P = Omit<Partial<RunEvent>, 'kind'> & { kind: RunEvent['kind'] };
  const script: [number, P][] = [
    [0, { kind: 'run_queued', stage: null, attempt: 0, counts: { constraints: brief.required.length + brief.preferred.length } }],
    [300, { kind: 'stage_started', stage: 'brief', span_id: 'sp-brief-1' }],
    [700, { kind: 'stage_finished', stage: 'brief', span_id: 'sp-brief-1', outcome: 'passed', duration_ms: 212, counts: { constraints: brief.required.length + brief.preferred.length } }],
    [1000, { kind: 'stage_started', stage: 'research', span_id: 'sp-research-1' }],
    [1500, { kind: 'tool_finished', stage: 'research', parent_span: 'sp-research-1', span_id: 'sp-tool-1', tool: 'offers.search', outcome: 'passed', duration_ms: 310, counts: { offers: 9 }, evidence_ids: ['src-offers-v1'] }],
    [1900, { kind: 'tool_finished', stage: 'research', parent_span: 'sp-research-1', span_id: 'sp-tool-2', tool: 'policies.fetch', outcome: 'retrying', reason_code: 'provider_timeout', duration_ms: 800 }],
    [2300, { kind: 'tool_finished', stage: 'research', parent_span: 'sp-research-1', span_id: 'sp-tool-3', tool: 'places.lookup', outcome: 'passed', duration_ms: 240, counts: { places: 6 }, evidence_ids: ['src-places-v1'] }],
    [2700, { kind: 'tool_finished', stage: 'research', parent_span: 'sp-research-1', span_id: 'sp-tool-4', tool: 'routes.lookup', outcome: 'passed', duration_ms: 180, counts: { routes: 8 } }],
    [3300, { kind: 'tool_finished', stage: 'research', parent_span: 'sp-research-1', span_id: 'sp-tool-5', tool: 'policies.fetch', outcome: 'passed', duration_ms: 420, counts: { clauses: 1 }, evidence_ids: ['cl-hotel-flex-cancel'] }],
    [3900, { kind: 'stage_finished', stage: 'research', span_id: 'sp-research-1', outcome: 'passed', duration_ms: 2900, counts: { offers: 9, places: 6, routes: 8 } }],
    [4200, { kind: 'stage_started', stage: 'eligibility', span_id: 'sp-elig-1' }],
    [4900, { kind: 'stage_finished', stage: 'eligibility', span_id: 'sp-elig-1', outcome: 'passed', duration_ms: 640, counts: { accepted: stepFree ? 5 : 6, excluded: stepFree ? 1 : 0 }, reason_code: stepFree ? 'required_fact_unknown' : null, evidence_ids: stepFree ? ['pl-museum-annex'] : [] }],
    [5200, { kind: 'stage_started', stage: 'scheduling', span_id: 'sp-sched-1' }],
    [6000, { kind: 'stage_finished', stage: 'scheduling', span_id: 'sp-sched-1', outcome: 'passed', duration_ms: 760, counts: { candidates: 4 } }],
    [6300, { kind: 'stage_started', stage: 'model_proposal', span_id: 'sp-model-1' }],
    [7000, { kind: 'stage_finished', stage: 'model_proposal', span_id: 'sp-model-1', outcome: 'skipped', duration_ms: 12, reason_code: 'model_not_called' }],
    [7300, { kind: 'stage_started', stage: 'validation', span_id: 'sp-valid-1' }],
    [8000, { kind: 'stage_finished', stage: 'validation', span_id: 'sp-valid-1', outcome: 'passed', duration_ms: 540, counts: { feasible_variants: n, holds_excluded: 1 } }],
    [8300, { kind: 'stage_started', stage: 'publication', span_id: 'sp-pub-1' }],
    [8800, { kind: 'stage_finished', stage: 'publication', span_id: 'sp-pub-1', outcome: 'passed', duration_ms: 380, counts: { variants: n, missing_labels: result.missing_labels.length } }],
    [9000, { kind: 'run_completed', stage: null, outcome: 'completed', counts: { variants: n } }],
  ];
  return script.map(([offset, p], i) => ({
    offset,
    event: {
      run_id: runId,
      seq: i + 1,
      version: 1,
      attempt: 1,
      at: new Date(createdAt + offset).toISOString(),
      duration_ms: null,
      outcome: null,
      counts: {},
      reason_code: null,
      evidence_ids: [],
      ...p,
      stage: p.stage ?? null,
    } as RunEvent,
  }));
}

export function answerPolicy(offerId: string, scenario: string | null | undefined): PolicyAnswer {
  if (offerId === 'off-hotel-flex') {
    if (!scenario) return needsTime as PolicyAnswer;
    return (scenario.slice(0, 16) >= '2027-01-15T18:00' ? flex1800 : flex1759) as PolicyAnswer;
  }
  if (offerId === 'off-hotel-std') return stdUnknown as PolicyAnswer;
  return { ...(stdUnknown as PolicyAnswer), reason: 'no_terms_for_offer' };
}
