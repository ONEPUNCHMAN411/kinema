/**
 * Check PREVIEW-DRIFT (A4): render a few frames through the bake path (`kc still`), draw the same
 * frames live in `kc preview` at full quality, and compare. Fails when the mean absolute RGB
 * difference of any frame exceeds 2/255.
 *
 *   bun tools/preview-drift.ts <entry.tsx> --comp <id> [--frames 0,40,80] [--out dir]
 *
 * Prints one JSON report; exit code 1 when the check fails.
 */
import { mkdirSync, readFileSync } from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import puppeteer from 'puppeteer-core';
import { parseArgs } from '../src/cli/main.ts';
import { PREVIEW_DRIFT_LIMIT, meanAbsDiff, type DriftResult } from '../src/preview/drift.ts';
import { startPreview } from '../src/preview/server.ts';
import { findChrome } from '../src/render/chrome.ts';
import { glLaunchArgs } from '../src/render/renderer.ts';

const { positional, flags } = parseArgs(process.argv.slice(2));
const entry = path.resolve(positional[0]!);
const comp = flags.get('comp')!;
const frames = (flags.get('frames') ?? '0,30,60').split(',').map(Number);
const outDir = path.resolve(flags.get('out') ?? path.join(os.tmpdir(), `kc-drift-${Date.now()}`));
mkdirSync(outDir, { recursive: true });

// 1. Bake path: one still per frame, through the normal CLI.
const kc = path.resolve(import.meta.dir, '..', 'bin', 'kc.ts');
const baked: string[] = [];
for (const f of frames) {
  const out = path.join(outDir, `bake-${f}.png`);
  const p = Bun.spawnSync(['bun', kc, 'still', entry, '--comp', comp, '--frame', String(f), '--out', out], { stdout: 'pipe', stderr: 'pipe' });
  if (p.exitCode !== 0) {
    process.stdout.write(`${JSON.stringify({ ok: false, code: 'PREVIEW-DRIFT', error: `kc still failed on frame ${f}`, stderr: p.stderr.toString().slice(-800) })}\n`);
    process.exit(1);
  }
  baked.push(out);
}

// 2. Live path: the preview page at full quality, frames drawn through the player's own seek.
const server = await startPreview({ entry, comp });
const browser = await puppeteer.launch({ executablePath: findChrome().path, headless: true, args: glLaunchArgs('gpu') });
const rows: Array<{ frame: number } & DriftResult & { pass: boolean }> = [];
try {
  const page = await browser.newPage();
  await page.setViewport({ width: 1600, height: 1000 });
  await page.goto(`${server.url}?q=full`, { waitUntil: 'load' });
  await page.waitForFunction(() => typeof (window as unknown as { __kcGrab?: unknown }).__kcGrab === 'function' && document.getElementById('tc')?.textContent?.includes('/'), { timeout: 120000 });
  // Let the player draw its own first frame (and load every asset) before seeking alongside it.
  await page.waitForFunction(() => /ms|RENDERED/.test(document.getElementById('hud')?.textContent ?? ''), { timeout: 300000 });
  for (let i = 0; i < frames.length; i++) {
    const f = frames[i]!;
    const live = await page.evaluate((fr) => (window as unknown as { __kcGrab: (n: number) => Promise<string> }).__kcGrab(fr), f);
    const bake = `data:image/png;base64,${readFileSync(baked[i]!).toString('base64')}`;
    // Decode both in the page (no PNG library needed here) and return raw RGBA.
    const [a, b] = await page.evaluate(async (x, y) => {
      const decode = async (url: string) => {
        const img = await createImageBitmap(await (await fetch(url)).blob(), { colorSpaceConversion: 'none', premultiplyAlpha: 'none' });
        const c = new OffscreenCanvas(img.width, img.height);
        const g = c.getContext('2d')!;
        g.drawImage(img, 0, 0);
        return Array.from(g.getImageData(0, 0, img.width, img.height).data);
      };
      return [await decode(x), await decode(y)];
    }, live, bake);
    const r = meanAbsDiff(Uint8Array.from(a), Uint8Array.from(b));
    rows.push({ frame: f, ...r, pass: r.mean <= PREVIEW_DRIFT_LIMIT });
  }
} finally {
  await browser.close();
  server.stop();
}
const ok = rows.every((r) => r.pass);
process.stdout.write(`${JSON.stringify({ ok, code: 'PREVIEW-DRIFT', limit: PREVIEW_DRIFT_LIMIT, frames: rows, stills: outDir }, null, 2)}\n`);
process.exit(ok ? 0 : 1);
