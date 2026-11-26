import { describe, expect, test } from 'bun:test';
import { FINISH_DEFAULTS, kneeCompress, letterboxRect, tileUv, vignetteStopsFactor, warpUv } from '../src/three/finish.ts';

describe('finishing tools for the video skills', () => {
  test('defaults leave the picture alone', () => {
    expect(FINISH_DEFAULTS.tile).toEqual([1, 1]);
    expect(FINISH_DEFAULTS.warp).toBe(0);
    expect(FINISH_DEFAULTS.vignetteStops).toBe(0);
    expect(FINISH_DEFAULTS.knee).toBe(0);
    expect(FINISH_DEFAULTS.letterbox).toBe(0);
    expect(tileUv([0.3, 0.7], [1, 1])).toEqual([0.3, 0.7].map((v) => expect.closeTo(v, 9)) as never);
  });

  test('tile: five repeats with mirrored folds, each seam continuous', () => {
    // Just either side of a seam the source UV is the same: a fold, not a jump.
    const seam = 0.5 + 0.5 / 5; // the seam between tile 0 and tile 1 in output space
    const a = tileUv([seam - 1e-4, 0.5], [5, 1]);
    const b = tileUv([seam + 1e-4, 0.5], [5, 1]);
    expect(Math.abs(a[0] - b[0])).toBeLessThan(1e-3);
    // Without mirroring the same seam jumps across the whole tile.
    const c = tileUv([seam - 1e-4, 0.5], [5, 1], [0, 0], false);
    const d = tileUv([seam + 1e-4, 0.5], [5, 1], [0, 0], false);
    expect(Math.abs(c[0] - d[0])).toBeGreaterThan(0.9);
    // Phase slides the pattern by whole tiles.
    expect(tileUv([0.5, 0.5], [5, 1], [2, 0])[0]).toBeCloseTo(tileUv([0.5, 0.5], [5, 1])[0], 9);
  });

  test('warp: barrel samples further out at the edges, the centre stays put; stretch squeezes one axis', () => {
    expect(warpUv([0.5, 0.5], 0.4, 16 / 9)).toEqual([0.5, 0.5]);
    const edge = warpUv([0.9, 0.5], 0.4, 16 / 9);
    expect(edge[0]).toBeGreaterThan(0.9);
    const pinch = warpUv([0.9, 0.5], -0.4, 16 / 9);
    expect(pinch[0]).toBeLessThan(0.9);
    const st = warpUv([0.5, 0.9], 0, 1, [1, 2]);
    expect(st[1]).toBeCloseTo(0.7, 9);
  });

  test('vignette in stops: none at the centre, the full stops at the corners, oval when anamorphic', () => {
    expect(vignetteStopsFactor([0.5, 0.5], 1)).toBe(1);
    expect(vignetteStopsFactor([0, 0], 1)).toBeCloseTo(0.5, 6);
    expect(vignetteStopsFactor([0, 0], 2)).toBeCloseTo(0.25, 6);
    // Anamorphic: at the same distance, the side darkens less than the top.
    const side = vignetteStopsFactor([0.05, 0.5], 1, 0.2, 0.6, 2);
    const top = vignetteStopsFactor([0.5, 0.05], 1, 0.2, 0.6, 2);
    expect(side).toBeGreaterThan(top);
  });

  test('knee: unchanged below, compressed above, never past twice the knee', () => {
    expect(kneeCompress(0.5, 1)).toBe(0.5);
    expect(kneeCompress(2, 1)).toBeCloseTo(1.5, 9);
    expect(kneeCompress(1e6, 1)).toBeLessThan(2);
    expect(kneeCompress(5, 0)).toBe(5);
  });

  test('letterbox: 2.39 on 1920x1080 leaves 803 px of picture and a safe area inside it', () => {
    const r = letterboxRect(1920, 1080, 2.39);
    expect(Math.round(r.h)).toBe(803);
    expect(r.y).toBeCloseTo((1080 - 1920 / 2.39) / 2, 6);
    expect(r.safe.y).toBeGreaterThan(r.y);
    expect(r.safe.y + r.safe.h).toBeLessThan(r.y + r.h);
  });
});
