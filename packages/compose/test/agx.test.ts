import { expect, test } from 'bun:test';
import { agxTone } from '../src/three/finish.ts';

test('agx keeps mid grey, rises monotonically, never clips early, and whitens saturated highlights', () => {
  const grey = agxTone([0.18, 0.18, 0.18]);
  expect(grey[0]).toBeCloseTo(0.18, 2);
  let prev = -1;
  for (let e = -10; e <= 6; e += 0.5) {
    const v = agxTone([0.18 * 2 ** e, 0.18 * 2 ** e, 0.18 * 2 ** e])[0];
    expect(v).toBeGreaterThanOrEqual(prev);
    prev = v;
  }
  expect(agxTone([0.18 * 2 ** 3, 0.18 * 2 ** 3, 0.18 * 2 ** 3])[0]).toBeLessThan(0.97);
  expect(agxTone([100, 100, 100])[0]).toBeGreaterThan(0.95);
  // A saturated red: dim it stays red, bright it heads to white (green and blue rise).
  const dim = agxTone([0.2, 0.01, 0.01]);
  const bright = agxTone([40, 2, 2]);
  expect(dim[0] / Math.max(dim[1], 1e-6)).toBeGreaterThan(bright[0] / Math.max(bright[1], 1e-6));
  expect(bright[1]).toBeGreaterThan(0.3);
});
