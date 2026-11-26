/**
 * Drivers and constraints (O8). Drivers are curves of other values; constraints pose an object from
 * others each frame. Pure: call them in `update` with the frame's time.
 */
import * as THREE from 'three';
import type { Curve } from './modifiers.ts';
import type { MotionPath } from './path.ts';

/** Drive a value from another curve through a mapping (a driver). */
export function driver(source: Curve, map: (v: number) => number): Curve {
  return (t) => map(source(t));
}

/** Point `obj` at `target`, optionally only partly (weight) and with an up vector. */
export function aimAt(obj: THREE.Object3D, target: THREE.Vector3, weight = 1, up = new THREE.Vector3(0, 1, 0)): void {
  const m = new THREE.Matrix4().lookAt(obj.position, target, up);
  // Object3D looks down -Z for cameras but +Z for meshes; lookAt matrix points -Z at the target.
  const q = new THREE.Quaternion().setFromRotationMatrix(m);
  obj.quaternion.slerp(q, weight);
}

/** Place `obj` on a motion path at time t, facing along it. */
export function followPath(obj: THREE.Object3D, path: MotionPath, t: number, orient = true): void {
  obj.position.copy(path.position(t));
  if (orient) obj.quaternion.copy(path.quaternion(t));
}

/** Copy another object's world transform with an offset matrix (a parent constraint that can be switched by weight). */
export function parentTo(obj: THREE.Object3D, parent: THREE.Object3D, offset: THREE.Matrix4, weight = 1): void {
  parent.updateMatrixWorld(true);
  const world = new THREE.Matrix4().multiplyMatrices(parent.matrixWorld, offset);
  const p = new THREE.Vector3();
  const q = new THREE.Quaternion();
  const s = new THREE.Vector3();
  world.decompose(p, q, s);
  obj.position.lerp(p, weight);
  obj.quaternion.slerp(q, weight);
  obj.scale.lerp(s, weight);
}

/** Keep `obj` within `max` of `anchor` (a limit-distance constraint). */
export function limitDistance(obj: THREE.Object3D, anchor: THREE.Vector3, max: number): void {
  const d = obj.position.clone().sub(anchor);
  if (d.length() > max) obj.position.copy(anchor).add(d.setLength(max));
}

/** An inertial bounce after a key: a decaying oscillation that settles (seconds since the key). */
export function inertialBounce(amplitude: number, frequency = 3, decay = 5): Curve {
  return (dt) => (dt <= 0 ? 0 : amplitude * Math.sin(2 * Math.PI * frequency * dt) * Math.exp(-decay * dt));
}
