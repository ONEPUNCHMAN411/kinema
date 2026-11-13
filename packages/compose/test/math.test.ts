import { describe, expect, test } from 'bun:test';
import { Easing, cubicBezier, resolveEasing } from '../src/math/easing.ts';
import { interpolate, progress } from '../src/math/interpolate.ts';
import { spring, measureSpring } from '../src/math/spring.ts';
import { stagger } from '../src/math/stagger.ts';
import { random, randomInt, createRandom, randomPick } from '../src/math/random.ts';
import { KinemaComposeError } from '../src/errors.ts';

const close = (a: number, b: number, eps = 1e-6) => expect(Math.abs(a - b)).toBeLessThanOrEqual(eps);

describe('interpolate', () => {
  test('linear two-point mapping', () => {
    expect(interpolate(5, [0, 10], [0, 100])).toBe(50);
  });
  test('multi-segment piecewise mapping', () => {
    expect(interpolate(15, [0, 10, 20], [0, 100, 50])).toBe(75);
  });
  test('clamp holds the edge values', () => {
    const o = { extrapolateLeft: 'clamp' as const, extrapolateRight: 'clamp' as const };
    expect(interpolate(-5, [0, 10], [0, 100], o)).toBe(0);
    expect(interpolate(99, [0, 10], [0, 100], o)).toBe(100);
  });
  test('extend continues the edge slope', () => {
    expect(interpolate(20, [0, 10], [0, 100])).toBe(200);
    expect(interpolate(-10, [0, 10], [0, 100])).toBe(-100);
  });
  test('identity returns the input unchanged outside the range', () => {
    const o = { extrapolateLeft: 'identity' as const, extrapolateRight: 'identity' as const };
    expect(interpolate(42, [0, 10], [0, 100], o)).toBe(42);
  });
  test('wrap repeats the range', () => {
    const o = { extrapolateLeft: 'wrap' as const, extrapolateRight: 'wrap' as const };
    expect(interpolate(12, [0, 10], [0, 100], o)).toBe(20);
  });
  test('easing applies inside the segment only', () => {
    expect(interpolate(5, [0, 10], [0, 1], { easing: Easing.easeInQuad })).toBe(0.25);
    expect(interpolate(5, [0, 10], [0, 1], { easing: 'easeInQuad' })).toBe(0.25);
  });
  test('mismatched ranges throw a typed BAD_ARGS error', () => {
    try {
      interpolate(1, [0, 1], [0]);
      throw new Error('expected throw');
    } catch (e) {
      expect(e).toBeInstanceOf(KinemaComposeError);
      expect((e as KinemaComposeError).code).toBe('BAD_ARGS');
    }
  });
  test('progress clamps to 0..1', () => {
    expect(progress(-3, 0, 10)).toBe(0);
    expect(progress(5, 0, 10)).toBe(0.5);
    expect(progress(50, 0, 10)).toBe(1);
  });
});

describe('easing', () => {
  test('every named easing hits both endpoints', () => {
    for (const [name, fn] of Object.entries(Easing)) {
      if (typeof fn !== 'function') continue;
      if (name === 'cubicBezier') continue;
      close((fn as (t: number) => number)(0), 0, 1e-9);
      close((fn as (t: number) => number)(1), 1, 1e-9);
    }
  });
  test('cubic-bezier linear diagonal is the identity', () => {
    const f = cubicBezier(0, 0, 1, 1);
    close(f(0.3), 0.3, 1e-6);
    close(f(0.8), 0.8, 1e-6);
  });
  test('CSS ease-in-out is symmetric about (0.5, 0.5)', () => {
    const f = cubicBezier(0.42, 0, 0.58, 1);
    close(f(0.5), 0.5, 1e-5);
    close(f(0.25) + f(0.75), 1, 1e-5);
  });
  test('CSS ease at t=0.5 matches the published value 0.8024', () => {
    const f = cubicBezier(0.25, 0.1, 0.25, 1);
    close(f(0.5), 0.8024, 2e-4);
  });
  test('cubic-bezier allows y overshoot', () => {
    const f = cubicBezier(0.34, 1.56, 0.64, 1);
    let max = 0;
    for (let i = 0; i <= 100; i++) max = Math.max(max, f(i / 100));
    expect(max).toBeGreaterThan(1);
  });
  test('cubic-bezier rejects x outside [0,1]', () => {
    expect(() => cubicBezier(1.5, 0, 0.5, 1)).toThrow(KinemaComposeError);
  });
  test('resolveEasing accepts names, functions and undefined', () => {
    expect(resolveEasing(undefined)(0.4)).toBe(0.4);
    expect(resolveEasing('easeOutCubic')(0.5)).toBe(Easing.easeOutCubic(0.5));
    const custom = (t: number) => t * 0.5;
    expect(resolveEasing(custom)(1)).toBe(0.5);
  });
});

