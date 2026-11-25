/**
 * Greebles (Workstream C4, L1.2): small surface detail at decreasing scales, the way model makers
 * covered Star Wars ships in kit parts, then smaller parts on those. Scale is read from detail, so
 * a hull with three graded levels of parts and a sprinkle of tiny lights reads as huge.
 *
 * Parts are placed on the model's own surface (area-weighted, seeded), aligned to the surface
 * normal, snapped to quarter turns, in mirrored pairs across the model's X = 0 plane (ships are
 * symmetric). Each level is about a quarter the size of the one above. Everything is instanced:
 * thousands of parts cost a few draw calls. Clean-room: the technique is decades old and public.
 */
import * as THREE from 'three';
import { MeshBVH } from 'three-mesh-bvh';
import { createRandom } from '../math/random.ts';

export interface GreebleOptions {
  seed?: number;
  /** Parts at the largest level; each smaller level has 4x as many. Default 30. */
  count?: number;
  /** Levels of detail. Default 3. */
  levels?: number;
  /** Largest part size as a fraction of the model's size. Default 0.022. */
  size?: number;
  /** Size ratio between levels. Default 0.3. */
  ratio?: number;
  /** Mirror every part across X = 0. Default true. */
  mirror?: boolean;
  /** Fraction of the smallest parts that are tiny lights (scale cues). Default 0.05. */
  lights?: number;
  /** Ignore surfaces facing down more than this (no parts on undersides). Default -0.6. */
  minUp?: number;
  /** Part colour; default: a darkened version of the most common material colour. */
  color?: THREE.ColorRepresentation;
  lightColors?: THREE.ColorRepresentation[];
}

interface Tri {
  a: THREE.Vector3;
  b: THREE.Vector3;
  c: THREE.Vector3;
  n: THREE.Vector3;
  area: number;
}

function surfaceTriangles(root: THREE.Object3D): { tris: Tri[]; total: number; size: number; color: THREE.Color } {
  root.updateMatrixWorld(true);
  const inv = new THREE.Matrix4().copy(root.matrixWorld).invert();
  const tris: Tri[] = [];
  let total = 0;
  const colours = new Map<number, number>();
  const box = new THREE.Box3();
  root.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || (m as THREE.InstancedMesh).isInstancedMesh || m.userData.kinemaGreeble) return;
    const mat = (Array.isArray(m.material) ? m.material[0] : m.material) as THREE.MeshStandardMaterial;
    const toRoot = new THREE.Matrix4().multiplyMatrices(inv, m.matrixWorld);
    const pos = m.geometry.attributes.position as THREE.BufferAttribute;
    const idx = m.geometry.index;
    const count = idx ? idx.count : pos.count;
    const P = (i: number) => new THREE.Vector3(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(toRoot);
    for (let k = 0; k + 2 < count; k += 3) {
      const a = P(idx ? idx.getX(k) : k);
      const b = P(idx ? idx.getX(k + 1) : k + 1);
      const c = P(idx ? idx.getX(k + 2) : k + 2);
      const cr = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
      const area = cr.length() / 2;
      if (!(area > 0)) continue;
      tris.push({ a, b, c, n: cr.normalize(), area });
      total += area;
      box.expandByPoint(a).expandByPoint(b).expandByPoint(c);
      if (mat?.color) {
        const hex = mat.color.getHex();
        colours.set(hex, (colours.get(hex) ?? 0) + area);
      }
    }
  });
  let best = 0x808080;
  let bestA = -1;
  for (const [hex, a] of colours) if (a > bestA) [best, bestA] = [hex, a];
  return { tris, total, size: box.getSize(new THREE.Vector3()).length(), color: new THREE.Color(best) };
}

