import { describe, expect, it } from 'vitest';
import type { CostLine } from '../api/types';
import { collectOffers, sortOffers, splitVerified } from '../lib/offers';
import { COMPLETED_FOUR } from '../mocks/data';

const l = (offer_id: string, minor: number, checked: string, extra: Partial<CostLine> = {}): CostLine => ({
  line_id: `ln-${offer_id}`, offer_id, type: 'lodging', title: offer_id, party_total_minor: minor, currency: 'USD', price_label: 'quote',
  checked_at: checked, expires_at: '2027-01-01T00:00:00Z', local_zone: 'America/New_York', supplier_url: 'https://s.example/x',
  included_in_cash: true, parent_line_id: null, ...extra,
});

describe('offer table order (TP-03)', () => {
  it('sorts by party total asc, then checked desc, then offer id asc', () => {
    const rows = sortOffers([
      l('b', 500, '2026-12-13T10:00:00Z'),
      l('a', 500, '2026-12-13T10:00:00Z'),
      l('c', 500, '2026-12-13T12:00:00Z'),
      l('d', 100, '2026-12-13T09:00:00Z'),
    ]);
    expect(rows.map((r) => r.offer_id)).toEqual(['d', 'c', 'a', 'b']);
  });

  it('lists every worked-case offer once with the hold in its own row', () => {
    const rows = sortOffers(collectOffers(COMPLETED_FOUR.variants));
    expect(rows.map((r) => r.offer_id)).toEqual([
      'off-transfer-subway', 'off-adm-museum', 'off-transfer-car', 'off-hold-flex', 'off-meals-family',
      'off-adm-museum-program', 'off-hotel-std', 'off-hotel-flex', 'off-air-bos-jfk',
    ]);
    expect(rows.find((r) => r.offer_id === 'off-hold-flex')!.included_in_cash).toBe(false);
  });

  it('separates unverified offers (no expiry or no supplier handoff)', () => {
    const { verified, unverified } = splitVerified([l('a', 1, '2026-12-13T10:00:00Z'), l('b', 2, '2026-12-13T10:00:00Z', { expires_at: null }), l('c', 3, '2026-12-13T10:00:00Z', { supplier_url: null })]);
    expect(verified.map((x) => x.offer_id)).toEqual(['a']);
    expect(unverified.map((x) => x.offer_id)).toEqual(['b', 'c']);
  });
});
