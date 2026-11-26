/**
 * Curve modifiers (O5), secondary motion (O7) and pose-to-pose helpers (O9). All pure functions of
 * time, so they stack on tracks and stay deterministic.
 *
 * Modifiers wrap a curve `(t) => value` without changing its keys, evaluated in the order written
 * (Blender's F-curve modifier stack, clean-room): noise, stepped ("on twos"), envelope, clamp,
 * Gaussian smooth, generators and time warp. Cycles live on the track itself (extrapolation).
 */
import type { Key } from './track.ts';

export type Curve = (t: number) => number;

function hash1(i: number, seed: number): number {
  const h = Math.sin(i * 127.1 + seed * 311.7) * 43758.5453;
  return h - Math.floor(h);
}

/** Smooth 1D value noise in [-1, 1]. */
export function noise1(x: number, seed = 1): number {
  const i = Math.floor(x);
  const f = x - i;
  const u = f * f * (3 - 2 * f);
  return (hash1(i, seed) * (1 - u) + hash1(i + 1, seed) * u) * 2 - 1;
}

export interface NoiseOptions {
  /** Feature length in seconds. Default 1. */
  scale?: number;
  strength?: number;
  phase?: number;
  /** Octaves. Default 1. */
  depth?: number;
  seed?: number;
  blend?: 'add' | 'multiply';
}

export function withNoise(c: Curve, o: NoiseOptions = {}): Curve {
  const scale = o.scale ?? 1;
  const strength = o.strength ?? 1;
  const depth = Math.max(1, Math.floor(o.depth ?? 1));
  return (t) => {
    let n = 0;
    let amp = 1;
    let norm = 0;
    for (let k = 0; k < depth; k++) {
      n += amp * noise1((t / scale) * 2 ** k + (o.phase ?? 0) + k * 17.3, (o.seed ?? 1) + k);
      norm += amp;
      amp *= 0.5;
    }
    n = (n / norm) * strength;
    return o.blend === 'multiply' ? c(t) * (1 + n) : c(t) + n;
  };
}

/** Hold the value for `frames` frames at a time ("on twos" = 2), for a stylised, choppy look. */
export function stepped(c: Curve, frames: number, fps: number): Curve {
  const step = frames / fps;
  return (t) => c(Math.floor(t / step + 1e-9) * step);
}

/** Map the curve's [from0, from1] range to [to0, to1]. */
export function envelope(c: Curve, from: [number, number], to: [number, number]): Curve {
  return (t) => to[0] + ((c(t) - from[0]) / (from[1] - from[0] || 1)) * (to[1] - to[0]);
}

export function clampCurve(c: Curve, min: number, max: number): Curve {
  return (t) => Math.min(max, Math.max(min, c(t)));
}

/** Gaussian smoothing over a window of +/- `radius` seconds (deterministic quadrature). */
export function smooth(c: Curve, radius: number, samples = 9): Curve {
  const w: number[] = [];
  for (let k = 0; k < samples; k++) {
    const x = (k / (samples - 1)) * 2 - 1;
    w.push(Math.exp(-4.5 * x * x));
  }
  const total = w.reduce((a, b) => a + b, 0);
  return (t) => {
    let s = 0;
    for (let k = 0; k < samples; k++) s += w[k]! * c(t + ((k / (samples - 1)) * 2 - 1) * radius);
    return s / total;
  };
}

export function sine(amplitude: number, period: number, phase = 0, offset = 0): Curve {
  return (t) => offset + amplitude * Math.sin((2 * Math.PI * t) / period + phase);
}

export function polynomial(coeffs: number[]): Curve {
  return (t) => coeffs.reduce((acc, c, k) => acc + c * t ** k, 0);
}

/** Evaluate `c` at warped time `warp(t)` (slow-downs, holds, reversals). */
export function timeWarp(c: Curve, warp: Curve): Curve {
  return (t) => c(warp(t));
}

/** Apply modifiers in order. */
export function stack(c: Curve, ...mods: Array<(c: Curve) => Curve>): Curve {
  return mods.reduce((acc, m) => m(acc), c);
}

// ------------------------------------------------------------------------------- O7 secondary

export interface SpringOptions {
  /** Natural frequency in Hz. Default 2. */
  frequency?: number;
  /** Damping ratio: 1 critical, < 1 overshoots and settles (follow-through). Default 0.45. */
  damping?: number;
  /** Simulation rate in Hz. Default 240. */
  rate?: number;
}

/**
 * Secondary motion: a value that follows `c` through a damped spring, so it lags, overshoots and
 * settles (antennas, cables, hair, a camera on a rig). Simulated once at a fixed step over
 * [t0, t1] and sampled; outside the range it holds the ends.
 */
export function springFollow(c: Curve, t0: number, t1: number, o: SpringOptions = {}): Curve {
  const w = 2 * Math.PI * (o.frequency ?? 2);
  const z = o.damping ?? 0.45;
  const rate = o.rate ?? 240;
  const n = Math.max(1, Math.ceil((t1 - t0) * rate));
  const dt = (t1 - t0) / n;
  const xs = new Float64Array(n + 1);
  let x = c(t0);
  let v = 0;
  xs[0] = x;
  for (let i = 1; i <= n; i++) {
    const target = c(t0 + i * dt);
    // Semi-implicit Euler on x'' = w^2 (target - x) - 2 z w x'.
    v += (w * w * (target - x) - 2 * z * w * v) * dt;
    x += v * dt;
    xs[i] = x;
  }
  return (t) => {
    if (t <= t0) return xs[0]!;
    if (t >= t1) return xs[n]!;
    const f = (t - t0) / dt;
    const i = Math.floor(f);
    return xs[i]! + (xs[Math.min(n, i + 1)]! - xs[i]!) * (f - i);
  };
}

// ------------------------------------------------------------------------------- O9 pose-to-pose

/** A breakdown key between two keys: at `when` (0-1 of the way in time), `favour` (0-1) toward b. */
export function breakdown(a: Key, b: Key, favour: number, when = 0.5): Key {
  return { t: a.t + (b.t - a.t) * when, v: a.v + (b.v - a.v) * favour, interp: a.interp };
}

/** A moving hold: the value drifts by `drift` (as a fraction of `range`) over the hold, so it never looks dead. */
export function movingHold(k: Key, until: number, drift = 0.02, range = 1): Key[] {
  return [k, { t: until, v: k.v + drift * range, interp: k.interp }];
}

/** Stretch the keys between t0 and t1 by `scale`, moving every later key so spacing is kept. */
export function retime(keys: Key[], t0: number, t1: number, scale: number): Key[] {
  const shift = (t1 - t0) * (scale - 1);
  return keys.map((k) => {
    if (k.t <= t0) return { ...k };
    if (k.t <= t1) return { ...k, t: t0 + (k.t - t0) * scale };
    return { ...k, t: k.t + shift };
  });
}
