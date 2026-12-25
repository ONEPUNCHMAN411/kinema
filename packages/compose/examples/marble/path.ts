/**
 * One camera and one clock for the whole film. The marble's place and size on the screen, the lens, and how fast we turn round it are single curves
 * from the first frame to the last, the smoothest there are through what is asked for (least jerk). Each world only has its own north: where one hands
 * over to the next the turning goes on, though the numbers jump. Its spin, too, is one motion, seen from the camera, except where it rolls on something.
 */
import * as THREE from 'three';
import type { View } from './rig.ts';
import { world } from './clock.ts';
import { R, track } from './drop.ts';
import { RATE } from './wall.ts';

/** When each scene begins in the film, seconds; its own clock at that moment; how long it melts out of the one before. */
export const PLACE = {
  bench: { at: 0, first: 0, melt: 0 }, under: { at: 243 / 24, first: 0, melt: 22 / 24 }, storm: { at: 366 / 24, first: 0, melt: 10 / 24 }, city: { at: 420 / 24, first: 0, melt: 26 / 24 }, ascend: { at: 729 / 24, first: 28 / 24, melt: 26 / 24 }, smash: { at: 816 / 24, first: 48 / 24, melt: 26 / 24 }, home: { at: 1113 / 24, first: 0, melt: 28 / 24 }, title: { at: 1296 / 24, first: 0, melt: 0 }, end: { at: 1440 / 24, first: 0, melt: 0 },
} as const;
export type Scene = Exclude<keyof typeof PLACE, 'end'>;
/** Film time of a scene's own time. */
export const film = (s: Scene, t: number) => PLACE[s].at + t - PLACE[s].first;

/**
 * The curve through (or, by `loose`, near) some values that changes its push the least: a chain of points, every one 1/24 s, joined by third
 * differences. `soft` seconds is the scale below which it will not follow.
 */
export function smoothest(keys: Array<[t: number, v: number, w?: number]>, from: number, to: number, soft = 0.5): (t: number) => number {
  const H = 1 / 24; const n = Math.ceil((to - from) / H) + 1; const B = 4; const A = new Float64Array(n * B); const y = new Float64Array(n); const lam = (soft / H) ** 6 * H;
  const d3 = [-1, 3, -3, 1]; for (let i = 0; i + 3 < n; i++) for (let a = 0; a < 4; a++) for (let b = a; b < 4; b++) A[(i + b) * B + (b - a)]! += lam * d3[a]! * d3[b]!;
  for (const [t, v, w = 1] of keys) { const x = Math.min(n - 1.001, Math.max(0, (t - from) / H)); const i = Math.floor(x); const f = x - i; const k = 400 * w; A[i * B]! += k * (1 - f) ** 2; A[(i + 1) * B]! += k * f * f; A[(i + 1) * B + 1]! += k * f * (1 - f); y[i]! += k * (1 - f) * v; y[i + 1]! += k * f * v; } for (let i = 0; i < n; i++) A[i * B]! += 1e-7;
  // Cholesky of a band: row i holds itself and the three before it.
  for (let i = 0; i < n; i++) for (let k = Math.min(3, i); k >= 0; k--) { const j = i - k; let s = A[i * B + k]!; for (let m = Math.max(0, i - 3); m < j; m++) if (j - m <= 3) s -= A[i * B + (i - m)]! * A[j * B + (j - m)]!; A[i * B + k] = k === 0 ? Math.sqrt(Math.max(1e-12, s)) : s / A[j * B]!; }
  for (let i = 0; i < n; i++) { let s = y[i]!; for (let k = 1; k <= Math.min(3, i); k++) s -= A[i * B + k]! * y[i - k]!; y[i] = s / A[i * B]!; } for (let i = n - 1; i >= 0; i--) { let s = y[i]!; for (let k = 1; k <= 3 && i + k < n; k++) s -= A[(i + k) * B + k]! * y[i + k]!; y[i] = s / A[i * B]!; }
  // Between the points a cubic through four of them (cubic B-spline would blunt it; Catmull and Rom's does not).
  return (t) => { const x = Math.min(n - 1.001, Math.max(0, (t - from) / H)); const i = Math.floor(x); const f = x - i; const p = (k: number) => y[Math.min(n - 1, Math.max(0, k))]!; const [a, b, c, d] = [p(i - 1), p(i), p(i + 1), p(i + 2)]; return b + 0.5 * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a))); };
}

