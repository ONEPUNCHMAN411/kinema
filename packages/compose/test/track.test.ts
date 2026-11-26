import { describe, expect, test } from 'bun:test';
import { Track, track } from '../src/anim/track.ts';

describe('keyframe tracks (O1, O2)', () => {
  test('every mode hits its keys exactly', () => {
    for (const mode of ['linear', 'bezier', 'auto', 'auto-clamped', 'plateau', 'spline', 'tcb'] as const) {
      const tr = track([[0, 0], [1, 10], [3, 4], [4, 4]], mode);
      for (const [t, v] of [[0, 0], [1, 10], [3, 4], [4, 4]]) expect(tr.value(t!)).toBeCloseTo(v!, 9);
    }
  });

  test('stepped and step-next hold and jump', () => {
    const c = track([[0, 1], [2, 5]], 'constant');
    expect(c.value(1.99)).toBe(1);
    const n = track([[0, 1], [2, 5]], 'step-next');
    expect(n.value(0.01)).toBe(5);
  });

  test('auto-clamped never overshoots its neighbours; spline does', () => {
    const keys: Array<[number, number]> = [[0, 0], [1, 10], [1.2, 10.5], [3, 0]];
    const clamped = track(keys, 'auto-clamped');
    const spline = track(keys, 'spline');
    let maxClamped = -Infinity;
    let maxSpline = -Infinity;
    for (let t = 0; t <= 3; t += 0.001) {
      maxClamped = Math.max(maxClamped, clamped.value(t));
      maxSpline = Math.max(maxSpline, spline.value(t));
    }
    expect(maxClamped).toBeLessThanOrEqual(10.5 + 1e-9);
    expect(maxSpline).toBeGreaterThan(10.5);
  });

  test('plateau is flat between equal keys and at the ends', () => {
    const tr = track([[0, 0], [1, 5], [2, 5], [3, 0]], 'plateau');
    for (let t = 1; t <= 2; t += 0.05) expect(tr.value(t)).toBeCloseTo(5, 9);
    expect(Math.abs(tr.velocity(0.0002))).toBeLessThan(0.05);
  });

  test('tcb with zero tension, continuity and bias equals Catmull-Rom on even spacing', () => {
    const a = track([[0, 0], [1, 3], [2, 1], [3, 4]], 'tcb');
    const b = track([[0, 0], [1, 3], [2, 1], [3, 4]], 'spline');
    for (let t = 0; t <= 3; t += 0.1) expect(a.value(t)).toBeCloseTo(b.value(t), 9);
    const tight = new Track([{ t: 0, v: 0, interp: 'tcb' }, { t: 1, v: 3, interp: 'tcb', tension: 1 }, { t: 2, v: 1, interp: 'tcb' }]);
    expect(Math.abs(tight.velocity(1))).toBeLessThan(0.01); // tension 1: the curve stops at the key
  });

  test('weighted bezier handles change the timing but not the keys', () => {
    const soft = new Track([{ t: 0, v: 0, interp: 'bezier', out: [0.9, 0], weighted: true }, { t: 1, v: 1, in: [-0.1, 0], weighted: true }]);
    const plain = track([[0, 0], [1, 1]], 'linear');
    expect(soft.value(0.5)).toBeLessThan(plain.value(0.5)); // a long ease-out handle: slow start
    expect(soft.value(1)).toBeCloseTo(1, 9);
  });

  test('extrapolation: hold, linear, cycle, cycle-offset, mirror', () => {
    const keys: Array<[number, number]> = [[0, 0], [1, 1]];
    expect(track(keys, 'linear').value(2)).toBe(1);
    expect(track(keys, 'linear', { post: 'linear' }).value(2)).toBeCloseTo(2, 9);
    expect(track(keys, 'linear', { post: 'cycle' }).value(1.25)).toBeCloseTo(0.25, 9);
    expect(track(keys, 'linear', { post: 'cycle-offset' }).value(2.5)).toBeCloseTo(2.5, 9);
    expect(track(keys, 'linear', { post: 'mirror' }).value(1.25)).toBeCloseTo(0.75, 9);
    expect(track(keys, 'linear', { pre: 'mirror' }).value(-0.25)).toBeCloseTo(0.25, 9);
  });

  test('bad tracks are refused', () => {
    expect(() => new Track([])).toThrow();
    expect(() => track([[1, 0], [1, 2]])).toThrow(/two keys/);
  });
});

