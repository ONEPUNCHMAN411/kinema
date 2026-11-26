/**
 * O11: motion trails and ghosting, the animator's views of a 3D move.
 *
 * - `motionTrail(position, { from, to, fps })`: the path an object takes, drawn as a line with a
 *   tick at every frame. Even tick spacing is constant speed; ticks bunching up show an ease in or
 *   out; a sudden gap is a speed jump (KEY-POP). Key frames get bigger ticks.
 * - `ghosts(source, pose, { at, offsets })`: faded copies of an object at nearby frames (onion
 *   skin), so spacing and arcs read in one still.
 *
 * Both return plain three.js objects tagged `kinemaGuide`, which the review overlays use; keep them
 * out of final renders by adding them only when `store.preview` is set, or with `guidesOnly`.
 */

import * as THREE from 'three';

export type Vec3Fn = (t: number) => THREE.Vector3 | [number, number, number];

export interface TrailOptions {
  from: number;
  to: number;
  fps: number;
  /** Key times (seconds) to mark with larger ticks. */
  keys?: number[];
  /** Tick size in world units. Default: 0.6% of the path's extent. */
  tick?: number;
  color?: THREE.ColorRepresentation;
}

const v3 = (p: THREE.Vector3 | [number, number, number]) => (p instanceof THREE.Vector3 ? p.clone() : new THREE.Vector3(p[0], p[1], p[2]));

/** Frame positions of a path, and the distance between consecutive frames (speed per frame). */
export function trailPoints(position: Vec3Fn, o: { from: number; to: number; fps: number }): { points: THREE.Vector3[]; spacing: number[] } {
  const n = Math.max(2, Math.round((o.to - o.from) * o.fps) + 1);
  const points: THREE.Vector3[] = [];
  for (let i = 0; i < n; i++) points.push(v3(position(o.from + i / o.fps)));
  const spacing = points.slice(1).map((p, i) => p.distanceTo(points[i]!));
  return { points, spacing };
}

export function motionTrail(position: Vec3Fn, o: TrailOptions): THREE.Group {
  const { points } = trailPoints(position, o);
  const group = new THREE.Group();
  group.name = 'kinema-trail';
  group.userData.kinemaGuide = 'trail';
  const color = new THREE.Color(o.color ?? 0xffb347);
  const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints(points), new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.85, depthTest: false }));
  line.renderOrder = 999;
  group.add(line);
  const box = new THREE.Box3().setFromPoints(points);
  const extent = Math.max(1e-6, box.getSize(new THREE.Vector3()).length());
  const tick = o.tick ?? extent * 0.006;
  const keyFrames = new Set((o.keys ?? []).map((k) => Math.round((k - o.from) * o.fps)));
  const geo = new THREE.OctahedronGeometry(1, 0);
  const mat = new THREE.MeshBasicMaterial({ color, depthTest: false });
  const ticks = new THREE.InstancedMesh(geo, mat, points.length);
  const m = new THREE.Matrix4();
  points.forEach((p, i) => {
    const s = keyFrames.has(i) ? tick * 2.5 : tick;
    m.compose(p, new THREE.Quaternion(), new THREE.Vector3(s, s, s));
    ticks.setMatrixAt(i, m);
  });
  ticks.instanceMatrix.needsUpdate = true;
  ticks.renderOrder = 1000;
  group.add(ticks);
  return group;
}

export interface GhostOptions {
  /** The current time, seconds. */
  at: number;
  /** Frame offsets to show. Default [-6, -4, -2, 2, 4, 6]. */
  offsets?: number[];
  fps: number;
  /** Opacity of the nearest ghost; farther ones fade. Default 0.35. */
  opacity?: number;
}

/**
 * Faded copies of `source`, each posed by `pose(copy, t)` at a nearby frame. Earlier frames are
 * tinted cool, later ones warm, as in an animation package's onion skin.
 */
export function ghosts(source: THREE.Object3D, pose: (copy: THREE.Object3D, t: number) => void, o: GhostOptions): THREE.Group {
  const group = new THREE.Group();
  group.name = 'kinema-ghosts';
  group.userData.kinemaGuide = 'ghosts';
  const offsets = o.offsets ?? [-6, -4, -2, 2, 4, 6];
  const maxOff = Math.max(...offsets.map(Math.abs), 1);
  for (const off of offsets) {
    const copy = source.clone(true);
    const fade = (o.opacity ?? 0.35) * (1 - (Math.abs(off) - 1) / (maxOff + 1));
    const tint = new THREE.Color(off < 0 ? 0x6ea8ff : 0xff9a5c);
    copy.traverse((c) => {
      const mesh = c as THREE.Mesh;
      if (!mesh.isMesh) return;
      mesh.material = new THREE.MeshBasicMaterial({ color: tint, transparent: true, opacity: fade, depthWrite: false });
      mesh.castShadow = false;
      mesh.receiveShadow = false;
    });
    pose(copy, o.at + off / o.fps);
    copy.userData.ghostOffset = off;
    group.add(copy);
  }
  return group;
}

/** Remove every guide (trails, ghosts) from a scene, e.g. before a final render. */
export function removeGuides(scene: THREE.Object3D): number {
  const found: THREE.Object3D[] = [];
  scene.traverse((o) => {
    if (o.userData.kinemaGuide) found.push(o);
  });
  for (const o of found) o.parent?.remove(o);
  return found.length;
}