interface Key { s: Scene; t: number; x?: number; y?: number; size?: number; az?: number; el?: number; fov?: number; w?: number }
/** What the camera is asked to do, in each scene's own time and north. */
const KEYS: Key[] = [
  { s: 'bench', t: 0, x: -0.42, y: -0.56, size: 0.15, az: 0.42, el: 0.045, fov: 40 }, { s: 'bench', t: 2.2, x: -0.36, y: -0.5, size: 0.175, az: 0.46, el: 0.06, fov: 39 }, { s: 'bench', t: 4.5, x: -0.14, y: -0.24, size: 0.225, az: 0.5, el: 0.13, fov: 34 }, { s: 'bench', t: 6.3, x: 0, y: 0.02, size: 0.21, az: 0.36, el: 0.2, fov: 31 }, { s: 'bench', t: 7.7, x: 0, y: 0.12, size: 0.17, az: 0.04, el: 0.08, fov: 28 }, { s: 'bench', t: 9.0, x: 0, y: 0.08, size: 0.22, az: -0.18, el: 0.02, fov: 27 }, { s: 'bench', t: 10.55, x: 0, y: -0.01, size: 0.4, az: -0.36, el: -0.02, fov: 31 },
  { s: 'under', t: 0.45, az: 0.35, el: -0.02 }, { s: 'under', t: 2.0, x: 0.06, y: 0.05, size: 0.32, az: 0.17, el: -0.14, fov: 43 }, { s: 'under', t: 3.7, x: 0.04, y: -0.04, size: 0.3, az: 0.0, el: -0.25, fov: 54 }, { s: 'under', t: 5.0, x: 0, y: 0, size: 0.35, az: -0.12, el: -0.36, fov: 54 },
  { s: 'storm', t: 0.2, az: 1.3, el: 0.06 }, { s: 'storm', t: 1.2, x: 0.02, y: 0.1, size: 0.28, az: 0.95, el: 0.03, fov: 52 }, { s: 'storm', t: 2.8, x: 0, y: 0.08, size: 0.25, az: -0.55, el: 0.1, fov: 49 },
  { s: 'city', t: 0.55, az: -0.55, el: 0.1 }, { s: 'city', t: 1.5, x: -0.06, y: -0.1, size: 0.22, az: -1.2, el: 0.09, fov: 50 }, { s: 'city', t: 2.7, x: 0, y: 0, size: 0.34, az: -1.5, el: 0.07, fov: 50 }, { s: 'city', t: 4.2, x: 0.02, y: -0.06, size: 0.5, az: -1.6, el: 0.05, fov: 49 }, { s: 'city', t: 6.2, x: -0.02, y: -0.24, size: 0.36, az: -1.53, el: 0.09, fov: 51 }, { s: 'city', t: 8.6, x: -0.1, y: -0.38, size: 0.27, az: -1.56, el: 0.1, fov: 52 }, { s: 'city', t: 10.8, x: -0.02, y: -0.36, size: 0.3, az: -1.54, el: 0.05, fov: 51 }, { s: 'city', t: 12.0, x: 0, y: -0.24, size: 0.33, az: -1.5, el: -0.08, fov: 50 }, { s: 'city', t: 13.45, x: -0.02, y: -0.12, size: 0.25, az: -1.42, el: -0.24, fov: 50 },
  { s: 'ascend', t: 1.7, az: 0.42, el: -0.1 }, { s: 'ascend', t: 3.0, x: -0.18, y: -0.15, size: 0.19, az: 0.36, el: 0.06, fov: 50 }, { s: 'ascend', t: 5.2, x: 0.02, y: -0.1, size: 0.22, az: 0.2, el: 0.05, fov: 49 },
  { s: 'smash', t: 2.5, az: 0.34, el: 0.0 }, { s: 'smash', t: 3.35, x: 0.72, y: -0.03, size: 0.31, az: 0.14, el: 0.01, fov: 50 }, { s: 'smash', t: 4.2, x: 1.0, y: 0.03, size: 0.36, az: -0.06, el: 0.0, fov: 50 }, { s: 'smash', t: 6.5, x: 0.78, y: 0.05, size: 0.38, az: -0.27, el: -0.02, fov: 50 }, { s: 'smash', t: 9.0, x: 0.2, y: 0.03, size: 0.35, az: -0.4, el: -0.02, fov: 50 }, { s: 'smash', t: 11.5, x: -0.45, y: 0.02, size: 0.3, az: -0.46, el: 0.02, fov: 50 }, { s: 'smash', t: 15, x: -0.9, y: 0, size: 0.24, az: -0.5, el: 0.05, fov: 50 },
];
/** The number in our own turning that is this scene's north. */
const NORTH: Record<'az' | 'el', Partial<Record<Scene, number>>> = { az: { bench: 0 }, el: { bench: 0 } };
const CURVES = (() => {
  const [a, b] = [PLACE.bench.at, PLACE.home.at + 3]; const plain = (k: 'x' | 'y' | 'size' | 'fov', soft: number) => smoothest(KEYS.filter((q) => q[k] !== undefined).map((q) => [film(q.s, q.t), k === 'size' ? Math.log(q[k]!) : q[k]!, q.w]), a, b, soft);
  const turn = (k: 'az' | 'el', soft: number) => { let off = 0; let last: Key | null = null; const l: Array<[number, number, number?]> = []; for (const q of KEYS) { if (q[k] === undefined) continue; if (last && last.s !== q.s) { /* The first key of a scene names the same moment as where the turning has come to by then. */ const p = l.at(-1)!; const pp = l.at(-2); const now = film(q.s, q.t); const rate = pp ? (p[1] - pp[1]) / (p[0] - pp[0]) : 0; const at = p[1] + rate * (now - p[0]) * 0.8; off = at - q[k]!; NORTH[k][q.s] = off; l.push([now, at, 0.05]); } else l.push([film(q.s, q.t), q[k]! + off, q.w]); last = q; } return smoothest(l, a, b, soft); };
  return { x: plain('x', 0.42), y: plain('y', 0.42), size: plain('size', 0.42), fov: plain('fov', 0.55), az: turn('az', 0.5), el: turn('el', 0.5) };
})();
/** How a scene is looked at, at its own time. */
export function look(s: Scene, t: number): View { const T = film(s, t); return { x: CURVES.x(T), y: CURVES.y(T), size: Math.exp(CURVES.size(T)), fov: CURVES.fov(T), az: CURVES.az(T) - NORTH.az[s]!, el: CURVES.el(T) - NORTH.el[s]! }; }
/** Which way the camera faces then. */
export function face(s: Scene, t: number): THREE.Quaternion { const v = look(s, t); const back = new THREE.Vector3(Math.cos(v.el) * Math.sin(v.az), Math.sin(v.el), Math.cos(v.el) * Math.cos(v.az)); return new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().lookAt(back, new THREE.Vector3(), new THREE.Vector3(0, 1, 0))); }

