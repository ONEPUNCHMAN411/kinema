/**
 * Damage states (S18): intact, damaged and destroyed variants of any asset, plus a damage ledger so
 * damage carries from one shot to the next.
 *
 * - `applyDamage(object, state, { impacts })` changes the object in place:
 *   - damaged: dents pushed in along the surface normal around each impact, and scorch (charred
 *     colour, a burnt-orange rim and rough soot) in a noisy falloff around it;
 *   - destroyed: the same, stronger, plus holes cut through the mesh at the impacts (booleans,
 *     three-bvh-csg) and a ring of instanced debris on the ground below.
 *   The object is tagged (`userData.kinemaDamage`) so the bake records its state per frame and
 *   `kin check` can see DAMAGE-CONTINUITY: an asset must not look less damaged in a later shot
 *   unless the ledger records a repair.
 * - The ledger is `damage.json` in the project, written by `kin asset damage <id> <state> --at <s>
 *   --impact x,y,z,r`. `damageAt(ledger, id, t)` gives the state and the impacts so far, so every
 *   shot of a film builds the same wreck from the same data.
 */

import * as THREE from 'three';
import { createRandom } from '../math/random.ts';
import { csg } from './booleans.ts';

export type DamageState = 'intact' | 'damaged' | 'destroyed';

export const DAMAGE_RANK: Record<DamageState, number> = { intact: 0, damaged: 1, destroyed: 2 };

export interface Impact {
  /** World position of the hit. */
  at: [number, number, number];
  /** Radius of the affected area, world units. */
  radius: number;
}

export interface DamageOptions {
  impacts: Impact[];
  seed?: number | string;
  /** Dent depth as a fraction of the impact radius. Default 0.12 (damaged), 0.25 (destroyed). */
  dent?: number;
  /** Cut holes through the mesh when destroyed. Default true. */
  holes?: boolean;
  /** Debris pieces per impact when destroyed. Default 40. 0 for none. */
  debris?: number;
  /** World height of the ground the debris rests on. Default: the bottom of the object's box. */
  groundY?: number;
}

/** A ledger entry: from `at` seconds on, the asset is in `state` (a repair returns it to intact). */
export interface LedgerEntry {
  asset: string;
  state: DamageState;
  at: number;
  impacts?: Impact[];
  repair?: boolean;
  note?: string;
}

export interface DamageLedger {
  schema: 'kinema.damage/1';
  entries: LedgerEntry[];
}

/**
 * The asset's state at time `t` and every impact it has taken so far (impacts accumulate; a repair
 * clears them).
 */
export function damageAt(ledger: DamageLedger | null | undefined, asset: string, t: number): { state: DamageState; impacts: Impact[] } {
  let state: DamageState = 'intact';
  let impacts: Impact[] = [];
  const entries = (ledger?.entries ?? []).filter((e) => e.asset === asset && e.at <= t).sort((a, b) => a.at - b.at);
  for (const e of entries) {
    if (e.repair === true) {
      state = e.state;
      impacts = [...(e.impacts ?? [])];
      continue;
    }
    if (DAMAGE_RANK[e.state] >= DAMAGE_RANK[state]) state = e.state;
    impacts = impacts.concat(e.impacts ?? []);
  }
  return { state, impacts };
}

const CHAR = new THREE.Color(0.035, 0.03, 0.028);
const EMBER = new THREE.Color(0.55, 0.22, 0.06);

/** Small seeded 3D value noise in 0-1, enough to break up a scorch edge. */
function noise3(x: number, y: number, z: number, seed: number): number {
  const h = (ix: number, iy: number, iz: number): number => {
    let n = (ix * 374761393 + iy * 668265263 + iz * 2147483647 + seed * 1442695041) | 0;
    n = (n ^ (n >>> 13)) * 1274126177;
    return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
  };
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z);
  const xf = x - xi, yf = y - yi, zf = z - zi;
  const s = (t: number): number => t * t * (3 - 2 * t);
  const u = s(xf), v = s(yf), w = s(zf);
  const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
  const x00 = lerp(h(xi, yi, zi), h(xi + 1, yi, zi), u);
  const x10 = lerp(h(xi, yi + 1, zi), h(xi + 1, yi + 1, zi), u);
  const x01 = lerp(h(xi, yi, zi + 1), h(xi + 1, yi, zi + 1), u);
  const x11 = lerp(h(xi, yi + 1, zi + 1), h(xi + 1, yi + 1, zi + 1), u);
  return lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
}

