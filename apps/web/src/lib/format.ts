/** Money is integer minor units; whole amounts drop the decimals ("USD 1,055"), others keep them ("USD 123.45"). */
export function formatMoney(minor: number, currency = 'USD'): string {
  const digits = fractionDigits(currency);
  const factor = 10 ** digits;
  const major = minor / factor;
  const whole = minor % factor === 0;
  const n = new Intl.NumberFormat('en-US', {
    minimumFractionDigits: whole ? 0 : digits,
    maximumFractionDigits: digits,
  }).format(Math.abs(major));
  return `${minor < 0 ? '−' : ''}${currency} ${n}`;
}

function fractionDigits(currency: string): number {
  try {
    return new Intl.NumberFormat('en-US', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits ?? 2;
  } catch {
    return 2;
  }
}

/** Whole-currency input (e.g. "1200") → minor units, or null when not a positive number. */
export function majorToMinor(input: string, currency = 'USD'): number | null {
  const v = Number(input);
  if (!Number.isFinite(v) || input.trim() === '') return null;
  return Math.round(v * 10 ** fractionDigits(currency));
}

/** Short zone name such as "EST" for an instant in an IANA zone. */
export function zoneAbbrev(instant: string | Date, zone: string): string {
  const d = typeof instant === 'string' ? new Date(instant) : instant;
  const part = new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: 'short' })
    .formatToParts(d)
    .find((p) => p.type === 'timeZoneName');
  return part?.value ?? zone;
}

/** RFC 3339 instant shown in the offer's local zone: "Fri 15 Jan 2027, 18:00 EST". */
export function formatInstantInZone(instant: string, zone: string): string {
  const d = new Date(instant);
  if (Number.isNaN(d.getTime())) return instant;
  const date = new Intl.DateTimeFormat('en-GB', { timeZone: zone, weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' }).format(d);
  const time = new Intl.DateTimeFormat('en-GB', { timeZone: zone, hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(d);
  return `${date.replace(/,/g, '')}, ${time} ${zoneAbbrev(d, zone)}`;
}

/** Civil local "YYYY-MM-DDTHH:MM" (no conversion): "Fri 15 Jan 2027, 18:00". */
export function formatCivil(local: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}))?/.exec(local);
  if (!m) return local;
  const d = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3]));
  const date = new Intl.DateTimeFormat('en-GB', { timeZone: 'UTC', weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' })
    .format(d)
    .replace(/,/g, '');
  return m[4] ? `${date}, ${m[4]}:${m[5]}` : date;
}

/** "HH:MM" part of a civil local time. */
export const clockOf = (local: string) => local.slice(11, 16);

/** Wall-clock HH:MM:SS of an instant in the viewer's zone (for "last event" labels). */
export function formatClock(instant: string | null): string {
  if (!instant) return '—';
  const d = new Date(instant);
  if (Number.isNaN(d.getTime())) return '—';
  return new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23' }).format(d);
}

export function formatDurationMs(ms: number | null): string {
  if (ms === null || ms < 0) return '—';
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(1)} s`;
  const m = Math.floor(s / 60);
  return `${m} min ${Math.round(s - m * 60)} s`;
}

export const PRICE_LABEL_TEXT = { quote: 'Quote', estimate: 'Estimate', refundable_hold: 'Refundable hold' } as const;

export const VARIANT_LABEL_TEXT = {
  value: 'Value',
  balanced: 'Balanced',
  flexible_comfort: 'Flexible/Comfort',
  interest_led: 'Interest-led',
} as const;

export const COST_TYPE_TEXT: Record<string, string> = {
  transport: 'Transport',
  lodging: 'Lodging',
  meals: 'Meals',
  admissions: 'Admissions',
  transfers: 'Transfers',
  mandatory_fee: 'Mandatory fee',
  hold: 'Hold',
};

export const humanize = (code: string) => code.replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase());
