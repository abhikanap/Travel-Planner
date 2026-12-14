import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { Compare } from '../components/Compare';
import { CAP_1000, COMPLETED_FOUR } from '../mocks/data';

const noop = () => {};

describe('Compare (TP-05)', () => {
  it('renders four plans with cash totals and the hold outside the total', () => {
    render(<Compare data={COMPLETED_FOUR} budgetMinor={120000} selection={null} focusedId={null} saving={null} onSelect={noop} onView={noop} onEditBudget={noop} />);
    expect(screen.getByText(/4 of 4/)).toBeTruthy();
    expect(screen.getByTestId('total-value').textContent).toBe('USD 995');
    expect(screen.getByTestId('total-balanced').textContent).toBe('USD 1,025');
    expect(screen.getByTestId('total-flexible_comfort').textContent).toBe('USD 1,055');
    expect(screen.getByTestId('total-interest_led').textContent).toBe('USD 1,115');
    expect(screen.getByText('Refundable hold USD 100 — not in cash total')).toBeTruthy();
    for (const h of ['Value', 'Balanced', 'Flexible/Comfort', 'Interest-led']) expect(screen.getByRole('heading', { name: h })).toBeTruthy();
    const selects = screen.getAllByRole('button', { name: 'Select this plan' });
    expect(selects).toHaveLength(4);
    expect(selects.every((b) => !(b as HTMLButtonElement).disabled)).toBe(true);
  });

  it('at a USD 1,000 cap shows only Value; others carry over-cap reasons, disabled select and an edit-budget action', () => {
    const onEdit = vi.fn();
    render(<Compare data={CAP_1000} budgetMinor={100000} selection={null} focusedId={null} saving={null} onSelect={noop} onView={noop} onEditBudget={onEdit} />);
    expect(screen.getByText(/1 of 4/)).toBeTruthy();
    expect(screen.getByTestId('total-value').textContent).toBe('USD 995');
    expect(screen.getAllByText('Not available')).toHaveLength(3);
    const balanced = screen.getByRole('article', { name: 'Balanced' });
    expect(within(balanced).getByText(/USD 1,025, above the USD 1,000 cap/)).toBeTruthy();
    const sel = within(balanced).getByRole('button', { name: 'Select this plan' }) as HTMLButtonElement;
    expect(sel.disabled).toBe(true);
    expect(sel.getAttribute('aria-describedby')).toBe('missing-balanced');
    const edits = screen.getAllByRole('button', { name: 'Edit budget and re-run' });
    expect(edits).toHaveLength(3);
    fireEvent.click(edits[0]);
    expect(onEdit).toHaveBeenCalledOnce();
  });

  it('disables selection for a variant above the current cap', () => {
    render(<Compare data={COMPLETED_FOUR} budgetMinor={100000} selection={null} focusedId={null} saving={null} onSelect={noop} onView={noop} onEditBudget={noop} />);
    const card = screen.getByRole('article', { name: 'Interest-led' });
    expect((within(card).getByRole('button', { name: 'Select this plan' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
