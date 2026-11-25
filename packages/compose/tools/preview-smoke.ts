/**
 * Smoke test for `kc preview`: starts the preview server on a film, opens it in headless Chrome
 * (GPU), plays for a few seconds and reports what the player measured (live fps, dropped frames,
 * per-frame cost, cached frames), saves a screenshot, and optionally writes and removes a test note.
 *
 *   bun tools/preview-smoke.ts <entry.tsx> --comp <id> [--audio f] [--project dir --asset id]
 *        [--q draft|preview|full] [--t <s>] [--seconds <n>] [--shot out.png] [--note]
 */
import { rmSync, existsSync } from 'node:fs';
import * as path from 'node:path';
import puppeteer from 'puppeteer-core';
import { findChrome } from '../src/render/chrome.ts';
import { glLaunchArgs } from '../src/render/renderer.ts';
import { startPreview } from '../src/preview/server.ts';
import { parseArgs } from '../src/cli/main.ts';

const { positional, flags } = parseArgs(process.argv.slice(2));
const entry = positional[0]!;
const server = await startPreview({
  entry,
  comp: flags.get('comp')!,
  audio: flags.get('audio'),
  project: flags.get('project'),
  asset: flags.get('asset'),
});
const renderSpec = flags.get('render');
if (renderSpec) {
  const [a, b] = renderSpec.split('-').map(Number);
  const t0 = Date.now();
  const res = await (await fetch(`${server.url}cache/render`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ from: a, to: b }) })).json();
  for (;;) {
    await new Promise((r) => setTimeout(r, 1000));
    const c = (await (await fetch(`${server.url}cache`)).json()) as { job: unknown; frames: number[] };
    if (c.job === null) {
      process.stderr.write(`rendered ${JSON.stringify(res)} in ${Date.now() - t0} ms; cached frames now ${c.frames.length}
`);
      break;
    }
  }
}
const q = flags.get('q') ?? 'draft';
const t = flags.get('t') ?? '0';
const seconds = Number(flags.get('seconds') ?? 6);
const report: Record<string, unknown> = { url: server.url, quality: q, startT: Number(t) };
const browser = await puppeteer.launch({
  executablePath: findChrome().path,
  headless: true,
  args: [...glLaunchArgs('gpu'), '--autoplay-policy=no-user-gesture-required'],
});
try {
  const page = await browser.newPage();
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  page.on('response', (r) => r.status() >= 400 && errors.push(`${r.status()} ${r.url()}`));
  await page.setViewport({ width: 1600, height: 1000 });
  const t0 = Date.now();
  await page.goto(`${server.url}?q=${q}&t=${t}`, { waitUntil: 'load' });
  await page.waitForFunction(() => document.getElementById('tc')?.textContent?.includes('/'), { timeout: 120000 });
  // Wait for the first frame to be drawn (the HUD shows a cost once a live frame is done).
  await page.waitForFunction(() => /ms|RENDERED/.test(document.getElementById('hud')?.textContent ?? ''), { timeout: 180000 });
  report.firstFrameMs = Date.now() - t0;
  await page.keyboard.press('Space');
  await new Promise((r) => setTimeout(r, seconds * 1000));
  report.hudWhilePlaying = await page.$eval('#hud', (e) => e.textContent);
  await page.keyboard.press('Space');
  report.timecodeAfter = await page.$eval('#tc', (e) => e.textContent);
  report.banner = await page.$eval('#banner', (e) => (e as HTMLElement).style.display === 'block' ? e.textContent : null);
  const shot = flags.get('shot');
  if (shot) await page.screenshot({ path: shot });
  if (flags.has('note') && flags.get('project')) {
    await page.keyboard.press('n');
    const box = await page.$eval('#overlay', (e) => {
      const r = e.getBoundingClientRect();
      return { x: r.left, y: r.top, w: r.width, h: r.height };
    });
    await page.mouse.move(box.x + box.w * 0.3, box.y + box.h * 0.3);
    await page.mouse.down();
    await page.mouse.move(box.x + box.w * 0.55, box.y + box.h * 0.6, { steps: 8 });
    await page.mouse.up();
    await page.type('#notebox textarea', 'SMOKE TEST note: preview-smoke, safe to delete');
    await page.click('#notebox button[data-act="save"]');
    await new Promise((r) => setTimeout(r, 2500));
    const listed = (await (await fetch(`${server.url}notes`)).json()) as { requests: Array<{ id: string; note: string; box: unknown; crop: string | null }> };
    const mine = listed.requests.filter((n) => n.note.startsWith('SMOKE TEST'));
    report.note = mine.map((n) => ({ id: n.id, box: n.box, crop: n.crop }));
    // Remove the test note and its crop again.
    const project = path.resolve(flags.get('project')!);
    for (const n of mine) {
      const file = path.join(project, '.kinema', 'requests', `${n.id}.json`);
      if (existsSync(file)) rmSync(file);
      if (n.crop && existsSync(n.crop)) rmSync(n.crop);
    }
    report.noteRemoved = mine.length;
  }
  report.errors = errors.slice(0, 10);
} finally {
  await browser.close();
  server.stop();
}
process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
process.exit(0);
