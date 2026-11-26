/**
 * Feel presets: named easing shapes for a segment between two keys, written as bezier handles.
 *
 * A segment from key A (t0, v0) to key B (t1, v1) has duration d = t1 - t0 and average slope m = (v1 - v0) / d.
 *   - outInfluence / inInfluence: the handle's time length as a fraction of d.
 *   - outSlope / inSlope: the speed at the key as a multiple of m (0 = the curve stops there; 1 = it passes at the average speed).
 * The out handle of A is [outInfluence*d, outSlope*m*outInfluence*d]; the in handle of B is
 * [-inInfluence*d, -inSlope*m*inInfluence*d]. Every key is built with interp 'bezier' and weighted handles.
 *
 * The numbers below are first-pass values, to be tuned by eye in the graph editor (`kin preview`, key V).
 */
import { Track, type Key, type TrackOptions } from './track.ts';

export type Feel = 'linear' | 'easy-ease' | 'ease-in' | 'ease-out' | 'snappy' | 'heavy' | 'floaty' | 'mechanical' | 'whip';

export interface FeelSpec {
  outInfluence: number;
  outSlope: number;
  inInfluence: number;
  inSlope: number;
  note: string;
}

export const FEELS: Record<Feel, FeelSpec> = {
  linear: { outInfluence: 1 / 3, outSlope: 1, inInfluence: 1 / 3, inSlope: 1, note: 'constant speed' },
  'easy-ease': { outInfluence: 1 / 3, outSlope: 0, inInfluence: 1 / 3, inSlope: 0, note: "the editors' default ease: zero speed at both keys, a symmetric hump" },
  'ease-in': { outInfluence: 1 / 3, outSlope: 0, inInfluence: 1 / 3, inSlope: 1, note: 'starts from rest, arrives at speed' },
  'ease-out': { outInfluence: 1 / 3, outSlope: 1, inInfluence: 1 / 3, inSlope: 0, note: 'leaves at speed, comes to rest' },
  snappy: { outInfluence: 0.08, outSlope: 0, inInfluence: 0.75, inSlope: 0, note: 'jumps away from the first key, long settle into the second' },
  heavy: { outInfluence: 0.6, outSlope: 0, inInfluence: 0.25, inSlope: 0, note: 'slow to get going, then carries momentum into a short stop' },
  floaty: { outInfluence: 0.5, outSlope: 0, inInfluence: 0.5, inSlope: 0, note: 'long gentle ease at both ends' },
  mechanical: { outInfluence: 0.12, outSlope: 0, inInfluence: 0.12, inSlope: 0, note: 'short, machine-like ease at both ends' },
  whip: { outInfluence: 0.75, outSlope: 0, inInfluence: 0.08, inSlope: 0, note: 'slow wind-up, fast arrival' },
};

/**
 * Keys for a chain of [t, v] pairs. `feel` is one preset for every segment, or one per segment
 * (pairs.length - 1 entries). A key between two segments carries the in handle of the segment before
 * and the out handle of the segment after.
 */
export function feelKeys(pairs: Array<[number, number]>, feel: Feel | Feel[]): Key[] {
  if (pairs.length < 2) throw new Error('a feel needs at least two keys');
  const n = pairs.length - 1;
  const feels: Feel[] = Array.isArray(feel) ? feel : new Array<Feel>(n).fill(feel);
  if (feels.length !== n) throw new Error(`feel: ${n} segment(s) need ${n} feel(s), got ${feels.length}`);
  for (const f of feels) {
    if (!Object.prototype.hasOwnProperty.call(FEELS, f)) throw new Error(`unknown feel '${String(f)}'`);
  }
  const keys: Key[] = pairs.map(([t, v]) => ({ t, v, interp: 'bezier', weighted: true }));
  for (let i = 0; i < n; i++) {
    const [t0, v0] = pairs[i]!;
    const [t1, v1] = pairs[i + 1]!;
    const d = t1 - t0;
    if (!(d > 0)) throw new Error(`feel: key times must increase (t = ${t0}, then ${t1})`);
    const m = (v1 - v0) / d;
    const f = FEELS[feels[i]!];
    keys[i]!.out = [f.outInfluence * d, f.outSlope * m * f.outInfluence * d];
    keys[i + 1]!.in = [-f.inInfluence * d, -f.inSlope * m * f.inInfluence * d];
  }
  return keys;
}

/** A track from [t, v] pairs with a feel per segment (see feelKeys). */
export function feelTrack(pairs: Array<[number, number]>, feel: Feel | Feel[], opts?: TrackOptions): Track {
  return new Track(feelKeys(pairs, feel), opts);
}
