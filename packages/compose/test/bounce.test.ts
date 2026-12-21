import { describe, expect, test } from 'bun:test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { renderStill } from '../src/render/renderer.ts';
import { agxTone } from '../src/three/finish.ts';

const dir = mkdtempSync(path.join(tmpdir(), 'bounce-'));
async function shot(name: string, props: Record<string, unknown>): Promise<Uint8Array> { const outFile = path.join(dir, `${name}.png`); await renderStill({ entry: path.join(import.meta.dir, '../examples/bounce-lab/index.tsx'), compositionId: 'bounce-lab', frame: 0, props: { quick: true, ...props }, outFile }); return Bun.spawnSync(['ffmpeg', '-nostdin', '-v', 'error', '-i', outFile, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-']).stdout; }
const at = (raw: Uint8Array, by: number, bx: number) => { const c = [0, 0, 0]; for (let y = by * 24; y < by * 24 + 24; y++) for (let x = bx * 24; x < bx * 24 + 24; x++) for (let k = 0; k < 3; k++) c[k]! += raw[(y * 960 + x) * 3 + k]! / 576; return c; };

describe('bounce light', () => {
  test('a box room matches an independent path tracer, and is far from it without bounce', async () => {
    // Linear light from a separate CPU path tracer, 720 samples, 9 bounces: block (row, column) of 24 pixels.
    const truth: Array<[string, number, number, [number, number, number]]> = [['ceiling', 2, 20, [0.725, 0.689, 0.566]], ['back wall', 7, 20, [0.878, 0.862, 0.745]], ['tall box', 13, 16, [0.49, 0.438, 0.387]], ['front of cube', 17, 23, [0.129, 0.097, 0.088]], ['floor', 20, 14, [1.005, 0.79, 0.76]], ['shadow', 18, 12, [0.223, 0.046, 0.037]]];
    const [on, off] = await Promise.all([shot('on', { shot: 'cornell' }), shot('off', { shot: 'cornell', on: false })]); let [good, bad] = [0, 0];
    for (const [name, y, x, linear] of truth) { const want = agxTone(linear, 0.9).map((v) => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055) * 255); const [a, b] = [at(on, y, x), at(off, y, x)]; const e = Math.max(...a.map((v, k) => Math.abs(v - want[k]!))); console.log(`${name.padEnd(14)} true ${want.map(Math.round)}  bounce ${a.map(Math.round)}  none ${b.map(Math.round)}`); expect(e).toBeLessThan(24); good += e; bad += Math.max(...b.map((v, k) => Math.abs(v - want[k]!))); }
    expect(bad).toBeGreaterThan(good * 4);
  }, 90000);
});
