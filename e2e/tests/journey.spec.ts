// W05a · Real-stack traveler journey (Compose: PostgreSQL, tp-api serving the UI, fixture tp-worker).
// Runs at 1280 px and 390 px (Playwright projects). Every expected number comes from specs/000 §3.
import { execFileSync } from 'node:child_process';
import { test, expect, type Page, type Response } from '@playwright/test';
import {
  apiEvents, deliveries, freshPage, money, overflow, setWorkedBrief, shooter, tabTo, uiEventList, watchErrors,
  type ApiEvent,
} from './support';

const PROJECT = process.env.TP_COMPOSE_PROJECT ?? 'tp-w05a';
const STAGES = ['brief', 'research', 'eligibility', 'scheduling', 'model_proposal', 'validation', 'publication'];

const runIdFrom = async (p: Promise<Response>) => ((await (await p).json()) as { run_id: string }).run_id;
const runCreated = (page: Page) =>
  page.waitForResponse((r) => r.request().method() === 'POST' && /\/api\/v1\/trips\/[^/]+\/runs$/.test(r.url()) && r.status() === 202);

/** Inspector rows must equal what the API history implies: 7 stage rows, no duplicates, tools per stage. */
async function assertInspectorMatches(page: Page, events: ApiEvent[]) {
  const rows = page.locator('#status li.stage');
  await expect(rows).toHaveCount(STAGES.length);
  expect(await rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-stage')))).toEqual(STAGES);
  await expect(page.locator('#status li.stage.stage-passed')).toHaveCount(STAGES.length);
  for (const stage of STAGES) {
    const expectedTools = [...new Set(events.filter((e) => e.kind === 'tool_finished' && e.stage === stage).map((e) => e.tool))].sort();
    const row = page.locator(`#status li.stage[data-stage="${stage}"]`);
    const toggle = row.locator('.stage-toggle');
    if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
    const shown = (await row.locator('ul.tools > li > span.mono').allTextContents()).sort();
    expect(shown, `tools shown for ${stage}`).toEqual(expectedTools);
    await toggle.click(); // collapse again
  }
  await expect(page.locator('#status .terminal')).toHaveCount(1);
}

/** TP-13: the UI's event list (first delivery per seq) equals GET /runs/{id}/events, in order. */
async function reconcile(page: Page, request: Parameters<typeof apiEvents>[0], runId: string) {
  const api = await apiEvents(request, runId);
  const seqs = api.map((e) => e.seq);
  expect(seqs, 'API history is gapless from seq 1').toEqual(api.map((_, i) => i + 1));
  expect(api.filter((e) => e.kind === 'run_completed'), 'exactly one terminal event').toHaveLength(1);
  // The recorder reads poll responses from a clone, which can settle just after the UI renders.
  await expect.poll(async () => uiEventList(await deliveries(page, runId)).length, { timeout: 5_000 }).toBeGreaterThanOrEqual(api.length);
  const ds = await deliveries(page, runId);
  const ui = uiEventList(ds);
  expect(ui, 'UI event list equals JSON replay').toEqual(api.map((e) => ({ seq: e.seq, kind: e.kind, stage: e.stage })));
  return { api, deliveries: ds.length, duplicatesDropped: ds.length - ui.length, viaSse: ds.filter((d) => d.via === 'sse').length, viaPoll: ds.filter((d) => d.via === 'poll').length };
}

test.describe('traveler journey on the real stack', () => {
  test('worked brief → compare → offers → itinerary → policy → select → cap → horizon', async ({ page, request, context }, info) => {
    const errs = watchErrors(page);
    const shot = shooter(page, info);
    const notes: Record<string, unknown> = {};
    await freshPage(page);

    await test.step('brief: set the worked case explicitly (TP-01 inputs)', async () => {
      await setWorkedBrief(page);
      await shot(page.locator('#brief'), 'brief-worked-case');
    });

    let runId = '';
    await test.step('TP-13 live inspector shows an active stage before completion; survives going offline', async () => {
      const created = runCreated(page);
      await page.getByRole('button', { name: 'Make my plans' }).click();
      runId = await runIdFrom(created);
      const active = page.locator('#status li.stage.stage-active');
      await expect(active).toHaveCount(1, { timeout: 15_000 });
      const activeStage = await active.getAttribute('data-stage');
      expect(await page.locator('#status .terminal').count(), 'no terminal state yet while a stage is active').toBe(0);
      const run = await (await request.get(`/api/v1/runs/${runId}`)).json();
      expect(['queued', 'running']).toContain(run.state);
      notes.active_stage_seen = activeStage;
      notes.run_state_while_active = run.state;
      await shot(page.locator('#status'), 'inspector-active-stage');

      // Interrupt the live connection: the browser goes offline mid-run, then returns. Chrome's
      // offline emulation does not cut an already-open stream, so the recorder also drops the
      // open EventSource the way a lost network does (close + error event).
      await context.setOffline(true);
      await page.evaluate(() => (window as unknown as { __tpE2E: { dropStreams: () => number } }).__tpE2E.dropStreams());
      await expect(page.locator('#status .conn')).toContainText('Reconnecting', { timeout: 5_000 });
      await page.waitForTimeout(1_500);
      notes.connection_while_offline = await page.locator('#status .conn').textContent();
      await shot(page.locator('#status'), 'inspector-offline');
      await context.setOffline(false);

      await expect(page.locator('#status .terminal-completed')).toBeVisible({ timeout: 45_000 });
      await shot(page.locator('#status'), 'inspector-completed');
      const r = await reconcile(page, request, runId);
      notes.reconcile = { events: r.api.length, deliveries: r.deliveries, duplicates_dropped: r.duplicatesDropped, via_sse: r.viaSse, via_poll: r.viaPoll };
      await assertInspectorMatches(page, r.api);
    });

    await test.step('TP-05 compare: 995 / 1,025 / 1,055 / 1,115 and the hold note; replay hit, no fallback', async () => {
      const compare = page.locator('#compare');
      await expect(compare.getByTestId('total-interest_led')).toBeVisible();
      for (const [label, text] of [['value', 'USD 995'], ['balanced', 'USD 1,025'], ['flexible_comfort', 'USD 1,055'], ['interest_led', 'USD 1,115']]) {
        await expect(compare.getByTestId(`total-${label}`)).toHaveText(text);
      }
      await expect(compare.locator('.compare-summary')).toContainText('4 of 4');
      await expect(compare.getByRole('article', { name: 'Flexible/Comfort' }).locator('.hold')).toHaveText('Refundable hold USD 100 — not in cash total');
      await expect(compare.locator('.compare-summary')).toContainText('model fixture · ok');
      await expect(compare.getByText('Deterministic fallback used')).toHaveCount(0);
      const v = await (await request.get(`/api/v1/runs/${runId}/variants`)).json();
      expect(v.model).toMatchObject({ profile: 'fixture', outcome: 'ok' });
      expect(v.variants.map((x: { fallback: boolean }) => x.fallback)).toEqual([false, false, false, false]);
      notes.model = v.model;
      await shot(compare, 'compare-cap-1200');
    });

    await test.step('TP-03 offer table sorted by party total, then fresher check, then ID; handoff + expiry each row', async () => {
      const rows = page.locator('#offers table.offers').first().locator('tbody tr');
      const n = await rows.count();
      expect(n).toBeGreaterThan(5);
      const totals: number[] = [];
      for (let i = 0; i < n; i++) {
        const row = rows.nth(i);
        totals.push(money(await row.locator('td[data-label="Party total"]').evaluate((td) => td.firstChild?.textContent ?? '')));
        await expect(row.getByRole('link', { name: /Open supplier page/ })).toHaveAttribute('href', /^https?:\/\//);
        await expect(row.locator('td[data-label="Expires (local)"]')).toContainText('America/New_York');
      }
      expect(totals, 'party totals ascending').toEqual([...totals].sort((a, b) => a - b));
      // Exact order matches the TP-03 rule applied to the API cost lines.
      const v = await (await request.get(`/api/v1/runs/${runId}/variants`)).json();
      const lines = new Map<string, { offer_id: string; party_total_minor: number; checked_at: string }>();
      for (const variant of v.variants) for (const l of variant.cost_lines) if (!lines.has(l.offer_id)) lines.set(l.offer_id, l);
      const expected = [...lines.values()].sort((a, b) => a.party_total_minor - b.party_total_minor || Date.parse(b.checked_at) - Date.parse(a.checked_at) || (a.offer_id < b.offer_id ? -1 : 1)).map((l) => l.offer_id);
      expect(await rows.evaluateAll((trs) => trs.map((tr) => tr.getAttribute('data-offer')))).toEqual(expected);
      await expect(page.locator('#offers tr[data-offer="off-hold-flex"]')).toContainText('not in cash total');
      notes.offer_order = expected;
      await shot(page.locator('#offers'), 'offers-sorted');
    });

    await test.step('TP-04 itinerary: headers, buffer + rest rows, durations, Open in Maps', async () => {
      const it = page.locator('#itinerary');
      const table = it.locator('table.itinerary').first();
      await expect(table.locator('thead th')).toHaveText(['Local time', 'Planned item', 'Duration']);
      expect(await it.locator('tr.row-buffer').count()).toBeGreaterThan(0);
      expect(await it.locator('tr.row-rest').count()).toBeGreaterThan(0);
      for (const d of await it.locator('td[data-label="Duration"]').allTextContents()) expect(d).toMatch(/^\d+ min$/);
      const maps = it.getByRole('link', { name: /in Maps/ });
      expect(await maps.count()).toBeGreaterThan(0);
      for (const href of await maps.evaluateAll((as) => as.map((a) => a.getAttribute('href')))) expect(href).toMatch(/^https:\/\/www\.google\.com\/maps/);
      notes.itinerary_rows = await it.locator('tbody tr').count();
      await shot(it, 'itinerary');
    });

    await test.step('TP-06 policy Q&A: 17:59 → USD 0, 18:00 → USD 320, quoted clause', async () => {
      const fp = page.locator('#fineprint');
      await fp.getByLabel('Fare or rate').selectOption('off-hotel-flex');
      await fp.getByRole('button', { name: 'Try Fri 17:59' }).click();
      await expect(fp.locator('.answer-amount')).toHaveText('USD 0');
      await expect(fp.locator('.answer blockquote')).toContainText('Cancel before January 15 at 18:00 New York time for a full refund');
      await expect(fp.locator('.answer cite')).toHaveText('Cancellation · refundable room');
      await shot(fp, 'policy-1759');
      await fp.getByRole('button', { name: 'Try Fri 18:00' }).click();
      await expect(fp.locator('.answer-amount')).toHaveText('USD 320');
      await expect(fp.locator('.answer blockquote')).toContainText('From 18:00, the one-night charge is retained.');
      await expect(fp.locator('.answer .deadline')).toContainText('America/New_York');
      await shot(fp, 'policy-1800');
    });

    await test.step('TP-05 select Flexible/Comfort, reload the page, same plan selected', async () => {
      const card = page.locator('#compare').getByRole('article', { name: 'Flexible/Comfort' });
      await card.getByRole('button', { name: 'Select this plan' }).click();
      await expect(card.getByText('Saved · rev 1')).toBeVisible();
      const before = await page.locator('#saved dl dd.mono').first().textContent();
      await page.reload();
      await expect(page.locator('#saved .saved-card h3')).toHaveText('Flexible/Comfort', { timeout: 15_000 });
      await expect(page.locator('#saved .saved-card .total')).toHaveText('USD 1,055');
      await expect(page.locator('#compare').getByRole('article', { name: 'Flexible/Comfort' }).getByText('Saved · rev 1')).toBeVisible({ timeout: 15_000 });
      expect(await page.locator('#saved dl dd.mono').first().textContent()).toBe(before);
      // TP-13: a fresh page reconstructs the same history from seq 0.
      await expect(page.locator('#status .terminal-completed')).toBeVisible();
      const again = await reconcile(page, request, runId);
      await assertInspectorMatches(page, again.api);
      notes.reload_reconcile = { events: again.api.length, deliveries: again.deliveries };
      await shot(page.locator('#saved'), 'saved-after-reload');
    });

    await test.step('TP-05 cap USD 1,000 re-run: only Value selectable, 3 over-cap reasons, Interest-led cites USD 1,115', async () => {
      await page.getByLabel('Total cash cap (USD, whole party)').fill('1000');
      const created = runCreated(page);
      await page.getByRole('button', { name: 'Update brief and re-run' }).click();
      const capRun = await runIdFrom(created);
      expect(capRun).not.toBe(runId);
      await expect(page.locator('#status .terminal-completed')).toBeVisible({ timeout: 45_000 });
      const compare = page.locator('#compare');
      await expect(compare.locator('.compare-summary')).toContainText('1 of 4');
      await expect(compare.getByTestId('total-value')).toHaveText('USD 995');
      const enabled = compare.locator('article.card').getByRole('button', { name: 'Select this plan' }).and(page.locator(':enabled'));
      await expect(enabled).toHaveCount(1);
      await expect(compare.getByRole('article', { name: 'Value' }).getByRole('button', { name: 'Select this plan' })).toBeEnabled();
      const missing = compare.locator('article.card.missing');
      await expect(missing).toHaveCount(3);
      await expect(missing.locator('.chip')).toHaveText(['Over cap', 'Over cap', 'Over cap']);
      await expect(compare.getByRole('article', { name: 'Interest-led' }).locator('.reason')).toContainText('USD 1,115');
      notes.cap_1000_reasons = await missing.locator('.reason').allTextContents();
      const r = await reconcile(page, request, capRun);
      notes.cap_reconcile = { events: r.api.length, deliveries: r.deliveries };
      await shot(compare, 'compare-cap-1000');
    });

    await test.step('TP-01 end date 2027-07-01 shows the field error; entries kept', async () => {
      const depart = page.locator('#brief').getByLabel('Depart');
      await depart.fill('2027-07-01');
      await page.getByRole('button', { name: 'Update brief and re-run' }).click();
      await expect(depart).toHaveAttribute('aria-invalid', 'true');
      const err = page.locator('#brief .field-error').first();
      await expect(err).toContainText('outside the planning horizon');
      await expect(page.locator('#brief .error-summary')).toContainText('End date');
      await expect(depart).toHaveValue('2027-07-01');
      await shot(page.locator('#brief'), 'brief-horizon-error');
    });

    await test.step('no uncaught page errors, no horizontal overflow', async () => {
      const o = await overflow(page);
      notes.overflow = o;
      expect(o.scrollWidth).toBeLessThanOrEqual(o.innerWidth);
      notes.page_errors = errs.pageErrors;
      notes.console_errors = errs.consoleErrors;
      notes.expected_http_logs = errs.expectedHttp.length;
      expect(errs.pageErrors).toEqual([]);
      expect(errs.consoleErrors).toEqual([]);
    });
    await info.attach('journey-notes.json', { body: JSON.stringify(notes, null, 2), contentType: 'application/json' });
    console.log(`[${info.project.name}] notes ${JSON.stringify(notes)}`);
  });

  test('TP-13 SSE interrupted by an API container restart mid-run: no duplicate or missing rows', async ({ page, request }, info) => {
    test.skip(info.project.name !== 'desktop-1280', 'container restart runs once (desktop project)');
    const errs = watchErrors(page);
    const shot = shooter(page, info);
    await freshPage(page);
    await setWorkedBrief(page);
    const created = runCreated(page);
    await page.getByRole('button', { name: 'Make my plans' }).click();
    const runId = await runIdFrom(created);
    await expect(page.locator('#status li.stage.stage-active')).toHaveCount(1, { timeout: 15_000 });
    // Duplicate delivery of an already-applied event must not add a row.
    await expect.poll(async () => (await deliveries(page, runId)).filter((d) => d.via === 'sse').length).toBeGreaterThan(0);
    const injected = await page.evaluate(() => (window as unknown as { __tpE2E: { injectDuplicate: () => number } }).__tpE2E.injectDuplicate());
    expect(injected).toBe(1);
    const before = (await deliveries(page, runId)).length;
    // Kill the server end of the SSE stream for real: restart the api container.
    execFileSync('docker', ['compose', '-p', PROJECT, 'restart', '-t', '0', 'api'], { stdio: 'inherit' });
    await expect(page.locator('#status .conn')).toContainText(/Reconnecting|Updating|Live|Up to date/);
    await shot(page.locator('#status'), 'restart-reconnecting');
    await expect(page.locator('#status .terminal-completed')).toBeVisible({ timeout: 60_000 });
    const r = await reconcile(page, request, runId);
    await assertInspectorMatches(page, r.api);
    await expect(page.locator('#compare').getByTestId('total-value')).toHaveText('USD 995');
    await shot(page.locator('#status'), 'restart-completed');
    const streams = await page.evaluate(() => (window as unknown as { __tpE2E: { streamsOpened: number; streamErrors: number } }).__tpE2E);
    expect(r.duplicatesDropped, 'the injected duplicate was delivered and dropped').toBeGreaterThanOrEqual(1);
    console.log(`[restart] injected_duplicates=${injected} events=${r.api.length} delivered_before_restart=${before} deliveries=${r.deliveries} dropped_dupes=${r.duplicatesDropped} sse=${r.viaSse} poll=${r.viaPoll} streams_opened=${streams.streamsOpened} stream_errors=${streams.streamErrors}`);
    expect(streams.streamErrors, 'the stream really broke').toBeGreaterThan(0);
    expect(errs.pageErrors).toEqual([]);
  });

  test('TP-09 keyboard only: brief → compare → select', async ({ page }, info) => {
    const errs = watchErrors(page);
    const shot = shooter(page, info);
    await freshPage(page);
    const brief = page.locator('#brief');
    await page.locator('body').focus();
    // Step-free access defaults to Required; the worked brief has it Off. Arrow keys move within the radio group.
    const stepFree = brief.getByRole('group', { name: 'Step-free access', exact: true });
    await tabTo(page, stepFree.getByRole('radio', { name: 'Required', exact: true }));
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');
    await expect(stepFree.getByRole('radio', { name: 'Off', exact: true })).toBeChecked();
    // Budget: reach it with Shift+Tab from where we are, select all, type.
    const budget = brief.getByLabel('Total cash cap (USD, whole party)');
    for (let i = 0; i < 60 && !(await budget.evaluate((el) => el === document.activeElement)); i++) await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('1200');
    await expect(budget).toHaveValue('1200');
    const submit = page.getByRole('button', { name: 'Make my plans' });
    await tabTo(page, submit);
    await page.keyboard.press('Enter');
    await expect(page.locator('#status .terminal-completed')).toBeVisible({ timeout: 45_000 });
    await expect(page.locator('#compare').getByTestId('total-interest_led')).toHaveText('USD 1,115');
    const card = page.locator('#compare').getByRole('article', { name: 'Flexible/Comfort' });
    const select = card.locator('.card-actions .btn.primary');
    const presses = await tabTo(page, select, 200);
    await page.keyboard.press('Enter');
    await expect(card.getByText('Saved · rev 1')).toBeVisible();
    await expect(select).toBeFocused(); // focus stays on the control after saving
    await shot(page.locator('#compare'), 'keyboard-selected');
    console.log(`[${info.project.name}] keyboard: Tab presses to reach Flexible/Comfort select = ${presses}`);
    expect(errs.pageErrors).toEqual([]);
  });
});
