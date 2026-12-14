import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { useState } from 'react';
import { ApiError, api } from '../api/client';
import { TripBriefForm } from '../components/TripBriefForm';
import { DEFAULT_FORM, mapBriefErrors, toWire, type BriefForm, type MappedErrors } from '../lib/brief';
import { resetDb } from '../mocks/db';
import { server } from '../mocks/node';
import severalFields from '../../../../contracts/examples/valid/error__several_fields.json';

beforeAll(() => server.listen({ onUnhandledRequest: 'error' }));
afterEach(() => { server.resetHandlers(); resetDb(); });
afterAll(() => server.close());

describe('brief error mapping', () => {
  it('maps the contract several-fields envelope to form controls', () => {
    const m = mapBriefErrors(severalFields.errors, 'fixed');
    expect(Object.keys(m.fields).sort()).toEqual(['end', 'origin']);
    expect(m.fields.origin).toMatch(/Local-only trip/);
    expect(m.form).toEqual([]);
  });
  it('maps flexible-date paths, indexed paths and unknown fields', () => {
    const m = mapBriefErrors([
      { code: 'outside_horizon', field: 'dates.latest', retryable: false },
      { code: 'inconsistent_party', field: 'party.child_age_bands[1]', retryable: false },
      { code: 'mystery', field: 'weird', retryable: false, message: 'Server says no' },
    ], 'flexible');
    expect(m.fields.latest).toMatch(/planning horizon/);
    expect(m.fields.children).toBeTruthy();
    expect(m.form).toEqual(['Server says no']);
  });
  it('builds the wire brief from the worked case form', () => {
    expect(toWire(DEFAULT_FORM)).toMatchObject({
      destination: 'nyc', origin: 'BOS', local_only: false, dates: { start: '2027-01-16', end: '2027-01-17' },
      party: { adults: 2, child_age_bands: ['6-12'], rooms: 1 }, budget: { currency: 'USD', minor: 120000 },
      required: ['step_free', 'vegetarian_lunch'], preferred: ['slow_pace', 'museum'], interests: ['museum'],
    });
    expect(toWire({ ...DEFAULT_FORM, localOnly: true }).origin).toBeNull();
  });
});

function Harness() {
  const [form, setForm] = useState<BriefForm>({ ...DEFAULT_FORM, end: '2027-07-01' });
  const [errors, setErrors] = useState<MappedErrors>({ fields: {}, form: [] });
  return (
    <TripBriefForm value={form} onChange={setForm} busy={false} hasTrip={false} errors={errors}
      onSubmit={async () => {
        try { await api.createTrip(toWire(form)); setErrors({ fields: {}, form: [] }); }
        catch (e) { if (e instanceof ApiError) setErrors(mapBriefErrors(e.errors, form.dateMode)); }
      }} />
  );
}

describe('Trip brief form with the mock API', () => {
  it('shows outside_horizon next to the end date with aria-describedby and keeps entries', async () => {
    render(<Harness />);
    const origin = screen.getByLabelText('Travelling from') as HTMLInputElement;
    fireEvent.change(origin, { target: { value: 'BOS' } });
    fireEvent.click(screen.getByRole('button', { name: 'Make my plans' }));
    const end = screen.getByLabelText('Depart') as HTMLInputElement;
    await waitFor(() => expect(end.getAttribute('aria-invalid')).toBe('true'));
    const ids = end.getAttribute('aria-describedby')!.split(' ');
    const msg = document.getElementById(ids[0])!;
    expect(msg.textContent).toMatch(/outside the planning horizon/);
    expect(end.value).toBe('2027-07-01'); // entries retained
    expect(origin.value).toBe('BOS');
    expect(screen.getByRole('alert').textContent).toMatch(/Depart|End date/);
  });

  it('offers Local-only trip when origin is blank', async () => {
    render(<Harness />);
    fireEvent.change(screen.getByLabelText('Travelling from'), { target: { value: '' } });
    fireEvent.change(screen.getByLabelText('Depart'), { target: { value: '2027-01-17' } });
    fireEvent.click(screen.getByRole('button', { name: 'Make my plans' }));
    await waitFor(() => expect(screen.getByLabelText('Travelling from').getAttribute('aria-invalid')).toBe('true'));
    fireEvent.click(screen.getByLabelText('Local-only trip'));
    expect((screen.getByLabelText('Travelling from') as HTMLInputElement).disabled).toBe(true);
  });
});
