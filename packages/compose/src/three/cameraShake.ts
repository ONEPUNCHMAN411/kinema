/**
 * Real recorded camera shake (P3, N3.4). The motion comes from the Camera Shakify shake data
 * (Ian Hubert and Nathan Vegdahl, CC0 1.0: github.com/EatTheFuture/camera_shakify; only the data is
 * used, never the add-on's GPL code): nine recordings of handheld, walking, running, a car window,
 * a bike on gravel and a spaceship shake, converted to JSON by tools/shake2json.py.
 *
 * `recordedShake(name, t)` returns a small position offset (metres) and rotation (radians) in the
 * camera's own space, looping the recording; `applyShake` adds it to a camera after it is posed.
 */
import * as THREE from 'three';
import data from './shake-data.json';

export type ShakeName =
  | 'investigation'
  | 'the_closeup'
  | 'the_wedding'
  | 'walk_to_the_store'
  | 'handycam_run'
  | 'out_car_window'
  | 'bike_on_gravel_2d'
  | 'spaceship_shake_2d'
  | 'the_zeek_2d';

interface Recording {
  label: string;
  fps: number;
  channels: Record<string, Array<[number, number]>>;
}

const SHAKES = (data as unknown as { shakes: Record<string, Recording> }).shakes;

export function shakeNames(): string[] {
  return Object.keys(SHAKES).sort();
}

export interface ShakeOptions {
  /** Scale of the motion. Default 1 (as recorded). */
  amount?: number;
  /** Playback speed of the recording. Default 1. */
  speed?: number;
  /** Start offset into the recording in seconds (to decorrelate several cameras). Default 0. */
  offset?: number;
  /** Rotation only (no translation), as for distant subjects. Default false. */
  rotationOnly?: boolean;
  /** Let the shake die out: full until `start` seconds, then down to zero over `duration` (a
   * quadratic fall, so it settles rather than stops). For a shake that dies into a cut or black. */
  decay?: { start: number; duration: number };
}

/** The decay envelope at time t: 1 before the start, then (1 - x)^2 down to 0. */
export function shakeEnvelope(t: number, decay?: { start: number; duration: number }): number {
  if (!decay) return 1;
  const x = (t - decay.start) / Math.max(1e-6, decay.duration);
  if (x <= 0) return 1;
  if (x >= 1) return 0;
  return (1 - x) * (1 - x);
}

function sample(points: Array<[number, number]>, frame: number): number {
  if (points.length === 0) return 0;
  const first = points[0]![0];
  const last = points[points.length - 1]![0];
  const span = Math.max(1, last - first);
  // Loop the recording, crossfading would need overlap; recordings start and end near their mean.
  let f = ((frame - first) % span + span) % span + first;
  let lo = 0;
  let hi = points.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (points[mid]![0] <= f) lo = mid;
    else hi = mid;
  }
  const a = points[lo]!;
  const b = points[hi]!;
  const u = b[0] === a[0] ? 0 : (f - a[0]) / (b[0] - a[0]);
  void f;
  return a[1] + (b[1] - a[1]) * Math.min(1, Math.max(0, u));
}

/** The shake offset at time `t` (seconds): position (metres) and Euler rotation (radians), camera space. */
export function recordedShake(name: ShakeName | string, t: number, opts: ShakeOptions = {}): { position: [number, number, number]; rotation: [number, number, number] } {
  const rec = SHAKES[name];
  if (!rec) throw new Error(`unknown shake "${name}"; known: ${shakeNames().join(', ')}`);
  const k = (opts.amount ?? 1) * shakeEnvelope(t, opts.decay);
  const frame = (t * (opts.speed ?? 1) + (opts.offset ?? 0)) * rec.fps;
  const ch = (path: string, i: number) => sample(rec.channels[`${path}.${i}`] ?? [], frame);
  // The recordings drift (a handheld wander); remove the mean so the camera stays where it is aimed.
  const mean = (path: string, i: number) => {
    const pts = rec.channels[`${path}.${i}`] ?? [];
    return pts.length === 0 ? 0 : pts.reduce((s, p) => s + p[1], 0) / pts.length;
  };
  const pos: [number, number, number] = opts.rotationOnly ? [0, 0, 0] : [0, 1, 2].map((i) => (ch('location', i) - mean('location', i)) * k) as [number, number, number];
  const rot = [0, 1, 2].map((i) => (ch('rotation_euler', i) - mean('rotation_euler', i)) * k) as [number, number, number];
  return { position: pos, rotation: rot };
}

/** Add a recorded shake to a camera that is already posed for this frame. */
export function applyShake(camera: THREE.Camera, name: ShakeName | string, t: number, opts: ShakeOptions = {}): void {
  const s = recordedShake(name, t, opts);
  camera.updateMatrixWorld();
  const right = new THREE.Vector3(1, 0, 0).applyQuaternion(camera.quaternion);
  const up = new THREE.Vector3(0, 1, 0).applyQuaternion(camera.quaternion);
  const back = new THREE.Vector3(0, 0, 1).applyQuaternion(camera.quaternion);
  camera.position.addScaledVector(right, s.position[0]).addScaledVector(up, s.position[2]).addScaledVector(back, -s.position[1]);
  // Blender cameras look down -Z with Y up, like three.js; its rotation_euler X/Y/Z become pitch/roll/yaw here.
  camera.rotateX(s.rotation[0]);
  camera.rotateY(s.rotation[2]);
  camera.rotateZ(s.rotation[1]);
}