function seedNumber(seed: number | string | undefined): number {
  const r = createRandom(seed ?? 'damage');
  return Math.floor(r() * 2 ** 31);
}

/**
 * Dent and scorch one mesh's geometry in place (it is cloned first, so shared geometry is safe).
 * Returns the largest dent applied, world units.
 */
function dentAndScorch(mesh: THREE.Mesh, impacts: Impact[], dentFrac: number, strength: number, seed: number): number {
  const geom = mesh.geometry.clone();
  mesh.geometry = geom;
  const pos = geom.getAttribute('position') as THREE.BufferAttribute;
  if (geom.getAttribute('normal') === undefined) geom.computeVertexNormals();
  const nrm = geom.getAttribute('normal') as THREE.BufferAttribute;
  const n = pos.count;
  const colors = new Float32Array(n * 3).fill(1);
  const existing = geom.getAttribute('color') as THREE.BufferAttribute | undefined;
  if (existing !== undefined) for (let i = 0; i < n; i++) colors.set([existing.getX(i), existing.getY(i), existing.getZ(i)], i * 3);
  mesh.updateMatrixWorld();
  const toWorld = mesh.matrixWorld;
  const toLocal = toWorld.clone().invert();
  const normalMatrix = new THREE.Matrix3().getNormalMatrix(toWorld);
  const p = new THREE.Vector3();
  const nw = new THREE.Vector3();
  const c = new THREE.Color();
  let deepest = 0;
  for (let i = 0; i < n; i++) {
    p.fromBufferAttribute(pos, i).applyMatrix4(toWorld);
    nw.fromBufferAttribute(nrm, i).applyMatrix3(normalMatrix).normalize();
    let dent = 0;
    let burn = 0;
    let rim = 0;
    for (const hit of impacts) {
      const d = p.distanceTo(new THREE.Vector3(...hit.at));
      const r = Math.max(1e-6, hit.radius);
      const wobble = 0.65 + 0.7 * noise3(p.x / (r * 0.35), p.y / (r * 0.35), p.z / (r * 0.35), seed);
      const x = d / (r * wobble);
      if (x < 1) {
        // Dent: a smooth bowl, deepest at the hit.
        const bowl = (1 - x * x) ** 2;
        dent = Math.max(dent, bowl * dentFrac * r);
      }
      // Scorch reaches past the dent, with a ragged edge; a thin hot rim sits at its boundary.
      const sx = d / (r * 1.6 * wobble);
      burn = Math.max(burn, Math.max(0, 1 - sx) ** 0.7);
      rim = Math.max(rim, Math.exp(-(((sx - 1) / 0.12) ** 2)));
    }
    if (dent > 0) {
      p.addScaledVector(nw, -dent);
      deepest = Math.max(deepest, dent);
      p.applyMatrix4(toLocal);
      pos.setXYZ(i, p.x, p.y, p.z);
    }
    c.setRGB(colors[i * 3]!, colors[i * 3 + 1]!, colors[i * 3 + 2]!);
    c.lerp(EMBER, Math.min(1, rim * 0.35 * strength));
    c.lerp(CHAR, Math.min(1, burn * strength));
    colors.set([c.r, c.g, c.b], i * 3);
  }
  pos.needsUpdate = true;
  geom.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  geom.computeVertexNormals();
  const sooty = (m: THREE.Material): THREE.Material => {
    const copy = m.clone() as THREE.MeshStandardMaterial;
    copy.vertexColors = true;
    // Soot is rough: lift roughness a little on a damaged asset (the charred areas carry the look).
    if (typeof copy.roughness === 'number') copy.roughness = Math.min(1, copy.roughness + 0.15 * strength);
    copy.needsUpdate = true;
    return copy;
  };
  mesh.material = Array.isArray(mesh.material) ? mesh.material.map(sooty) : sooty(mesh.material);
  return deepest;
}

