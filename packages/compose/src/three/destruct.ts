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
import { runBodies } from './bodies.ts';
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
  const began = performance.now(); const fps = o.fps ?? 24; const G = o.gravity ?? 9.81; const ground = o.ground === undefined ? 0 : o.ground; const rate = o.rate ?? 1; const perSec = o.steps ?? 120;
  // Pieces in world rest space. A body maps rest space to the world: x = R (p - com) + pos.
  const pieces: Piece[] = []; const solidOf: number[] = []; const mats: Array<{ density: number; strength: number; friction: number; bounce: number }> = []; const fixed: boolean[] = []; const bonds: Array<Bond & { strength: number; base: number }> = []; const freed: Array<Map<number, number>> = []; const start: Array<{ v: THREE.Vector3; w: THREE.Vector3 }> = [];
  const place = (p: Piece, q: THREE.Quaternion, t: THREE.Vector3): Piece => { const m = new THREE.Matrix4().compose(t, q, V(1, 1, 1)); const v = V(); const pts = new Float64Array(p.points.length); for (let i = 0; i < pts.length; i += 3) { v.set(p.points[i]!, p.points[i + 1]!, p.points[i + 2]!).applyMatrix4(m); pts.set([v.x, v.y, v.z], i); } const pl = new Float64Array(p.planes.length); for (let i = 0; i < pl.length; i += 4) { v.set(p.planes[i]!, p.planes[i + 1]!, p.planes[i + 2]!).applyQuaternion(q); pl.set([v.x, v.y, v.z, p.planes[i + 3]! + v.dot(t)], i); } return { geometry: p.geometry.clone().applyMatrix4(m), centre: p.centre.clone().applyMatrix4(m), volume: p.volume, points: pts, planes: pl, radius: p.radius }; };
  o.solids.forEach((s, k) => {
    const q = s.rotation ?? new THREE.Quaternion(); const t = s.position ?? V(); const base = pieces.length; const m = typeof s.material === 'object' ? s.material : SOLIDS[s.material ?? 'concrete']; start.push({ v: s.velocity ?? V(), w: s.spin ?? V() });
    for (const p of s.fracture.pieces) { pieces.push(place(p, q, t)); solidOf.push(k); mats.push(m); fixed.push(s.anchored?.(p.centre, p) ?? false); }
    for (const b of s.fracture.bonds) bonds.push({ ...b, a: b.a + base, b: b.b + base, at: b.at.clone().applyQuaternion(q).add(t), normal: b.normal.clone().applyQuaternion(q), strength: m.strength, base });
  });
  const own = pieces.length; for (let p = 0; p < own; p++) freed.push(new Map()); const hard = { density: 7800, strength: Infinity, friction: 0.5, bounce: 0.1 };
  const convex = (g: THREE.BufferGeometry): Piece => { const f = g.index ? g.toNonIndexed() : g; const s = hull(f)!; const c = V(); for (let i = 0; i < s.points.length; i += 3) c.add(V(s.points[i], s.points[i + 1], s.points[i + 2])); c.divideScalar(s.points.length / 3); let radius = 0; for (let i = 0; i < s.points.length; i += 3) radius = Math.max(radius, c.distanceTo(V(s.points[i], s.points[i + 1], s.points[i + 2]))); return { geometry: f, centre: c, volume: 1, ...s, radius }; };
  const movers = o.movers ?? []; for (const g of [...(o.statics ?? []), ...movers.map((m) => m.geometry)]) { pieces.push(convex(g)); mats.push(hard); fixed.push(true); solidOf.push(-1); } const firstMover = own + (o.statics?.length ?? 0); const N = pieces.length;

  // The movement itself is worked out in crates/kinema-bodies (rigid.rs); everything goes there as one row of numbers.
  const total = Math.ceil(((o.frames - 1) / fps) * rate * perSec) + 1; const rows = total + 2; const blasts = o.blasts ?? []; const size = 16 + pieces.reduce((n, p) => n + 13 + p.points.length + p.planes.length, 0) + start.length * 6 + bonds.length * 10 + blasts.length * 7 + movers.length * rows * 7; const row = new Float64Array(size); let at = 0; const put = (...v: number[]) => { row.set(v, at); at += v.length; };
  put(N, own, start.length, bonds.length, blasts.length, firstMover, o.frames, fps, rate, perSec, G, ground === null ? 0 : 1, ground ?? 0, (o.collapse ?? true) ? 1 : 0, rows, 0);
  pieces.forEach((p, i) => { const m = mats[i]!; put(solidOf[i]!, fixed[i] ? 1 : 0, m.density, m.strength, m.friction, m.bounce, p.centre.x, p.centre.y, p.centre.z, p.volume, p.radius, p.points.length / 3, p.planes.length / 4); });
  for (const p of pieces) { row.set(p.points, at); at += p.points.length; row.set(p.planes, at); at += p.planes.length; }
  for (const s of start) put(...s.v.toArray(), ...s.w.toArray()); for (const b of bonds) put(b.a, b.b, b.area, ...b.at.toArray(), ...b.normal.toArray(), b.strength); for (const b of blasts) put(b.t, ...b.at.toArray(), b.radius, b.speed, b.up ?? 0);
  const [mp, mq] = [V(), new THREE.Quaternion()]; for (let s = 0; s < rows; s++) for (const m of movers) { mp.set(0, 0, 0); mq.identity(); m.pose(s / perSec / rate, mp, mq); put(mp.x, mp.y, mp.z, mq.x, mq.y, mq.z, mq.w); }
  const out = runBodies(row, bonds.length); const events: SimEvent[] = []; for (let i = 0; i < out.events.length; i += 9) { const e = out.events; events.push({ t: e[i]!, kind: e[i + 1] ? 'hit' : 'break', at: [e[i + 2]!, e[i + 3]!, e[i + 4]!], velocity: [e[i + 5]!, e[i + 6]!, e[i + 7]!], size: e[i + 8]! }); }
  bonds.forEach((b, i) => { freed[b.a]!.set(b.b - b.base, out.until[i]!); freed[b.b]!.set(b.a - b.base, out.until[i]!); });
  return { frames: o.frames, fps, pieces: pieces.slice(0, own), solidOf: new Int32Array(solidOf.slice(0, own)), poses: out.poses.slice(), events, ground, freed, stats: { bodies: out.counts[2]!, brokenBonds: out.counts[1]!, bonds: bonds.length, deepest: out.counts[3]!, ms: performance.now() - began } };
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
