import { describe, expect, test } from 'bun:test';
import { checkStyleCoverage, dHash64, hamming64, checkStyleCopy } from '../src/three/index.ts';

describe('style kit grammar & anti-copy (Step 15: Q2, Q6, Q7)', () => {
  test('checkStyleCoverage flags missing or overused signature elements', () => {
    const kit = {
      name: 'neon-tech',
      version: '1.0.0',
      elements: [
        { id: 'chrome-slam', kind: 'kinetic-type' as const, minPerMin: 2, maxPerMin: 6 },
        { id: 'line-callout', kind: 'motion-graphics' as const, minPerMin: 1, maxPerMin: 4 },
      ],
    };
    const bad = checkStyleCoverage(kit, { 'chrome-slam': 0, 'line-callout': 2 }, 60);
    expect(bad.length).toBe(1);
    expect(bad[0]!.element).toBe('chrome-slam');
    const ok = checkStyleCoverage(kit, { 'chrome-slam': 3, 'line-callout': 2 }, 60);
    expect(ok.length).toBe(0);
  });

  test('dHash64 + checkStyleCopy catches copied frames and passes distinct ones', () => {
    const grad = new Uint8Array(16 * 16 * 4);
    const inv = new Uint8Array(16 * 16 * 4);
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        const i = (y * 16 + x) * 4;
        const v = x * 16;
        grad[i] = v; grad[i + 1] = v; grad[i + 2] = v; grad[i + 3] = 255;
        const u = 255 - v;
        inv[i] = u; inv[i + 1] = u; inv[i + 2] = u; inv[i + 3] = 255;
      }
    }
    const hA = dHash64(grad, 16, 16);
    const hB = dHash64(inv, 16, 16);
    expect(hamming64(hA, hA)).toBe(0);
    expect(checkStyleCopy(hA, [hA])?.code).toBe('STYLE-COPY');
    expect(checkStyleCopy(hB, [hA])).toBeNull();
  });
});
