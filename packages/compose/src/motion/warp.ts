// Bending pictures and shapes: by pins, as a paper puppet, or by a grid of handles.
import { parsePath, toPathData, type Cubic, type Path } from '../path/ops.ts';

type P2 = [number, number];
export interface Pin { /** Where the pin sits on the flat picture, and where it is now. */ at: P2; to: P2; /** Turn of the picture around this pin, degrees; left out, it follows its neighbours. */ turn?: number; /** Pull against other pins. Default 1. */ weight?: number }
export type Warp = (x: number, y: number) => P2;

/**
 * Puppet pins: everything moves with the pins near it and stays as stiff as it can (rigid moving least squares,
 * Schaefer et al. 2006), so an arm swings instead of stretching like rubber.
 */
export function puppet(pins: Pin[], o: { /** 1 bends far around, 2 usual, 3 keeps the bend close to the pins. */ stiff?: number } = {}): Warp {
  if (!pins.length) return (x, y) => [x, y]; const a = o.stiff ?? 2;
  // A pin with a turn is three pins: itself and two beside it, turned.
  const all: Array<{ p: P2; q: P2; w: number }> = []; const reach = pins.length > 1 ? Math.min(...pins.flatMap((p, i) => pins.slice(i + 1).map((q) => Math.hypot(p.at[0] - q.at[0], p.at[1] - q.at[1])))) * 0.18 : 20; for (const n of pins) { const w = n.weight ?? 1; all.push({ p: n.at, q: n.to, w }); if (n.turn !== undefined) { const r = (n.turn * Math.PI) / 180; const [c, s] = [Math.cos(r), Math.sin(r)]; for (const [dx, dy] of [[reach, 0], [-reach, 0], [0, reach], [0, -reach]] as const) all.push({ p: [n.at[0] + dx, n.at[1] + dy], q: [n.to[0] + dx * c - dy * s, n.to[1] + dx * s + dy * c], w: w * 0.6 }); } }
  if (all.length === 1) { const d = all[0]!; return (x, y) => [x + d.q[0] - d.p[0], y + d.q[1] - d.p[1]]; }
  return (x, y) => {
    let W = 0; let [px, py, qx, qy] = [0, 0, 0, 0]; const w: number[] = []; for (const c of all) { const d = (c.p[0] - x) ** 2 + (c.p[1] - y) ** 2; if (d < 1e-9) return [c.q[0], c.q[1]]; const k = c.w / d ** a; w.push(k); W += k; px += k * c.p[0]; py += k * c.p[1]; qx += k * c.q[0]; qy += k * c.q[1]; } px /= W; py /= W; qx /= W; qy /= W;
    let [c, s] = [0, 0]; all.forEach((e, i) => { const [ax, ay, bx, by] = [e.p[0] - px, e.p[1] - py, e.q[0] - qx, e.q[1] - qy]; c += w[i]! * (ax * bx + ay * by); s += w[i]! * (ax * by - ay * bx); }); const l = Math.hypot(c, s) || 1; const [u, v] = [x - px, y - py]; return [qx + (u * c - v * s) / l, qy + (u * s + v * c) / l];
  };
}