/** How it turns when it touches nothing, as we see it: about one axis, from the bench's roll gently down to a drift. */
const AXIS = new THREE.Vector3(-0.28, 0.12, -0.95).normalize(); const LOOSE = 6.9; const FAST = 2.6; const SLOW = 0.5; const angle = (T: number) => { const d = T - LOOSE; return SLOW * d + (FAST - SLOW) * 1.6 * (1 - Math.exp(-d / 1.6)); };
/** How it lay as it left the bench. */
export const LEAN = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.5, 0.2, 1.1)); export const LETS_GO = 6.9; const FIRST = face('bench', LETS_GO).invert().multiply(new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, -1), track(world(LETS_GO)).way / R).multiply(LEAN));
export function spin(s: Scene, t: number): THREE.Quaternion { return face(s, t).multiply(new THREE.Quaternion().setFromAxisAngle(AXIS, angle(film(s, t)))).multiply(FIRST); }

/** How large the Earth is on the screen as it is left behind, out there and then in the glass: its radius in half heights. */
const E = PLACE.home.at + PLACE.home.melt / 2; const EARTHS = smoothest([[E - 3.35, Math.log(3.6)], [E - 1.55, Math.log(1.05)], [E, Math.log(0.42)], [E + 1.45, Math.log(0.255)], [E + 4.25, Math.log(0.16)], [E + 6.05, Math.log(0.158)], [E + 8.05, Math.log(0.158)]], E - 4, E + 9, 0.45); /** When we begin to leave the wreck, film time. */ export const LEAVES_AT = E - 3.55; export const earthly = (T: number) => Math.exp(EARTHS(T));

