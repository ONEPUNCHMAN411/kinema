/** Cuts a surface given by numbers into triangles about as large as a pixel where it is seen, and larger where it is not. */
import * as THREE from 'three';

export interface Eye { at: THREE.Vector3; pixel: number; cone?: THREE.Frustum }
export interface Sheet {
  /** Where the point (u, v) lies, without the finest detail; writes three numbers. */
  place(u: number, v: number, out: Float64Array): void;
  /** The point as it is drawn. The same as `place` when left out. */
  finish?(u: number, v: number, out: Float64Array): void;
  /** Squares to start from. */
  start: [number, number]; from?: [number, number]; to?: [number, number];
  /** A place where the sheet cannot be seen: under ground, in deep water. */
  buried?(u: number, v: number): boolean;
  /** Squares that are left out. */
  skip?(u0: number, v0: number, u1: number, v1: number): boolean;
}
/** `px`: longest edge in pixels. `least`: no edge is cut below this many metres. */
export function dice(s: Sheet, eye: Eye | null, o0: { px?: number; least?: number; most?: number; unseen?: number } = {}): { points: Float32Array; uv: Float64Array; faces: Uint32Array } {
  // A coarse trial tells how many triangles there will be; too many, and all of them get larger together.
  let o = o0; if (eye) { const px = o.px ?? 2; const most = o.most ?? 1_500_000; const n = (cut(s, eye, { ...o, px: px * 5, most: 200_000 }, true).faces.length / 3) * 21; if (n > most) o = { ...o, px: px * Math.sqrt(n / most) }; } return cut(s, eye, o, false);
}
function cut(s: Sheet, eye: Eye | null, o: { px?: number; least?: number; most?: number; unseen?: number }, trial: boolean): { points: Float32Array; uv: Float64Array; faces: Uint32Array } {
  const [nu, nv] = s.start; const [u0, v0] = s.from ?? [0, 0]; const [u1, v1] = s.to ?? [1, 1]; const most = o.most ?? 1_500_000; const px = (o.px ?? 2) * (eye?.pixel ?? 0); const least = o.least ?? 0.004; const unseen = o.unseen ?? 12;
  let room = 1 << 16; let P = new Float64Array(room * 3); let U = new Float64Array(room * 2); let n = 0; const w = new Float64Array(3);
  const add = (u: number, v: number) => { if (n === room) { room *= 2; const a = new Float64Array(room * 3); a.set(P); P = a; const b = new Float64Array(room * 2); b.set(U); U = b; } s.place(u, v, w); P[n * 3] = w[0]!; P[n * 3 + 1] = w[1]!; P[n * 3 + 2] = w[2]!; U[n * 2] = u; U[n * 2 + 1] = v; return n++; };
  for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) add(u0 + ((u1 - u0) * i) / nu, v0 + ((v1 - v0) * j) / nv);
  let T = new Uint32Array(nu * nv * 6); let m = 0; for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) { const a = j * (nu + 1) + i; if (s.skip?.(U[a * 2]!, U[a * 2 + 1]!, U[(a + nu + 2) * 2]!, U[(a + nu + 2) * 2 + 1]!)) continue; const t = (i + j) & 1 ? [a, a + nu + 1, a + 1, a + 1, a + nu + 1, a + nu + 2] : [a, a + nu + 1, a + nu + 2, a, a + nu + 2, a + 1]; T.set(t, m); m += 6; } T = T.slice(0, m);
  const planes = eye?.cone?.planes.map((p) => [p.normal.x, p.normal.y, p.normal.z, p.constant] as const) ?? []; const [ex, ey, ez] = eye ? [eye.at.x, eye.at.y, eye.at.z] : [0, 0, 0];
  const long = (a: number, b: number): boolean => {
    const [ax, ay, az] = [P[a * 3]!, P[a * 3 + 1]!, P[a * 3 + 2]!]; const x = P[b * 3]! - ax; const y = P[b * 3 + 1]! - ay; const z = P[b * 3 + 2]! - az; const l = x * x + y * y + z * z; if (l < least * least) return false; if (!eye) return false;
    const [qx, qy, qz] = [ex - ax, ey - ay, ez - az]; const t = Math.min(1, Math.max(0, (qx * x + qy * y + qz * z) / l)); const d = (qx - t * x) ** 2 + (qy - t * y) ** 2 + (qz - t * z) ** 2; let k = px; const g = qx * x + qy * y + qz * z - l / 2; const seen = l - (0.88 * g * g) / Math.max(1e-9, (qx - x / 2) ** 2 + (qy - y / 2) ** 2 + (qz - z / 2) ** 2); // as long as it looks: edges that point away from the eye may be longer
    // An edge no part of which is in the picture may be long: only its shadow and mirror image are seen.
    if (l < d) { const r = Math.sqrt(l); for (const p of planes) if (p[0] * (ax + x / 2) + p[1] * (ay + y / 2) + p[2] * (az + z / 2) + p[3] < -r) { k = px * unseen; break; } }
    if (seen <= k * k * d) return false; if (s.buried && l < 40000 && s.buried((U[a * 2]! + U[b * 2]!) / 2, (U[a * 2 + 1]! + U[b * 2 + 1]!) / 2)) return seen > 900 * k * k * d; return true;
  };
  // One table of cut edges for every round; an edge is cut the same way from both sides, so nothing opens.
  let size = 1 << 17; let keyA = new Int32Array(size); let keyB = new Int32Array(size); let val = new Int32Array(size); let used = 0;
  const put = (a: number, b: number, v: number) => { let h = (Math.imul(a, 0x9e3779b1) ^ Math.imul(b, 0x85ebca77)) >>> 0; h = (h ^ (h >>> 15)) & (size - 1); while (keyA[h]! >= 0) h = (h + 1) & (size - 1); keyA[h] = a; keyB[h] = b; val[h] = v; used++; };
  const mid = (p: number, q: number): number => {
    const [a, b] = p < q ? [p, q] : [q, p]; let h = (Math.imul(a, 0x9e3779b1) ^ Math.imul(b, 0x85ebca77)) >>> 0; h = (h ^ (h >>> 15)) & (size - 1); while (keyA[h]! >= 0) { if (keyA[h] === a && keyB[h] === b) return val[h]!; h = (h + 1) & (size - 1); }
    const v = long(a, b) ? add((U[a * 2]! + U[b * 2]!) / 2, (U[a * 2 + 1]! + U[b * 2 + 1]!) / 2) : -1; if (v < 0) return -1; keyA[h] = a; keyB[h] = b; val[h] = v; used++;
    if (used > size * 0.6) { const [ka, kb, vv] = [keyA, keyB, val]; size *= 2; keyA = new Int32Array(size).fill(-1); keyB = new Int32Array(size); val = new Int32Array(size); used = 0; for (let i = 0; i < ka.length; i++) if (ka[i]! >= 0) put(ka[i]!, kb[i]!, vv[i]!); } return v;
  };
  // Triangles that are done are laid aside; only the others are looked at again.
  let done = new Uint32Array(1 << 18); let k = 0; const keep = (a: number, b: number, c: number) => { if (k + 3 > done.length) { const d = new Uint32Array(done.length * 2); d.set(done); done = d; } done[k++] = a; done[k++] = b; done[k++] = c; };
  for (let round = 0; T.length && round < 26; round++) {
    keyA.fill(-1); used = 0; const last = (k + T.length) / 3 > most * 1.6 || round === 25; const out = new Uint32Array(T.length * 4); let e = 0; const push = (a: number, b: number, c: number) => { out[e++] = a; out[e++] = b; out[e++] = c; };
    for (let i = 0; i < T.length; i += 3) { const [a, b, c] = [T[i]!, T[i + 1]!, T[i + 2]!]; if (last) { keep(a, b, c); continue; } const [x, y, z] = [mid(a, b), mid(b, c), mid(c, a)]; const q = (x >= 0 ? 1 : 0) + (y >= 0 ? 1 : 0) + (z >= 0 ? 1 : 0); if (q === 0) { keep(a, b, c); continue; } if (q === 3) { push(a, x, z); push(x, b, y); push(z, y, c); push(x, y, z); } else if (q === 1) { if (x >= 0) { push(a, x, c); push(x, b, c); } else if (y >= 0) { push(b, y, a); push(y, c, a); } else { push(c, z, b); push(z, a, b); } } else if (x < 0) { push(c, z, y); push(z, a, b); push(z, b, y); } else if (y < 0) { push(a, x, z); push(x, b, c); push(x, c, z); } else { push(b, y, x); push(y, c, a); push(y, a, x); } }
    T = out.slice(0, e);
  }
  const points = new Float32Array(n * 3); if (s.finish && !trial) for (let i = 0; i < n; i++) { s.finish(U[i * 2]!, U[i * 2 + 1]!, w); points[i * 3] = w[0]!; points[i * 3 + 1] = w[1]!; points[i * 3 + 2] = w[2]!; } else points.set(P.subarray(0, n * 3)); return { points, uv: U.slice(0, n * 2), faces: done.slice(0, k) };
}
/** Directions of the points, from the faces around them. */
export function facing(points: Float32Array, faces: Uint32Array): Float32Array { const N = new Float32Array(points.length); for (let i = 0; i < faces.length; i += 3) { const [a, b, c] = [faces[i]! * 3, faces[i + 1]! * 3, faces[i + 2]! * 3]; const ux = points[b]! - points[a]!; const uy = points[b + 1]! - points[a + 1]!; const uz = points[b + 2]! - points[a + 2]!; const vx = points[c]! - points[a]!; const vy = points[c + 1]! - points[a + 1]!; const vz = points[c + 2]! - points[a + 2]!; const x = uy * vz - uz * vy; const y = uz * vx - ux * vz; const z = ux * vy - uy * vx; for (const v of [a, b, c]) { N[v]! += x; N[v + 1]! += y; N[v + 2]! += z; } } for (let i = 0; i < N.length; i += 3) { const l = Math.hypot(N[i]!, N[i + 1]!, N[i + 2]!) || 1; N[i]! /= l; N[i + 1]! /= l; N[i + 2]! /= l; } return N; }