/** A grid of handles over a box: `points[row][column]` say where each crossing is now. Smooth between them. */
export function gridWarp(box: { x: number; y: number; width: number; height: number }, points: P2[][]): Warp {
  const [n, m] = [points.length, points[0]!.length]; if (n < 2 || m < 2 || points.some((r) => r.length !== m)) throw new Error('gridWarp needs at least 2 rows of the same length, 2 or more'); const cr = (a: number, b: number, c: number, d: number, t: number) => b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a))); const g = (j: number, i: number, k: 0 | 1): number => { const e = (v: number, max: number) => Math.max(0, Math.min(max, v)); if (j < 0) return 2 * g(0, i, k) - g(1, i, k); if (j >= n) return 2 * g(n - 1, i, k) - g(n - 2, i, k); if (i < 0) return 2 * points[e(j, n - 1)]![0]![k] - points[e(j, n - 1)]![1]![k]; if (i >= m) return 2 * points[e(j, n - 1)]![m - 1]![k] - points[e(j, n - 1)]![m - 2]![k]; return points[j]![i]![k]; };
  return (x, y) => { const u = ((x - box.x) / box.width) * (m - 1); const v = ((y - box.y) / box.height) * (n - 1); const i = Math.max(0, Math.min(m - 2, Math.floor(u))); const j = Math.max(0, Math.min(n - 2, Math.floor(v))); const [s, t] = [u - i, v - j]; return ([0, 1] as const).map((k) => cr(...([-1, 0, 1, 2].map((d) => cr(g(j + d, i - 1, k), g(j + d, i, k), g(j + d, i + 1, k), g(j + d, i + 2, k), s)) as [number, number, number, number]), t)) as unknown as P2; };
}
/** Ready bends over a box: `arc`, `flag`, `bulge`, `twist`, `fish`, by an amount from -1 to 1; `phase` moves a flag. */
export function bend(kind: 'arc' | 'flag' | 'bulge' | 'twist' | 'fish', box: { x: number; y: number; width: number; height: number }, amount: number, phase = 0): Warp {
  const [cx, cy, w, h] = [box.x + box.width / 2, box.y + box.height / 2, box.width / 2, box.height / 2]; return (x, y) => { const [u, v] = [(x - cx) / w, (y - cy) / h]; switch (kind) { case 'arc': { if (Math.abs(amount) < 1e-4) return [x, y]; const a = amount * Math.PI * 0.5; const r = w / a; const d = r - (y - cy); return [cx + Math.sin(u * a) * d, cy + r - Math.cos(u * a) * d]; } case 'flag': { const k = (u + 1) / 2; return [x + Math.cos(k * 7 - phase) * amount * w * 0.03 * k, y + Math.sin(k * 7 - phase) * amount * h * 0.45 * Math.min(1, k * 1.6)]; } case 'bulge': { const r = Math.hypot(u, v); const f = r < 1 ? 1 + amount * 0.8 * (1 - r * r) ** 2 : 1; return [cx + u * w * f, cy + v * h * f]; } case 'twist': { const r = Math.hypot(u, v); const a = amount * Math.PI * Math.max(0, 1 - r) ** 2; const [c, s] = [Math.cos(a), Math.sin(a)]; const [dx, dy] = [x - cx, y - cy]; return [cx + dx * c - dy * s, cy + dx * s + dy * c]; } case 'fish': return [cx + u * w * (1 + amount * 0.35 * (v * v)), cy + v * h * (1 + amount * 0.35 * (u * u))]; } };
}
/** Any warp on vector shapes: lines become the curves they should. */
export function warpPath(d: string | Path, f: Warp, detail = 6): string {
  const p = typeof d === 'string' ? parsePath(d) : d; return toPathData(p.map((s) => ({ closed: s.closed, segs: s.segs.flatMap((c) => Array.from({ length: detail }, (_, i): Cubic => { const at = (t: number): P2 => { const u = 1 - t; const [a, b, e, g] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]; return f(a * c[0] + b * c[2] + e * c[4] + g * c[6], a * c[1] + b * c[3] + e * c[5] + g * c[7]); }; const [t0, t1] = [i / detail, (i + 1) / detail]; const [p0, p1, q1, q2] = [at(t0), at(t1), at(t0 + (t1 - t0) / 3), at(t0 + ((t1 - t0) * 2) / 3)]; const c1: P2 = [0, 1].map((k) => (-5 * p0[k]! + 18 * q1[k]! - 9 * q2[k]! + 2 * p1[k]!) / 6) as P2; const c2: P2 = [0, 1].map((k) => (2 * p0[k]! - 9 * q1[k]! + 18 * q2[k]! - 5 * p1[k]!) / 6) as P2; return [...p0, ...c1, ...c2, ...p1] as Cubic; })) })));
}
