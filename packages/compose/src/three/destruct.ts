/**
 * Destruction: break any solid into pieces, then let physics decide what falls.
 *
 *   const wall = fracture(new THREE.BoxGeometry(6, 3, 0.3), { pieces: 160, focus: [hit], seed: 2 });
 *   const bake = destroy({ frames: 96, solids: [{ fracture: wall, material: 'brick', anchored: (p) => p.y < 0.1 }],
 *                          movers: [ball], blasts: [{ t: 0.5, at: hit, radius: 1.2, speed: 9 }] });
 *   const view = brokenMesh(bake, { color: 0x9a5a44, inside: 0x8a7f74 }); view.update(frame);
 *
 * Pieces are Voronoi cells, held together by bonds with the real strength of the material. Hits, falls
 * and the structure's own weight break bonds; whatever is no longer held falls as one body and may
 * break again when it lands (after the support-graph idea in NVIDIA Blast). Motion is a rigid-body
 * solver with small steps and soft contacts (after Catto, "Solver2D", 2024).
 *
 * The bake is a pure function of its options: every frame can be drawn alone, in any order.
 */
import * as THREE from 'three';
import { ConvexHull } from 'three/examples/jsm/math/ConvexHull.js';
import { csg } from './booleans.ts';

const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z);
function rng(seed: number): () => number {
  let a = (seed * 2654435761) >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
function noise3(x: number, y: number, z: number): number {
  const [i, j, k] = [Math.floor(x), Math.floor(y), Math.floor(z)]; const f = (t: number) => t * t * (3 - 2 * t); const [u, v, w] = [f(x - i), f(y - j), f(z - k)];
  const h = (a: number, b: number, c: number) => { let n = Math.imul(i + a, 374761393) ^ Math.imul(j + b, 668265263) ^ Math.imul(k + c, 1274126177); n = Math.imul(n ^ (n >>> 13), 1103515245); return ((n ^ (n >>> 16)) >>> 0) / 4294967296; };
  const m = (a: number, b: number, t: number) => a + (b - a) * t; return m(m(m(h(0, 0, 0), h(1, 0, 0), u), m(h(0, 1, 0), h(1, 1, 0), u), v), m(m(h(0, 0, 1), h(1, 0, 1), u), m(h(0, 1, 1), h(1, 1, 1), u), v), w);
}

// ------------------------------------------------------------------------------------------ fracture

export type Pattern = 'chunks' | 'glass' | 'splinters';

export interface FractureOptions {
  /** How many pieces to aim for. Default 80. */
  pieces?: number;
  /** Hit points: pieces are small near them and large far away. */
  focus?: THREE.Vector3[];
  /** How strongly pieces gather at the focus, 0 to 1. Default 0.6. */
  gather?: number;
  /** 'glass' breaks in rays and rings around the first focus; 'splinters' are long along `grain`. */
  pattern?: Pattern;
  grain?: THREE.Vector3;
  /** Depth of the bumps on broken faces, metres. Default: a hundredth of the size. */
  rough?: number;
  seed?: number;
}

export interface Piece {
  /** In the solid's own space. Attribute `aInner` is 0 outside; on a broken face, 1 + the neighbour (0.5 when it has none). */
  geometry: THREE.BufferGeometry;
  centre: THREE.Vector3;
  volume: number;
  /** Convex outline for contact: corner points and outward planes (nx, ny, nz, d). */
  points: Float64Array;
  planes: Float64Array;
  radius: number;
}
export interface Bond { a: number; b: number; area: number; at: THREE.Vector3; normal: THREE.Vector3 }
export interface Fracture { pieces: Piece[]; bonds: Bond[]; volume: number }

interface Face { pts: THREE.Vector3[]; n: THREE.Vector3; d: number; mate: number }

/** Cut a convex solid by the half space n.x <= d. */
function clip(faces: Face[], n: THREE.Vector3, d: number, mate: number): Face[] {
  const out: Face[] = []; const rim: THREE.Vector3[] = []; let cut = false; const E = 1e-9;
  for (const f of faces) {
    const pts: THREE.Vector3[] = []; const m = f.pts.length;
    for (let i = 0; i < m; i++) {
      const a = f.pts[i]!; const b = f.pts[(i + 1) % m]!; const da = a.dot(n) - d; const db = b.dot(n) - d;
      if (da <= E) pts.push(a); else cut = true;
      if ((da < -E && db > E) || (da > E && db < -E)) { const p = a.clone().lerp(b, da / (da - db)); pts.push(p); rim.push(p); } else if (Math.abs(da) <= E) rim.push(a);
    }
    if (pts.length > 2) out.push({ ...f, pts });
  }
  if (!cut) return faces;
  const ring: THREE.Vector3[] = []; for (const p of rim) if (!ring.some((q) => q.distanceToSquared(p) < 1e-14)) ring.push(p);
  if (ring.length < 3) return out;
  const c = V(); for (const p of ring) c.add(p); c.divideScalar(ring.length); const u = ring[0]!.clone().sub(c).normalize(); const w = V().crossVectors(n, u); const angle = (p: THREE.Vector3) => { const q = p.clone().sub(c); return Math.atan2(q.dot(w), q.dot(u)); };
  ring.sort((a, b) => angle(a) - angle(b)); out.push({ pts: ring, n: n.clone(), d, mate }); return out;
}

function box(b: THREE.Box3): Face[] {
  const [a, z] = [b.min, b.max]; const p = (i: number) => V(i & 1 ? z.x : a.x, i & 2 ? z.y : a.y, i & 4 ? z.z : a.z);
  const face = (q: number[], n: THREE.Vector3): Face => ({ pts: q.map(p), n, d: p(q[0]!).dot(n), mate: -1 });
  return [face([0, 4, 6, 2], V(-1, 0, 0)), face([1, 3, 7, 5], V(1, 0, 0)), face([0, 1, 5, 4], V(0, -1, 0)), face([2, 6, 7, 3], V(0, 1, 0)), face([0, 2, 3, 1], V(0, 0, -1)), face([4, 5, 7, 6], V(0, 0, 1))];
}

/** Outward planes of a convex mesh, or null when the mesh is not convex. */
function convexPlanes(g: THREE.BufferGeometry): Array<[THREE.Vector3, number]> | null {
  const p = g.getAttribute('position'); const idx = g.index; const at = (i: number) => V().fromBufferAttribute(p, idx ? idx.getX(i) : i); const n = idx ? idx.count : p.count; const planes: Array<[THREE.Vector3, number]> = []; const size = g.boundingBox!.getSize(V()).length();
  for (let i = 0; i < n; i += 3) { const [a, b, c] = [at(i), at(i + 1), at(i + 2)]; const m = b.sub(a).cross(c.sub(a)); if (m.length() < 1e-12) continue; m.normalize(); const d = m.dot(a); if (!planes.some(([q, e]) => q.dot(m) > 0.99999 && Math.abs(e - d) < 1e-5 * size)) planes.push([m, d]); if (planes.length > 400) return null; }
  for (let i = 0; i < p.count; i++) { const v = V().fromBufferAttribute(p, i); for (const [m, d] of planes) if (v.dot(m) - d > 1e-4 * size) return null; }
  return planes;
}

function seeds(b: THREE.Box3, o: FractureOptions, inside: (p: THREE.Vector3) => boolean): THREE.Vector3[] {
  const r = rng((o.seed ?? 1) * 7 + 1); const want = o.pieces ?? 80; const size = b.getSize(V()); const out: THREE.Vector3[] = []; const focus = o.focus ?? []; const gather = focus.length ? (o.gather ?? 0.6) : 0; const reach = size.length() * 0.5; let guard = 0;
  if (o.pattern === 'glass') {
    // Rays from the hit with rings between them; the pane is thin along its smallest side.
    const c = focus[0] ?? b.getCenter(V()); const thin = size.x < size.y && size.x < size.z ? 0 : size.y < size.z ? 1 : 2; const [i, j] = thin === 0 ? [1, 2] : thin === 1 ? [0, 2] : [0, 1]; const rays = Math.max(7, Math.round(Math.sqrt(want * 2.2))); const rings = Math.ceil(want / rays) + 2; const mid = b.getCenter(V());
    for (let k = 0; k < rings; k++) for (let a = 0; a < rays; a++) { const rad = reach * 1.6 * ((k + 0.45 + 0.5 * r()) / rings) ** 1.9; const t = ((a + (k % 2) * 0.35 + 0.35 * (r() - 0.5)) / rays) * Math.PI * 2; const p = mid.clone(); p.setComponent(i, c.getComponent(i) + Math.cos(t) * rad); p.setComponent(j, c.getComponent(j) + Math.sin(t) * rad); if (b.containsPoint(p) && inside(p)) out.push(p); }
    return out;
  }
  while (out.length < want && guard++ < want * 400) {
    const p = V(b.min.x + size.x * r(), b.min.y + size.y * r(), b.min.z + size.z * r());
    if (r() < gather) { const f = focus[Math.floor(r() * focus.length)]!; const z = r() * 2 - 1; const t = r() * Math.PI * 2; const s = Math.sqrt(1 - z * z); p.set(s * Math.cos(t), z, s * Math.sin(t)).multiplyScalar(reach * 0.75 * r() ** 1.7).add(f); }
    if (b.containsPoint(p) && inside(p)) out.push(p);
  }
  return out;
}

/** Break a closed mesh into pieces. Convex solids are exact and fast; others are cut with booleans. */
export function fracture(source: THREE.BufferGeometry, o: FractureOptions = {}): Fracture {
  const src = source.clone(); src.computeBoundingBox(); const bounds = src.boundingBox!; const diag = bounds.getSize(V()).length(); const planes = convexPlanes(src);
  // Splinters: do the work in a space squeezed along the grain, then stretch back.
  const g = (o.grain ?? V(0, 1, 0)).clone().normalize(); const k = o.pattern === 'splinters' ? 6 : 1; const squeeze = (p: THREE.Vector3) => p.clone().addScaledVector(g, p.dot(g) * (1 / k - 1));
  let inside = (p: THREE.Vector3) => planes!.every(([n, d]) => p.dot(n) <= d);
  if (!planes) { const mesh = new THREE.Mesh(src, new THREE.MeshBasicMaterial({ side: THREE.DoubleSide })); const ray = new THREE.Raycaster(); inside = (p) => { ray.set(p, V(0.5773, 0.5774, 0.5773).normalize()); return ray.intersectObject(mesh).length % 2 === 1; }; }
  const at = seeds(bounds, o, inside); const sq = at.map(squeeze); const n = at.length; const rough = o.rough ?? Math.min(0.03, diag * 0.004); const pieces: Piece[] = []; const map = new Int32Array(n).fill(-1); const shared: Array<Map<number, { area: number; at: THREE.Vector3; n: THREE.Vector3 }>> = [];
  for (let i = 0; i < n; i++) {
    let faces = box(bounds.clone().expandByScalar(planes ? 0 : diag * 0.001));
    if (planes) for (const [m, d] of planes) faces = clip(faces, m, d, -1);
    const order = Array.from({ length: n }, (_, j) => j).filter((j) => j !== i).sort((a, b) => sq[a]!.distanceToSquared(sq[i]!) - sq[b]!.distanceToSquared(sq[i]!)); let far = Infinity;
    for (const j of order) {
      if (sq[j]!.distanceTo(sq[i]!) / 2 > far) break; const m = sq[j]!.clone().sub(sq[i]!); const mid = sq[i]!.clone().add(sq[j]!).multiplyScalar(0.5); const d0 = m.dot(mid);
      // m.S(x) = d0, with S the squeeze (symmetric): the plane in real space is S(m).x = d0.
      const real = squeeze(m); const l = real.length(); const before = faces; faces = clip(faces, real.divideScalar(l), d0 / l, j); if (faces.length < 4) break; if (faces !== before) { far = 0; for (const f of faces) for (const p of f.pts) far = Math.max(far, squeeze(p).distanceTo(sq[i]!)); }
    }
    if (faces.length < 4) continue;
    const links = new Map<number, { area: number; at: THREE.Vector3; n: THREE.Vector3 }>(); let geometry: THREE.BufferGeometry;
    if (planes) {
      geometry = solid(faces, rough); for (const f of faces) if (f.mate >= 0) { const a = polygon(f); links.set(f.mate, { area: a.area, at: a.centre, n: f.n }); }
    } else {
      const cell = flatten(solid(faces, 0)); const whole = new THREE.Mesh(flatten(src), new THREE.MeshBasicMaterial()); const cut = csg(whole, new THREE.Mesh(cell, new THREE.MeshBasicMaterial()), 'intersect').geometry; const flat = cut.index ? cut.toNonIndexed() : cut; const p = flat.getAttribute('position'); if (!p || p.count < 12) continue;
      const inner = new Float32Array(p.count); const [a, b, c] = [V(), V(), V()];
      for (let t = 0; t < p.count; t += 3) { a.fromBufferAttribute(p, t); b.fromBufferAttribute(p, t + 1); c.fromBufferAttribute(p, t + 2); const mid = a.clone().add(b).add(c).divideScalar(3); const w = b.clone().sub(a).cross(c.clone().sub(a)); const area = w.length() / 2; if (area < 1e-12) continue; w.normalize(); const f = faces.find((x) => x.mate >= 0 && w.dot(x.n) > 0.999 && Math.abs(mid.dot(x.n) - x.d) < diag * 1e-4); if (!f) continue; inner.fill(1 + f.mate, t, t + 3); const l = links.get(f.mate) ?? { area: 0, at: V(), n: f.n }; l.at.multiplyScalar(l.area).addScaledVector(mid, area).divideScalar(l.area + area); l.area += area; links.set(f.mate, l); }
      geometry = new THREE.BufferGeometry(); geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(p.array), 3)); geometry.setAttribute('normal', flat.getAttribute('normal') ? new THREE.BufferAttribute(new Float32Array(flat.getAttribute('normal').array), 3) : new THREE.BufferAttribute(new Float32Array(p.count * 3), 3)); if (!flat.getAttribute('normal')) geometry.computeVertexNormals(); geometry.setAttribute('aInner', new THREE.BufferAttribute(inner, 1));
    }
    const shape = planes ? outline(faces) : hull(geometry); const mass = volume(geometry); if (!shape || !(mass.volume > diag ** 3 * 1e-9)) continue; let radius = 0; for (let q = 0; q < shape.points.length; q += 3) radius = Math.max(radius, Math.hypot(shape.points[q]! - mass.centre.x, shape.points[q + 1]! - mass.centre.y, shape.points[q + 2]! - mass.centre.z));
    map[i] = pieces.length; pieces.push({ geometry, centre: mass.centre, volume: mass.volume, ...shape, radius }); shared.push(links);
  }
  for (const p of pieces) { const a = p.geometry.getAttribute('aInner'); for (let i = 0; i < a.count; i++) if (a.getX(i) > 0) { const m = map[a.getX(i) - 1]!; a.setX(i, m < 0 ? 0.5 : 1 + m); }; }
  const bonds: Bond[] = []; pieces.forEach((_, a) => { for (const [seed, l] of shared[a]!) { const b = map[seed]!; if (b > a && l.area > 1e-8) bonds.push({ a, b, area: l.area, at: l.at, normal: l.n.clone() }); } });
  return { pieces, bonds, volume: pieces.reduce((s, p) => s + p.volume, 0) };
}

