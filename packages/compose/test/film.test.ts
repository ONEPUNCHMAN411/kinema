/** The film renderer against sums done by hand. Needs a browser with WebGPU; on a machine without one it says so. */
import { describe, expect, test } from 'bun:test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { renderStill } from '../src/render/renderer.ts';

describe('film renderer', () => {
  test('light adds up as it does on paper', async () => {
    if (process.platform === 'linux') process.env.KINEMA_ANGLE ??= 'vulkan';
    let said: { film?: string[] }; try { said = await renderStill({ entry: path.join(import.meta.dir, '../examples/film-lab/numbers.tsx'), compositionId: 'film-numbers', frame: 0, props: {}, outFile: path.join(mkdtempSync(path.join(tmpdir(), 'film-')), 'n.png') }) as { film?: string[] }; } catch (e) { if (/WebGPU/.test(String((e as Error).message))) { console.warn('no WebGPU here: the film renderer was not checked'); return; } throw e; }
    const n = JSON.parse(said.film![0]!) as Record<string, number>; const want: Record<string, [number, number]> = { chalk: [1, 0.01], mirror: [1, 0.01], 'rough mirror': [1, 0.03], glass: [1, 0.005], 'frosted glass': [1, 0.02], 'thin glass': [1, 0.005], plastic: [1, 0.02], sun: [1.5 / Math.PI, 0.01], lamp: [10 / 8 / Math.PI, 0.01], panel: [0.4789, 0.01], tint: [0.5104, 0.01], soot: [Math.exp(-1.2), 0.02], steam: [1, 0.01], caustic: [0.4407, 0.04] };
    for (const [k, [v, off]] of Object.entries(want)) { const e = Math.abs(n[k]! / v - 1); if (e > off) console.error(`${k}: ${n[k]} instead of ${v}`); expect(e).toBeLessThan(off); }
  }, 120_000);
});
