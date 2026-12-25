/** The wall of `wall.ts` as something to put into a scene: `set(f)` lays every brick where the bake has it at frame f, and lets it fly on after the last. */
import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { dice, surface, V, type Skin } from './kit.ts';
import { BRICK, broken, FRAMES, JOINT, RATE, wall, WALL } from './wall.ts';
interface Part { mesh: THREE.InstancedMesh; ids: number[] }
export interface Bricks { group: THREE.Group; set(f: number): void }
/** `wide`: how far it goes on, in plaster, to each side, metres from its middle. */
export function bricks(stone: Skin, P: Float32Array, wide = 0, /** Colours for the light of day; else those for a lamp at night. */ day = false): Bricks {
  const scene = new THREE.Group(); scene.name = 'wall'; const parts: Part[] = [];
    const w = wall(); const centre = w.fracture.pieces.map((p) => p.centre); const home = w.at; const by = new Map<string, number[]>(); w.shapes.forEach((s, i) => { const k = `${s.kind},${s.bit}`; const l = by.get(k); if (l) l.push(i); else by.set(k, [i]); });
    const clay = surface(stone, { color: 0xffffff, roughness: 1, specularIntensity: day ? 0.3 : 1 }); const ways = broken(); const col = new THREE.Color(); 
    for (const [k, ids] of by) { const [kind, bit] = k.split(',').map(Number) as [number, number]; let g: THREE.BufferGeometry; if (kind < 0) { g = new RoundedBoxGeometry(BRICK.w - JOINT, BRICK.h - JOINT, BRICK.d - JOINT, 3, 0.0045); } else { g = ways[kind]!.pieces[bit]!.geometry.clone(); } const p = g.getAttribute('position'); const n = g.getAttribute('normal'); const uv = new Float32Array(p.count * 2); for (let i = 0; i < p.count; i++) { const [a, b, c] = [Math.abs(n.getX(i)), Math.abs(n.getY(i)), Math.abs(n.getZ(i))]; const [x, y, z] = [p.getX(i), p.getY(i), p.getZ(i)]; const q = c >= a && c >= b ? [x, y] : a >= b ? [z, y] : [x, z]; uv[i * 2] = q[0]! * 1.6; uv[i * 2 + 1] = q[1]! * 1.6; } g.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
      const mesh = new THREE.InstancedMesh(g, clay, ids.length); ids.forEach((id, j) => { const q = Math.round(home[id]!.x * 1000) + Math.round(home[id]!.y * 1000) * 31; mesh.setColorAt(j, day ? col.setHSL(0.03 + 0.03 * dice(q, 1), 0.42 + 0.16 * dice(q, 2), 0.44 + 0.18 * dice(q, 3) - (dice(q, 4) > 0.88 ? 0.2 : 0)) : col.setHSL(0.028 + 0.022 * dice(q, 1), 0.5 + 0.2 * dice(q, 2), 0.24 + 0.2 * dice(q, 3) - (dice(q, 4) > 0.9 ? 0.12 : 0))); }); mesh.frustumCulled = false; scene.add(mesh); parts.push({ mesh, ids }); }
    const first = home.map((_, i) => i).filter((i) => w.shapes[i]!.bit === 0); const lime = new THREE.InstancedMesh(new THREE.BoxGeometry(BRICK.w + 0.0004, BRICK.h + 0.0004, BRICK.d - 0.024), surface(stone, { color: 0x8f877c }), first.length); lime.frustumCulled = false; scene.add(lime); const mortar: Part = { mesh: lime, ids: first };

  for (const s of [-1, 1]) { const long = wide - WALL.w / 2 + 0.2; if (long <= 0) break; const m = new THREE.Mesh(new THREE.BoxGeometry(long, WALL.h + 0.25, 0.38), surface(stone, { color: 0x7d7166 })); m.position.set(s * (WALL.w / 2 - 0.2 + long / 2), (WALL.h + 0.25) / 2, 0); scene.add(m); }
  const own = home.length; const [a, b, c] = [V(), V(), V()]; const [q, r] = [new THREE.Quaternion(), new THREE.Quaternion()]; const m = new THREE.Matrix4(); const one = V(1, 1, 1); const none = V(1e-4, 1e-4, 1e-4);
  return { group: scene, set(f) {
    const i0 = Math.max(0, Math.min(FRAMES - 2, Math.floor(f))); const k = Math.min(1, Math.max(0, f - i0)); const more = Math.max(0, f - (FRAMES - 1)); const dt = RATE / 24;
    const at = (id: number) => { const x = (i0 * own + id) * 7; const y = x + own * 7; const mid = centre[id]!; q.fromArray(P, x + 3); r.fromArray(P, y + 3); a.fromArray(P, x).add(c.copy(mid).applyQuaternion(q)); b.fromArray(P, y).add(c.copy(mid).applyQuaternion(r));
      if (more > 0) { /* Past the end of the bake: on as it was going, down, and a little way along the ground. */ const [vx, vy, vz] = [(b.x - a.x) / dt, (b.y - a.y) / dt, (b.z - a.z) / dt]; const fast = Math.hypot(vx, vy, vz); q.copy(r); if (fast > 0.3) { const t = more * dt; const y0 = Math.max(0.04, b.y); const land = (vy + Math.sqrt(vy * vy + 19.62 * (y0 - 0.04))) / 9.81; const f = Math.min(t, land); const slid = 0.2 * (1 - Math.exp(-(t - f) * 5)); b.set(b.x + vx * (f + slid), Math.max(0.04, y0 + vy * f - 4.905 * f * f), b.z + vz * (f + slid)); } a.copy(b); } else { a.lerp(b, k); q.slerp(r, k); }
      return a.sub(c.copy(mid).applyQuaternion(q)); };
    for (const p of [...parts, mortar]) { p.ids.forEach((id, j) => { const off = at(id); const gone = p === mortar && off.length() > 0.002 && dice(id, 9) > 0.55; m.compose(off.add(c.copy(home[id]!).applyQuaternion(q)), q, gone ? none : one); p.mesh.setMatrixAt(j, m); }); p.mesh.instanceMatrix.needsUpdate = true; }
  } };
}