import * as THREE from 'three';
import { QuatTrack, maxEulerStep, unwrapEuler } from '../src/anim/rotation.ts';

describe('rotation (O4)', () => {
  const q = (x: number, y: number, z: number) => {
    const r = new THREE.Quaternion().setFromEuler(new THREE.Euler(x, y, z));
    return [r.x, r.y, r.z, r.w] as [number, number, number, number];
  };
  test('squad passes through its keys and takes the short way round', () => {
    const tr = new QuatTrack([{ t: 0, q: q(0, 0, 0) }, { t: 1, q: q(0, 1.5, 0) }, { t: 2, q: q(0.5, 2.5, 0) }]);
    expect(tr.value(1).angleTo(new THREE.Quaternion(...q(0, 1.5, 0)))).toBeLessThan(1e-6);
    // A key stored with the opposite sign still interpolates the short way.
    const neg = q(0, 0.4, 0).map((v) => -v) as [number, number, number, number];
    const short = new QuatTrack([{ t: 0, q: q(0, 0, 0) }, { t: 1, q: neg }]);
    expect(short.value(0.5).angleTo(new THREE.Quaternion())).toBeCloseTo(0.2, 3);
  });
  test('the Euler filter removes 360 and 180 degree flips', () => {
    const raw: Array<[number, number, number]> = [];
    for (let i = 0; i < 40; i++) {
      const z = i * 0.2;
      // Wrapped to (-pi, pi], as most exporters write it.
      raw.push([0, 0, Math.atan2(Math.sin(z), Math.cos(z))]);
    }
    expect(maxEulerStep(raw)).toBeGreaterThan(5);
    expect(maxEulerStep(unwrapEuler(raw))).toBeLessThan(0.21);
  });
});

import { breakdown, clampCurve, movingHold, noise1, retime, sine, smooth, springFollow, stack, stepped, withNoise } from '../src/anim/modifiers.ts';

describe('modifiers, secondary motion, pose-to-pose (O5, O7, O9)', () => {
  test('noise is smooth, bounded and seeded; stepped holds on twos', () => {
    expect(noise1(1.37, 4)).toBe(noise1(1.37, 4));
    for (let x = 0; x < 20; x += 0.13) expect(Math.abs(noise1(x))).toBeLessThanOrEqual(1);
    const c = stepped((t) => t, 2, 24);
    expect(c(1 / 24)).toBe(0);
    expect(c(2 / 24)).toBeCloseTo(2 / 24, 9);
    const n = withNoise(() => 5, { strength: 0.1, seed: 2 });
    expect(Math.abs(n(0.4) - 5)).toBeLessThanOrEqual(0.1);
  });
  test('stack applies modifiers in order', () => {
    const c = stack(sine(2, 1), (x) => clampCurve(x, -1, 1), (x) => smooth(x, 0.01));
    expect(Math.abs(c(0.25))).toBeLessThanOrEqual(1);
  });
  test('a spring follower lags, overshoots and settles', () => {
    const step = (t: number) => (t < 0.1 ? 0 : 1);
    const f = springFollow(step, 0, 3, { frequency: 2, damping: 0.3 });
    expect(f(0.12)).toBeLessThan(0.5); // lag
    let peak = 0;
    for (let t = 0.1; t < 1; t += 0.005) peak = Math.max(peak, f(t));
    expect(peak).toBeGreaterThan(1.05); // overshoot
    expect(Math.abs(f(3) - 1)).toBeLessThan(0.02); // settles
  });
  test('breakdown, moving hold and retime', () => {
    const b = breakdown({ t: 0, v: 0 }, { t: 2, v: 10 }, 0.7);
    expect(b).toEqual({ t: 1, v: 7, interp: undefined });
    expect(movingHold({ t: 1, v: 5 }, 2, 0.02, 10)[1]).toEqual({ t: 2, v: 5.2, interp: undefined });
    const r = retime([{ t: 0, v: 0 }, { t: 1, v: 1 }, { t: 2, v: 2 }, { t: 3, v: 3 }], 1, 2, 2);
    expect(r.map((k) => k.t)).toEqual([0, 1, 3, 4]);
  });
});

