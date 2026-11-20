import { describe, expect, test } from 'bun:test';
import { droneRig, monotoneCubic, type DroneSpec } from '../src/three/drone.ts';

const dist = (a: number[], b: number[]) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);

// An L-shaped flight: down -z, then a turn to the right (+x), with a hover-ish slow middle.
const spec: DroneSpec = {
  duration: 10,
  path: [
    { t: 0, at: [0, 1.5, 0] },
    { t: 3, at: [0, 1.5, -6] },
    { t: 5, at: [0.5, 1.5, -8] },
    { t: 7, at: [3, 1.5, -9] },
    { t: 10, at: [9, 1.5, -9.5] },
  ],
  look: [
    { t: 0, at: [0, 1.4, -10] },
    { t: 10, at: [14, 1.4, -10] },
  ],
};

describe('monotoneCubic', () => {
  test('passes through its points and never overshoots a flat stretch', () => {
    const f = monotoneCubic([0, 1, 2, 3], [0, 1, 1, 2]);
    expect(f(1)).toBeCloseTo(1, 9);
    expect(f(2)).toBeCloseTo(1, 9);
    for (let x = 1; x <= 2; x += 0.05) expect(f(x)).toBeCloseTo(1, 9);
  });

  test('is monotone when its data is', () => {
    const f = monotoneCubic([0, 1, 1.2, 4], [0, 5, 5.1, 6]);
    let prev = -Infinity;
    for (let x = 0; x <= 4; x += 0.01) {
      expect(f(x)).toBeGreaterThanOrEqual(prev - 1e-12);
      prev = f(x);
    }
  });
});

describe('droneRig', () => {
  const rig = droneRig(spec);

  test('flies close to each waypoint at its time', () => {
    for (const k of spec.path.slice(1, -1)) expect(dist(rig(k.t).eye, k.at)).toBeLessThan(0.6);
  });

  test('never flies backwards along its path', () => {
    // Every step agrees with the local direction of travel (the chord over the surrounding second).
    for (let t = 0.5; t <= 9.5; t += 0.05) {
      const a = rig(t).eye;
      const b = rig(t + 0.05).eye;
      const before = rig(t - 0.5).eye;
      const after = rig(t + 0.5).eye;
      const step = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
      const chord = [after[0] - before[0], after[1] - before[1], after[2] - before[2]];
      expect(step[0] * chord[0] + step[1] * chord[1] + step[2] * chord[2]).toBeGreaterThan(0);
    }
  });

  test('banks into the right-hand turn and stays inside its limit', () => {
    let peak = 0;
    for (let t = 0; t <= 10; t += 0.05) {
      const r = rig(t).rollDeg;
      expect(Math.abs(r)).toBeLessThanOrEqual(6 + 1e-9);
      if (Math.abs(r) > Math.abs(peak)) peak = r;
    }
    expect(peak).toBeGreaterThan(0.5);
  });

  test('keeps a unit up vector perpendicular to the view', () => {
    for (const t of [0.5, 4, 6, 9]) {
      const p = rig(t);
      const f = [p.look[0] - p.eye[0], p.look[1] - p.eye[1], p.look[2] - p.eye[2]];
      const fl = Math.hypot(f[0], f[1], f[2]);
      const dot = (p.up[0] * f[0] + p.up[1] * f[1] + p.up[2] * f[2]) / fl;
      expect(Math.hypot(...p.up)).toBeCloseTo(1, 6);
      expect(Math.abs(dot)).toBeLessThan(1e-6);
    }
  });

  test('is deterministic', () => {
    expect(droneRig(spec)(3.3)).toEqual(rig(3.3));
  });
});
