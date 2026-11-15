import { describe, expect, test } from 'bun:test';
import { accumulateSubframe, apertureOffsets, resolveAverage, subframeTimes } from '../src/three/shutter.ts';

describe('shutter sub-frames', () => {
  test('a 180 degree shutter spans half a frame, centred on the frame', () => {
    const times = subframeTimes(10, 180, 8);
    expect(times).toHaveLength(8);
    expect(Math.min(...times)).toBeGreaterThan(9.7);
    expect(Math.max(...times)).toBeLessThan(10.3);
    const mean = times.reduce((s, t) => s + t, 0) / times.length;
    expect(mean).toBeCloseTo(10, 9);
  });

  test('sub-frame times are strictly increasing and deterministic', () => {
    const a = subframeTimes(42, 180, 8);
    const b = subframeTimes(42, 180, 8);
    expect(a).toEqual(b);
    for (let i = 1; i < a.length; i += 1) expect(a[i]!).toBeGreaterThan(a[i - 1]!);
  });
});

/** A one-pixel-high row with a bright dot at x = speed * t + x0, sampled at the given times. */
function renderRow(width: number, times: number[], x0: number, speed: number): Uint8Array {
  const acc = new Float32Array(width * 4);
  const sub = new Uint8Array(width * 4);
  for (const t of times) {
    sub.fill(0);
    const x = Math.floor(x0 + speed * t);
    if (x >= 0 && x < width) sub.set([255, 255, 255, 255], x * 4);
    accumulateSubframe(acc, sub);
  }
  const out = new Uint8Array(width * 4);
  resolveAverage(acc, times.length, out);
  return out;
}

function litPixels(row: Uint8Array): number {
  let n = 0;
  for (let i = 0; i < row.length; i += 4) if (row[i + 3]! > 0) n += 1;
  return n;
}

describe('motion blur averaging', () => {
  test('a shutter of 0 (one sample) leaves a moving dot as a single crisp pixel', () => {
    const row = renderRow(400, subframeTimes(5, 0, 1), 20, 40);
    expect(litPixels(row)).toBe(1);
    expect(row[(20 + 40 * 5) * 4]).toBe(255);
  });

  test('a 180 degree shutter turns a fast-moving dot into a streak', () => {
    const row = renderRow(400, subframeTimes(5, 180, 8), 20, 40);
    // The dot moves 40 px per frame; a half-frame shutter smears it over about 20 px. Eight point
    // samples leave eight lit pixels (a real render fills the gaps with anti-aliasing), so check the span.
    const lit: number[] = [];
    for (let i = 0; i < row.length; i += 4) if (row[i + 3]! > 0) lit.push(i / 4);
    const span = lit[lit.length - 1]! - lit[0]!;
    expect(span).toBeGreaterThanOrEqual(15);
    expect(span).toBeLessThanOrEqual(25);
  });

  test('a static object is unchanged by the shutter', () => {
    const still = renderRow(400, subframeTimes(5, 180, 8), 100, 0);
    expect(litPixels(still)).toBe(1);
    expect(still[(100) * 4 + 3]).toBe(255);
  });

  test('resolveAverage rounds half up and clamps to 255', () => {
    const acc = new Float32Array([4, 5, 1000, 0]);
    const out = new Uint8Array(4);
    resolveAverage(acc, 2, out);
    expect(Array.from(out)).toEqual([2, 3, 255, 0]);
  });
});

describe('depth of field lens offsets', () => {
  test('there is one offset per sample', () => {
    for (const n of [1, 2, 3, 8, 11, 12, 16]) expect(apertureOffsets(n, 0.05)).toHaveLength(n);
    expect(apertureOffsets(0, 0.05)).toHaveLength(1);
  });

  test('an even count has a mean of zero (the points come in opposite pairs)', () => {
    for (const n of [2, 4, 8, 12, 16]) {
      const pts = apertureOffsets(n, 0.07);
      const sx = pts.reduce((s, p) => s + p[0], 0);
      const sy = pts.reduce((s, p) => s + p[1], 0);
      expect(sx).toBeCloseTo(0, 12);
      expect(sy).toBeCloseTo(0, 12);
    }
  });

  test('an odd count adds the centre point, and the mean is still zero', () => {
    const pts = apertureOffsets(9, 0.07);
    expect(pts[pts.length - 1]).toEqual([0, 0]);
    expect(pts.reduce((s, p) => s + p[0], 0)).toBeCloseTo(0, 12);
    expect(pts.reduce((s, p) => s + p[1], 0)).toBeCloseTo(0, 12);
  });

  test('every point lies inside the aperture radius, and the rim is reached', () => {
    const a = 0.07;
    const pts = apertureOffsets(16, a);
    const radii = pts.map((p) => Math.hypot(p[0], p[1]));
    for (const r of radii) expect(r).toBeLessThanOrEqual(a + 1e-12);
    expect(Math.max(...radii)).toBeGreaterThan(0.9 * a);
  });

  test('aperture 0 puts every sample at the centre', () => {
    expect(apertureOffsets(12, 0)).toEqual(Array.from({ length: 12 }, () => [0, 0]));
  });

  test('the offsets are deterministic across calls', () => {
    expect(apertureOffsets(12, 0.05)).toEqual(apertureOffsets(12, 0.05));
  });
});
