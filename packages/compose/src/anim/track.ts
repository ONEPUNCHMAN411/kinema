/**
 * Keyframe tracks (Workstream O1, O2): the graph-editor model professional animation tools share,
 * clean-room. A track is a list of keys; each key chooses how the curve leaves it:
 *
 *   constant     hold the value until the next key (stepped)
 *   step-next    jump to the next key's value at once
 *   linear       straight line
 *   bezier       cubic with explicit handles (`out`/`in` as [dt, dv]); `weighted` handles keep
 *                their own length (influence), unweighted ones are a third of the segment
 *   auto         Catmull-Rom slope through the neighbours
 *   auto-clamped auto, but flat at local extremes and limited so the curve never overshoots its
 *                neighbours (Fritsch-Carlson monotone limiter)
 *   plateau      auto-clamped, plus flat first and last keys and flat between equal keys
 *   spline       Catmull-Rom (no clamping)
 *   tcb          Kochanek-Bartels (SIGGRAPH 1984): tension, continuity, bias
 *
 * Extrapolation before the first and after the last key: constant, linear, cycle, cycle-offset
 * (each repeat continues from where the last ended), mirror (ping-pong).
 * Everything is a pure function of t, so bakes stay deterministic.
 */

export type Interp = 'constant' | 'step-next' | 'linear' | 'bezier' | 'auto' | 'auto-clamped' | 'plateau' | 'spline' | 'tcb';
export type Extrap = 'constant' | 'linear' | 'cycle' | 'cycle-offset' | 'mirror';

export interface Key {
  t: number;
  v: number;
  /** How the curve leaves this key. Default 'auto-clamped'. */
  interp?: Interp;
  /** Bezier handles relative to the key, [dt, dv]: `in` points back in time (dt < 0), `out` forward. */
  in?: [number, number];
  out?: [number, number];
  /** Weighted handles keep their length; unweighted ones are a third of the segment. */
  weighted?: boolean;
  tension?: number;
  continuity?: number;
  bias?: number;
}

export interface TrackOptions {
  pre?: Extrap;
  post?: Extrap;
}

interface Slopes {
  in: number;
  out: number;
}

function slopesFor(keys: Key[]): Slopes[] {
  const n = keys.length;
  const out: Slopes[] = [];
  const delta = (i: number) => (keys[i + 1]!.v - keys[i]!.v) / (keys[i + 1]!.t - keys[i]!.t);
  for (let i = 0; i < n; i++) {
    const k = keys[i]!;
    const mode = k.interp ?? 'auto-clamped';
    const prev = i > 0 ? keys[i - 1]! : null;
    const next = i < n - 1 ? keys[i + 1]! : null;
    let m: number;
    if (prev && next) m = (next.v - prev.v) / (next.t - prev.t);
    else if (next) m = delta(i);
    else if (prev) m = delta(i - 1);
    else m = 0;
    if (mode === 'tcb') {
      const T = k.tension ?? 0;
      const C = k.continuity ?? 0;
      const B = k.bias ?? 0;
      // At the ends, mirror the one existing side (so an end key gets the one-sided slope).
      const dPrev = prev ? k.v - prev.v : next ? next.v - k.v : 0;
      const dNext = next ? next.v - k.v : dPrev;
      const dtPrev = prev ? k.t - prev.t : 1;
      const dtNext = next ? next.t - k.t : 1;
      const dOut = ((1 - T) * (1 + C) * (1 + B)) / 2 * dPrev + ((1 - T) * (1 - C) * (1 - B)) / 2 * dNext;
      const dIn = ((1 - T) * (1 - C) * (1 + B)) / 2 * dPrev + ((1 - T) * (1 + C) * (1 - B)) / 2 * dNext;
      // Per-segment derivatives to slopes (non-uniform spacing: the average neighbouring span).
      const span = (prev && next ? (dtPrev + dtNext) / 2 : prev ? dtPrev : dtNext) || 1;
      out.push({ in: dIn / span, out: dOut / span });
      continue;
    }
    const clamped = mode === 'auto-clamped' || mode === 'plateau';
    if (clamped && prev && next) {
      const a = k.v - prev.v;
      const b = next.v - k.v;
      if (a * b <= 0) m = 0; // a local extreme or a flat neighbour: no overshoot
    }
    if (mode === 'plateau' && (!prev || !next)) m = 0;
    out.push({ in: m, out: m });
  }
  // Monotone limiter (Fritsch-Carlson) for the clamped modes, per segment.
  for (let i = 0; i < n - 1; i++) {
    const a = keys[i]!;
    const b = keys[i + 1]!;
    const am = a.interp ?? 'auto-clamped';
    const bm = b.interp ?? 'auto-clamped';
    if (!(am === 'auto-clamped' || am === 'plateau') && !(bm === 'auto-clamped' || bm === 'plateau')) continue;
    const d = delta(i);
    if (d === 0) {
      out[i]!.out = 0;
      out[i + 1]!.in = 0;
      continue;
    }
    const al = out[i]!.out / d;
    const be = out[i + 1]!.in / d;
    const s = al * al + be * be;
    if (s > 9) {
      const tau = 3 / Math.sqrt(s);
      out[i]!.out = tau * al * d;
      out[i + 1]!.in = tau * be * d;
    }
  }
  return out;
}

