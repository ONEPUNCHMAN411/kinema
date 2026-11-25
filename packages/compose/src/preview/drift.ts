/**
 * PREVIEW-DRIFT: the live preview at "full" quality must show the same picture a bake renders. The
 * player runs the same bundle with full accumulation, so any difference beyond sample noise means the
 * preview lies to the person judging the film (a stale cache, a different canvas size, a missed
 * asset, a colour-space step done twice).
 *
 * Measure: mean absolute difference over the RGB channels of two equally sized RGBA buffers, in
 * 0-255 units. Threshold 2/255 (A4 in docs/UPGRADE-PLAN.md).
 */

export const PREVIEW_DRIFT_LIMIT = 2;

export interface DriftResult {
  /** Mean absolute RGB difference, 0-255. */
  mean: number;
  /** Largest single-channel difference, 0-255. */
  max: number;
  /** Fraction of pixels whose largest channel difference exceeds 16. */
  changedShare: number;
}

/** Compare two RGBA byte buffers of the same size. Alpha is ignored. */
export function meanAbsDiff(a: Uint8ClampedArray | Uint8Array, b: Uint8ClampedArray | Uint8Array): DriftResult {
  if (a.length !== b.length || a.length % 4 !== 0) {
    throw new Error(`buffers differ in size (${a.length} vs ${b.length})`);
  }
  let sum = 0;
  let max = 0;
  let changed = 0;
  const pixels = a.length / 4;
  for (let i = 0; i < a.length; i += 4) {
    let px = 0;
    for (let c = 0; c < 3; c++) {
      const d = Math.abs(a[i + c]! - b[i + c]!);
      sum += d;
      if (d > px) px = d;
    }
    if (px > max) max = px;
    if (px > 16) changed++;
  }
  return { mean: pixels === 0 ? 0 : sum / (pixels * 3), max, changedShare: pixels === 0 ? 0 : changed / pixels };
}
