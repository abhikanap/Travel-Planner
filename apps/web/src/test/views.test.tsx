import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { ImageWithFallback } from '../components/ImageWithFallback';
import { Itinerary } from '../components/Itinerary';
import { OfferTable } from '../components/OfferTable';
import { COMPLETED_FOUR } from '../mocks/data';

describe('Daily itinerary (TP-04, TP-09)', () => {
  it('uses the exact headers, shows buffer and rest rows and Open in Maps links', () => {
    render(<Itinerary variants={COMPLETED_FOUR.variants} focusedId={null} onFocus={() => {}} />);
    const tables = screen.getAllByRole('table');
    expect(tables).toHaveLength(2);
    const headers = within(tables[0]).getAllByRole('columnheader').map((h) => h.textContent);
    expect(headers).toEqual(['Local time', 'Planned item', 'Duration']);
    expect(within(tables[0]).getByText('Buffer · walk to station and allow for delay')).toBeTruthy();
    expect(within(tables[0]).getAllByText(/Unscheduled rest/).length).toBeGreaterThan(0);
    expect(within(tables[0]).getByText('09:30–10:30')).toBeTruthy();
    const maps = screen.getAllByRole('link', { name: /in Maps/ });
    expect(maps.length).toBeGreaterThanOrEqual(2);
    expect(maps[0].textContent).toBe('Open in Maps');
  });
});

describe('Image fallback (TP-09)', () => {
  it('shows title and alt text when the image fails', () => {
    render(<ImageWithFallback src="/nope.jpg" alt="A museum facade" title="Museum visit" />);
    fireEvent.error(screen.getByRole('img'));
    const fb = screen.getByRole('img', { name: 'Museum visit: A museum facade' });
    expect(fb.textContent).toContain('Museum visit');
    expect(fb.textContent).toContain('A museum facade');
  });
});

describe('Offer table (TP-03)', () => {
  it('labels prices, shows local expiry with zone and supplier links', () => {
    render(<OfferTable variants={COMPLETED_FOUR.variants} />);
    const rows = screen.getAllByRole('row').slice(1);
    expect(rows).toHaveLength(9);
    expect(rows[0].getAttribute('data-offer')).toBe('off-transfer-subway');
    const hold = rows.find((r) => r.getAttribute('data-offer') === 'off-hold-flex')!;
    expect(within(hold).getByText('Refundable hold')).toBeTruthy();
    expect(within(hold).getByText('not in cash total')).toBeTruthy();
    const meals = rows.find((r) => r.getAttribute('data-offer') === 'off-meals-family')!;
    expect(within(meals).getByText('Estimate')).toBeTruthy();
    expect(within(meals).getByText('Review by (estimate expiry)')).toBeTruthy();
    expect(within(meals).getByText('Sat 9 Jan 2027, 00:00 EST')).toBeTruthy();
    expect(screen.getAllByRole('link', { name: /Open supplier page/ })).toHaveLength(9);
  });
});