function bezierSolve(t: number, x0: number, x1: number, x2: number, x3: number): number {
  // Solve x(s) = t for s in [0, 1] (x is monotone when handles stay inside the segment).
  let lo = 0;
  let hi = 1;
  let s = (t - x0) / (x3 - x0 || 1);
  for (let it = 0; it < 24; it++) {
    const u = 1 - s;
    const x = u * u * u * x0 + 3 * u * u * s * x1 + 3 * u * s * s * x2 + s * s * s * x3;
    const dx = 3 * u * u * (x1 - x0) + 6 * u * s * (x2 - x1) + 3 * s * s * (x3 - x2);
    if (Math.abs(x - t) < 1e-9) return s;
    if (x < t) lo = s;
    else hi = s;
    const ns = dx !== 0 ? s - (x - t) / dx : (lo + hi) / 2;
    s = ns > lo && ns < hi ? ns : (lo + hi) / 2;
  }
  return s;
}

export class Track {
  readonly keys: Key[];
  readonly pre: Extrap;
  readonly post: Extrap;
  private readonly slopes: Slopes[];

  constructor(keys: Key[], opts: TrackOptions = {}) {
    if (keys.length === 0) throw new Error('a track needs at least one key');
    this.keys = [...keys].sort((a, b) => a.t - b.t);
    for (let i = 1; i < this.keys.length; i++) {
      if (this.keys[i]!.t === this.keys[i - 1]!.t) throw new Error(`two keys at t = ${this.keys[i]!.t}`);
    }
    this.pre = opts.pre ?? 'constant';
    this.post = opts.post ?? 'constant';
    this.slopes = slopesFor(this.keys);
  }

  get start(): number {
    return this.keys[0]!.t;
  }

  get end(): number {
    return this.keys[this.keys.length - 1]!.t;
  }

  /** The value at time t, with extrapolation outside the keys. */
  value(t: number): number {
    const k = this.keys;
    if (k.length === 1) return k[0]!.v;
    const span = this.end - this.start;
    if (t < this.start || t > this.end) {
      const mode = t < this.start ? this.pre : this.post;
      const first = k[0]!;
      const last = k[k.length - 1]!;
      switch (mode) {
        case 'constant':
          return t < this.start ? first.v : last.v;
        case 'linear':
          return t < this.start ? first.v + this.slopes[0]!.in * (t - first.t) : last.v + this.slopes[k.length - 1]!.out * (t - last.t);
        case 'cycle':
        case 'cycle-offset': {
          const n = Math.floor((t - this.start) / span);
          const local = t - n * span;
          const base = this.inside(local);
          return mode === 'cycle' ? base : base + n * (last.v - first.v);
        }
        case 'mirror': {
          const n = Math.floor((t - this.start) / span);
          const f = t - this.start - n * span;
          return this.inside(this.start + (n % 2 === 0 ? f : span - f));
        }
      }
    }
    return this.inside(t);
  }

  /** Slope (value per unit time) at t, numerically. */
  velocity(t: number, h = 1e-4): number {
    return (this.value(t + h) - this.value(t - h)) / (2 * h);
  }

  private inside(t: number): number {
    const k = this.keys;
    let i = 0;
    let j = k.length - 1;
    while (j - i > 1) {
      const m = (i + j) >> 1;
      if (k[m]!.t <= t) i = m;
      else j = m;
    }
    const a = k[i]!;
    const b = k[i + 1] ?? a;
    if (b === a || t <= a.t) return a.v;
    if (t >= b.t) return b.v;
    const mode = a.interp ?? 'auto-clamped';
    const dt = b.t - a.t;
    if (mode === 'constant') return a.v;
    if (mode === 'step-next') return b.v;
    if (mode === 'linear') return a.v + ((b.v - a.v) * (t - a.t)) / dt;
    // Cubic in (time, value): handles from explicit bezier handles or from the slopes.
    let h1t: number;
    let h1v: number;
    let h2t: number;
    let h2v: number;
    if (mode === 'bezier' && a.out) {
      h1t = a.weighted ? Math.min(Math.max(a.out[0], 0), dt) : dt / 3;
      h1v = a.weighted ? a.out[1] : (a.out[1] / (a.out[0] || dt / 3)) * (dt / 3);
    } else {
      h1t = dt / 3;
      h1v = this.slopes[i]!.out * (dt / 3);
    }
    if (b.in && (b.interp === 'bezier' || mode === 'bezier')) {
      h2t = b.weighted ? Math.min(Math.max(-b.in[0], 0), dt) : dt / 3;
      h2v = b.weighted ? -b.in[1] : (b.in[1] / (b.in[0] || -dt / 3)) * (dt / 3);
    } else {
      h2t = dt / 3;
      h2v = this.slopes[i + 1]!.in * (dt / 3);
    }
    const s = bezierSolve(t, a.t, a.t + h1t, b.t - h2t, b.t);
    const u = 1 - s;
    return u * u * u * a.v + 3 * u * u * s * (a.v + h1v) + 3 * u * s * s * (b.v - h2v) + s * s * s * b.v;
  }
}

/** Convenience: a track from [t, v] pairs with one interpolation for all keys. */
export function track(pairs: Array<[number, number]>, interp: Interp = 'auto-clamped', opts: TrackOptions = {}): Track {
  return new Track(pairs.map(([t, v]) => ({ t, v, interp })), opts);
}
