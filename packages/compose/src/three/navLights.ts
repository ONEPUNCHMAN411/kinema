/**
 * Running lights for craft (L1.5): the small lights that make a model read as a real vehicle and
 * give it scale. Placement follows aviation practice (14 CFR 25.1385 and 25.1401):
 *   - red position light at the left (port) extreme, green at the right (starboard), white at the tail
 *   - anti-collision strobes (white) at the top and bottom, flashing 40-100 times a minute
 * "Left" and "right" are as seen from the pilot: the model's forward axis is -Z by default.
 * Lights are tiny emissive points (instanced), animated by `update(t)`; their size scales with the
 * model so they stay small next to the hull, which is the point.
 */
import * as THREE from 'three';

export interface NavLightOptions {
  /** The model's forward direction in its own space. Default [0, 0, -1]. */
  forward?: [number, number, number];
  /** Strobe flashes per minute (40-100 per the regulation). Default 60. */
  strobeRate?: number;
  /** Light size as a fraction of the model's size. Default 0.0035. */
  size?: number;
  /** Brightness multiplier (HDR, so they bloom a little). Default 4. */
  intensity?: number;
  /** Phase offset in seconds, so a formation does not flash in unison. Default 0. */
  phase?: number;
}

export interface NavLights {
  group: THREE.Group;
  update(t: number): void;
}

export function navLights(model: THREE.Object3D, opts: NavLightOptions = {}): NavLights {
  model.updateMatrixWorld(true);
  const inv = new THREE.Matrix4().copy(model.matrixWorld).invert();
  const fwd = new THREE.Vector3(...(opts.forward ?? [0, 0, -1])).normalize();
  const up = new THREE.Vector3(0, 1, 0);
  const right = new THREE.Vector3().crossVectors(fwd, up).normalize();
  // The lights sit on the hull's real extreme points (wingtips, tail, top, bottom), found from the
  // vertices in the model's own space, not on a bounding box that may float off the hull.
  const best = { port: [Infinity, new THREE.Vector3()], star: [-Infinity, new THREE.Vector3()], tail: [-Infinity, new THREE.Vector3()], top: [-Infinity, new THREE.Vector3()], bottom: [Infinity, new THREE.Vector3()] } as Record<string, [number, THREE.Vector3]>;
  const box = new THREE.Box3();
  const v = new THREE.Vector3();
  model.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || (m as THREE.InstancedMesh).isInstancedMesh || m.userData.kinemaGreeble || m.userData.kinemaDecal) return;
    const toLocal = new THREE.Matrix4().multiplyMatrices(inv, m.matrixWorld);
    const pos = m.geometry.attributes.position as THREE.BufferAttribute;
    for (let i = 0; i < pos.count; i++) {
      v.set(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(toLocal);
      box.expandByPoint(v);
      const r = v.dot(right);
      const back = -v.dot(fwd);
      if (r < best.port![0]) best.port = [r, v.clone()];
      if (r > best.star![0]) best.star = [r, v.clone()];
      if (back > best.tail![0]) best.tail = [back, v.clone()];
      if (v.y > best.top![0]) best.top = [v.y, v.clone()];
      if (v.y < best.bottom![0]) best.bottom = [v.y, v.clone()];
    }
  });
  const size = box.getSize(new THREE.Vector3());
  const s = size.length() * (opts.size ?? 0.0035);
  const k = opts.intensity ?? 4;
  const group = new THREE.Group();
  group.name = 'nav-lights';
  group.userData.kinemaGreeble = true;
  const dot = (pos: THREE.Vector3, c: THREE.Color, scale = 1) => {
    const m = new THREE.Mesh(new THREE.SphereGeometry(s * scale, 10, 8), new THREE.MeshBasicMaterial({ color: c.clone().multiplyScalar(k) }));
    m.position.copy(pos);
    m.userData.kinemaGreeble = true;
    group.add(m);
    return m;
  };
  dot(best.port![1], new THREE.Color(1, 0.05, 0.03)); // port: red
  dot(best.star![1], new THREE.Color(0.05, 1, 0.25)); // starboard: green
  dot(best.tail![1], new THREE.Color(1, 1, 1)); // tail: white
  const strobes = [dot(best.top![1], new THREE.Color(1, 1, 1), 1.2), dot(best.bottom![1], new THREE.Color(1, 0.1, 0.05), 1.2)];
  const rate = Math.min(100, Math.max(40, opts.strobeRate ?? 60)) / 60;
  const phase = opts.phase ?? 0;
  model.add(group);
  return {
    group,
    update(t: number) {
      // A short flash (60 ms) at the start of each period.
      const f = ((t + phase) * rate) % 1;
      const on = f < 0.06 * rate ? 1 : 0;
      for (const m of strobes) m.visible = on === 1;
    },
  };
}
