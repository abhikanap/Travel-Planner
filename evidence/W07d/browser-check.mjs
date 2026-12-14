import { createRequire } from 'node:module';
const require = createRequire(process.argv[2] + '/');
const { chromium } = require('@playwright/test');
const routes = ['/', '/product/', '/architecture/', '/lifecycle/', '/contracts/', '/operations/', '/evaluation/', '/evidence/', '/delivery/', '/progress/', '/ideation/'];
const browser = await chromium.launch({ channel: 'chrome' });
let bad = 0;
for (const w of [1280, 390]) {
  const page = await browser.newPage({ viewport: { width: w, height: 900 } });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  for (const r of routes) {
    await page.goto('http://127.0.0.1:4391' + r, { waitUntil: 'networkidle' });
    await page.evaluate(() => { for (const i of document.images) i.loading = 'eager'; });
    await page.waitForTimeout(1200);
    const res = await page.evaluate(() => ({
      left: document.querySelectorAll('pre > code.language-mermaid').length,
      svgs: document.querySelectorAll('main figure svg').length,
      brokenImgs: [...document.images].filter(i => !i.complete || i.naturalWidth === 0).length,
      overflow: document.documentElement.scrollWidth > window.innerWidth + 1,
    }));
    if (res.left || res.brokenImgs || errors.length) bad++;
    console.log(w, r, JSON.stringify(res), errors.length ? errors : '');
    errors.length = 0;
  }
  await page.close();
}
await browser.close();
console.log(bad ? `FAIL ${bad}` : 'OK');
