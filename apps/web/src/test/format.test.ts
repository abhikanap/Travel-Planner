import { describe, expect, it } from 'vitest';
import { formatCivil, formatInstantInZone, formatMoney, majorToMinor } from '../lib/format';

describe('money formatting from minor units', () => {
  it('formats whole amounts without decimals and with separators', () => {
    expect(formatMoney(99500, 'USD')).toBe('USD 995');
    expect(formatMoney(105500, 'USD')).toBe('USD 1,055');
    expect(formatMoney(10000, 'USD')).toBe('USD 100');
    expect(formatMoney(0, 'USD')).toBe('USD 0');
  });
  it('keeps cents when present and signs negatives', () => {
    expect(formatMoney(12345, 'USD')).toBe('USD 123.45');
    expect(formatMoney(-2000, 'USD')).toBe('−USD 20');
  });
  it('respects zero-decimal currencies', () => {
    expect(formatMoney(1500, 'JPY')).toBe('JPY 1,500');
  });
  it('converts whole-dollar input to minor units', () => {
    expect(majorToMinor('1200')).toBe(120000);
    expect(majorToMinor('')).toBeNull();
  });
});

describe('local time formatting', () => {
  it('shows an instant in the offer zone with abbreviation', () => {
    expect(formatInstantInZone('2027-01-15T23:00:00Z', 'America/New_York')).toBe('Fri 15 Jan 2027, 18:00 EST');
  });
  it('formats civil local time without conversion', () => {
    expect(formatCivil('2027-01-15T18:00')).toBe('Fri 15 Jan 2027, 18:00');
  });
});
