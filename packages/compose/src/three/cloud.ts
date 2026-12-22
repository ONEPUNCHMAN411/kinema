/**
 * A cloud with a place and a size, light travelling through all of it. For clouds the camera passes, enters or looks down on; the sky's own
 * clouds (`sky={{ clouds }}`) stay for what is far away.
 *
 *   scene.add(cloud({ size: [2200, 1300, 1900], seed: 3 }));            // metres, in <FilmCanvas>
 *
 * It grows as fair-weather clouds do: towers of bubbles on a flat base, each bubble covered with smaller ones, edges torn by the wind.
 */
import * as THREE from 'three';
import { cloudNoise } from './sky.ts';
import type { GasData } from './film/film.ts';

export interface CloudShape {
  seed?: number;
  /** Width, height and depth, in scene units (metres). */
  size?: [number, number, number];
  /** Cells along the longest side. The small billows are finer than that. Default 256. */
  cells?: number;
  /** How torn the edges are, 0 a cauliflower, 1 rags. Default 0.35. */
  torn?: number;
  /** Water: how much light is stopped in a metre of it. A real one has 0.03 to 0.15 a metre. Default 0.12. */
  thick?: number;
  /** Heights of towers against the width of the base, 0 flat to 1 tall. Default 0.5. */
  towers?: number;
}
let made = 0;

