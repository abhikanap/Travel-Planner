import type { CostLine, Variant } from '../api/types';

/** One row per offer across every variant (first occurrence wins). */
export function collectOffers(variants: Variant[]): CostLine[] {
  const seen = new Map<string, CostLine>();
  for (const v of variants) for (const l of v.cost_lines) if (!seen.has(l.offer_id)) seen.set(l.offer_id, l);
  return [...seen.values()];
}

/** TP-03 order: party total ascending, then last checked descending, then offer ID ascending. */
export function sortOffers(lines: CostLine[]): CostLine[] {
  return [...lines].sort((a, b) => {
    if (a.party_total_minor !== b.party_total_minor) return a.party_total_minor - b.party_total_minor;
    const ca = Date.parse(a.checked_at);
    const cb = Date.parse(b.checked_at);
    if (ca !== cb) return cb - ca;
    return a.offer_id < b.offer_id ? -1 : a.offer_id > b.offer_id ? 1 : 0;
  });
}

/** Offers without an expiry or a supplier handoff are shown separately as unverified. */
export function splitVerified(lines: CostLine[]): { verified: CostLine[]; unverified: CostLine[] } {
  const verified: CostLine[] = [];
  const unverified: CostLine[] = [];
  for (const l of lines) (l.expires_at && l.supplier_url ? verified : unverified).push(l);
  return { verified, unverified };
}

/** Travel minutes and timed-reservation counts for compare cards. */
export function travelMinutes(v: Variant): number {
  return v.days.flatMap((d) => d.rows).filter((r) => r.kind === 'travel').reduce((s, r) => s + r.duration_min, 0);
}
