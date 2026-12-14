// End-to-end journey against the REAL Compose stack (W05a). System Chrome, no browser download.
// Start the stack first (`make stack-up`), then `npm test` (or `make e2e`).
import { defineConfig } from '@playwright/test';

const baseURL = process.env.TP_E2E_BASE_URL ?? `http://127.0.0.1:${process.env.TP_APP_PORT ?? '8080'}`;

export default defineConfig({
  testDir: './tests',
  timeout: 180_000,
  expect: { timeout: 15_000 },
  fullyParallel: false,
  workers: 1, // one shared fixture worker: keep run timing deterministic
  retries: 0,
  reporter: [
    ['list'],
    ['json', { outputFile: '../evidence/W05a/e2e-report.json' }],
  ],
  outputDir: './test-results',
  use: {
    baseURL,
    channel: 'chrome',
    headless: true,
    timezoneId: 'America/New_York',
    locale: 'en-US',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'desktop-1280', use: { viewport: { width: 1280, height: 900 } } },
    { name: 'mobile-390', use: { viewport: { width: 390, height: 844 } } },
  ],
});
