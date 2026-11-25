import { describe, expect, test } from 'bun:test';
import { TEXTURE_SIDE_CAP, fitTextureSize } from '../src/three/studio.ts';

describe('fitTextureSize (A1: oversized textures)', () => {
  test('images inside the cap come back unchanged', () => {
    expect(fitTextureSize(2048, 1024)).toEqual({ width: 2048, height: 1024, scaled: false });
    expect(fitTextureSize(16384, 8192)).toEqual({ width: 16384, height: 8192, scaled: false });
  });

  test('the 21600 px Blue Marble becomes 16384 x 8192 with its aspect kept', () => {
    const fit = fitTextureSize(21600, 10800);
    expect(fit).toEqual({ width: 16384, height: 8192, scaled: true });
    expect(TEXTURE_SIDE_CAP).toBe(16384);
  });

  test('a tall image is limited by its height', () => {
    expect(fitTextureSize(3000, 20000, 8192)).toEqual({ width: 1229, height: 8192, scaled: true });
  });

  test('a smaller GPU limit wins', () => {
    expect(fitTextureSize(21600, 10800, 8192)).toEqual({ width: 8192, height: 4096, scaled: true });
  });

  test('extreme aspect ratios never collapse to zero', () => {
    const fit = fitTextureSize(100000, 2, 1024);
    expect(fit.width).toBe(1024);
    expect(fit.height).toBe(1);
  });

  test('an image with no size is refused', () => {
    expect(() => fitTextureSize(0, 100)).toThrow();
  });
});

import { PREVIEW_DRIFT_LIMIT, meanAbsDiff } from '../src/preview/drift.ts';

describe('meanAbsDiff (A4: PREVIEW-DRIFT)', () => {
  test('identical buffers differ by zero', () => {
    const a = Uint8Array.from([10, 20, 30, 255, 40, 50, 60, 255]);
    expect(meanAbsDiff(a, a)).toEqual({ mean: 0, max: 0, changedShare: 0 });
  });
  test('alpha is ignored and the mean is over RGB', () => {
    const a = Uint8Array.from([0, 0, 0, 255, 0, 0, 0, 255]);
    const b = Uint8Array.from([3, 3, 3, 0, 0, 0, 0, 0]);
    const r = meanAbsDiff(a, b);
    expect(r.mean).toBe(1.5);
    expect(r.max).toBe(3);
    expect(r.mean <= PREVIEW_DRIFT_LIMIT).toBe(true);
  });
  test('size mismatches are refused', () => {
    expect(() => meanAbsDiff(new Uint8Array(8), new Uint8Array(4))).toThrow();
  });
});