/** The water of a cloud as numbers, for the film renderer. */
export function cloudData(o: CloudShape = {}): GasData {
  const size = o.size ?? [2200, 1300, 1900]; const most = o.cells ?? 256; const cell = Math.max(...size) / most; const n = size.map((s) => Math.max(8, Math.ceil(s / cell / 8) * 8)) as [number, number, number]; const [nx, ny, nz] = n; const [W, H, D] = [nx * cell, ny * cell, nz * cell]; let s = ((o.seed ?? 1) * 2654435761) >>> 0; const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  // Bubbles: a few large ones on the base, stacked higher towards the middle, each with smaller ones on its upper side.
  const balls: Array<[number, number, number, number]> = []; const base = H * 0.14; const tall = o.towers ?? 0.5; const put = (x: number, y: number, z: number, r: number, deep: number) => { const k = 1 / Math.max(1, Math.hypot(x / (W / 2 - r * 1.05), z / (D / 2 - r * 1.05))); x *= k; z *= k; y = Math.min(y, H - r * 1.06); balls.push([x, y, z, r]); if (deep === 0) return; const m = deep === 3 ? 12 : deep === 2 ? 11 : 9; for (let i = 0; i < m; i++) { const u = rnd() * 1.25 - 0.25; const a = rnd() * 6.283; const c = Math.sqrt(1 - u * u); const q = r * (0.3 + 0.24 * rnd()); const far = r * (0.78 + 0.16 * rnd()); put(x + c * Math.cos(a) * far, y + u * far, z + c * Math.sin(a) * far, q, deep - 1); } };
  const feet = 12 + Math.floor(rnd() * 5); for (let i = 0; i < feet; i++) { const a = (i / feet) * 6.283 + rnd(); const far = Math.sqrt(rnd()) * 0.86; const mid = 1 - far; const r = Math.min(W, D, H * 1.6) * (0.085 + 0.07 * rnd()) * (0.7 + 0.8 * mid); let [x, y, z] = [Math.cos(a) * far * W * 0.5, base + r * 0.55, Math.sin(a) * far * D * 0.5]; put(x, y, z, r, 3); const floors = Math.round(mid * mid * tall * 7 * rnd() + mid * tall * 2); let q = r; for (let k = 0; k < floors; k++) { q *= 0.86; x += (rnd() - 0.5) * q; z += (rnd() - 0.5) * q; y += q * 0.95; put(x, y, z, q, 3); } }
  const d = new Float32Array(nx * ny * nz).fill(1e9); const [ox, oz] = [-W / 2, -D / 2]; for (const [x, y, z, r] of balls) { const R = r + cell * 3; const lo = [Math.max(0, Math.floor((x - R - ox) / cell)), Math.max(0, Math.floor((y - R) / cell)), Math.max(0, Math.floor((z - R - oz) / cell))] as const; const hi = [Math.min(nx - 1, Math.ceil((x + R - ox) / cell)), Math.min(ny - 1, Math.ceil((y + R) / cell)), Math.min(nz - 1, Math.ceil((z + R - oz) / cell))] as const; for (let k = lo[2]; k <= hi[2]; k++) for (let j = lo[1]; j <= hi[1]; j++) { const b = ((j + 0.5) * cell - y) ** 2 + ((k + 0.5) * cell + oz - z) ** 2; if (b > R * R) continue; let i = (k * ny + j) * nx + lo[0]; for (let q = lo[0]; q <= hi[0]; q++, i++) { const e = ((q + 0.5) * cell + ox - x) ** 2 + b; if (e > R * R) continue; const v = Math.sqrt(e) - r; if (v < d[i]!) d[i] = v; } } }
  // From the outline inwards, 0 to 1 over the depth the small billows reach; they are cut out while light is followed, finer than the cells.
  const N = cloudNoise(); const m = N.size; const rim = new Uint8Array(m ** 3 * 2); { const wide = (c: number) => { let [p, q] = [0, 0]; for (let i = 0; i < m ** 3; i++) { const v = N.data[i * 4 + c]!; p += v; q += v * v; } const mid = p / m ** 3; const off = Math.sqrt(q / m ** 3 - mid * mid); for (let i = 0; i < m ** 3; i++) rim[i * 2 + c] = Math.min(255, Math.max(0, 128 + ((N.data[i * 4 + c]! - mid) / off) * 58)); }; wide(0); wide(1); } const look = (x: number, z: number) => { const w = (v: number) => ((v % m) + m) % m; const [a, e] = [Math.floor(x), Math.floor(z)]; const [fx, fz] = [x - a, z - e]; const at = (i: number, k: number) => N.data[((w(e + k) * m + 9) * m + w(a + i)) * 4]! / 255; return (at(0, 0) * (1 - fx) + at(1, 0) * fx) * (1 - fz) + (at(0, 1) * (1 - fx) + at(1, 1) * fx) * fz; };
  const big = Math.max(W, D); const torn = o.torn ?? 0.35; const deep = big * 0.05; const f = (m * 4) / big; const smoke = new Uint8Array(nx * ny * nz); let i = 0; for (let k = 0; k < nz; k++) for (let j = 0; j < ny; j++) for (let q = 0; q < nx; q++, i++) { const v = -d[i]! + deep * 0.35; if (v <= 0) continue; const y = (j + 0.5) * cell; const low = 1 - Math.min(1, Math.max(0, (y - base) / (H * 0.4))); const floor = (y - base * (0.7 + 0.8 * look(q * cell * f, k * cell * f))) / (base * 0.9); const t = Math.min(1, v / deep) - torn * 0.35 * low * Math.max(0, 1 - v / deep / 2); const e = Math.min(t, floor); if (e > 0) smoke[i] = 255 * Math.min(1, e); }
  const times = 5; return { version: 1e6 + ++made, n, smoke, fire: null, low: new THREE.Vector3(-W / 2, 0, -D / 2), size: new THREE.Vector3(W, H, D), thick: o.thick ?? 0.12, albedo: new THREE.Color(0.9999, 0.9999, 0.9999), glow: 0, hotter: 0, smokeTop: 1, flameTop: 0, forward: 0.8, rim: { n: m, data: rim, times: [(times * W) / big, (times * H) / big, (times * D) / big], deep: 0.55 + torn * 0.3 } };
}
/** A cloud to put in a scene; its base is at the object's place. It can be moved, not turned. */
export function cloud(o: CloudShape = {}): THREE.Object3D { const g = cloudData(o); const home = g.low.clone(); const it = new THREE.Object3D(); it.name = 'cloud'; const at = new THREE.Vector3(); it.userData.film = { gas: () => { it.updateWorldMatrix(true, false); at.setFromMatrixPosition(it.matrixWorld); g.low.copy(home).add(at); return g; } }; return it; }