describe('spring', () => {
  test('frame 0 returns from, far future settles at to', () => {
    expect(spring({ frame: 0, fps: 30, from: 2, to: 7 })).toBe(2);
    close(spring({ frame: 600, fps: 30, from: 0, to: 1 }), 1, 1e-6);
  });
  test('underdamped default config overshoots past the target', () => {
    let max = 0;
    for (let f = 0; f <= 120; f++) max = Math.max(max, spring({ frame: f, fps: 30 }));
    expect(max).toBeGreaterThan(1);
  });
  test('overshootClamping never passes the target', () => {
    let max = 0;
    for (let f = 0; f <= 120; f++) {
      max = Math.max(max, spring({ frame: f, fps: 30, overshootClamping: true }));
    }
    expect(max).toBeLessThanOrEqual(1 + 1e-12);
  });
  test('heavy damping is monotone with no overshoot', () => {
    let prev = -1;
    for (let f = 0; f <= 90; f++) {
      const v = spring({ frame: f, fps: 30, config: { damping: 200, stiffness: 100, mass: 1 } });
      expect(v).toBeGreaterThanOrEqual(prev - 1e-12);
      expect(v).toBeLessThanOrEqual(1 + 1e-9);
      prev = v;
    }
  });
  test('durationInFrames lands exactly on the target at the end', () => {
    close(spring({ frame: 20, fps: 30, durationInFrames: 20, from: 0, to: 100 }), 100, 1e-6);
  });
  test('is a pure function of its arguments', () => {
    const a = spring({ frame: 13, fps: 30, config: { stiffness: 200 } });
    const b = spring({ frame: 13, fps: 30, config: { stiffness: 200 } });
    expect(a).toBe(b);
  });
  test('measureSpring returns a positive frame count', () => {
    expect(measureSpring({}, 30)).toBeGreaterThan(0);
  });
  test('non-positive fps is a typed BAD_ARGS error', () => {
    expect(() => spring({ frame: 1, fps: 0 })).toThrow(KinemaComposeError);
  });
});

describe('stagger', () => {
  test('start anchor gives increasing offsets', () => {
    expect(stagger(4, { each: 2 })).toEqual([0, 2, 4, 6]);
  });
  test('end anchor counts down to zero', () => {
    expect(stagger(3, { from: 'end' })).toEqual([-2, -1, 0]);
  });
  test('center anchor is symmetric', () => {
    expect(stagger(5, { from: 'center' })).toEqual([-2, -1, 0, 1, 2]);
  });
  test('numeric anchor index', () => {
    expect(stagger(4, { from: 1 })).toEqual([-1, 0, 1, 2]);
  });
  test('empty count gives an empty list', () => {
    expect(stagger(0)).toEqual([]);
  });
  test('bad count throws', () => {
    expect(() => stagger(-1)).toThrow(KinemaComposeError);
  });
});

describe('random', () => {
  test('same seed gives the same value, different seeds differ', () => {
    expect(random('bubble-3')).toBe(random('bubble-3'));
    expect(random(42)).toBe(random(42));
    expect(random('a')).not.toBe(random('b'));
  });
  test('values stay in [0, 1)', () => {
    for (let i = 0; i < 500; i++) {
      const v = random(`s${i}`);
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThan(1);
    }
  });
  test('createRandom stream is reproducible', () => {
    const a = createRandom('clouds');
    const b = createRandom('clouds');
    const xs = [a(), a(), a()];
    expect(xs).toEqual([b(), b(), b()]);
    expect(new Set(xs).size).toBe(3);
  });
  test('randomInt respects inclusive bounds', () => {
    for (let i = 0; i < 300; i++) {
      const v = randomInt(`k${i}`, 2, 5);
      expect(v).toBeGreaterThanOrEqual(2);
      expect(v).toBeLessThanOrEqual(5);
      expect(Number.isInteger(v)).toBe(true);
    }
  });
  test('randomPick returns an element of the list', () => {
    const items = ['x', 'y', 'z'] as const;
    expect(items).toContain(randomPick('pick', items));
  });
});