/** The clock of the flight and the street: time runs, thickens as the wall is struck, and runs again. `STRUCK`: on screen, seconds into the scene. */
export const STRUCK = 2.85; const rate = smoothest([[-1, 1], [0, 1], [1.6, 1], [2.75, RATE + 0.05], [3.4, RATE], [4.1, RATE + 0.06], [5.3, 1], [6.5, 1], [8, 1], [16, 1]], -1, 16, 0.32);
const RUN = (() => { const H = 1 / 240; const l = [0]; for (let i = 0; i * H < 17; i++) l.push(l[i]! + Math.min(1, Math.max(0.15, rate(-1 + (i + 0.5) * H))) * H); const at = (t: number) => { const x = Math.min(l.length - 1.001, Math.max(0, (t + 1) / H)); const i = Math.floor(x); return l[i]! + (l[i + 1]! - l[i]!) * (x - i); }; const zero = at(STRUCK); return (t: number) => at(t) - zero; })();
/** Real seconds since the blow. */
export const since = (t: number) => RUN(t);
/** On screen, when so many real seconds have passed since the blow. */
export function shown(real: number): number { let [a, b] = [-1, 15.9]; for (let i = 0; i < 40; i++) { const m = (a + b) / 2; if (RUN(m) < real) a = m; else b = m; } return (a + b) / 2; }
/** The time of the smash at a time on screen: it runs up, thickens at the first touch, and slowly runs again. */
const pace = smoothest([[0, 1.35], [1, 1.35], [3, 1.3], [4.1, 0.6], [5.2, 0.44], [8, 0.44], [10.5, 0.7], [13, 0.9], [17, 0.9]], 0, 17, 0.35); const PACED = (() => { const H = 1 / 240; const l = [0]; for (let i = 0; i * H < 17; i++) l.push(l[i]! + pace((i + 0.5) * H) * H); return (t: number) => { const x = Math.min(l.length - 1.001, Math.max(0, t / H)); const i = Math.floor(x); return l[i]! + (l[i + 1]! - l[i]!) * (x - i); }; })();
export const smashing = (t: number) => 2.07 + PACED(t) - PACED(3.76);
/** `bun path.ts` writes cut.json. */
if ((import.meta as { main?: boolean }).main) { const l = Object.entries(PLACE); const f = (x: number) => Math.round(x * 24); console.log(JSON.stringify({ note: 'The cut, written by path.ts. Each scene: first frame used, how many, and how many frames it melts into from the scene before.', fps: 24, fades: { bench: [16, 0], home: [0, 16], title: [12, 22] }, scenes: l.slice(0, -1).map(([n, q], i) => { const next = l[i + 1]![1]; return [n, f(q.first), f(next.at + next.melt - q.at), f(q.melt)]; }) }, null, 1)); }
