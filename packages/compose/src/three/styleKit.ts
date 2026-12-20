/**
 * Style Kit Grammar & Verification (UPGRADE-PLAN Step 15: Q2, Q6, Q7).
 *
 * A style kit holds a global look profile, a vocabulary of recurring signature elements, and
 * usage grammar (target rate per minute). `checkStyleCoverage` enforces `STYLE-COVERAGE` so new
 * videos actually use the learned vocabulary, and `hamming64` + `checkStyleCopy` enforces
 * `STYLE-COPY` so reference frames are never copied verbatim.
 */

export interface StyleElementRule {
  id: string;
  kind: 'kinetic-type' | 'motion-graphics' | '3d' | '2.5d' | 'vfx' | 'transition' | 'overlay';
  minPerMin: number;
  maxPerMin: number;
}

export interface StyleKit {
  name: string;
  version: string;
  elements: StyleElementRule[];
}

export interface StyleCoverageFinding {
  code: 'STYLE-COVERAGE';
  element: string;
  actualPerMin: number;
  expectedRange: [number, number];
  message: string;
}

/** Check STYLE-COVERAGE (Q7): verify each signature element appears at its learned rate per minute. */
export function checkStyleCoverage(
  kit: StyleKit,
  observedCounts: Record<string, number>,
  durationSec: number,
): StyleCoverageFinding[] {
  const mins = Math.max(1e-3, durationSec / 60);
  const findings: StyleCoverageFinding[] = [];
  for (const rule of kit.elements) {
    const count = observedCounts[rule.id] ?? 0;
    const rate = count / mins;
    if (rate < rule.minPerMin || rate > rule.maxPerMin) {
      findings.push({
        code: 'STYLE-COVERAGE',
        element: rule.id,
        actualPerMin: rate,
        expectedRange: [rule.minPerMin, rule.maxPerMin],
        message: `Element "${rule.id}" appears ${rate.toFixed(2)}/min (expected ${rule.minPerMin}..${rule.maxPerMin}/min)`,
      });
    }
  }
  return findings;
}

/** Compute an 8x8 average perceptual hash (64-bit BigInt) from an RGBA8 frame (Q6/Q7 STYLE-COPY). */
export function dHash64(rgba: Uint8Array | Uint8ClampedArray, width: number, height: number): bigint {
  const sample = (gx: number, gy: number): number => {
    const x = Math.min(width - 1, Math.floor((gx / 9) * width));
    const y = Math.min(height - 1, Math.floor((gy / 8) * height));
    const i = (y * width + x) * 4;
    return 0.2126 * rgba[i]! + 0.7152 * rgba[i + 1]! + 0.0722 * rgba[i + 2]!;
  };
  let hash = 0n;
  let bit = 0n;
  for (let y = 0; y < 8; y++) {
    for (let x = 0; x < 8; x++) {
      if (sample(x, y) > sample(x + 1, y)) hash |= 1n << bit;
      bit++;
    }
  }
  return hash;
}

/** Hamming distance between two 64-bit perceptual hashes. */
export function hamming64(a: bigint, b: bigint): number {
  let x = a ^ b;
  let n = 0;
  while (x > 0n) {
    n += Number(x & 1n);
    x >>= 1n;
  }
  return n;
}

/** Check STYLE-COPY (Q7): flag if an output frame's perceptual hash is within `maxDist` of any reference. */
export function checkStyleCopy(
  outputHash: bigint,
  referenceHashes: bigint[],
  maxDist = 6,
): { code: 'STYLE-COPY'; refIndex: number; distance: number } | null {
  for (let i = 0; i < referenceHashes.length; i++) {
    const d = hamming64(outputHash, referenceHashes[i]!);
    if (d <= maxDist) return { code: 'STYLE-COPY', refIndex: i, distance: d };
  }
  return null;
}
