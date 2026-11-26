import { describe, expect, test } from 'bun:test';
import { FEELS, feelTrack, feelKeys, type Feel } from '../src/anim/feel.ts';
import { sampleCurve } from '../src/anim/graph.ts';
import { tracksFromKeyFile } from '../src/anim/graph.ts';
import { checkMotion } from '../src/anim/analyze.ts';

const FPS = 120;
const ALL = Object.keys(FEELS) as Feel[];

/** Index and relative position (0..1) of the peak speed over a 0->1 s segment sampled at FPS. */
function peakOf(feel: Feel | Feel[], pairs: Array<[number, number]> = [[0, 0], [1, 10]]) {
  const s = sampleCurve('f', feelTrack(pairs, feel), pairs[0]![0], pairs[pairs.length - 1]![0], FPS);
  let best = 0;
  for (let i = 1; i < s.speed.length; i++) if (Math.abs(s.speed[i]!) > Math.abs(s.speed[best]!)) best = i;
  const span = s.t[s.t.length - 1]! - s.t[0]!;
  return { s, peakSpeed: Math.abs(s.speed[best]!), at: (s.t[best]! - s.t[0]!) / span };
}

describe('feel presets', () => {
  test('every preset hits the key values at both ends and does not overshoot a 0->10 move', () => {
    for (const feel of ALL) {
      const s = sampleCurve('f', feelTrack([[0, 0], [1, 10]], feel), 0, 1, FPS);
      expect(s.value[0]).toBeCloseTo(0, 9);
      expect(s.value[s.value.length - 1]).toBeCloseTo(10, 9);
      for (const v of s.value) {
        expect(v).toBeGreaterThanOrEqual(-1e-9);
        expect(v).toBeLessThanOrEqual(10 + 1e-9);
      }
    }
  });

  test('easy-ease: speed at both ends below 2% of peak, peak at 0.5 s +/- 0.03', () => {
    const { s, peakSpeed, at } = peakOf('easy-ease');
    expect(Math.abs(s.speed[0]!) / peakSpeed).toBeLessThan(0.02);
    expect(Math.abs(s.speed[s.speed.length - 1]!) / peakSpeed).toBeLessThan(0.02);
    expect(Math.abs(at - 0.5)).toBeLessThan(0.03);
  });

  test('ease-in starts from rest with its peak in the second half; ease-out is the mirror', () => {
    const a = peakOf('ease-in');
    expect(Math.abs(a.s.speed[0]!) / a.peakSpeed).toBeLessThan(0.02);
    expect(a.at).toBeGreaterThan(0.5);
    const b = peakOf('ease-out');
    expect(Math.abs(b.s.speed[b.s.speed.length - 1]!) / b.peakSpeed).toBeLessThan(0.02);
    expect(b.at).toBeLessThan(0.5);
  });

  test('snappy peaks in the first 25%, whip in the last 25%, heavy after the midpoint', () => {
    expect(peakOf('snappy').at).toBeLessThanOrEqual(0.25);
    expect(peakOf('whip').at).toBeGreaterThanOrEqual(0.75);
    expect(peakOf('heavy').at).toBeGreaterThan(0.5);
  });

  test('linear: speed constant within 1% across the middle 80%', () => {
    const { s, peakSpeed } = peakOf('linear');
    const n = s.speed.length;
    for (let i = Math.round(0.1 * n); i <= Math.round(0.9 * n); i++) {
      expect(Math.abs(Math.abs(s.speed[i]!) - peakSpeed) / peakSpeed).toBeLessThan(0.01);
    }
  });

  test('three-key chain [ease-out, ease-in] is continuous, with no KEY-POP', () => {
    const pairs: Array<[number, number]> = [[0, 0], [1, 10], [2, 20]];
    const tr = feelTrack(pairs, ['ease-out', 'ease-in']);
    const s = sampleCurve('chain', tr, 0, 2, FPS);
    // No jump in value between neighbouring samples: the largest step is small against the whole move.
    let maxStep = 0;
    for (let i = 1; i < s.value.length; i++) maxStep = Math.max(maxStep, Math.abs(s.value[i]! - s.value[i - 1]!));
    expect(maxStep).toBeLessThan(0.25);
    expect(tr.value(1)).toBeCloseTo(10, 9);
    const pops = checkMotion(tr, { fps: FPS }).filter((f) => f.code === 'KEY-POP');
    expect(pops).toEqual([]);
  });

  test('tracksFromKeyFile builds a feel track equal, sample by sample, to feelTrack', () => {
    const [[name, built]] = tracksFromKeyFile({ fps: 30, tracks: { x: { feel: 'easy-ease', pairs: [[0, 0], [1, 10]] } } });
    expect(name).toBe('x');
    const a = sampleCurve('x', built, 0, 1, 30);
    const b = sampleCurve('x', feelTrack([[0, 0], [1, 10]], 'easy-ease'), 0, 1, 30);
    expect(a.value.length).toBe(b.value.length);
    for (let i = 0; i < a.value.length; i++) expect(a.value[i]).toBeCloseTo(b.value[i]!, 12);
  });
});

describe('feel keys', () => {
  test('one feel per segment: the shared key carries the in handle of one segment and the out handle of the next', () => {
    const keys = feelKeys([[0, 0], [1, 10], [3, 10]], ['ease-out', 'snappy']);
    expect(keys[1]!.in).toBeDefined();
    expect(keys[1]!.out).toBeDefined();
    expect(keys[1]!.weighted).toBe(true);
    expect(keys[1]!.interp).toBe('bezier');
  });

  test('rejects a feel count that does not match the segments, and unknown feels', () => {
    expect(() => feelKeys([[0, 0], [1, 1], [2, 2]], ['linear'])).toThrow();
    expect(() => feelKeys([[0, 0], [1, 1]], 'nope' as Feel)).toThrow();
  });
});
