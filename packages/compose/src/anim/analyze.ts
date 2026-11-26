/**
 * Cleaning up dense motion (O10) and the animation checks (O12).
 *
 * `reduceKeys` turns dense samples (motion capture, a baked simulation) into a few keys: starting
 * from the ends, it adds the worst-fitting sample until a smooth track through the kept samples
 * stays within the tolerance everywhere.
 *
 * `checkMotion` reports what animators look for on the graph:
 *   KEY-POP              a jump in speed at a key that is not stepped
 *   OVERSHOOT-UNINTENDED the curve leaves the range of its two neighbouring keys (the "boomerang")
 *   DEAD-HOLD            the value frozen exactly for more than `deadFrames` frames
 *   LINEAR-ROBOTIC       a linear segment that starts or stops instantly (speed from 0 to full)
 * Thresholds are starting points to calibrate on approved shots.
 */
import { Track, type Key } from './track.ts';

export function reduceKeys(times: number[], values: number[], tolerance: number): Track {
  if (times.length !== values.length || times.length < 2) throw new Error('need at least two samples of equal length');
  // Greedy fit: start from the ends and add the worst-fitting sample until a smooth (Catmull-Rom)
  // track through the kept samples is within tolerance everywhere.
  const keep = new Set<number>([0, times.length - 1]);
  const build = () =>
    new Track([...keep].sort((x, y) => x - y).map((i) => ({ t: times[i]!, v: values[i]!, interp: 'auto' as const })));
  for (let pass = 0; pass < times.length; pass++) {
    const tr = build();
    let worst = 0;
    let at = -1;
    for (let i = 0; i < times.length; i++) {
      const d = Math.abs(tr.value(times[i]!) - values[i]!);
      if (d > worst) [worst, at] = [d, i];
    }
    if (worst <= tolerance || at < 0 || keep.has(at)) return tr;
    keep.add(at);
  }
  return build();
}

export interface MotionFinding {
  code: 'KEY-POP' | 'OVERSHOOT-UNINTENDED' | 'DEAD-HOLD' | 'LINEAR-ROBOTIC';
  t: number;
  message: string;
}

export interface MotionCheckOptions {
  fps?: number;
  /** Relative speed jump at a key that counts as a pop. Default 0.5 (50%). */
  popRatio?: number;
  /** Frames of an exact freeze that count as dead. Default 12. */
  deadFrames?: number;
  /** Key times where an overshoot is intended (a declared settle). */
  allowOvershootAt?: number[];
}

export function checkMotion(tr: Track, opts: MotionCheckOptions = {}): MotionFinding[] {
  const fps = opts.fps ?? 30;
  const out: MotionFinding[] = [];
  const keys = tr.keys;
  const h = 1 / (fps * 8);
  const range = Math.max(...keys.map((k) => k.v)) - Math.min(...keys.map((k) => k.v)) || 1;
  for (let i = 1; i < keys.length - 1; i++) {
    const k = keys[i]!;
    const mode = keys[i - 1]!.interp ?? 'auto-clamped';
    if (mode === 'constant' || mode === 'step-next' || (k.interp ?? 'auto-clamped') === 'constant') continue;
    const before = (tr.value(k.t) - tr.value(k.t - h)) / h;
    const after = (tr.value(k.t + h) - tr.value(k.t)) / h;
    const scale = Math.max(Math.abs(before), Math.abs(after), (range * fps) / 100);
    if (Math.abs(after - before) / scale > (opts.popRatio ?? 0.5)) {
      out.push({ code: 'KEY-POP', t: k.t, message: `speed jumps from ${before.toFixed(3)} to ${after.toFixed(3)} per second at the key` });
    }
  }
  for (let i = 0; i < keys.length - 1; i++) {
    const a = keys[i]!;
    const b = keys[i + 1]!;
    if (opts.allowOvershootAt?.some((t) => Math.abs(t - b.t) < 1e-9 || Math.abs(t - a.t) < 1e-9)) continue;
    const lo = Math.min(a.v, b.v);
    const hi = Math.max(a.v, b.v);
    const tol = range * 0.002;
    for (let t = a.t; t <= b.t; t += 1 / fps) {
      const v = tr.value(t);
      if (v < lo - tol || v > hi + tol) {
        out.push({ code: 'OVERSHOOT-UNINTENDED', t, message: `value ${v.toFixed(3)} leaves [${lo}, ${hi}] between the keys at ${a.t} and ${b.t}` });
        break;
      }
    }
    if ((a.interp ?? 'auto-clamped') === 'linear' && a.v !== b.v) {
      const prevLinear = i > 0 && (keys[i - 1]!.interp ?? 'auto-clamped') === 'linear';
      if (!prevLinear) out.push({ code: 'LINEAR-ROBOTIC', t: a.t, message: 'linear move starts at full speed with no ease' });
    }
  }
  // Exact freezes.
  let run = 0;
  let runStart = tr.start;
  let prev = tr.value(tr.start);
  for (let f = 1; f <= Math.round((tr.end - tr.start) * fps); f++) {
    const t = tr.start + f / fps;
    const v = tr.value(t);
    if (v === prev) {
      if (run === 0) runStart = t - 1 / fps;
      run++;
      if (run === (opts.deadFrames ?? 12)) out.push({ code: 'DEAD-HOLD', t: runStart, message: `the value is frozen for ${opts.deadFrames ?? 12}+ frames; use a moving hold` });
    } else run = 0;
    prev = v;
  }
  return out;
}

/** Convenience for tests and tools: keys from pairs. */
export function keysOf(pairs: Array<[number, number]>, interp: Key['interp'] = 'auto-clamped'): Key[] {
  return pairs.map(([t, v]) => ({ t, v, interp }));
}
