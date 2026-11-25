/**
 * Profiles live-preview cost: seeks every frame of a composition in draft quality (headless GPU
 * Chrome, same page and settings as `kc preview`) and reports frames slower than the real-time
 * budget, grouped into spans, plus the first-visit vs second-visit cost of each slow frame (a
 * large first-visit cost means shader compilation or texture upload, not steady drawing).
 *
 *   bun tools/preview-profile.ts <entry.tsx> --comp <id> [--q draft] [--from a --to b] [--step n]
 */
import puppeteer from 'puppeteer-core';
import { findChrome } from '../src/render/chrome.ts';
import { glLaunchArgs } from '../src/render/renderer.ts';
import { startPreview } from '../src/preview/server.ts';
import { parseArgs } from '../src/cli/main.ts';

const { positional, flags } = parseArgs(process.argv.slice(2));
const server = await startPreview({ entry: positional[0]!, comp: flags.get('comp')! });
const q = flags.get('q') ?? 'draft';
const browser = await puppeteer.launch({ executablePath: findChrome().path, headless: true, args: glLaunchArgs('gpu'), protocolTimeout: 900000 });
try {
  const page = await browser.newPage();
  await page.setViewport({ width: 1600, height: 1000 });
  // Load the page but keep the player's own clock from seeking: it stays paused at frame 0.
  await page.goto(`${server.url}?q=${q}&t=0&warm=${flags.get('warm') ?? '0'}`, { waitUntil: 'load' });
  if (flags.get('warm') === '1') {
    const t0 = Date.now();
    try {
      await page.waitForFunction(() => (window as unknown as { __kcWarm?: { done: boolean } }).__kcWarm?.done === true, { timeout: 900000, polling: 500 });
    } catch (e) {
      const where = await page.evaluate(() => (window as unknown as { __kcWarm?: unknown }).__kcWarm ?? null);
      throw new Error(`warm-up did not finish in 900 s; last progress ${JSON.stringify(where)}: ${String(e)}`);
    }
    process.stderr.write(`warm-up finished in ${((Date.now() - t0) / 1000).toFixed(1)} s (page says ${JSON.stringify(await page.evaluate(() => (window as unknown as { __kcWarm?: unknown }).__kcWarm))})
`);
  }
  await page.waitForFunction(() => /ms|RENDERED|warm/.test(document.getElementById('hud')?.textContent ?? ''), { timeout: 180000 });
  const result = await page.evaluate(
    async (opts: { from: number; to: number; step: number }) => {
      const cfg = (window as unknown as { __KC_PREVIEW__: { comp: { id: string; fps: number; durationInFrames: number } } }).__KC_PREVIEW__;
      const api = window.__kinema!;
      const to = Math.min(opts.to, cfg.comp.durationInFrames - 1);
      const px = new Uint8Array(4);
      const sync = (): void => {
        const c = document.querySelector('#kc-root canvas') as HTMLCanvasElement | null;
        const gl = c?.getContext('webgl2');
        gl?.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
      };
      const first: number[] = [];
      const frames: number[] = [];
      for (let f = opts.from; f <= to; f += opts.step) {
        const t0 = performance.now();
        await api.seek({ compositionId: cfg.comp.id, frame: f });
        // Include the GPU: a 1-pixel read forces the frame to finish (no vsync rounding).
        sync();
        first.push(performance.now() - t0);
        frames.push(f);
      }
      // Second visit of the slowest 40 frames: steady cost without first-use compile/upload.
      const order = first.map((c, i) => [c, i] as const).sort((a, b) => b[0] - a[0]).slice(0, 40);
      const second: Record<number, number> = {};
      for (const [, i] of order) {
        const t0 = performance.now();
        await api.seek({ compositionId: cfg.comp.id, frame: frames[i]! });
        sync();
        second[frames[i]!] = performance.now() - t0;
      }
      return { fps: cfg.comp.fps, frames, first, second };
    },
    { from: Number(flags.get('from') ?? 0), to: Number(flags.get('to') ?? 1e9), step: Number(flags.get('step') ?? 1) },
  );
  const budget = 1000 / result.fps;
  const slow = result.frames.filter((_, i) => result.first[i]! > budget);
  const spans: Array<{ from: number; to: number; worstMs: number }> = [];
  result.frames.forEach((f, i) => {
    const c = result.first[i]!;
    if (c <= budget) return;
    const last = spans[spans.length - 1];
    if (last && f - last.to <= 6) {
      last.to = f;
      last.worstMs = Math.max(last.worstMs, c);
    } else spans.push({ from: f, to: f, worstMs: c });
  });
  const sorted = [...result.first].sort((a, b) => a - b);
  const pct = (p: number) => sorted[Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length))]!.toFixed(1);
  const worst = Object.entries(result.second)
    .map(([f, s]) => ({ frame: Number(f), firstMs: +result.first[result.frames.indexOf(Number(f))]!.toFixed(1), secondMs: +s.toFixed(1) }))
    .sort((a, b) => b.firstMs - a.firstMs)
    .slice(0, 15);
  process.stdout.write(
    `${JSON.stringify(
      {
        quality: q,
        budgetMs: +budget.toFixed(2),
        measured: result.frames.length,
        overBudget: slow.length,
        p50: pct(50),
        p90: pct(90),
        p99: pct(99),
        max: sorted[sorted.length - 1]!.toFixed(1),
        spans: spans.map((s) => ({ ...s, fromS: +(s.from / result.fps).toFixed(2), toS: +(s.to / result.fps).toFixed(2), worstMs: +s.worstMs.toFixed(1) })),
        worst,
      },
      null,
      1,
    )}\n`,
  );
} finally {
  await browser.close();
  server.stop();
}
process.exit(0);