const flatten = (g: THREE.BufferGeometry) => { const f = g.clone(); for (const k of Object.keys(f.attributes)) if (!['position', 'normal', 'uv'].includes(k)) f.deleteAttribute(k); if (!f.getAttribute('normal')) f.computeVertexNormals(); if (!f.getAttribute('uv')) f.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(f.getAttribute('position').count * 2), 2)); f.clearGroups(); return f; };
function polygon(f: Face): { area: number; centre: THREE.Vector3 } {
  const c = V(); let area = 0; const o = f.pts[0]!; for (let i = 1; i < f.pts.length - 1; i++) { const a = f.pts[i]!; const b = f.pts[i + 1]!; const s = a.clone().sub(o).cross(b.clone().sub(o)).length() / 2; area += s; c.addScaledVector(o.clone().add(a).add(b), s / 3); } return { area, centre: area > 0 ? c.divideScalar(area) : o.clone() };
}
function volume(g: THREE.BufferGeometry): { volume: number; centre: THREE.Vector3 } {
  const p = g.getAttribute('position'); const [a, b, c] = [V(), V(), V()]; let vol = 0; const m = V(); for (let i = 0; i < p.count; i += 3) { a.fromBufferAttribute(p, i); b.fromBufferAttribute(p, i + 1); c.fromBufferAttribute(p, i + 2); const v = a.dot(V().crossVectors(b, c)) / 6; vol += v; m.addScaledVector(a.clone().add(b).add(c), v / 4); } return { volume: vol, centre: vol ? m.divideScalar(vol) : a };
}
function outline(faces: Face[]): { points: Float64Array; planes: Float64Array } {
  const pts: THREE.Vector3[] = []; for (const f of faces) for (const p of f.pts) if (!pts.some((q) => q.distanceToSquared(p) < 1e-10)) pts.push(p); return { points: new Float64Array(pts.flatMap((p) => [p.x, p.y, p.z])), planes: new Float64Array(faces.flatMap((f) => [f.n.x, f.n.y, f.n.z, f.d])) };
}
function hull(g: THREE.BufferGeometry): { points: Float64Array; planes: Float64Array } | null {
  const p = g.getAttribute('position'); const seen = new Map<string, THREE.Vector3>(); for (let i = 0; i < p.count; i++) { const v = V().fromBufferAttribute(p, i); seen.set(`${v.x.toFixed(4)},${v.y.toFixed(4)},${v.z.toFixed(4)}`, v); } if (seen.size < 4) return null;
  const h = new ConvexHull().setFromPoints([...seen.values()]); const planes: number[][] = []; const pts = new Set<THREE.Vector3>();
  for (const f of h.faces) { let e = f.edge; do { pts.add(e.head().point); e = e.next!; } while (e !== f.edge); if (!planes.some((q) => q[0]! * f.normal.x + q[1]! * f.normal.y + q[2]! * f.normal.z > 0.999 && Math.abs(q[3]! - f.constant) < 1e-3)) planes.push([f.normal.x, f.normal.y, f.normal.z, f.constant]); }
  return { points: new Float64Array([...pts].flatMap((q) => [q.x, q.y, q.z])), planes: new Float64Array(planes.flat()) };
}

/** Triangles of a convex piece. Broken faces get rings of extra points, pushed in and out like broken stone. */
function solid(faces: Face[], rough: number): THREE.BufferGeometry {
  const P: number[] = []; const N: number[] = []; const I: number[] = [];
  for (const f of faces) {
    const inner = f.mate >= 0; const tri = (a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3) => { const n = b.clone().sub(a).cross(c.clone().sub(a)); if (n.length() < 1e-14) return; n.normalize(); for (const p of [a, b, c]) { P.push(p.x, p.y, p.z); N.push(n.x, n.y, n.z); I.push(inner ? 1 + f.mate : 0); } };
    if (!inner || rough <= 0) { for (let i = 1; i < f.pts.length - 1; i++) tri(f.pts[0]!, f.pts[i]!, f.pts[i + 1]!); continue; }
    // Both sides of a crack use the same bump, so they still fit together.
    const c = polygon(f).centre; const s = f.n.x + f.n.y * 0.37 + f.n.z * 0.11 > 0 ? 1 : -1; const span = Math.max(...f.pts.map((p) => p.distanceTo(c))); const amp = Math.min(rough, span * 0.16); const q = 1.1 / Math.max(amp * 5, 0.02); const rings = span > rough * 6 ? 3 : 2; const m = f.pts.length; const edge: THREE.Vector3[] = [];
    for (let i = 0; i < m; i++) { const a = f.pts[i]!; const b = f.pts[(i + 1) % m]!; const parts = Math.max(1, Math.min(4, Math.round(a.distanceTo(b) / (span * 0.5)))); for (let j = 0; j < parts; j++) edge.push(a.clone().lerp(b, j / parts)); }
    const bump = (p: THREE.Vector3, w: number) => p.addScaledVector(f.n, s * amp * w * (2.4 * noise3(p.x * q, p.y * q, p.z * q) - 1.2)); const rows = [edge]; for (let r = 1; r < rings; r++) rows.push(edge.map((p) => bump(p.clone().lerp(c, r / rings), 1))); const mid = bump(c.clone(), 1); const M = edge.length;
    for (let r = 0; r < rings - 1; r++) for (let i = 0; i < M; i++) { const j = (i + 1) % M; tri(rows[r]![i]!, rows[r]![j]!, rows[r + 1]![j]!); tri(rows[r]![i]!, rows[r + 1]![j]!, rows[r + 1]![i]!); }
    for (let i = 0; i < M; i++) tri(rows[rings - 1]![i]!, rows[rings - 1]![(i + 1) % M]!, mid);
  }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3)); g.setAttribute('aInner', new THREE.Float32BufferAttribute(I, 1)); return g;
}

// ------------------------------------------------------------------------------------------- physics

/** Density in kg per cubic metre, tensile strength in pascals, friction and bounce. */
export const SOLIDS = {
  concrete: { density: 2400, strength: 2.6e6, friction: 0.7, bounce: 0.08 }, brick: { density: 1900, strength: 0.35e6, friction: 0.7, bounce: 0.08 }, stone: { density: 2600, strength: 6e6, friction: 0.65, bounce: 0.12 },
  glass: { density: 2500, strength: 1.2e6, friction: 0.35, bounce: 0.15 }, wood: { density: 650, strength: 5e6, friction: 0.5, bounce: 0.2 }, plaster: { density: 1100, strength: 0.5e6, friction: 0.7, bounce: 0.05 }, ice: { density: 917, strength: 0.9e6, friction: 0.08, bounce: 0.1 },
} as const;
export type SolidMaterial = keyof typeof SOLIDS;

export interface Solid {
  fracture: Fracture; material?: SolidMaterial | { density: number; strength: number; friction: number; bounce: number };
  position?: THREE.Vector3; rotation?: THREE.Quaternion;
  /** Pieces whose centre (in the solid's space) passes stay fixed in place: foundations, frames. */
  anchored?: (centre: THREE.Vector3, piece: Piece) => boolean;
  /** Starting motion for a solid that is not anchored. */
  velocity?: THREE.Vector3; spin?: THREE.Vector3;
}
/** A moving object that pushes and is not pushed back: a wrecking ball on its path, a vehicle, a fist. */
export interface Mover { geometry: THREE.BufferGeometry; pose: (t: number, position: THREE.Vector3, rotation: THREE.Quaternion) => void }
/** An outward push that also breaks bonds near its centre. */
export interface Blast { t: number; at: THREE.Vector3; radius: number; speed: number; up?: number }
export interface DestroyOptions {
  solids: Solid[]; movers?: Mover[]; blasts?: Blast[];
  /** Convex things that never move: floors at other heights, walls, steps. Geometry in world space. */
  statics?: THREE.BufferGeometry[];
  frames: number; fps?: number; ground?: number | null; gravity?: number;
  /** Slow motion: 0.25 plays the physics four times slower. */
  rate?: number;
  /** Physics steps per second of simulated time. Default 120, each with 4 small steps. */
  steps?: number;
  /** Let structures give way under their own weight. Default true. */
  collapse?: boolean;
}
export interface SimEvent { t: number; kind: 'break' | 'hit'; at: [number, number, number]; velocity: [number, number, number]; /** Broken area in square metres, or impulse in newton seconds. */ size: number }
export interface DestroyBake {
  frames: number; fps: number; pieces: Piece[]; solidOf: Int32Array; /** 7 numbers per piece per frame: position offset and rotation. */ poses: Float32Array; events: SimEvent[]; ground: number | null;
  /** For every piece, when each bond to a neighbour (numbered inside its solid) snapped, in seconds. */ freed: Array<Map<number, number>>;
  stats: { bodies: number; brokenBonds: number; bonds: number; deepest: number; ms: number };
}