/** Debris: small rough chunks scattered around each impact on the ground, as one instanced mesh. */
export function makeDebris(impacts: Impact[], count: number, groundY: number, seed: number | string = 'debris'): THREE.InstancedMesh {
  const r = createRandom(seed);
  const geom = new THREE.IcosahedronGeometry(1, 0);
  const mat = new THREE.MeshStandardMaterial({ color: 0x2a2724, roughness: 0.95, metalness: 0.1 });
  const total = Math.max(0, count * impacts.length);
  const mesh = new THREE.InstancedMesh(geom, mat, Math.max(1, total));
  mesh.count = total;
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const e = new THREE.Euler();
  let k = 0;
  for (const hit of impacts) {
    for (let i = 0; i < count; i++) {
      // Most pieces land near the hit, a few far out (a heavy tail).
      const dist = hit.radius * (0.4 + 2.6 * r() ** 2);
      const ang = r() * Math.PI * 2;
      const size = hit.radius * (0.015 + 0.06 * r() ** 3);
      e.set(r() * 6.3, r() * 6.3, r() * 6.3);
      q.setFromEuler(e);
      m.compose(
        new THREE.Vector3(hit.at[0] + Math.cos(ang) * dist, groundY + size * 0.5, hit.at[2] + Math.sin(ang) * dist),
        q,
        new THREE.Vector3(size * (0.7 + 0.6 * r()), size * (0.4 + 0.5 * r()), size * (0.7 + 0.6 * r())),
      );
      mesh.setMatrixAt(k++, m);
    }
  }
  mesh.instanceMatrix.needsUpdate = true;
  mesh.name = 'kinema-debris';
  mesh.userData.kinemaDebris = true;
  return mesh;
}

/**
 * Put `object` into `state`. Returns the object (meshes may be replaced by cut copies when
 * destroyed) and, when destroyed with debris, the debris mesh to add to the scene.
 */
export function applyDamage(object: THREE.Object3D, state: DamageState, options: DamageOptions): { object: THREE.Object3D; debris: THREE.InstancedMesh | null; deepest: number } {
  object.userData.kinemaDamage = state;
  if (state === 'intact' || options.impacts.length === 0) return { object, debris: null, deepest: 0 };
  const seed = seedNumber(options.seed);
  const destroyed = state === 'destroyed';
  const dentFrac = options.dent ?? (destroyed ? 0.25 : 0.12);
  const strength = destroyed ? 1 : 0.8;
  object.updateMatrixWorld(true);
  const meshes: THREE.Mesh[] = [];
  object.traverse((o) => {
    if ((o as THREE.Mesh).isMesh && !(o as THREE.InstancedMesh).isInstancedMesh) meshes.push(o as THREE.Mesh);
  });
  let deepest = 0;
  for (const mesh of meshes) deepest = Math.max(deepest, dentAndScorch(mesh, options.impacts, dentFrac, strength, seed));
  if (destroyed && options.holes !== false) {
    for (const mesh of meshes) {
      let cut = mesh;
      for (const hit of options.impacts) {
        const local = new THREE.Box3().setFromObject(cut);
        if (local.distanceToPoint(new THREE.Vector3(...hit.at)) > hit.radius * 0.45) continue;
        const ball = new THREE.Mesh(new THREE.IcosahedronGeometry(hit.radius * 0.45, 2));
        ball.position.set(...hit.at);
        ball.updateMatrixWorld();
        cut.updateMatrixWorld();
        const result = csg(cut, ball, 'subtract');
        // csg returns world-space geometry: bring it back under the original parent.
        const inv = cut.parent !== null ? cut.parent.matrixWorld.clone().invert() : new THREE.Matrix4();
        result.geometry.applyMatrix4(inv);
        result.name = cut.name;
        result.userData = { ...cut.userData };
        result.castShadow = cut.castShadow;
        result.receiveShadow = cut.receiveShadow;
        if (cut.parent !== null) {
          cut.parent.add(result);
          cut.parent.remove(cut);
        }
        cut = result;
      }
    }
  }
  let debris: THREE.InstancedMesh | null = null;
  if (destroyed && (options.debris ?? 40) > 0) {
    const ground = options.groundY ?? new THREE.Box3().setFromObject(object).min.y;
    debris = makeDebris(options.impacts, options.debris ?? 40, ground, `${String(options.seed ?? 'damage')}-debris`);
  }
  return { object, debris, deepest };
}

