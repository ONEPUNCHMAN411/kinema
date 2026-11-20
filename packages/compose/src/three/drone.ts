/**
 * A drone camera rig: the "Follow Path + Track To" camera of a 3D package, for compositions.
 *
 * A keyed camera interpolates position and aim through timed keys, so the path's shape depends on
 * the timing, the camera can drift backwards between keys, and every key is an acceleration step.
 * A drone works the other way round:
 *
 *   1. Path. The eye flies a centripetal Catmull-Rom curve through the waypoints: the shape is
 *      spatial only, with no cusps or overshoot.
 *   2. Progress. Each waypoint carries an arrival time. Arc length along the path is a monotone
 *      cubic (Fritsch-Carlson) of time through those arrivals, so the drone never stops dead,
 *      reverses or overshoots a waypoint; it only speeds up and slows down.
 *   3. Gimbal. Where the camera points is keyed separately (points of interest at times), blended
 *      with a monotone cubic per axis, so the operator can watch a subject while the drone flies past.
 *   4. Bank. On a turn the drone rolls into it by `gain` degrees per m/s^2 of lateral acceleration,
 *      clamped to `maxDeg`, as a real airframe does.
 *   5. Damping. The whole pose goes through `dampedTrack`, so speed, aim and roll all change smoothly.
 *
 * Pure and deterministic: the result is a function of t only.
 */

import * as THREE from 'three';
import { dampedTrack, type DampOptions } from './damp.ts';

export type Vec3 = [number, number, number];

export interface DroneKey {
  /** Seconds. */
  t: number;
  /** World position: a waypoint the drone flies through, or a point the gimbal aims at. */
  at: Vec3;
}

export interface DroneSpec {
  /** Waypoints with arrival times, ascending in time. At least two. */
  path: DroneKey[];
  /** Gimbal targets with times, ascending in time. At least one. */
  look: DroneKey[];
  /** Length of the move in seconds. */
  duration: number;
  /** Bank into turns. Default gain 0.8 degrees per m/s^2, max 6 degrees. */
  bank?: { gain?: number; maxDeg?: number };
  /** Final smoothing of eye, aim and roll. Default sigma 0.35 s. */
  damp?: DampOptions;
}

export interface DronePose {
  eye: Vec3;
  look: Vec3;
  /** The camera's up vector after banking. */
  up: Vec3;
  rollDeg: number;
}

/** Fritsch-Carlson monotone cubic through (xs[i], ys[i]); xs strictly increasing. */
export function monotoneCubic(xs: number[], ys: number[]): (x: number) => number {
  const n = xs.length;
  if (n === 1) return () => ys[0];
  const h: number[] = [];
  const d: number[] = [];
  for (let i = 0; i < n - 1; i++) {
    h.push(xs[i + 1] - xs[i]);
    d.push((ys[i + 1] - ys[i]) / h[i]);
  }
  const m: number[] = new Array(n).fill(0);
  m[0] = d[0];
  m[n - 1] = d[n - 2];
  for (let i = 1; i < n - 1; i++) {
    if (d[i - 1] * d[i] <= 0) m[i] = 0;
    else {
      const w1 = 2 * h[i] + h[i - 1];
      const w2 = h[i] + 2 * h[i - 1];
      m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
    }
  }
  return (x: number) => {
    if (x <= xs[0]) return ys[0] + m[0] * (x - xs[0]);
    if (x >= xs[n - 1]) return ys[n - 1] + m[n - 1] * (x - xs[n - 1]);
    let i = 0;
    while (i < n - 2 && x > xs[i + 1]) i++;
    const t = (x - xs[i]) / h[i];
    const t2 = t * t;
    const t3 = t2 * t;
    return (
      (2 * t3 - 3 * t2 + 1) * ys[i] +
      (t3 - 2 * t2 + t) * h[i] * m[i] +
      (-2 * t3 + 3 * t2) * ys[i + 1] +
      (t3 - t2) * h[i] * m[i + 1]
    );
  };
}

export function droneRig(spec: DroneSpec): (t: number) => DronePose {
  if (spec.path.length < 2) throw new Error('droneRig: the path needs at least two waypoints');
  if (spec.look.length < 1) throw new Error('droneRig: the gimbal needs at least one target');
  const curve = new THREE.CatmullRomCurve3(
    spec.path.map((k) => new THREE.Vector3(...k.at)),
    false,
    'centripetal',
  );
  // Arc length at each waypoint: waypoint i sits at curve parameter i / (n - 1).
  const divisions = 400 * (spec.path.length - 1);
  const lengths = curve.getLengths(divisions);
  const total = lengths[lengths.length - 1];
  const sAt = spec.path.map((_, i) => lengths[Math.round((i / (spec.path.length - 1)) * divisions)]);
  const progress = monotoneCubic(
    spec.path.map((k) => k.t),
    sAt,
  );
  const lookAxes = [0, 1, 2].map((a) =>
    monotoneCubic(
      spec.look.map((k) => k.t),
      spec.look.map((k) => k.at[a]),
    ),
  );
  const gain = spec.bank?.gain ?? 0.8;
  const maxDeg = spec.bank?.maxDeg ?? 6;

  const eyeAt = (t: number): THREE.Vector3 => {
    const s = Math.min(Math.max(progress(t), 0), total);
    return curve.getPointAt(total > 0 ? s / total : 0);
  };
  const raw = (t: number): number[] => {
    const eye = eyeAt(t);
    const look = new THREE.Vector3(lookAxes[0](t), lookAxes[1](t), lookAxes[2](t));
    // Lateral acceleration: second difference of the eye, projected on the camera's right.
    const h = 1 / 30;
    const ahead = eyeAt(t + h);
    const behind = eyeAt(t - h);
    const acc = ahead.clone().add(behind).sub(eye.clone().multiplyScalar(2)).divideScalar(h * h);
    // The airframe banks relative to its direction of travel, not to where the gimbal points.
    const heading = ahead.sub(behind);
    heading.y = 0;
    const right = heading.lengthSq() > 1e-10 ? heading.normalize().cross(new THREE.Vector3(0, 1, 0)).normalize() : new THREE.Vector3();
    const roll = Math.max(-maxDeg, Math.min(maxDeg, gain * acc.dot(right)));
    return [eye.x, eye.y, eye.z, look.x, look.y, look.z, Number.isFinite(roll) ? roll : 0];
  };
  const smooth = dampedTrack(raw, spec.duration, spec.damp ?? { sigma: () => 0.35 });

  return (t: number): DronePose => {
    const v = smooth(t);
    const eye = new THREE.Vector3(v[0], v[1], v[2]);
    const look = new THREE.Vector3(v[3], v[4], v[5]);
    const rollDeg = v[6];
    const forward = look.clone().sub(eye).normalize();
    const right = forward.clone().cross(new THREE.Vector3(0, 1, 0)).normalize();
    const up0 = right.clone().cross(forward).normalize();
    const r = (rollDeg * Math.PI) / 180;
    const up = up0.multiplyScalar(Math.cos(r)).addScaledVector(right, Math.sin(r));
    return { eye: [eye.x, eye.y, eye.z], look: [look.x, look.y, look.z], up: [up.x, up.y, up.z], rollDeg };
  };
}
