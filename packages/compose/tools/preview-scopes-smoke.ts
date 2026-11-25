/**
 * Smoke test for the preview's review tools (L5): scopes (S), grab reference (G), compare (C).
 *   bun tools/preview-scopes-smoke.ts <entry.tsx> --comp <id> --out <dir>
 * Saves one screenshot per scope mode and one with the compare wipe, and prints what the page said.
 */
import { mkdirSync, rmSync, existsSync } from 'node:fs';
import * as path from 'node:path';
import puppeteer from 'puppeteer-core';
import { parseArgs } from '../src/cli/main.ts';
import { startPreview } from '../src/preview/server.ts';
import { findChrome } from '../src/render/chrome.ts';
import { glLaunchArgs } from '../src/render/renderer.ts';

const { positional, flags } = parseArgs(process.argv.slice(2));
const entry = path.resolve(positional[0]!);
const out = path.resolve(flags.get('out')!);
mkdirSync(out, { recursive: true });
const refsDir = path.join(path.dirname(entry), 'refs');
const hadRefs = existsSync(refsDir);
const server = await startPreview({ entry, comp: flags.get('comp')! });
const browser = await puppeteer.launch({ executablePath: findChrome().path, headless: true, args: glLaunchArgs('gpu') });
const report: Record<string, unknown> = {};
try {
  const page = await browser.newPage();
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.setViewport({ width: 1600, height: 1000 });
  await page.goto(`${server.url}?q=preview&warm=0`, { waitUntil: 'load' });
  await page.waitForFunction(() => /ms|RENDERED/.test(document.getElementById('hud')?.textContent ?? ''), { timeout: 180000 });
  for (const mode of ['waveform', 'vectorscope', 'histogram', 'false-colour']) {
    await page.keyboard.press('s');
    await new Promise((r) => setTimeout(r, 600));
    await page.screenshot({ path: path.join(out, `scope-${mode}.png`) });
  }
  await page.keyboard.press('s'); // off
  await page.keyboard.press('g');
  await new Promise((r) => setTimeout(r, 1200));
  report.afterGrab = await page.$eval('#hud', (e) => e.textContent);
  await page.keyboard.press('c');
  await new Promise((r) => setTimeout(r, 1200));
  const box = await page.$eval('#overlay', (e) => {
    const r = e.getBoundingClientRect();
    return { x: r.left, y: r.top, w: r.width, h: r.height };
  });
  await page.mouse.move(box.x + box.w * 0.35, box.y + box.h * 0.5);
  await new Promise((r) => setTimeout(r, 400));
  await page.screenshot({ path: path.join(out, 'compare-wipe.png') });
  report.errors = errors;
} finally {
  await browser.close();
  server.stop();
  // Leave no test references behind in an example folder that had none.
  if (!hadRefs && existsSync(refsDir)) rmSync(refsDir, { recursive: true });
}
process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
process.exit(0);
