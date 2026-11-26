/**
 * Rotation done right (Workstream O4).
 * - QuatTrack: quaternion keys interpolated with squad (Shoemake, "Animating rotation with
 *   quaternion curves", SIGGRAPH 1985): smooth through several keys, no gimbal lock, always the
 *   short way round (key signs are made continuous first).
 * - unwrapEuler: the Euler continuity filter. Per frame it picks, among the equivalent Euler
 *   triples (each axis plus or minus 2 pi, and the alternate solution x + pi, pi - y, z + pi), the
 *   one nearest the previous frame, across the whole rotation rather than per axis.
 */
import * as THREE from 'three';

export interface QuatKey {
  t: number;
  /** [x, y, z, w]. */
  q: [number, number, number, number];
}

function qlog(q: THREE.Quaternion): THREE.Vector3 {
  const v = new THREE.Vector3(q.x, q.y, q.z);
  const s = v.length();
  if (s < 1e-9) return new THREE.Vector3();
  const a = Math.atan2(s, q.w);
  return v.multiplyScalar(a / s);
}

function qexp(v: THREE.Vector3): THREE.Quaternion {
  const a = v.length();
  if (a < 1e-9) return new THREE.Quaternion(0, 0, 0, 1);
  const s = Math.sin(a) / a;
  return new THREE.Quaternion(v.x * s, v.y * s, v.z * s, Math.cos(a));
}

export class QuatTrack {
  readonly times: number[];
  readonly quats: THREE.Quaternion[];
  private readonly ctrl: THREE.Quaternion[];

  constructor(keys: QuatKey[]) {
    if (keys.length === 0) throw new Error('a rotation track needs at least one key');
    const sorted = [...keys].sort((a, b) => a.t - b.t);
    this.times = sorted.map((k) => k.t);
    this.quats = sorted.map((k) => new THREE.Quaternion(...k.q).normalize());
    // Continuous signs: each key on the same side as the previous one (the short way round).
    for (let i = 1; i < this.quats.length; i++) {
      if (this.quats[i]!.dot(this.quats[i - 1]!) < 0) {
        const q = this.quats[i]!;
        q.set(-q.x, -q.y, -q.z, -q.w);
      }
    }
    // Squad inner control points: s_i = q_i exp(-(log(q_i^-1 q_{i+1}) + log(q_i^-1 q_{i-1})) / 4).
    this.ctrl = this.quats.map((q, i) => {
      const prev = this.quats[Math.max(0, i - 1)]!;
      const next = this.quats[Math.min(this.quats.length - 1, i + 1)]!;
      const inv = q.clone().invert();
      const a = qlog(inv.clone().multiply(next));
      const b = qlog(inv.clone().multiply(prev));
      return q.clone().multiply(qexp(a.add(b).multiplyScalar(-0.25)));
    });
  }

  value(t: number): THREE.Quaternion {
    const n = this.times.length;
    if (n === 1 || t <= this.times[0]!) return this.quats[0]!.clone();
    if (t >= this.times[n - 1]!) return this.quats[n - 1]!.clone();
    let i = 0;
    while (i < n - 2 && this.times[i + 1]! <= t) i++;
    const h = (t - this.times[i]!) / (this.times[i + 1]! - this.times[i]!);
    const a = this.quats[i]!.clone().slerp(this.quats[i + 1]!, h);
    const b = this.ctrl[i]!.clone().slerp(this.ctrl[i + 1]!, h);
    return a.slerp(b, 2 * h * (1 - h));
  }
}

const TAU = Math.PI * 2;

function nearestTurn(v: number, ref: number): number {
  return v + TAU * Math.round((ref - v) / TAU);
}

/** Remove flips from a sequence of XYZ Euler angles (radians). Returns a new array. */
export function unwrapEuler(frames: Array<[number, number, number]>): Array<[number, number, number]> {
  const out: Array<[number, number, number]> = [];
  for (const f of frames) {
    const prev = out[out.length - 1];
    if (!prev) {
      out.push([...f]);
      continue;
    }
    const a: [number, number, number] = [nearestTurn(f[0], prev[0]), nearestTurn(f[1], prev[1]), nearestTurn(f[2], prev[2])];
    const alt: [number, number, number] = [f[0] + Math.PI, Math.PI - f[1], f[2] + Math.PI];
    const b: [number, number, number] = [nearestTurn(alt[0], prev[0]), nearestTurn(alt[1], prev[1]), nearestTurn(alt[2], prev[2])];
    const dist = (x: number[]) => Math.abs(x[0]! - prev[0]) + Math.abs(x[1]! - prev[1]) + Math.abs(x[2]! - prev[2]);
    out.push(dist(b) < dist(a) ? b : a);
  }
  return out;
}

/** Largest change between consecutive frames, in radians: the EULER-FLIP check's measure. */
export function maxEulerStep(frames: Array<[number, number, number]>): number {
  let m = 0;
  for (let i = 1; i < frames.length; i++) {
    for (let k = 0; k < 3; k++) m = Math.max(m, Math.abs(frames[i]![k]! - frames[i - 1]![k]!));
  }
  return m;
}