/** Run the physics once and keep every frame. */
export function destroy(o: DestroyOptions): DestroyBake {
  const began = performance.now(); const fps = o.fps ?? 24; const G = o.gravity ?? 9.81; const ground = o.ground === undefined ? 0 : o.ground; const rate = o.rate ?? 1; const perSec = o.steps ?? 120; const dt = 1 / perSec; const SUB = 4; const h = dt / SUB; const events: SimEvent[] = [];
  // Pieces in world rest space. A body maps rest space to the world: x = R (p - com) + pos.
  const pieces: Piece[] = []; const solidOf: number[] = []; const mats: Array<{ density: number; strength: number; friction: number; bounce: number }> = []; const fixed: boolean[] = []; const bonds: Array<Bond & { live: boolean; strength: number; base: number }> = []; const freed: Array<Map<number, number>> = []; const start: Array<{ v: THREE.Vector3; w: THREE.Vector3 }> = [];
  const place = (p: Piece, q: THREE.Quaternion, t: THREE.Vector3): Piece => { const m = new THREE.Matrix4().compose(t, q, V(1, 1, 1)); const v = V(); const pts = new Float64Array(p.points.length); for (let i = 0; i < pts.length; i += 3) { v.set(p.points[i]!, p.points[i + 1]!, p.points[i + 2]!).applyMatrix4(m); pts.set([v.x, v.y, v.z], i); } const pl = new Float64Array(p.planes.length); for (let i = 0; i < pl.length; i += 4) { v.set(p.planes[i]!, p.planes[i + 1]!, p.planes[i + 2]!).applyQuaternion(q); pl.set([v.x, v.y, v.z, p.planes[i + 3]! + v.dot(t)], i); } return { geometry: p.geometry.clone().applyMatrix4(m), centre: p.centre.clone().applyMatrix4(m), volume: p.volume, points: pts, planes: pl, radius: p.radius }; };
  o.solids.forEach((s, k) => {
    const q = s.rotation ?? new THREE.Quaternion(); const t = s.position ?? V(); const base = pieces.length; const m = typeof s.material === 'object' ? s.material : SOLIDS[s.material ?? 'concrete']; start.push({ v: s.velocity ?? V(), w: s.spin ?? V() });
    for (const p of s.fracture.pieces) { pieces.push(place(p, q, t)); solidOf.push(k); mats.push(m); fixed.push(s.anchored?.(p.centre, p) ?? false); }
    for (const b of s.fracture.bonds) bonds.push({ ...b, a: b.a + base, b: b.b + base, at: b.at.clone().applyQuaternion(q).add(t), normal: b.normal.clone().applyQuaternion(q), live: true, strength: m.strength, base });
  });
  const own = pieces.length; for (let p = 0; p < own; p++) freed.push(new Map()); for (const b of bonds) { freed[b.a]!.set(b.b - b.base, Infinity); freed[b.b]!.set(b.a - b.base, Infinity); } const hard = { density: 7800, strength: Infinity, friction: 0.5, bounce: 0.1 };
  const convex = (g: THREE.BufferGeometry): Piece => { const f = g.index ? g.toNonIndexed() : g; const s = hull(f)!; const c = V(); for (let i = 0; i < s.points.length; i += 3) c.add(V(s.points[i], s.points[i + 1], s.points[i + 2])); c.divideScalar(s.points.length / 3); let radius = 0; for (let i = 0; i < s.points.length; i += 3) radius = Math.max(radius, c.distanceTo(V(s.points[i], s.points[i + 1], s.points[i + 2]))); return { geometry: f, centre: c, volume: 1, ...s, radius }; };
  const movers = o.movers ?? []; for (const g of [...(o.statics ?? []), ...movers.map((m) => m.geometry)]) { pieces.push(convex(g)); mats.push(hard); fixed.push(true); solidOf.push(-1); } const firstMover = own + (o.statics?.length ?? 0); const N = pieces.length;

  // Bodies: arrays that grow as clusters split.
  interface Body { list: number[]; com: THREE.Vector3; pos: Float64Array; q: Float64Array; R: Float64Array; v: Float64Array; w: Float64Array; im: number; Il: Float64Array; Iw: Float64Array; still: number; asleep: boolean; mover: number }
  const bodies: Body[] = []; const bodyOf = new Int32Array(N); const links: number[][] = Array.from({ length: N }, () => []); bonds.forEach((b, i) => { links[b.a]!.push(i); links[b.b]!.push(i); });
  const setR = (b: Body) => { const [x, y, z, w] = b.q as unknown as [number, number, number, number]; const R = b.R; R[0] = 1 - 2 * (y * y + z * z); R[1] = 2 * (x * y - z * w); R[2] = 2 * (x * z + y * w); R[3] = 2 * (x * y + z * w); R[4] = 1 - 2 * (x * x + z * z); R[5] = 2 * (y * z - x * w); R[6] = 2 * (x * z - y * w); R[7] = 2 * (y * z + x * w); R[8] = 1 - 2 * (x * x + y * y); };
  const setI = (b: Body) => { if (!b.im) return; const R = b.R; const L = b.Il; const T = [0, 0, 0, 0, 0, 0, 0, 0, 0]; for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) T[i * 3 + j] = R[i * 3]! * L[j]! + R[i * 3 + 1]! * L[3 + j]! + R[i * 3 + 2]! * L[6 + j]!; for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) b.Iw[i * 3 + j] = T[i * 3]! * R[j * 3]! + T[i * 3 + 1]! * R[j * 3 + 1]! + T[i * 3 + 2]! * R[j * 3 + 2]!; };
  /** Mass and inertia of a cluster, each piece as a solid of its own size. */
  const make = (list: number[], from?: Body): Body => {
    const held = list.some((p) => fixed[p]); const com = V(); let mass = 0; for (const p of list) { const m = pieces[p]!.volume * mats[p]!.density; mass += m; com.addScaledVector(pieces[p]!.centre, m); } com.divideScalar(mass);
    const I = [0, 0, 0, 0, 0, 0]; for (const p of list) { const m = pieces[p]!.volume * mats[p]!.density; const pt = pieces[p]!.points; const n = pt.length / 3; for (let i = 0; i < pt.length; i += 3) { const x = (pt[i]! - pieces[p]!.centre.x) * 0.77 + pieces[p]!.centre.x - com.x; const y = (pt[i + 1]! - pieces[p]!.centre.y) * 0.77 + pieces[p]!.centre.y - com.y; const z = (pt[i + 2]! - pieces[p]!.centre.z) * 0.77 + pieces[p]!.centre.z - com.z; const k = m / n; I[0]! += k * (y * y + z * z); I[1]! += k * (x * x + z * z); I[2]! += k * (x * x + y * y); I[3]! -= k * x * y; I[4]! -= k * x * z; I[5]! -= k * y * z; } }
    const inv = new THREE.Matrix3().set(I[0]!, I[3]!, I[4]!, I[3]!, I[1]!, I[5]!, I[4]!, I[5]!, I[2]!).invert().transpose().elements;
    const b: Body = { list, com, pos: new Float64Array([com.x, com.y, com.z]), q: new Float64Array([0, 0, 0, 1]), R: new Float64Array([1, 0, 0, 0, 1, 0, 0, 0, 1]), v: new Float64Array(3), w: new Float64Array(3), im: held ? 0 : 1 / mass, Il: held ? new Float64Array(9) : new Float64Array(inv), Iw: new Float64Array(9), still: 0, asleep: false, mover: -1 };
    if (from) { const d = [com.x - from.com.x, com.y - from.com.y, com.z - from.com.z]; const R = from.R; const r = [R[0]! * d[0]! + R[1]! * d[1]! + R[2]! * d[2]!, R[3]! * d[0]! + R[4]! * d[1]! + R[5]! * d[2]!, R[6]! * d[0]! + R[7]! * d[1]! + R[8]! * d[2]!] as const; b.pos.set([from.pos[0]! + r[0], from.pos[1]! + r[1], from.pos[2]! + r[2]]); b.q.set(from.q); b.R.set(from.R); if (!held) { b.v.set([from.v[0]! + from.w[1]! * r[2] - from.w[2]! * r[1], from.v[1]! + from.w[2]! * r[0] - from.w[0]! * r[2], from.v[2]! + from.w[0]! * r[1] - from.w[1]! * r[0]]); b.w.set(from.w); } }
    setI(b); return b;
  };
  const clusters = (set: number[]): number[][] => { const left = new Set(set); const out: number[][] = []; for (const s of set) { if (!left.has(s)) continue; left.delete(s); const c = [s]; for (let i = 0; i < c.length; i++) for (const l of links[c[i]!]!) { const b = bonds[l]!; if (!b.live) continue; const q = b.a === c[i] ? b.b : b.a; if (left.delete(q)) c.push(q); } out.push(c); } return out; };
  o.solids.forEach((_, k) => { const mine: number[] = []; for (let p = 0; p < own; p++) if (solidOf[p] === k) mine.push(p); for (const c of clusters(mine)) { const b = make(c); if (b.im) { b.v.set(start[k]!.v.toArray()); b.w.set(start[k]!.w.toArray()); } for (const p of c) bodyOf[p] = bodies.length; bodies.push(b); } });
  for (let p = own; p < N; p++) { const b = make([p]); if (p >= firstMover) { b.mover = p - firstMover; b.com.set(0, 0, 0); } bodyOf[p] = bodies.length; bodies.push(b); }

  let broken = 0; const dirty = new Set<number>(); const load = new Float64Array(N); const velocityAt = (b: Body, x: number, y: number, z: number): [number, number, number] => { const [rx, ry, rz] = [x - b.pos[0]!, y - b.pos[1]!, z - b.pos[2]!]; return [b.v[0]! + b.w[1]! * rz - b.w[2]! * ry, b.v[1]! + b.w[2]! * rx - b.w[0]! * rz, b.v[2]! + b.w[0]! * ry - b.w[1]! * rx]; };
  const toWorld = (b: Body, p: THREE.Vector3): [number, number, number] => { const [x, y, z] = [p.x - b.com.x, p.y - b.com.y, p.z - b.com.z]; const R = b.R; return [R[0]! * x + R[1]! * y + R[2]! * z + b.pos[0]!, R[3]! * x + R[4]! * y + R[5]! * z + b.pos[1]!, R[6]! * x + R[7]! * y + R[8]! * z + b.pos[2]!]; };
  const snap = (i: number, t: number) => { const b = bonds[i]!; if (!b.live) return; b.live = false; broken++; freed[b.a]!.set(b.b - b.base, t); freed[b.b]!.set(b.a - b.base, t); const body = bodies[bodyOf[b.a]!]!; dirty.add(bodyOf[b.a]!); const at = toWorld(body, b.at); events.push({ t, kind: 'break', at, velocity: velocityAt(body, ...at), size: b.area }); };
  const split = () => { for (const k of dirty) { const b = bodies[k]!; const parts = clusters(b.list); if (parts.length === 1) continue; parts.sort((x, y) => y.length - x.length); parts.forEach((c, i) => { const nb = make(c, b); if (i === 0) bodies[k] = nb; else { for (const p of c) bodyOf[p] = bodies.length; bodies.push(nb); } }); } dirty.clear(); };

  /**
   * Which bonds fail under the structure's own weight: every piece hangs on its bonds like a network of
   * springs (stiffness = area / distance); solve for rest, then compare each bond's pull with its strength.
   */
  const weigh = (b: Body, t: number): void => {
    const ids = b.list; const n = ids.length; const slot = new Map(ids.map((p, i) => [p, i])); const held = ids.map((p) => fixed[p]!); const es: Array<[number, number, number, number]> = []; const seen = new Set<number>();
    for (const p of ids) for (const l of links[p]!) { const c = bonds[l]!; if (!c.live || seen.has(l)) continue; seen.add(l); es.push([slot.get(c.a)!, slot.get(c.b)!, c.area / Math.max(0.01, pieces[c.a]!.centre.distanceTo(pieces[c.b]!.centre)), l]); }
    // Conjugate gradients on one axis: weight pulls down, and the same solve gives every bond's share.
    const x = new Float64Array(n); const r = new Float64Array(n); const diag = new Float64Array(n); const mul = (v: Float64Array, out: Float64Array) => { out.fill(0); for (const [i, j, k] of es) { const f = k * (v[i]! - v[j]!); out[i]! += f; out[j]! -= f; } for (let i = 0; i < n; i++) if (held[i]) out[i] = 0; };
    for (const [i, j, k] of es) { diag[i]! += k; diag[j]! += k; } let rz = 0; const z = new Float64Array(n); const d = new Float64Array(n); const Ad = new Float64Array(n); let total = 0;
    for (let i = 0; i < n; i++) { if (held[i]) continue; r[i] = pieces[ids[i]!]!.volume * mats[ids[i]!]!.density * G + load[ids[i]!]!; total += r[i]!; z[i] = r[i]! / (diag[i]! || 1); d[i] = z[i]!; rz += r[i]! * z[i]!; } if (!total) return; const stop = rz * 1e-8;
    for (let it = 0; it < 220 && rz > stop; it++) { mul(d, Ad); let dAd = 0; for (let i = 0; i < n; i++) dAd += d[i]! * Ad[i]!; if (dAd <= 0) break; const a = rz / dAd; let nz = 0; for (let i = 0; i < n; i++) { if (held[i]) continue; x[i]! += a * d[i]!; r[i]! -= a * Ad[i]!; z[i] = r[i]! / (diag[i]! || 1); nz += r[i]! * z[i]!; } const be = nz / rz; rz = nz; for (let i = 0; i < n; i++) d[i] = z[i]! + be * d[i]!; }
    let worst = 1; let which = -1; const fail: number[] = [];
    for (const [i, j, k, l] of es) { const c = bonds[l]!; const force = Math.abs(k * (x[i]! - x[j]!)); const down = Math.abs(c.normal.y); const squeezed = (x[i]! - x[j]!) * (pieces[c.a]!.centre.y - pieces[c.b]!.centre.y) > 0 && down > 0.6; const limit = c.area * c.strength * (squeezed ? 10 : 1 - 0.4 * (1 - down)); const s = force / limit; if (s > 1.6) fail.push(l); else if (s > worst) { worst = s; which = l; } }
    if (!fail.length && which >= 0) fail.push(which); for (const l of fail) snap(l, t);
  };

  // ---- contacts
  interface Contact { a: number; b: number; n: number; nx: number; ny: number; nz: number; mu: number; e: number; key: number; /** Meeting or sliding fast: nothing is carried over from the last small step. */ hot: boolean; pts: Float64Array /* per point: localA xyz, localB xyz, sep, jn, jt1, jt2, mass, m1, m2, vn0, id, maxJ, lever arms for this small step (6), gap */ }
  const S = 23; let old = new Map<number, Contact>(); const live: Contact[] = []; const cp = new Float64Array(64 * 5); let cn = 0; const seps = new Map<number, number>();
  const rel = new Float64Array(12); const wpA = new Float64Array(3 * 256);
  /** Transform taking rest space of body A into rest space of body B, as 3x4. */
  const relate = (A: Body, B: Body) => { const Ra = A.R; const Rb = B.R; const tx = A.pos[0]! - B.pos[0]!; const ty = A.pos[1]! - B.pos[1]!; const tz = A.pos[2]! - B.pos[2]!; for (let i = 0; i < 3; i++) { for (let j = 0; j < 3; j++) rel[i * 4 + j] = Rb[i]! * Ra[j]! + Rb[3 + i]! * Ra[3 + j]! + Rb[6 + i]! * Ra[6 + j]!; const c = i === 0 ? B.com.x : i === 1 ? B.com.y : B.com.z; rel[i * 4 + 3] = Rb[i]! * tx + Rb[3 + i]! * ty + Rb[6 + i]! * tz + c - rel[i * 4]! * A.com.x - rel[i * 4 + 1]! * A.com.y - rel[i * 4 + 2]! * A.com.z; } };
  const MARGIN = 0.012; let margin = MARGIN; const ahead = new Float64Array(N); const moved = (p: Float64Array, out: Float64Array) => { for (let i = 0; i < p.length; i += 3) { const x = p[i]!; const y = p[i + 1]!; const z = p[i + 2]!; out[i] = rel[0]! * x + rel[1]! * y + rel[2]! * z + rel[3]!; out[i + 1] = rel[4]! * x + rel[5]! * y + rel[6]! * z + rel[7]!; out[i + 2] = rel[8]! * x + rel[9]! * y + rel[10]! * z + rel[11]!; } };
  /** Best separating face of `planes` against points: [separation, face]. */
  const facing = (planes: Float64Array, pts: Float64Array, m: number, first: number): [number, number] => { let best = -1e9; let which = 0; const F = planes.length / 4; for (let q = 0; q < F; q++) { const f = q === 0 ? first : q === first ? 0 : q; const a = planes[f * 4]!; const b = planes[f * 4 + 1]!; const c = planes[f * 4 + 2]!; const d = planes[f * 4 + 3]!; let low = 1e9; for (let i = 0; i < m; i += 3) { const s = a * pts[i]! + b * pts[i + 1]! + c * pts[i + 2]! - d; if (s < low) { low = s; if (low < best) break; } } if (low > best) { best = low; which = f; if (best > margin) return [best, f]; } } return [best, which]; };
  const other = new Float64Array(3 * 256);
  const touch = (pa: number, pb: number) => {
    const ka = bodyOf[pa]!; const kb = bodyOf[pb]!; const A = bodies[ka]!; const B = bodies[kb]!; const P = pieces[pa]!; const Q = pieces[pb]!; if (P.points.length > 768 || Q.points.length > 768) return; const key = pa * N + pb;
    relate(A, B); moved(P.points, wpA); const hint = seps.get(key) ?? 0; const [s1, f1] = facing(Q.planes, wpA, P.points.length, hint < Q.planes.length / 4 ? hint : 0); if (s1 > margin) { seps.set(key, f1); return; }
    relate(B, A); moved(Q.points, other); const [s2, f2] = facing(P.planes, other, Q.points.length, 0); if (s2 > margin) return;
    // Reference face: the one that separates most. Points of the other piece near it, and its own corners inside the other piece.
    const swap = s2 > s1 + 1e-4; const refP = swap ? P : Q; const incPts = swap ? other : wpA; const incN = swap ? Q.points.length : P.points.length; const incPl = swap ? Q.planes : P.planes; const f = swap ? f2 : f1; const pl = refP.planes; const [nx, ny, nz, nd] = [pl[f * 4]!, pl[f * 4 + 1]!, pl[f * 4 + 2]!, pl[f * 4 + 3]!]; cn = 0; let deep = 1e9; let di = 0;
    for (let i = 0; i < incN; i += 3) { const s = nx * incPts[i]! + ny * incPts[i + 1]! + nz * incPts[i + 2]! - nd; if (s < deep) { deep = s; di = i; } if (s > margin || cn > 40) continue; let ok = true; for (let g = 0; g < pl.length && ok; g += 4) if (g !== f * 4 && pl[g]! * incPts[i]! + pl[g + 1]! * incPts[i + 1]! + pl[g + 2]! * incPts[i + 2]! - pl[g + 3]! > 0.004) ok = false; if (ok) { cp.set([incPts[i]!, incPts[i + 1]!, incPts[i + 2]!, s, i / 3], cn * 5); cn++; } }
    // `rel` now maps B's rest space into A's. Corners of the reference piece go to the other piece's space.
    if (swap) relate(A, B); else relate(B, A); const rp = refP.points; for (let i = 0; i < rp.length && cn < 60; i += 3) { if (Math.abs(nx * rp[i]! + ny * rp[i + 1]! + nz * rp[i + 2]! - nd) > 0.002) continue; const x = rel[0]! * rp[i]! + rel[1]! * rp[i + 1]! + rel[2]! * rp[i + 2]! + rel[3]!; const y = rel[4]! * rp[i]! + rel[5]! * rp[i + 1]! + rel[6]! * rp[i + 2]! + rel[7]!; const z = rel[8]! * rp[i]! + rel[9]! * rp[i + 1]! + rel[10]! * rp[i + 2]! + rel[11]!; let most = -1e9; for (let g = 0; g < incPl.length; g += 4) most = Math.max(most, incPl[g]! * x + incPl[g + 1]! * y + incPl[g + 2]! * z - incPl[g + 3]!); if (most < 0.004) { cp.set([rp[i]!, rp[i + 1]!, rp[i + 2]!, Math.max(deep, most), 128 + i / 3], cn * 5); cn++; } }
    if (cn === 0) { const p = [incPts[di]!, incPts[di + 1]!, incPts[di + 2]!] as [number, number, number]; for (let it = 0; it < 4; it++) for (let g = 0; g < pl.length; g += 4) { if (g === f * 4) continue; const s = pl[g]! * p[0] + pl[g + 1]! * p[1] + pl[g + 2]! * p[2] - pl[g + 3]!; if (s > 0) { p[0] -= s * pl[g]!; p[1] -= s * pl[g + 1]!; p[2] -= s * pl[g + 2]!; } } cp.set([...p, deep, 255], 0); cn = 1; }
    // Keep the spread: the deepest and the ones farthest from those kept.
    if (cn > 5) { const keep = [0]; for (let i = 1; i < cn; i++) if (cp[i * 5 + 3]! < cp[keep[0]! * 5 + 3]!) keep[0] = i; while (keep.length < 5) { let b = -1; let bd = 0; for (let i = 0; i < cn; i++) { let m = 1e9; for (const k of keep) m = Math.min(m, (cp[i * 5]! - cp[k * 5]!) ** 2 + (cp[i * 5 + 1]! - cp[k * 5 + 1]!) ** 2 + (cp[i * 5 + 2]! - cp[k * 5 + 2]!) ** 2); if (m > bd) { bd = m; b = i; } } if (b < 0) break; keep.push(b); } const t = keep.sort((a, b) => a - b).map((k) => cp.slice(k * 5, k * 5 + 5)); t.forEach((q, i) => cp.set(q, i * 5)); cn = t.length; }
    // World: points sit in the reference body's rest space; the normal points from A to B.
    const refB = swap ? A : B; const R = refB.R; const sgn = swap ? 1 : -1; emit(ka, kb, key, sgn * (R[0]! * nx + R[1]! * ny + R[2]! * nz), sgn * (R[3]! * nx + R[4]! * ny + R[5]! * nz), sgn * (R[6]! * nx + R[7]! * ny + R[8]! * nz), refB, pa, pb);
  };
  const emit = (ka: number, kb: number, key: number, nx: number, ny: number, nz: number, frame: Body | null, pa: number, pb: number) => {
    const A = bodies[ka]!; const B = kb >= 0 ? bodies[kb]! : null; const pts = new Float64Array(cn * S); const was = old.get(key); const ma = mats[pa]!; const mb = pb >= 0 ? mats[pb]! : ma;
    for (let i = 0; i < cn; i++) {
      let [x, y, z] = [cp[i * 5]!, cp[i * 5 + 1]!, cp[i * 5 + 2]!]; if (frame) { const R = frame.R; const [u, v, w] = [x - frame.com.x, y - frame.com.y, z - frame.com.z]; x = R[0]! * u + R[1]! * v + R[2]! * w + frame.pos[0]!; y = R[3]! * u + R[4]! * v + R[5]! * w + frame.pos[1]!; z = R[6]! * u + R[7]! * v + R[8]! * w + frame.pos[2]!; }
      const k = i * S; const loc = (b: Body, at: number) => { const [u, v, w] = [x - b.pos[0]!, y - b.pos[1]!, z - b.pos[2]!]; const R = b.R; pts[at] = R[0]! * u + R[3]! * v + R[6]! * w; pts[at + 1] = R[1]! * u + R[4]! * v + R[7]! * w; pts[at + 2] = R[2]! * u + R[5]! * v + R[8]! * w; }; loc(A, k); if (B) loc(B, k + 3); else { pts[k + 3] = x; pts[k + 4] = y; pts[k + 5] = z; }
      pts[k + 6] = cp[i * 5 + 3]!; pts[k + 14] = cp[i * 5 + 4]!; if (was) for (let j = 0; j < was.n; j++) if (was.pts[j * S + 14] === pts[k + 14]) { pts[k + 7] = was.pts[j * S + 7]!; pts[k + 8] = was.pts[j * S + 8]!; pts[k + 9] = was.pts[j * S + 9]!; break; }
    }
    live.push({ a: ka, b: kb, n: cn, nx, ny, nz, mu: Math.sqrt(ma.friction * mb.friction), e: Math.max(ma.bounce, mb.bounce), key, hot: false, pts }); };
  const onGround = (p: number) => { const k = bodyOf[p]!; const b = bodies[k]!; const pt = pieces[p]!.points; const R = b.R; cn = 0; for (let i = 0; i < pt.length; i += 3) { const [x, y, z] = [pt[i]! - b.com.x, pt[i + 1]! - b.com.y, pt[i + 2]! - b.com.z]; const wy = R[3]! * x + R[4]! * y + R[5]! * z + b.pos[1]!; const s = wy - ground!; if (s < MARGIN + ahead[p]! && cn < 60) { cp.set([R[0]! * x + R[1]! * y + R[2]! * z + b.pos[0]!, wy, R[6]! * x + R[7]! * y + R[8]! * z + b.pos[2]!, s, i / 3], cn * 5); cn++; } } if (cn) { if (cn > 8) { cn = 8; } emit(k, -1, N * N + p, 0, -1, 0, null, p, -1); } };

  // ---- solver
  const T = new Float64Array(6); const hz = Math.min(30, 0.25 / h); const om = 2 * Math.PI * hz; const zeta = 10; const a1 = 2 * zeta + h * om; const a2 = h * om * a1; const a3 = 1 / (1 + a2); const biasRate = om / a1; const softMass = a2 * a3; const softImp = a3;
  const tangents = (c: Contact) => { const { nx, ny, nz } = c; if (Math.abs(nx) > 0.6) { const l = Math.hypot(ny, nx); T[0] = -ny / l; T[1] = nx / l; T[2] = 0; } else { const l = Math.hypot(nz, ny); T[0] = 0; T[1] = -nz / l; T[2] = ny / l; } T[3] = ny * T[2]! - nz * T[1]!; T[4] = nz * T[0]! - nx * T[2]!; T[5] = nx * T[1]! - ny * T[0]!; };
  const inv = (b: Body | null, rx: number, ry: number, rz: number, x: number, y: number, z: number): number => { if (!b || !b.im) return 0; const cx = ry * z - rz * y; const cy = rz * x - rx * z; const cz = rx * y - ry * x; const I = b.Iw; return b.im + cx * (I[0]! * cx + I[1]! * cy + I[2]! * cz) + cy * (I[3]! * cx + I[4]! * cy + I[5]! * cz) + cz * (I[6]! * cx + I[7]! * cy + I[8]! * cz); };
  const push = (b: Body | null, s: number, rx: number, ry: number, rz: number, x: number, y: number, z: number) => { if (!b || !b.im) return; const v = b.v; const w = b.w; const I = b.Iw; v[0]! += s * b.im * x; v[1]! += s * b.im * y; v[2]! += s * b.im * z; const cx = ry * z - rz * y; const cy = rz * x - rx * z; const cz = rx * y - ry * x; w[0]! += s * (I[0]! * cx + I[1]! * cy + I[2]! * cz); w[1]! += s * (I[3]! * cx + I[4]! * cy + I[5]! * cz); w[2]! += s * (I[6]! * cx + I[7]! * cy + I[8]! * cz); };
  const arm = new Float64Array(6); const arms = (c: Contact, k: number, A: Body, B: Body | null) => { const p = c.pts; const R = A.R; const [x, y, z] = [p[k]!, p[k + 1]!, p[k + 2]!]; arm[0] = R[0]! * x + R[1]! * y + R[2]! * z; arm[1] = R[3]! * x + R[4]! * y + R[5]! * z; arm[2] = R[6]! * x + R[7]! * y + R[8]! * z; if (B) { const Q = B.R; const [u, v, w] = [p[k + 3]!, p[k + 4]!, p[k + 5]!]; arm[3] = Q[0]! * u + Q[1]! * v + Q[2]! * w; arm[4] = Q[3]! * u + Q[4]! * v + Q[5]! * w; arm[5] = Q[6]! * u + Q[7]! * v + Q[8]! * w; } else { arm[3] = p[k + 3]!; arm[4] = p[k + 4]!; arm[5] = p[k + 5]!; } };
  /** Speed at which the two points (arms in `arm`) part along a direction. */
  const gapV = (A: Body, B: Body | null, x: number, y: number, z: number): number => {
    const v = A.v; const w = A.w; const rx = arm[0]!; const ry = arm[1]!; const rz = arm[2]!; let s = -((v[0]! + w[1]! * rz - w[2]! * ry) * x + (v[1]! + w[2]! * rx - w[0]! * rz) * y + (v[2]! + w[0]! * ry - w[1]! * rx) * z);
    if (B) { const v2 = B.v; const w2 = B.w; const qx = arm[3]!; const qy = arm[4]!; const qz = arm[5]!; s += (v2[0]! + w2[1]! * qz - w2[2]! * qy) * x + (v2[1]! + w2[2]! * qx - w2[0]! * qz) * y + (v2[2]! + w2[0]! * qy - w2[1]! * qx) * z; } return s;
  };
  const prepare = () => { for (const c of live) { const A = bodies[c.a]!; const B = c.b >= 0 ? bodies[c.b]! : null; for (let i = 0; i < c.n; i++) { const k = i * S; arms(c, k, A, B); c.pts[k + 13] = gapV(A, B, c.nx, c.ny, c.nz); c.pts[k + 6]! -= gapAt(c, A, B); const v = Math.hypot(gapV(A, B, 1, 0, 0), gapV(A, B, 0, 1, 0), gapV(A, B, 0, 0, 1)); if (v > 0.7) c.hot = true; } } };
  /** How far the two points have moved apart along the normal, from `arm`. */
  const gapAt = (c: Contact, A: Body, B: Body | null) => ((B ? B.pos[0]! + arm[3]! : arm[3]!) - A.pos[0]! - arm[0]!) * c.nx + ((B ? B.pos[1]! + arm[4]! : arm[4]!) - A.pos[1]! - arm[1]!) * c.ny + ((B ? B.pos[2]! + arm[5]! : arm[5]!) - A.pos[2]! - arm[2]!) * c.nz;
  /**
   * Once per small step: lever arms and effective masses, kept for all passes of that step. Splinters
   * spin so fast that values from the start of a whole step would be wrong, and the error would grow.
   */
  const level = () => { for (const b of bodies) if (b.im) setI(b); for (const c of live) { const A = bodies[c.a]!; const B = c.b >= 0 ? bodies[c.b]! : null; tangents(c); const p = c.pts; for (let i = 0; i < c.n; i++) { const k = i * S; arms(c, k, A, B); for (let q = 0; q < 6; q++) p[k + 16 + q] = arm[q]!; const m = (x: number, y: number, z: number) => { const s = inv(A, arm[0]!, arm[1]!, arm[2]!, x, y, z) + inv(B, arm[3]!, arm[4]!, arm[5]!, x, y, z); return s > 0 ? 1 / s : 0; }; p[k + 10] = m(c.nx, c.ny, c.nz); p[k + 11] = m(T[0]!, T[1]!, T[2]!); p[k + 12] = m(T[3]!, T[4]!, T[5]!); p[k + 22] = p[k + 6]! + gapAt(c, A, B); } } };
  const solve = (bias: boolean, warm: boolean) => {
    for (const c of live) {
      const A = bodies[c.a]!; const B = c.b >= 0 ? bodies[c.b]! : null; tangents(c); const { nx, ny, nz, pts: p } = c;
      for (let i = 0; i < c.n; i++) {
        const k = i * S; let s = p[k + 22]!;
        // After the move the gap has changed; points already touching stay touching.
        if (!bias && !warm && s > 0) { arms(c, k, A, B); s = p[k + 6]! + gapAt(c, A, B); }
        for (let q = 0; q < 6; q++) arm[q] = p[k + 16 + q]!; const ax = arm[0]!; const ay = arm[1]!; const az = arm[2]!; const bx = arm[3]!; const by = arm[4]!; const bz = arm[5]!;
        if (warm && c.hot) { p[k + 7] = p[k + 8] = p[k + 9] = 0; continue; }
        if (warm) { const [j, u, w] = [p[k + 7]!, p[k + 8]!, p[k + 9]!]; const [x, y, z] = [j * nx + u * T[0]! + w * T[3]!, j * ny + u * T[1]! + w * T[4]!, j * nz + u * T[2]! + w * T[5]!]; push(A, -1, ax, ay, az, x, y, z); push(B, 1, bx, by, bz, x, y, z); continue; }
        // The final pass settles the normal force first, so friction is limited by the force that really acts.
        for (const part of bias ? [0, 1] : [1, 0]) if (part === 0) {
          // Friction acts against the slide, whatever its direction: the pair of impulses is limited together.
          const lim = c.mu * p[k + 7]!; const w1 = p[k + 8]!; const w2 = p[k + 9]!; let j1 = w1 - p[k + 11]! * gapV(A, B, T[0]!, T[1]!, T[2]!); let j2 = w2 - p[k + 12]! * gapV(A, B, T[3]!, T[4]!, T[5]!); const jl = Math.hypot(j1, j2); if (jl > lim) { j1 *= lim / jl; j2 *= lim / jl; } p[k + 8] = j1; p[k + 9] = j2; const [d1, d2] = [j1 - w1, j2 - w2];
          const [fx, fy, fz] = [d1 * T[0]! + d2 * T[3]!, d1 * T[1]! + d2 * T[4]!, d1 * T[2]! + d2 * T[5]!]; push(A, -1, ax, ay, az, fx, fy, fz); push(B, 1, bx, by, bz, fx, fy, fz);
        } else {
          let b = 0; let ms = 1; let is = 0; if (s > 0) b = s / h; else if (bias) { b = Math.max(biasRate * (s + 0.0005 < 0 ? s + 0.0005 : 0), -3); ms = softMass; is = softImp; }
          const vn = gapV(A, B, nx, ny, nz); const was = p[k + 7]!; const now = Math.max(0, was - p[k + 10]! * ms * (vn + b) - is * was); p[k + 7] = now; p[k + 15] = Math.max(p[k + 15]!, now); const d = now - was; push(A, -1, ax, ay, az, d * nx, d * ny, d * nz); push(B, 1, bx, by, bz, d * nx, d * ny, d * nz);
        }
      }
    }
  };
  const bounce = () => { for (const c of live) { if (c.e <= 0) continue; const A = bodies[c.a]!; const B = c.b >= 0 ? bodies[c.b]! : null; for (let i = 0; i < c.n; i++) { const k = i * S; const p = c.pts; if (p[k + 13]! > -1 || p[k + 15]! <= 0) continue; arms(c, k, A, B); const vn = gapV(A, B, c.nx, c.ny, c.nz); const was = p[k + 7]!; const now = Math.max(0, was - p[k + 10]! * (vn + c.e * p[k + 13]!)); p[k + 7] = now; const d = now - was; push(A, -1, arm[0]!, arm[1]!, arm[2]!, d * c.nx, d * c.ny, d * c.nz); push(B, 1, arm[3]!, arm[4]!, arm[5]!, d * c.nx, d * c.ny, d * c.nz); } } };
  const drift = (b: Body) => { if (!b.im && b.mover < 0) return; const { pos, q, v, w } = b; for (let i = 0; i < 3; i++) pos[i]! += h * v[i]!; const [x, y, z, s] = q as unknown as [number, number, number, number]; const f = h / 2; q[0]! += f * (w[0]! * s + w[1]! * z - w[2]! * y); q[1]! += f * (w[1]! * s + w[2]! * x - w[0]! * z); q[2]! += f * (w[2]! * s + w[0]! * y - w[1]! * x); q[3]! += f * (-w[0]! * x - w[1]! * y - w[2]! * z); const l = Math.hypot(q[0]!, q[1]!, q[2]!, q[3]!); for (let i = 0; i < 4; i++) q[i]! /= l; setR(b); };

  // ---- main loop
  const poses = new Float32Array(own * 7 * o.frames); const total = Math.ceil(((o.frames - 1) / fps) * rate * perSec) + 1; const centre = new Float64Array(N * 3); const mp = V(); const mq = new THREE.Quaternion(); const mp2 = V(); const mq2 = new THREE.Quaternion(); let deepest = 0; let next = 0; const blasts = [...(o.blasts ?? [])].sort((a, b) => a.t - b.t); let bi = 0; const collapse = o.collapse ?? true; let settle = true;
  const record = (f: number) => { for (let p = 0; p < own; p++) { const b = bodies[bodyOf[p]!]!; const R = b.R; const { x, y, z } = b.com; const at = (f * own + p) * 7; poses[at] = b.pos[0]! - (R[0]! * x + R[1]! * y + R[2]! * z); poses[at + 1] = b.pos[1]! - (R[3]! * x + R[4]! * y + R[5]! * z); poses[at + 2] = b.pos[2]! - (R[6]! * x + R[7]! * y + R[8]! * z); poses.set(b.q, at + 3); } };
  for (let step = 0; step <= total; step++) {
    const t = step * dt; const shown = t / rate; while (next < o.frames && shown >= next / fps - 1e-9) record(next++); if (next >= o.frames) break;
    for (; bi < blasts.length && blasts[bi]!.t * rate <= t + 1e-9; bi++) {
      const bl = blasts[bi]!; const c = bl.at; bonds.forEach((b, i) => { if (!b.live) return; const w = toWorld(bodies[bodyOf[b.a]!]!, b.at); const d = Math.hypot(w[0] - c.x, w[1] - c.y, w[2] - c.z); if (d < bl.radius * (0.75 + 0.5 * noise3(w[0] * 3, w[1] * 3, w[2] * 3))) snap(i, shown); }); split();
      for (const b of bodies) { if (!b.im) continue; const d = V(b.pos[0]! - c.x, b.pos[1]! - c.y + (bl.up ?? 0) * bl.radius, b.pos[2]! - c.z); const l = d.length(); if (l > bl.radius * 3) continue; const size = Math.cbrt(1 / b.im / 2400); const k = bl.speed * Math.min(1, (bl.radius / Math.max(l, bl.radius * 0.4)) ** 2 * 1.2) * Math.min(1.6, 0.35 / (size + 0.12)); d.normalize(); b.v[0]! += d.x * k; b.v[1]! += d.y * k; b.v[2]! += d.z * k; b.w[0]! += d.z * k * 0.6; b.w[2]! -= d.x * k * 0.6; b.w[1]! += (noise3(l * 9, k, 1) - 0.5) * k; b.asleep = false; b.still = 0; } settle = true;
    }
    for (const b of bodies) if (b.mover >= 0) { const m = movers[b.mover]!; mp.set(0, 0, 0); mq.identity(); m.pose(t / rate, mp, mq); mp2.set(0, 0, 0); mq2.identity(); m.pose((t + dt) / rate, mp2, mq2); b.pos.set(mp.toArray()); b.q.set([mq.x, mq.y, mq.z, mq.w]); setR(b); for (let i = 0; i < 3; i++) b.v[i] = (mp2.getComponent(i) - mp.getComponent(i)) / dt; const dq = mq2.multiply(mq.invert()); if (dq.w < 0) dq.set(-dq.x, -dq.y, -dq.z, -dq.w); b.w.set([(2 * dq.x) / dt, (2 * dq.y) / dt, (2 * dq.z) / dt]); }
    // Pairs from a grid; one cell is as wide as a typical piece.
    for (let p = 0; p < N; p++) centre.set(toWorld(bodies[bodyOf[p]!]!, p >= firstMover ? V().copy(pieces[p]!.centre) : pieces[p]!.centre), p * 3);
    old = new Map(live.map((c) => [c.key, c])); live.length = 0; let mean = 0; for (let p = 0; p < own; p++) mean += pieces[p]!.radius; const cell = Math.max(0.05, (mean / Math.max(1, own)) * 2.2); const grid = new Map<number, number[]>(); const ck = (i: number, j: number, k: number) => ((i + 1024) * 2048 + (j + 1024)) * 2048 + (k + 1024);
    for (let p = 0; p < N; p++) { const b = bodies[bodyOf[p]!]!; ahead[p] = Math.min(0.25, (Math.hypot(b.v[0]!, b.v[1]!, b.v[2]!) + Math.hypot(b.w[0]!, b.w[1]!, b.w[2]!) * pieces[p]!.radius) * dt); }
    const reach = (p: number) => pieces[p]!.radius + MARGIN + ahead[p]!; const lo = (p: number, a: number) => Math.floor((centre[p * 3 + a]! - reach(p)) / cell); const hi = (p: number, a: number) => Math.floor((centre[p * 3 + a]! + reach(p)) / cell); const tested = new Set<number>(); const active = (p: number) => { const b = bodies[bodyOf[p]!]!; return (b.im > 0 && !b.asleep) || b.mover >= 0; };
    const big: number[] = []; for (let p = 0; p < N; p++) { if (pieces[p]!.radius > cell * 6) { big.push(p); continue; } for (let i = lo(p, 0); i <= hi(p, 0); i++) for (let j = lo(p, 1); j <= hi(p, 1); j++) for (let k = lo(p, 2); k <= hi(p, 2); k++) { const q = ck(i, j, k); const l = grid.get(q); if (l) l.push(p); else grid.set(q, [p]); } }
    const test = (p: number, q: number) => { const a = p < q ? p : q; const b = p < q ? q : p; if (bodyOf[a] === bodyOf[b] || (!active(a) && !active(b))) return; const A = bodies[bodyOf[a]!]!; const B = bodies[bodyOf[b]!]!; if (!A.im && !B.im && A.mover < 0 && B.mover < 0) return; const d2 = (centre[a * 3]! - centre[b * 3]!) ** 2 + (centre[a * 3 + 1]! - centre[b * 3 + 1]!) ** 2 + (centre[a * 3 + 2]! - centre[b * 3 + 2]!) ** 2; if (d2 > (reach(a) + reach(b)) ** 2) return; const key = a * N + b; if (tested.has(key)) return; tested.add(key); margin = MARGIN + ahead[a]! + ahead[b]!; touch(a, b); };
    for (const [, l] of grid) for (let i = 0; i < l.length; i++) for (let j = i + 1; j < l.length; j++) test(l[i]!, l[j]!); for (const p of big) for (let q = 0; q < N; q++) if (q !== p) test(p, q);
    if (ground !== null) for (let p = 0; p < own; p++) { const b = bodies[bodyOf[p]!]!; if (b.im && !b.asleep && centre[p * 3 + 1]! - pieces[p]!.radius < ground + MARGIN + ahead[p]!) onGround(p); }
    // A sleeping body wakes when something moving touches it.
    for (const c of live) { const A = bodies[c.a]!; const B = c.b >= 0 ? bodies[c.b]! : null; if (!B) continue; const quick = (b: Body) => Math.hypot(...(b.v as unknown as number[])) + 0.3 * Math.hypot(...(b.w as unknown as number[])) > 0.35; if (A.asleep && quick(B)) { A.asleep = false; A.still = 0; } if (B.asleep && quick(A)) { B.asleep = false; B.still = 0; } }
    const saved = bodies.map((b) => b.im); for (const b of bodies) if (b.asleep) b.im = 0;
    prepare();
    for (let s = 0; s < SUB; s++) { for (const b of bodies) if (b.im) { b.v[1]! -= G * h; const turn = Math.hypot(b.w[0]!, b.w[1]!, b.w[2]!); const damp = Math.min(1 - h * 0.12, 90 / Math.max(1, turn)); for (let i = 0; i < 3; i++) b.w[i]! *= damp; } level(); solve(false, true); solve(true, false); for (const b of bodies) drift(b); solve(false, false); }
    bounce(); bodies.forEach((b, i) => { b.im = saved[i]!; });
    // What the contacts did: hard hits break bonds, and are reported for sound and dust.
    const hitBy = new Float64Array(N);
    for (const c of live) { let j = 0; let sep = 0; for (let i = 0; i < c.n; i++) { j += c.pts[i * S + 15]!; } const pa = c.key >= N * N ? c.key - N * N : Math.floor(c.key / N); const pb = c.key >= N * N ? -1 : c.key % N; const fast = Math.min(0, ...Array.from({ length: c.n }, (_, i) => c.pts[i * S + 13]!)); const mover = pb >= 0 && (pa >= firstMover ? pb : pb >= firstMover ? pa : -1); if (mover !== false && mover >= 0 && mover < own && !bodies[bodyOf[mover]!]!.im && !fixed[mover] && fast < -0.2 && c.pts.some((v, i) => i % S === 6 && v < 0.01 - fast * dt)) { let area = 0; for (const l of links[mover]!) if (bonds[l]!.live) area += bonds[l]!.area; hitBy[mover]! += mats[mover]!.strength * area * h * (1.01 + (fast * fast) / 12); events.push({ t: shown, kind: 'hit', at: toWorld(bodies[bodyOf[mover]!]!, pieces[mover]!.centre), velocity: [...bodies[bodyOf[pa >= firstMover ? pa : pb]!]!.v] as [number, number, number], size: pieces[mover]!.volume * mats[mover]!.density * -fast }); }
      if (fast < -0.6) { hitBy[pa]! += j; if (pb >= 0) hitBy[pb]! += j; if (j > 4 && fast < -1.2) { const A = bodies[c.a]!; arms(c, 0, A, c.b >= 0 ? bodies[c.b]! : null); events.push({ t: shown, kind: 'hit', at: [A.pos[0]! + arm[0]!, A.pos[1]! + arm[1]!, A.pos[2]! + arm[2]!], velocity: [A.v[0]!, A.v[1]!, A.v[2]!], size: j }); } } for (let i = 0; i < c.n; i++) { const A = bodies[c.a]!; const B = c.b >= 0 ? bodies[c.b]! : null; arms(c, i * S, A, B); sep = Math.min(sep, c.pts[i * S + 6]! + ((B ? B.pos[0]! + arm[3]! : arm[3]!) - A.pos[0]! - arm[0]!) * c.nx + ((B ? B.pos[1]! + arm[4]! : arm[4]!) - A.pos[1]! - arm[1]!) * c.ny + ((B ? B.pos[2]! + arm[5]! : arm[5]!) - A.pos[2]! - arm[2]!) * c.nz); } if (c.b < 0 || bodies[c.b]!.mover < 0) deepest = Math.min(deepest, sep); }
    for (let p = 0; p < own; p++) { if (!hitBy[p]) continue; let area = 0; for (const l of links[p]!) if (bonds[l]!.live) area += bonds[l]!.area; if (!area) continue; const pressure = hitBy[p]! / h / area; if (pressure > mats[p]!.strength) { const over = pressure / mats[p]!.strength; const wave = [p]; const done = new Set(wave); let left = Math.min(4, Math.log2(over) / 1.6); for (let ring = 0; left > 0 && ring < 4; ring++, left--) { const more: number[] = []; for (const q of wave) for (const l of links[q]!) { const b = bonds[l]!; if (!b.live) continue; const to = b.a === q ? b.b : b.a; if (ring === 0 || noise3(l * 1.7, ring, 3) < left * 0.6) snap(l, shown); if (!done.has(to)) { done.add(to); more.push(to); } } wave.splice(0, wave.length, ...more); } } }
    if (dirty.size) { split(); settle = true; }
    if (collapse && settle && step % 2 === 0) { const before = broken; for (let k = 0; k < bodies.length; k++) { const b = bodies[k]!; if (b.im === 0 && b.mover < 0 && b.list.length > 1 && !b.asleep) weigh(b, shown); } if (dirty.size) split(); settle = broken !== before; }
    for (const b of bodies) { if (!b.im || b.asleep) continue; const e = Math.hypot(b.v[0]!, b.v[1]!, b.v[2]!) + 0.3 * Math.hypot(b.w[0]!, b.w[1]!, b.w[2]!); b.still = e < 0.09 ? b.still + dt : 0; if (b.still > 0.4) { b.asleep = true; b.v.fill(0); b.w.fill(0); } }
  }
  while (next < o.frames) record(next++);
  return { frames: o.frames, fps, pieces: pieces.slice(0, own), solidOf: new Int32Array(solidOf.slice(0, own)), poses, events, ground, freed, stats: { bodies: bodies.length - (N - own), brokenBonds: broken, bonds: bonds.length, deepest: -deepest, ms: performance.now() - began } };
}