/**
 * Procedural radial scorch decal texture for blast marks on large faces (T2 A10).
 * Dark charred core fading smoothly through soot-brown to transparent edges.
 */
export function scorchDecalTexture(size = 128, seed = 1): THREE.DataTexture {
  const r = createRandom(seed);
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const dx = (x / (size - 1)) * 2 - 1;
      const dy = (y / (size - 1)) * 2 - 1;
      const rad = Math.hypot(dx, dy);
      const jitter = (r() - 0.5) * 0.14;
      const d0 = Math.max(0, 1 - (rad + jitter));
      const alpha = Math.pow(d0, 1.8);
      const i = (y * size + x) * 4;
      data[i] = Math.round(18 + 26 * (1 - d0));
      data[i + 1] = Math.round(14 + 18 * (1 - d0));
      data[i + 2] = Math.round(12 + 14 * (1 - d0));
      data[i + 3] = Math.round(Math.max(0, Math.min(1, alpha)) * 235);
    }
  }
  const tex = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  tex.needsUpdate = true;
  return tex;
}

/**
 * Multi-shape debris group (T2 A10): scatters three distinct geometries (angular chunks, thin
 * armour plates, sharp shards) around each impact so wreckage never reads as one repeated rock.
 */
export function makeDebrisGroup(
  impacts: Impact[],
  count: number,
  groundY: number,
  seed: number | string = 'debris-group',
): THREE.Group {
  const group = new THREE.Group();
  group.name = 'kinema-debris-group';
  const r = createRandom(seed);
  const geoms: [string, THREE.BufferGeometry, [number, number, number]][] = [
    ['rock', new THREE.IcosahedronGeometry(1, 0), [1.0, 0.7, 1.0]],
    ['plate', new THREE.BoxGeometry(1.6, 0.14, 1.1), [1.2, 0.8, 1.2]],
    ['shard', new THREE.ConeGeometry(0.55, 1.8, 4), [0.9, 1.1, 0.9]],
  ];
  const mat = new THREE.MeshStandardMaterial({ color: 0x2a2724, roughness: 0.9, metalness: 0.25 });
  const perKind = Math.max(1, Math.ceil((count * Math.max(1, impacts.length)) / geoms.length));
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const e = new THREE.Euler();
  for (const [label, geom, scaleBias] of geoms) {
    const mesh = new THREE.InstancedMesh(geom, mat, perKind);
    mesh.name = `kinema-debris-${label}`;
    for (let k = 0; k < perKind; k++) {
      const hit = impacts[k % Math.max(1, impacts.length)] ?? { at: [0, 0, 0] as [number, number, number], radius: 1 };
      const ang = r() * Math.PI * 2;
      const dist = hit.radius * (0.4 + r() * 2.2);
      const sz = hit.radius * (0.04 + r() * 0.14);
      e.set(r() * 6.3, r() * 6.3, r() * 6.3);
      q.setFromEuler(e);
      m.compose(
        new THREE.Vector3(hit.at[0] + Math.cos(ang) * dist, groundY + sz * 0.4, hit.at[2] + Math.sin(ang) * dist),
        q,
        new THREE.Vector3(sz * scaleBias[0], sz * scaleBias[1], sz * scaleBias[2]),
      );
      mesh.setMatrixAt(k, m);
    }
    mesh.instanceMatrix.needsUpdate = true;
    group.add(mesh);
  }
  return group;
}
