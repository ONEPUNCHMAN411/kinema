/**
 * Path and speed kept separate (O3) and animation layers and clips (O6).
 *
 * motionPath: where something goes is a centripetal Catmull-Rom curve through waypoints (no cusps,
 * no boomerang between equal keys); how fast it travels is the arc length as a monotone cubic of
 * time through the waypoint times, so it never stops dead, reverses or overshoots a waypoint.
 * `roving` ignores the middle waypoint times and travels at even speed between the first and last
 * (After Effects' roving keys idea). `orient` turns the object along the path (banking is ship flight
 * work, N2).
 *
 * Layers: a base curve plus additive or override layers, each with a weight that can itself be
 * animated. Clips: a reusable curve placed with an offset, a time scale, a repeat count and eased
 * blend in/out.
 */
import * as THREE from 'three';
import type { Curve } from './modifiers.ts';

export interface PathKey {
  t: number;
  p: [number, number, number];
}

export interface MotionPath {
  position(t: number): THREE.Vector3;
  /** Unit direction of travel. */
  tangent(t: number): THREE.Vector3;
  /** Orientation facing along the path (forward = -Z), up = +Y. */
  quaternion(t: number): THREE.Quaternion;
  length: number;
}

/** Monotone cubic (Fritsch-Carlson) through (x, y) pairs with increasing x and non-decreasing y. */
function monotone(xs: number[], ys: number[]): (x: number) => number {
  const n = xs.length;
  const d: number[] = [];
  for (let i = 0; i < n - 1; i++) d.push((ys[i + 1]! - ys[i]!) / (xs[i + 1]! - xs[i]!));
  const m: number[] = [d[0] ?? 0];
  for (let i = 1; i < n - 1; i++) m.push(d[i - 1]! * d[i]! <= 0 ? 0 : (d[i - 1]! + d[i]!) / 2);
  m.push(d[n - 2] ?? 0);
  for (let i = 0; i < n - 1; i++) {
    if (d[i] === 0) {
      m[i] = 0;
      m[i + 1] = 0;
      continue;
    }
    const a = m[i]! / d[i]!;
    const b = m[i + 1]! / d[i]!;
    const s = a * a + b * b;
    if (s > 9) {
      const tau = 3 / Math.sqrt(s);
      m[i] = tau * a * d[i]!;
      m[i + 1] = tau * b * d[i]!;
    }
  }
  return (x) => {
    if (x <= xs[0]!) return ys[0]!;
    if (x >= xs[n - 1]!) return ys[n - 1]!;
    let i = 0;
    while (i < n - 2 && xs[i + 1]! <= x) i++;
    const h = xs[i + 1]! - xs[i]!;
    const u = (x - xs[i]!) / h;
    const h00 = 2 * u ** 3 - 3 * u ** 2 + 1;
    const h10 = u ** 3 - 2 * u ** 2 + u;
    const h01 = -2 * u ** 3 + 3 * u ** 2;
    const h11 = u ** 3 - u ** 2;
    return h00 * ys[i]! + h10 * h * m[i]! + h01 * ys[i + 1]! + h11 * h * m[i + 1]!;
  };
}

export function motionPath(keys: PathKey[], opts: { roving?: boolean; ease?: number } = {}): MotionPath {
  if (keys.length < 2) throw new Error('a motion path needs at least two waypoints');
  const ks = [...keys].sort((a, b) => a.t - b.t);
  const curve = new THREE.CatmullRomCurve3(ks.map((k) => new THREE.Vector3(...k.p)), false, 'centripetal');
  const lengths = curve.getLengths(400);
  const total = lengths[lengths.length - 1]!;
  // Arc length at each waypoint (the curve passes through them at u = i / (n - 1)).
  const arcAt = ks.map((_, i) => lengths[Math.round((i / (ks.length - 1)) * (lengths.length - 1))]!);
  const t0 = ks[0]!.t;
  const t1 = ks[ks.length - 1]!.t;
  const ease = opts.ease ?? 0;
  const progress = opts.roving
    ? (t: number) => {
        // Even speed, with an optional eased start and stop (fraction of the duration).
        let x = Math.min(1, Math.max(0, (t - t0) / (t1 - t0)));
        if (ease > 0) x = x < ease ? (x * x) / (2 * ease * (1 - ease)) : x > 1 - ease ? 1 - ((1 - x) * (1 - x)) / (2 * ease * (1 - ease)) : (x - ease / 2) / (1 - ease);
        return x * total;
      }
    : monotone(ks.map((k) => k.t), arcAt);
  const u = (t: number) => Math.min(1, Math.max(0, progress(t) / (total || 1)));
  const position = (t: number) => curve.getPointAt(u(t));
  const tangent = (t: number) => curve.getTangentAt(u(t)).normalize();
  return {
    length: total,
    position,
    tangent,
    quaternion(t: number) {
      const m = new THREE.Matrix4().lookAt(new THREE.Vector3(), tangent(t).negate(), new THREE.Vector3(0, 1, 0));
      return new THREE.Quaternion().setFromRotationMatrix(m);
    },
  };
}

// ------------------------------------------------------------------------------- O6 layers, clips

export interface Layer {
  curve: Curve;
  /** Weight 0-1, constant or animated. */
  weight?: number | Curve;
  mode?: 'add' | 'override';
}

/** A base curve with layers applied in order. */
export function layered(base: Curve, layers: Layer[]): Curve {
  return (t) => {
    let v = base(t);
    for (const l of layers) {
      const w = typeof l.weight === 'function' ? l.weight(t) : (l.weight ?? 1);
      v = l.mode === 'override' ? v + (l.curve(t) - v) * w : v + l.curve(t) * w;
    }
    return v;
  };
}

export interface ClipPlacement {
  /** Where the clip starts on the timeline (s). */
  start: number;
  /** The clip's own length (s). */
  length: number;
  /** Playback speed. Default 1. */
  scale?: number;
  /** Times to play. Default 1. */
  repeat?: number;
  /** Eased blend in and out (s). Default 0. */
  blendIn?: number;
  blendOut?: number;
}

/** Place a clip on the timeline: returns its local value and its blend weight at time t. */
export function placeClip(clip: Curve, p: ClipPlacement): { value: Curve; weight: Curve } {
  const scale = p.scale ?? 1;
  const repeat = p.repeat ?? 1;
  const span = (p.length * repeat) / scale;
  const end = p.start + span;
  const smooth = (x: number) => x * x * (3 - 2 * x);
  return {
    value: (t) => {
      const local = Math.min(Math.max(t - p.start, 0), span) * scale;
      const inClip = repeat > 1 && local < p.length * repeat ? local % p.length : Math.min(local, p.length);
      return clip(inClip);
    },
    weight: (t) => {
      if (t < p.start || t > end) return 0;
      const a = p.blendIn ? smooth(Math.min(1, (t - p.start) / p.blendIn)) : 1;
      const b = p.blendOut ? smooth(Math.min(1, (end - t) / p.blendOut)) : 1;
      return Math.min(a, b);
    },
  };
}
