/** The film renderer against sums done by hand. Needs a browser with WebGPU; on a machine without one it says so. */
import { describe, expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { packFrames, renderFrames, renderStill } from '../src/render/renderer.ts';

const said = async (file: string, id: string): Promise<Record<string, number> | null> => {
  if (process.platform === 'linux') process.env.KINEMA_ANGLE ??= 'vulkan'; const was = process.env.KINEMA_GL; delete process.env.KINEMA_GL; // the graphics card, not the software drawing other tests compare with
  try { const s = await renderStill({ entry: path.join(import.meta.dir, `../examples/film-lab/${file}.tsx`), compositionId: id, frame: 0, props: {}, outFile: path.join(mkdtempSync(path.join(tmpdir(), 'film-')), 'n.png') }) as { film?: string[] }; return JSON.parse(s.film![0]!) as Record<string, number>; } catch (e) { if (/WebGPU/.test(String((e as Error).message))) { console.warn('no WebGPU here: the film renderer was not checked'); return null; } throw e; } finally { if (was !== undefined) process.env.KINEMA_GL = was; }
};
const check = (n: Record<string, number>, want: Record<string, [number, number]>) => { for (const [k, [v, off]] of Object.entries(want)) { const e = v === 0 ? Math.abs(n[k]!) : Math.abs(n[k]! / v - 1); if (!(e <= off)) console.error(`${k}: ${n[k]} instead of ${v}`); expect(e).toBeLessThanOrEqual(off); } };

describe('film renderer', () => {
  test('light adds up as it does on paper', async () => {
    const n = await said('numbers', 'film-numbers'); if (n) check(n, { chalk: [1, 0.01], mirror: [1, 0.01], 'rough mirror': [1, 0.03], glass: [1, 0.005], 'frosted glass': [1, 0.02], 'thin glass': [1, 0.005], plastic: [1, 0.02], sun: [1.5 / Math.PI, 0.01], lamp: [10 / 8 / Math.PI, 0.01], panel: [0.4789, 0.01], giant: [0.6062, 0.015], crowd: [0.4138, 0.02], tint: [0.5104, 0.01], soot: [Math.exp(-1.2), 0.02], steam: [1, 0.01], cloud: [1, 0.005], caustic: [0.4407, 0.04] });
  }, 120_000);
  test('the layers of a picture add up to it, and shadows, movement and a bent lens are where they should be', async () => {
    const n = await said('parts', 'film-parts'); if (n) check(n, { kinds: [0, 1e-4], groups: [0, 1e-4], key: [1, 0], deep: [0, 1e-3], cover: [0, 1e-3], chalk: [1, 0], glass: [2, 0], smoke: [4, 0], motion: [1, 0.03], pieces: [0, 1e-5], count: [4, 0], wall: [0.5, 0.05], open: [1, 1e-4], clear: [0, 1e-6], bend: [1, 0.005], quarters: [1, 0], little: [1, 0], grey: [0.5, 0.01] });
  }, 120_000);
  test('kin film trace makes the same picture without a browser', async () => {
    const root = path.join(import.meta.dir, '../../..'); const kin = ['quick', 'release', 'debug'].map((d) => path.join(root, 'target', d, process.platform === 'win32' ? 'kin.exe' : 'kin')).find(existsSync); if (!kin) { console.warn('kin is not built here: the native tracer was not checked'); return; }
    if (process.platform === 'linux') process.env.KINEMA_ANGLE ??= 'vulkan'; const was = process.env.KINEMA_GL; delete process.env.KINEMA_GL; const dir = mkdtempSync(path.join(tmpdir(), 'film-')); const o = { entry: path.join(import.meta.dir, '../examples/film-lab/pack.tsx'), compositionId: 'film-pack', frames: [1], props: {} };
    try {
      await packFrames({ ...o, outDir: path.join(dir, 'scene') }).catch((e: unknown) => { if (/WebGPU/.test(String((e as Error).message))) { console.warn('no WebGPU here'); return null; } throw e; }).then(async (r) => { if (!r) return;
        const t = spawnSync(kin, ['film', 'trace', path.join(dir, 'scene')], { encoding: 'utf8' }); expect(t.status).toBe(0); expect(readdirSync(path.join(dir, 'scene', '.parts'))).toEqual([]);
        await renderFrames({ ...o, outDir: path.join(dir, 'a') }); await renderFrames({ ...o, outDir: path.join(dir, 'b'), traced: path.join(dir, 'scene') }); expect(readFileSync(path.join(dir, 'b/frame-000001.png')).equals(readFileSync(path.join(dir, 'a/frame-000001.png')))).toBe(true); });
    } finally { if (was !== undefined) process.env.KINEMA_GL = was; rmSync(dir, { recursive: true, force: true }); }
  }, 120_000);
});