import { checkMotion, keysOf, reduceKeys } from '../src/anim/analyze.ts';

describe('curve clean-up and animation checks (O10, O12)', () => {
  test('dense noisy-free samples reduce to few keys within tolerance', () => {
    const times: number[] = [];
    const values: number[] = [];
    for (let i = 0; i <= 240; i++) {
      times.push(i / 60);
      values.push(Math.sin(i / 30) * 2);
    }
    const tr = reduceKeys(times, values, 0.01);
    expect(tr.keys.length).toBeLessThan(30);
    for (let i = 0; i <= 240; i++) expect(Math.abs(tr.value(times[i]!) - values[i]!)).toBeLessThanOrEqual(0.0100001);
  });
  test('checks find a pop, a boomerang, a dead hold and a robotic start', () => {
    const pop = new Track([{ t: 0, v: 0, interp: 'linear' }, { t: 1, v: 1, interp: 'linear' }, { t: 2, v: 1.2, interp: 'linear' }]);
    expect(checkMotion(pop).map((f) => f.code)).toContain('KEY-POP');
    expect(checkMotion(pop).map((f) => f.code)).toContain('LINEAR-ROBOTIC');
    const boom = new Track(keysOf([[0, 0], [1, 10], [1.2, 10.5], [3, 0]], 'spline'));
    expect(checkMotion(boom).map((f) => f.code)).toContain('OVERSHOOT-UNINTENDED');
    const dead = new Track(keysOf([[0, 0], [1, 1], [2, 1], [3, 0]], 'plateau'));
    expect(checkMotion(dead).map((f) => f.code)).toContain('DEAD-HOLD');
    const clean = new Track(keysOf([[0, 0], [1, 1], [2, 0.4]], 'auto-clamped'));
    expect(checkMotion(clean)).toEqual([]);
  });
});

import { layered, motionPath, placeClip } from '../src/anim/path.ts';

describe('path and speed, layers and clips (O3, O6)', () => {
  test('the path passes its waypoints on time and never reverses', () => {
    const p = motionPath([{ t: 0, p: [0, 0, 0] }, { t: 1, p: [10, 0, 0] }, { t: 3, p: [10, 0, -10] }]);
    expect(p.position(1).distanceTo(new THREE.Vector3(10, 0, 0))).toBeLessThan(0.15);
    let prev = -1;
    for (let t = 0; t <= 3; t += 0.01) {
      const along = p.position(t).x + -p.position(t).z;
      expect(along).toBeGreaterThanOrEqual(prev - 1e-6);
      prev = along;
    }
  });
  test('roving keys give even speed', () => {
    const p = motionPath([{ t: 0, p: [0, 0, 0] }, { t: 0.2, p: [5, 0, 0] }, { t: 2, p: [10, 0, 0] }], { roving: true });
    const d1 = p.position(0.5).distanceTo(p.position(0));
    const d2 = p.position(1.5).distanceTo(p.position(1));
    expect(Math.abs(d1 - d2)).toBeLessThan(0.05);
  });
  test('layers add or override with weights; clips repeat and blend', () => {
    const v = layered(() => 1, [{ curve: () => 2, mode: 'add', weight: 0.5 }, { curve: () => 10, mode: 'override', weight: (t) => t }]);
    expect(v(0)).toBe(2);
    expect(v(1)).toBe(10);
    const c = placeClip((t) => t, { start: 1, length: 2, repeat: 2, blendIn: 0.5 });
    expect(c.value(4)).toBeCloseTo(1, 9); // second repeat, 1 s in
    expect(c.weight(1.25)).toBeCloseTo(0.5, 9);
    expect(c.weight(6)).toBe(0);
  });
});
