import { expect, test } from 'bun:test';
import twist from './index.ts';

test('kinema.twist rotates by angle per unit height and leaves the pivot plane alone', () => {
  const p = twist.resolve({ degreesPerUnit: 90 });
  const pos = new Float32Array([1, 0, 0, 1, 1, 0]);
  twist.run(pos, p, { t: 0, frame: 0, fps: 30, seed: 1 });
  expect(pos[0]).toBeCloseTo(1);
  expect(pos[3]).toBeCloseTo(0, 5);
  expect(pos[5]).toBeCloseTo(-1, 5);
});

test('kinema.twist is pure: the same input gives the same output', () => {
  const p = twist.resolve({ degreesPerUnit: 30, spinPerSecond: 20 });
  const a = new Float32Array([0.3, 1.2, -0.4, -1, 2, 0.5]);
  const b = Float32Array.from(a);
  const ctx = { t: 1.25, frame: 37, fps: 30, seed: 9 };
  twist.run(a, p, ctx);
  twist.run(b, p, ctx);
  expect(Array.from(a)).toEqual(Array.from(b));
});
