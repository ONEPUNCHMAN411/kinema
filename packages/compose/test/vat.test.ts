import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import * as path from 'node:path';
import { vatFromBuffer, type VatMeta } from '../src/three/vat.ts';

const dir = path.join(import.meta.dir, 'fixtures', 'vat');

describe('vertex animation playback (P7)', () => {
  test('a synthetic two-frame bake interpolates between frames', () => {
    const meta: VatMeta = { schema: 'kinema.vat/1', name: 't', vertices: 3, triangles: 1, frames: 2, frame_start: 1, fps: 10, bounds: { min: [0, 0, 0], max: [1, 1, 1] }, offsets: { indices: 0, uv: 12, positions: 36, normals: 108 }, bin: 't.vat.bin' };
    const buf = new ArrayBuffer(108 + 18);
    new Uint32Array(buf, 0, 3).set([0, 1, 2]);
    new Float32Array(buf, 36, 18).set([0, 0, 0, 1, 0, 0, 0, 1, 0, /* frame 1 */ 0, 2, 0, 1, 2, 0, 0, 3, 0]);
    new Int8Array(buf, 108, 18).fill(127);
    const vat = vatFromBuffer(meta, buf);
    vat.play(0.05); // half way: frame 0.5
    const p = vat.geometry.getAttribute('position');
    expect(p.getY(0)).toBeCloseTo(1, 6);
    expect(p.getY(2)).toBeCloseTo(2, 6);
    vat.play(10);
    expect(p.getY(0)).toBeCloseTo(2, 6);
  });

  test('the Blender cloth bake plays: the cloth falls and drapes over the ball', () => {
    const meta = JSON.parse(readFileSync(path.join(dir, 'cloth.vat.json'), 'utf8')) as VatMeta;
    const raw = readFileSync(path.join(dir, meta.bin));
    const vat = vatFromBuffer(meta, raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength));
    expect(meta.frames).toBe(12);
    const pos = vat.geometry.getAttribute('position');
    const yRange = () => {
      let lo = Infinity, hi = -Infinity;
      for (let i = 0; i < pos.count; i++) {
        lo = Math.min(lo, pos.getY(i));
        hi = Math.max(hi, pos.getY(i));
      }
      return [lo, hi];
    };
    vat.play(0);
    const [lo0, hi0] = yRange();
    expect(hi0 - lo0).toBeLessThan(0.01); // a flat sheet at the start
    vat.play((meta.frames - 1) / meta.fps);
    const [lo1, hi1] = yRange();
    expect(hi1 - lo1).toBeGreaterThan(0.5); // draped: edges hang below the top of the ball
    expect(hi1).toBeLessThan(hi0);
  });
});