/** Add graded greebles to `root` (in its local space). Returns the group of parts it added. */
export function greeble(root: THREE.Object3D, opts: GreebleOptions = {}): THREE.Group {
  const o = { seed: 1, count: 30, levels: 3, size: 0.022, ratio: 0.3, mirror: true, lights: 0.05, minUp: -0.6, ...opts };
  const rnd = createRandom(`greeble-${o.seed}`);
  const { tris, total, size, color } = surfaceTriangles(root);
  const group = new THREE.Group();
  group.name = 'greebles';
  group.userData.kinemaGreeble = true;
  if (tris.length === 0 || total <= 0) return group;
  // Area-weighted triangle picking.
  const usable = tris.filter((t) => t.n.y >= o.minUp);
  const cum: number[] = [];
  let acc = 0;
  for (const t of usable) cum.push((acc += t.area));
  const pick = (minArea = 0): Tri => {
    // Large parts need large panels: re-draw (a bounded number of times) until the panel fits.
    for (let tries = 0; tries < 12; tries++) {
      const t = pickAny();
      if (t.area >= minArea) return t;
    }
    return pickAny();
  };
  const pickAny = (): Tri => {
    const x = rnd() * acc;
    let lo = 0;
    let hi = cum.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (cum[mid]! < x) lo = mid + 1;
      else hi = mid;
    }
    return usable[lo]!;
  };
  // Parts read as machinery: the hull colour pulled toward a mid-dark neutral grey.
  // Mirrored parts are kept only where the mirror point really lies on the hull (within 1% of the
  // model's size): asymmetric models then get parts on one side instead of parts floating in space.
  const flat = new Float32Array(tris.length * 9);
  tris.forEach((t, i) => flat.set([t.a.x, t.a.y, t.a.z, t.b.x, t.b.y, t.b.z, t.c.x, t.c.y, t.c.z], i * 9));
  const surfGeo = new THREE.BufferGeometry();
  surfGeo.setAttribute('position', new THREE.BufferAttribute(flat, 3));
  const surface = new MeshBVH(surfGeo);
  const near = { point: new THREE.Vector3(), distance: 0, faceIndex: 0 };
  const onHull = (q: THREE.Vector3) => {
    const hit = surface.closestPointToPoint(q, near as never) as unknown as { distance: number } | null;
    return hit !== null && hit.distance < size * 0.01;
  };
  const partColor = new THREE.Color(o.color ?? color.clone().lerp(new THREE.Color(0x4a4e56), 0.65).multiplyScalar(0.85));
  const mat = new THREE.MeshStandardMaterial({ color: partColor, roughness: 0.6, metalness: 0.45 });
  const boxes: THREE.Matrix4[] = [];
  const pipes: THREE.Matrix4[] = [];
  const antennas: THREE.Matrix4[] = [];
  const lights: Array<{ m: THREE.Matrix4; c: THREE.Color }> = [];
  const lightColors = (o.lightColors ?? [0xfff2d8, 0xffc070, 0xff3020, 0x40ff80]).map((c) => new THREE.Color(c));
  const up = new THREE.Vector3(0, 1, 0);
  const add = (list: THREE.Matrix4[], p: THREE.Vector3, n: THREE.Vector3, s: THREE.Vector3, spin: number) => {
    const q = new THREE.Quaternion().setFromUnitVectors(up, n).multiply(new THREE.Quaternion().setFromAxisAngle(up, spin));
    // Sit on the surface: half the height out along the normal.
    const at = p.clone().addScaledVector(n, s.y * 0.5);
    list.push(new THREE.Matrix4().compose(at, q, s));
    if (o.mirror && Math.abs(p.x) > size * 0.01 && onHull(new THREE.Vector3(-p.x, p.y, p.z))) {
      const pm = new THREE.Vector3(-p.x, p.y, p.z);
      const nm = new THREE.Vector3(-n.x, n.y, n.z);
      const qm = new THREE.Quaternion().setFromUnitVectors(up, nm).multiply(new THREE.Quaternion().setFromAxisAngle(up, -spin));
      list.push(new THREE.Matrix4().compose(pm.addScaledVector(nm, s.y * 0.5), qm, s));
    }
  };
  for (let level = 0; level < o.levels; level++) {
    const n = Math.round(o.count * Math.pow(4, level));
    const base = size * o.size * Math.pow(o.ratio, level);
    for (let k = 0; k < n; k++) {
      const t = pick(level === 0 ? base * base * 4 : 0);
      // A part never overhangs its panel by much: its footprint is limited by the panel's size.
      const fit = Math.min(1, (0.8 * Math.sqrt(t.area * 2)) / Math.max(base, 1e-9));
      // A uniform point in the triangle.
      let u = rnd();
      let v = rnd();
      if (u + v > 1) {
        u = 1 - u;
        v = 1 - v;
      }
      const p = t.a.clone().addScaledVector(new THREE.Vector3().subVectors(t.b, t.a), u).addScaledVector(new THREE.Vector3().subVectors(t.c, t.a), v);
      const spin = Math.floor(rnd() * 4) * (Math.PI / 2);
      const roll = rnd();
      if (level === o.levels - 1 && roll < o.lights) {
        const s = base * 0.45;
        const q = new THREE.Quaternion().setFromUnitVectors(up, t.n);
        lights.push({ m: new THREE.Matrix4().compose(p.clone().addScaledVector(t.n, s * 0.5), q, new THREE.Vector3(s, s, s)), c: lightColors[Math.floor(rnd() * lightColors.length)]! });
        continue;
      }
      if (level === 1 && roll < 0.06) {
        add(antennas, p, t.n, new THREE.Vector3(base * 0.08, base * (2 + 3 * rnd()), base * 0.08), spin);
      } else if (roll < 0.62) {
        add(boxes, p, t.n, new THREE.Vector3(fit * base * (0.6 + 0.8 * rnd()), base * (0.15 + 0.45 * rnd()), fit * base * (0.4 + 0.9 * rnd())), spin);
      } else {
        const r = fit * base * (0.15 + 0.25 * rnd());
        add(pipes, p, t.n, new THREE.Vector3(r * 2, base * (0.2 + 0.6 * rnd()), r * 2), spin);
      }
    }
  }
  const inst = (geo: THREE.BufferGeometry, m: THREE.Material, list: THREE.Matrix4[]) => {
    if (list.length === 0) return;
    const mesh = new THREE.InstancedMesh(geo, m, list.length);
    list.forEach((mm, i) => mesh.setMatrixAt(i, mm));
    mesh.instanceMatrix.needsUpdate = true;
    mesh.userData.kinemaGreeble = true;
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    group.add(mesh);
  };
  inst(new THREE.BoxGeometry(1, 1, 1), mat, boxes);
  inst(new THREE.CylinderGeometry(0.5, 0.5, 1, 10), mat, pipes);
  inst(new THREE.CylinderGeometry(0.5, 0.5, 1, 5), mat, antennas);
  if (lights.length > 0) {
    const mesh = new THREE.InstancedMesh(new THREE.SphereGeometry(0.5, 8, 6), new THREE.MeshBasicMaterial({ color: 0xffffff }), lights.length);
    lights.forEach((l, i) => {
      mesh.setMatrixAt(i, l.m);
      mesh.setColorAt(i, l.c.clone().multiplyScalar(8));
    });
    mesh.instanceMatrix.needsUpdate = true;
    if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    mesh.userData.kinemaGreeble = true;
    group.add(mesh);
  }
  root.add(group);
  return group;
}
