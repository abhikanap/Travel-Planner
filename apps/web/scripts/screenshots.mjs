// Mock-mode journey screenshots at 1280 px and 390 px (playwright-core + system Chrome).
// Usage: start `npm run dev:mock -- --port 5199 --strictPort`, then `node scripts/screenshots.mjs [baseUrl] [outDir]`.
import { chromium } from 'playwright-core';
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const base = process.argv[2] ?? 'http://127.0.0.1:5199/';
const out = resolve(process.argv[3] ?? resolve(import.meta.dirname, '../../../evidence/W03d/screenshots'));
mkdirSync(out, { recursive: true });
const executablePath = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

const report = { base, generated_at: new Date().toISOString(), widths: {} };

async function shot(page, selector, name) {
  const el = page.locator(selector);
  await el.scrollIntoViewIfNeeded();
  await page.waitForTimeout(700); // let entrance animations settle
  await el.screenshot({ path: resolve(out, name) });
  return name;
}

async function overflow(page) {
  return page.evaluate(() => ({ scrollWidth: document.documentElement.scrollWidth, innerWidth: window.innerWidth }));
}

async function journey(width) {
  const browser = await chromium.launch({ executablePath, headless: true });
  const ctx = await browser.newContext({ viewport: { width, height: 900 }, timezoneId: 'America/New_York', locale: 'en-US', deviceScaleFactor: 1 });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  const httpStatusLogs = []; // Chrome logs every non-2xx fetch; expected ones (422 brief, 404 no selection yet, 503 stream) land here
  page.on('console', (m) => {
    if (m.type() !== 'error') return;
    if (/Failed to load resource: the server responded with a status of (422|404|409|503)/.test(m.text()) || /EventSource/.test(m.text())) httpStatusLogs.push(m.text());
    else errors.push(m.text());
  });
  const r = { files: [], checks: {}, overflow: {}, errors, httpStatusLogs };
  const sfx = `${width}.png`;

  await page.goto(base);
  await page.evaluate(() => { localStorage.clear(); sessionStorage.clear(); });
  await page.reload();
  await page.getByRole('heading', { name: 'Trip brief' }).waitFor();
  r.files.push(await shot(page, '#brief', `01-brief-${sfx}`));
  r.overflow.brief = await overflow(page);

  // 422 outside_horizon: end after 2027-06-30, entries retained
  await page.getByLabel('Depart').fill('2027-07-01');
  await page.getByRole('button', { name: 'Make my plans' }).click();
  await page.locator('.field-error').first().waitFor();
  r.checks.horizon_error = await page.getByLabel('Depart').getAttribute('aria-invalid');
  r.checks.retained_end = await page.getByLabel('Depart').inputValue();
  r.files.push(await shot(page, '#brief', `02-brief-error-${sfx}`));

  // Valid worked case at USD 1,200
  await page.getByLabel('Depart').fill('2027-01-17');
  await page.getByRole('button', { name: 'Make my plans' }).click();
  const research = page.locator('.stage[data-stage="research"] .stage-toggle');
  await page.locator('.stage[data-stage="research"].stage-active').waitFor({ timeout: 10000 });
  await research.focus();
  await page.keyboard.press('Enter'); // expand with the keyboard
  await page.waitForTimeout(1600);
  r.checks.focus_kept_mid_run = await page.evaluate(() => document.activeElement?.closest('.stage')?.className ?? null);
  r.checks.connection_mid_run = await page.locator('.conn').textContent();
  r.files.push(await shot(page, '#status', `03-inspector-mid-run-${sfx}`));
  r.checks.focus_after_updates = await page.evaluate(() => document.activeElement?.textContent ?? null);

  await page.locator('.terminal-completed').waitFor({ timeout: 20000 });
  await page.getByTestId('total-interest_led').waitFor();
  r.checks.totals_1200 = await page.locator('[data-testid^="total-"]').allTextContents();
  r.files.push(await shot(page, '#compare', `04-compare-cap-1200-${sfx}`));
  r.overflow.compare = await overflow(page);

  r.files.push(await shot(page, '#offers', `05-offers-${sfx}`));

  await page.locator('#fineprint').scrollIntoViewIfNeeded();
  await page.getByRole('button', { name: 'Try Fri 18:00' }).click();
  await page.locator('.answer blockquote').waitFor();
  r.checks.policy_1800 = await page.locator('.answer-amount').textContent();
  r.files.push(await shot(page, '#fineprint', `06-policy-1800-${sfx}`));

  r.files.push(await shot(page, '#itinerary', `07-itinerary-${sfx}`));
  r.checks.itinerary_headers = await page.locator('#itinerary table').first().locator('th').allTextContents();

  // Select Flexible/Comfort with the keyboard, then reload the page
  const flex = page.getByRole('article', { name: 'Flexible/Comfort' }).getByRole('button', { name: 'Select this plan' });
  await flex.focus();
  await page.keyboard.press('Space');
  await page.getByRole('article', { name: 'Flexible/Comfort' }).getByText(/Saved · rev 1/).waitFor();
  await page.reload();
  await page.locator('.saved-card h3', { hasText: 'Flexible/Comfort' }).waitFor({ timeout: 15000 });
  await page.getByRole('button', { name: 'Reload saved plan' }).click();
  await page.getByText(/Reloaded from the server/).waitFor();
  r.checks.saved_after_reload = await page.locator('.saved-card h3').textContent();
  await page.getByRole('article', { name: 'Flexible/Comfort' }).getByText(/Saved · rev 1/).waitFor({ timeout: 15000 });
  r.checks.compare_marks_saved_after_reload = true;
  r.files.push(await shot(page, '#saved', `08-saved-plan-after-reload-${sfx}`));

  // Cap USD 1,000 → only Value; edit budget and re-run via the brief (PATCH If-Match + new run)
  await page.getByLabel('Total cash cap (USD, whole party)').fill('1000');
  await page.getByRole('button', { name: 'Update brief and re-run' }).click();
  await page.waitForTimeout(500);
  await page.locator('.terminal-completed').waitFor({ timeout: 20000 });
  await page.locator('.compare-summary', { hasText: '1 of 4' }).waitFor();
  r.checks.cap_1000_missing = await page.locator('.card.missing .reason').allTextContents();
  r.files.push(await shot(page, '#compare', `09-compare-cap-1000-${sfx}`));
  r.overflow.final = await overflow(page);

  await page.emulateMedia({ reducedMotion: 'reduce' });
  r.checks.reduced_motion_animation = await page.evaluate(() => getComputedStyle(document.querySelector('.panel')).animationName);

  await browser.close();
  return r;
}

for (const w of [1280, 390]) report.widths[w] = await journey(w);
for (const [w, r] of Object.entries(report.widths)) {
  for (const [k, o] of Object.entries(r.overflow)) r.overflow[k].ok = o.scrollWidth <= o.innerWidth;
  console.log(w, JSON.stringify(r.checks), JSON.stringify(r.overflow), 'errors:', r.errors.length);
}
writeFileSync(resolve(out, '../screenshots-report.json'), JSON.stringify(report, null, 2));