// ---------------------------------------------------------------------------------------------- view

export interface BrokenLook { color?: THREE.ColorRepresentation; inside?: THREE.ColorRepresentation; roughness?: number; metalness?: number; /** Outer pattern: brick courses need the wall in the XY plane. */ pattern?: 'plain' | 'brick'; /** Pebbles in the broken faces, metres. */ grain?: number; opacity?: number }

/** All pieces in one draw call per solid. `update` takes fractional frames, so motion blur is right. */
export function brokenMesh(bake: DestroyBake, looks: BrokenLook | BrokenLook[] = {}): { object: THREE.Group; update(frame: number): void } {
  const object = new THREE.Group(); object.name = 'broken'; const list = Array.isArray(looks) ? looks : [looks]; const solids = Math.max(...bake.solidOf) + 1; const own = bake.pieces.length; const parts: Array<{ mesh: THREE.BatchedMesh; ids: number[] }> = []; const now = { value: 0 };
  for (let s = 0; s < solids; s++) {
    const l = list[Math.min(s, list.length - 1)]!; const ids = [...bake.pieces.keys()].filter((p) => bake.solidOf[p] === s); const verts = ids.reduce((n, p) => n + bake.pieces[p]!.geometry.getAttribute('position').count, 0); const own_ = { uIn: { value: new THREE.Color(l.inside ?? 0x8d8780) }, uGrain: { value: l.grain ?? ((l.opacity ?? 1) < 1 ? 0 : 0.018) }, uBrick: { value: l.pattern === 'brick' ? 1 : 0 }, uNow: now };
    const mat = new THREE.MeshStandardMaterial({ color: l.color ?? 0xa8a29a, roughness: l.roughness ?? 0.9, metalness: l.metalness ?? 0, transparent: (l.opacity ?? 1) < 1, opacity: l.opacity ?? 1 });
    mat.onBeforeCompile = (sh) => {
      Object.assign(sh.uniforms, own_); sh.vertexShader = sh.vertexShader.replace('#include <common>', '#include <common>\nattribute float aInner, aFree; uniform float uNow; varying float vInner; varying vec3 vRest; varying vec3 vRestN; varying mat3 vRestM;').replace('#include <begin_vertex>', '#include <begin_vertex>\nif (aFree > uNow) transformed = vec3(0.0); vInner = aInner; vRest = position; vRestN = normal; vRestM = normalMatrix;\n#ifdef USE_BATCHING\nvRestM = normalMatrix * mat3(batchingMatrix);\n#endif');
      sh.fragmentShader = sh.fragmentShader.replace('#include <common>', `#include <common>
varying float vInner; varying vec3 vRest, vRestN; varying mat3 vRestM; uniform vec3 uIn; uniform float uGrain, uBrick;
float dh(vec3 p) { p = fract(p * 0.1031); p += dot(p, p.zyx + 31.32); return fract((p.x + p.y) * p.z); }
float dn(vec3 p) { vec3 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(mix(dh(i), dh(i + vec3(1, 0, 0)), f.x), mix(dh(i + vec3(0, 1, 0)), dh(i + vec3(1, 1, 0)), f.x), f.y), mix(mix(dh(i + vec3(0, 0, 1)), dh(i + vec3(1, 0, 1)), f.x), mix(dh(i + vec3(0, 1, 1)), dh(i + vec3(1, 1, 1)), f.x), f.y), f.z); }
float df(vec3 p) { return dn(p) * 0.5 + dn(p * 2.1 + 3.0) * 0.27 + dn(p * 4.3 + 7.0) * 0.15 + dn(p * 8.9) * 0.08; }
vec2 pebble(vec3 p) { vec3 i = floor(p), f = fract(p); float a = 9.0, id = 0.0; for (int z = -1; z <= 1; z++) for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) { vec3 c = vec3(x, y, z); float h = dh(i + c); vec3 o = vec3(h, dh(i + c + 17.0), dh(i + c + 31.0)); float d = length(c + o - f) / (0.35 + 0.65 * h); if (d < a) { a = d; id = h; } } return vec2(a, id); }
/** x: mortar, y: which brick. */
vec2 bricks(vec2 p) { vec2 q = p / vec2(0.225, 0.075); q.x += 0.5 * mod(floor(q.y), 2.0); vec2 f = fract(q), e = min(f, 1.0 - f) * vec2(0.225, 0.075); return vec2(1.0 - smoothstep(0.004, 0.0065, min(e.x, e.y) + 0.0015 * (dn(vec3(p * 90.0, 1.0)) - 0.5)), dh(vec3(floor(q), 3.0))); }
float relief(vec3 p) { if (uGrain <= 0.0) return 0.0; float k = 1.0 / uGrain; if (vInner > 0.5) { vec2 g = pebble(p * k); return uGrain * (0.55 * smoothstep(0.75, 0.2, g.x) * step(0.45, g.y) + 0.9 * df(p * k * 0.6)); } float r = 0.0012 * df(p * 60.0); if (uBrick > 0.5) r -= 0.005 * bricks(abs(vRestN.z) > 0.5 ? p.xy : p.zy).x; return r; }`)
        .replace('#include <color_fragment>', `#include <color_fragment>
if (uGrain <= 0.0) { if (vInner > 0.5) { diffuseColor.rgb = uIn; diffuseColor.a = min(1.0, diffuseColor.a * 2.2); } } else { float k = 1.0 / uGrain; if (vInner > 0.5) { vec2 g = pebble(vRest * k); vec3 stone = uIn * (0.65 + 0.8 * fract(g.y * 7.3)) * mix(vec3(1.06, 1.0, 0.92), vec3(0.94, 1.0, 1.08), fract(g.y * 13.7)); float in_ = smoothstep(0.8, 0.6, g.x) * step(0.45, g.y); diffuseColor.rgb = mix(uIn * (0.62 + 0.75 * df(vRest * k * 0.8)), stone, in_ * 0.7); if (uBrick > 0.5) diffuseColor.rgb = mix(diffuse * (0.7 + 0.7 * df(vRest * 50.0)), diffuseColor.rgb, 0.3 + 0.5 * bricks(vRest.xy).x); }
  else { diffuseColor.rgb *= 0.78 + 0.44 * df(vRest * 3.1); diffuseColor.rgb *= 0.9 + 0.2 * df(vRest * 41.0); if (uBrick > 0.5) { vec2 b = bricks(abs(vRestN.z) > 0.5 ? vRest.xy : vRest.zy); diffuseColor.rgb = mix(diffuseColor.rgb * (0.62 + 0.75 * b.y) * mix(vec3(1.0), vec3(1.1, 0.92, 0.8), fract(b.y * 9.1)), vec3(0.42, 0.4, 0.37) * (0.8 + 0.3 * df(vRest * 30.0)), b.x); } } }`)
        .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
{ vec3 px = dFdx(-vViewPosition), py = dFdy(-vViewPosition); vec3 rx = dFdx(vRest), ry = dFdy(vRest); float h0 = relief(vRest), hx = relief(vRest + rx) - h0, hy = relief(vRest + ry) - h0; vec3 r1 = cross(py, normal), r2 = cross(normal, px); float det = dot(px, r1); vec3 bent = abs(det) * normal - sign(det) * (hx * r1 + hy * r2); if (dot(bent, bent) > 1e-20) normal = normalize(bent); }`);
    };
    mat.customProgramCacheKey = () => 'broken-solid'; const mesh = new THREE.BatchedMesh(ids.length, verts, 1, mat); mesh.name = `solid_${s}`; mesh.receiveShadow = true; mesh.castShadow = (l.opacity ?? 1) > 0.6; mesh.frustumCulled = false; mesh.perObjectFrustumCulled = false; mesh.sortObjects = false; for (const p of ids) { const g = bake.pieces[p]!.geometry.clone(); const a = g.getAttribute('aInner'); const free = new Float32Array(a.count); for (let i = 0; i < a.count; i++) { const m = a.getX(i); const t = m >= 1 ? bake.freed[p]!.get(m - 1) : m > 0 ? 0 : -1; free[i] = t === undefined ? 0 : Math.min(1e6, t); a.setX(i, m > 0 ? 1 : 0); } g.setAttribute('aFree', new THREE.BufferAttribute(free, 1)); mesh.addInstance(mesh.addGeometry(g)); } object.add(mesh); parts.push({ mesh, ids });
  }
  const m = new THREE.Matrix4(); const [a, b, one] = [V(), V(), V(1, 1, 1)]; const q = new THREE.Quaternion(); const q2 = new THREE.Quaternion();
  const update = (frame: number) => { const f = Math.max(0, Math.min(bake.frames - 1, frame)); now.value = f / bake.fps; const i = Math.min(bake.frames - 2, Math.floor(f)); const k = bake.frames > 1 ? f - i : 0; const P = bake.poses; for (const { mesh, ids } of parts) ids.forEach((p, n) => { const x = (Math.max(0, i) * own + p) * 7; const y = bake.frames > 1 ? x + own * 7 : x; a.fromArray(P, x); b.fromArray(P, y); q.fromArray(P, x + 3); q2.fromArray(P, y + 3); // turn about the piece, not about the origin
      const c = bake.pieces[p]!.centre; a.add(c.clone().applyQuaternion(q)); b.add(c.clone().applyQuaternion(q2)); a.lerp(b, k); q.slerp(q2, k); a.sub(c.clone().applyQuaternion(q)); mesh.setMatrixAt(n, m.compose(a, q, one)); }); };
  update(0); return { object, update };
}

/** Small fragments thrown from every crack: too small for the physics, too visible to leave out. */
export function chips(bake: DestroyBake, o: { perSquareMetre?: number; size?: [number, number]; color?: THREE.ColorRepresentation; max?: number; seed?: number } = {}): { object: THREE.InstancedMesh; update(frame: number): void } {
  const r = rng((o.seed ?? 1) * 19 + 5); const [lo, hi] = o.size ?? [0.004, 0.035]; const list: Array<{ t: number; p: THREE.Vector3; v: THREE.Vector3; s: number; w: THREE.Vector3 }> = []; const max = o.max ?? 6000; const ev = bake.events.filter((e) => e.kind === 'break'); const total = ev.reduce((s, e) => s + e.size, 0) || 1; const per = Math.min(o.perSquareMetre ?? 260, max / total);
  for (const e of ev) { const n = Math.floor(e.size * per + r()); const spread = Math.sqrt(e.size) * 0.5; for (let k = 0; k < n; k++) { const s = (lo ** -2 + r() * (hi ** -2 - lo ** -2)) ** -0.5; const d = V(r() - 0.5, r() - 0.3, r() - 0.5).normalize(); const speed = Math.hypot(...e.velocity); list.push({ t: e.t + r() * 0.05, p: V(...e.at).add(V(r() - 0.5, r() - 0.5, r() - 0.5).multiplyScalar(spread)), v: V(...e.velocity).multiplyScalar(0.6 + 0.6 * r()).addScaledVector(d, (0.5 + speed * 0.45) * (0.3 + r())), s, w: V(r() - 0.5, r() - 0.5, r() - 0.5).multiplyScalar(24) }); } }
  const g = new THREE.DodecahedronGeometry(1, 0); const p = g.getAttribute('position'); for (let i = 0; i < p.count; i++) p.setXYZ(i, p.getX(i) * (0.75 + 0.5 * noise3(p.getX(i) * 9, p.getY(i) * 9, 1)), p.getY(i) * 0.6, p.getZ(i) * (0.75 + 0.5 * noise3(p.getY(i) * 9, p.getZ(i) * 9, 4))); g.computeVertexNormals();
  const object = new THREE.InstancedMesh(g, new THREE.MeshStandardMaterial({ color: o.color ?? 0x8d8780, roughness: 0.95 }), Math.max(1, list.length)); object.name = 'chips'; object.castShadow = object.receiveShadow = true; object.frustumCulled = false; const m = new THREE.Matrix4(); const q = new THREE.Quaternion(); const e = new THREE.Euler(); const at = V(); const sc = V(); list.forEach((c, i) => { const k = 0.7 + 0.5 * noise3(i * 1.3, 0, 0); object.setColorAt(i, new THREE.Color(k, k, k)); });
  const update = (frame: number) => { const t = frame / bake.fps; list.forEach((c, i) => {
    let left = t - c.t; if (left < 0) { m.makeScale(0, 0, 0); object.setMatrixAt(i, m); return; } at.copy(c.p); let [vx, vy, vz] = [c.v.x, c.v.y, c.v.z]; const floor = (bake.ground ?? -1e6) + c.s * 0.5; let turn = left;
    for (let b = 0; b < 4 && left > 0; b++) { const fall = at.y > floor ? (vy + Math.sqrt(Math.max(0, vy * vy + 19.62 * (at.y - floor)))) / 9.81 : vy > 0 ? (2 * vy) / 9.81 : 0; const d = Math.min(left, fall); at.x += vx * d; at.z += vz * d; at.y += vy * d - 4.905 * d * d; left -= d; if (left > 0) { at.y = floor; vy = Math.abs(vy - 9.81 * d) * 0.28; vx *= 0.55; vz *= 0.55; if (vy < 0.25 || b === 3) { turn -= left; break; } } }
    m.compose(at, q.setFromEuler(e.set(c.w.x * turn, c.w.y * turn, c.w.z * turn)), sc.setScalar(c.s)); object.setMatrixAt(i, m); }); object.instanceMatrix.needsUpdate = true; };
  update(0); return { object, update };
}

/**
 * Dust from cracks and landings: soft lit puffs that grow, slow down and thin out. Each sample of a frame
 * sees every puff at a slightly different depth, so its cut against walls averages into a soft edge.
 */
export function dust(bake: Pick<DestroyBake, 'events' | 'ground' | 'fps'>, o: { color?: THREE.ColorRepresentation; amount?: number; size?: number; life?: number; sun?: THREE.Vector3; sunColor?: THREE.ColorRepresentation; sky?: THREE.ColorRepresentation; max?: number; seed?: number; /** Draw puffs out along their motion: 0 for dust, 2 to 5 for wind-torn spray. */ stretch?: number; /** How fast puffs grow, and fall (m/s^2). Dust: 3.2 and 0. Spray: 0.8 and 5. */ grow?: number; fall?: number; opacity?: number } = {}): { object: THREE.Mesh; update(frame: number): void; puffs: number } {
  const r = rng((o.seed ?? 1) * 23 + 7); const at: number[] = []; const vel: number[] = []; const misc: number[] = []; const max = o.max ?? 700; const size = o.size ?? 1; const weight = (e: SimEvent) => (e.kind === 'break' ? Math.sqrt(e.size) * 1.2 : Math.min(2, Math.sqrt(e.size) * 0.012)); const total = bake.events.reduce((s, e) => s + weight(e), 0) || 1; const per = Math.min(5 * (o.amount ?? 1), max / total);
  for (const e of bake.events) { const n = Math.floor(weight(e) * per + r()); for (let k = 0; k < n; k++) { at.push(...e.at); const low = e.kind === 'hit' ? 1 : 0; vel.push(e.velocity[0] * 0.35 + (r() - 0.5) * (1.2 + low * 1.6), Math.max(0, e.velocity[1] * 0.2) + 0.15 + r() * 0.5, e.velocity[2] * 0.35 + (r() - 0.5) * (1.2 + low * 1.6), e.t); misc.push((0.12 + 0.35 * r()) * size, (o.life ?? 3.2) * (0.6 + 0.8 * r()), r() * 100, r() * 6.28); } }
  const g = new THREE.InstancedBufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], 3)); g.setIndex([0, 1, 2, 0, 2, 3]); g.setAttribute('aAt', new THREE.InstancedBufferAttribute(new Float32Array(at), 3)); g.setAttribute('aVel', new THREE.InstancedBufferAttribute(new Float32Array(vel), 4)); g.setAttribute('aMisc', new THREE.InstancedBufferAttribute(new Float32Array(misc), 4)); g.instanceCount = at.length / 3;
  const mat = new THREE.ShaderMaterial({ transparent: true, depthWrite: false, uniforms: { uT: { value: 0 }, uFloor: { value: bake.ground ?? -1e6 }, uLong: { value: o.stretch ?? 0 }, uGrow: { value: new THREE.Vector3(o.grow ?? 3.2, o.fall ?? 0, o.opacity ?? 0.42) }, uC: { value: new THREE.Color(o.color ?? 0xb0a596) }, uSun: { value: (o.sun ?? V(0.5, 0.8, 0.3)).clone().normalize() }, uSunC: { value: new THREE.Color(o.sunColor ?? 0xffffff) }, uSky: { value: new THREE.Color(o.sky ?? 0x4a5566) } },
    vertexShader: /* glsl */ `attribute vec3 aAt; attribute vec4 aVel, aMisc; uniform float uT, uFloor, uLong; uniform vec3 uGrow; varying vec2 vP; varying float vA, vS, vH; varying vec3 vC; varying vec3 vR, vU;
void main() { float a = uT - aVel.w, k = a / aMisc.y; vP = position.xy; vS = aMisc.z; vA = a < 0.0 || k > 1.0 ? 0.0 : smoothstep(0.0, 0.06, k) * pow(1.0 - k, 1.6); float size = aMisc.x * (1.0 + uGrow.x * sqrt(max(a, 0.0))); vec3 c = aAt + aVel.xyz * (1.0 - exp(-max(a, 0.0) * 1.7)) / 1.7; c.y -= 0.5 * uGrow.y * a * a; c.y = max(c.y, uFloor + size * 0.45); vec3 right = vec3(viewMatrix[0][0], viewMatrix[1][0], viewMatrix[2][0]), up = vec3(viewMatrix[0][1], viewMatrix[1][1], viewMatrix[2][1]); if (uLong > 0.0) { vec2 m = vec2(dot(aVel.xyz, right), dot(aVel.xyz, up)); float l = length(m); if (l > 1e-3) { m /= l; vec3 r2 = right * m.x + up * m.y; up = up * m.x - right * m.y; right = r2 * (1.0 + uLong * min(1.0, l * 0.12)); } } vR = normalize(right); vU = normalize(up); vC = c; float jit = fract(sin(dot(vec2(aMisc.z, uT * 61.7), vec2(12.9898, 78.233))) * 43758.5453) * 2.0 - 1.0; vec3 w = c + (right * position.x + up * position.y) * size + normalize(cameraPosition - c) * size * (0.25 + 0.95 * jit); vH = (w.y - uFloor) / (size * 0.7); if (vA <= 0.0) w = c; gl_Position = projectionMatrix * viewMatrix * vec4(w, 1.0); }`,
    fragmentShader: /* glsl */ `precision highp float; uniform vec3 uC, uSun, uSunC, uSky, uGrow; uniform float uT; varying vec2 vP; varying float vA, vS, vH; varying vec3 vR, vU;
float h(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); } float n(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); } float fb(vec2 p) { return n(p) * 0.5 + n(p * 2.1 + 5.0) * 0.27 + n(p * 4.3 + 9.0) * 0.15 + n(p * 8.7) * 0.08; }
void main() { vec2 q = vP * 1.6 + vS; float f = fb(q + 0.8 * fb(q * 1.3 + uT * 0.12)); float r = length(vP); float d = smoothstep(1.0, 0.15, r + (f - 0.5) * 1.1) * smoothstep(1.0, 0.8, r) * smoothstep(0.0, 1.0, vH); if (d * vA < 0.003) discard; vec2 e = vec2(0.06, 0.0); vec2 gr = vec2(fb(q + e.xy) - f, fb(q + e.yx) - f) / 0.06; vec3 nrm = normalize(vR * (vP.x * 0.8 - gr.x * 0.7) + vU * (vP.y * 0.8 - gr.y * 0.7) + cross(vR, vU) * sqrt(max(0.05, 1.0 - r * r))); float lit = 0.35 + 0.65 * max(0.0, 0.35 + 0.65 * dot(nrm, uSun)); gl_FragColor = vec4(uC * (uSunC * lit * 0.36 + uSky * 0.2), d * vA * uGrow.z); }` });
  const object = new THREE.Mesh(g, mat); object.name = 'dust'; object.frustumCulled = false; object.renderOrder = 20; object.userData.kinemaVfx = { group: 'destruction', layer: 'dust' }; return { object, puffs: g.instanceCount, update(f) { mat.uniforms.uT!.value = f / bake.fps; } };
}
