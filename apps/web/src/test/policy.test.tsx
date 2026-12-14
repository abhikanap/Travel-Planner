import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { PolicyAnswerView } from '../components/PolicyQA';
import { answerPolicy } from '../mocks/data';

describe('Policy answer rendering (TP-06)', () => {
  it('18:00 on the refundable room: USD 320, quoted text, section and local cutoff', () => {
    const { container } = render(<PolicyAnswerView answer={answerPolicy('off-hotel-flex', '2027-01-15T18:00')} />);
    expect(screen.getByText('Supported')).toBeTruthy();
    expect(screen.getByText('USD 320')).toBeTruthy();
    expect(container.querySelector('blockquote')!.textContent).toBe(
      'Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night charge is retained.');
    expect(container.querySelector('cite')!.textContent).toBe('Cancellation · refundable room');
    expect(screen.getByText('Fri 15 Jan 2027, 18:00')).toBeTruthy();
    expect(screen.getByText('(America/New_York)')).toBeTruthy();
  });

  it('17:59: USD 0 penalty', () => {
    render(<PolicyAnswerView answer={answerPolicy('off-hotel-flex', '2027-01-15T17:59')} />);
    expect(screen.getByText('USD 0')).toBeTruthy();
  });

  it('standard rate without terms renders Unknown with a reason and no amount', () => {
    const { container } = render(<PolicyAnswerView answer={answerPolicy('off-hotel-std', '2027-01-15T18:00')} />);
    expect(screen.getAllByText('Unknown').length).toBeGreaterThan(0);
    expect(screen.getByText(/No cancellation terms are attached to this rate/)).toBeTruthy();
    expect(container.querySelector('blockquote')).toBeNull();
    expect(container.querySelector('.answer-amount')).toBeNull();
  });

  it('missing scenario time asks for input', () => {
    render(<PolicyAnswerView answer={answerPolicy('off-hotel-flex', null)} />);
    expect(screen.getByText('Needs input')).toBeTruthy();
    expect(screen.getByText(/Missing: Scenario time local/)).toBeTruthy();
  });
});
