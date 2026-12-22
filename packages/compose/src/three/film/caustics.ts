/** Sunlight under moving water: how waves gather it into lines and shafts, at every depth. */
import * as THREE from 'three';

export interface SunUnder { version: number; n: [number, number, number]; data: Uint8Array; /** Corner of the square, its side, height of calm water and depth of the last layer, metres. */ low: [number, number]; side: number; level: number; deep: number }
export interface CausticOptions { centre: [number, number]; side?: number; level?: number; deep: number; /** Towards the sun. */ sun: THREE.Vector3; ior?: number; cells?: number; layers?: number }
/** Where the sun goes under water. */
export function bentSun(sun: THREE.Vector3, ior = 1.333): THREE.Vector3 { const s = sun.clone().normalize(); const k = 1 / ior; const c = Math.max(0.02, s.y); const t = Math.sqrt(1 - k * k * (1 - c * c)); return new THREE.Vector3(-s.x * k, -t, -s.z * k); }
let count = 0;
/**
 * Light over calm water is 1; `height(x, z)` is the water against its calm level. A grid of rays is bent at the surface and caught on
 * layers of growing depth, so folds, crossings and focus come out as they are. Stored as the root of a sixteenth, to spare the dark.
 */
export function caustics(height: (x: number, z: number) => number, o: CausticOptions): SunUnder {
  const M = o.cells ?? 320; const S = o.layers ?? 40; const side = o.side ?? 24; const level = o.level ?? 0; const ior = o.ior ?? 1.333; const down = bentSun(o.sun, ior); const rim = Math.ceil((0.5 * o.deep * (Math.hypot(down.x, down.z) / -down.y) + 0.6) / (side / M)); const edge = rim * (side / M); const per = (M + 2 * rim) * 3 <= 1500 ? 3 : 2; /* whole rays to a cell: calm water then shows no pattern */ const N = (M + 2 * rim) * per; const step = side / M / per; const [x0, z0] = [o.centre[0] - side / 2 - edge, o.centre[1] - side / 2 - edge];
  // Rays start upstream of where they land in the middle layer.
  const [mx, mz] = [(down.x / -down.y) * o.deep * 0.5, (down.z / -down.y) * o.deep * 0.5]; const W = N + 2; const H = new Float32Array(W * W); for (let j = 0; j < W; j++) for (let i = 0; i < W; i++) H[j * W + i] = height(x0 - mx + (i - 0.5) * step, z0 - mz + (j - 0.5) * step);
  const n = N * N; const P = new Float32Array(n * 4); const s = o.sun.clone().normalize(); for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) { const q = (j + 1) * W + i + 1; const gx = (H[q + 1]! - H[q - 1]!) / (2 * step); const gz = (H[q + W]! - H[q - W]!) / (2 * step); const l = 1 / Math.sqrt(1 + gx * gx + gz * gz); const [nx, ny, nz] = [-gx * l, l, -gz * l]; const c = Math.max(0.01, nx * s.x + ny * s.y + nz * s.z); const k = 1 / ior; const t = k * c - Math.sqrt(1 - k * k * (1 - c * c)); const dx = -s.x * k + nx * t; const dy = -s.y * k + ny * t; const dz = -s.z * k + nz * t; const a = (j * N + i) * 4; const y = H[q]!; P[a + 2] = dx / -dy; P[a + 3] = dz / -dy; P[a] = -mx + (i + 0.5) * step - edge + y * P[a + 2]!; P[a + 1] = -mz + (j + 0.5) * step - edge + y * P[a + 3]!; }
  const data = new Uint8Array(M * M * S); const cell = side / M; const full = (cell / step) ** 2; const F = new Float32Array((M + 4) * (M + 4)); const B = new Float32Array((M + 4) * (M + 4)); const R = M + 4;
  for (let q = 0; q < S; q++) {
    const D = ((q + 0.5) / S) * o.deep; F.fill(0); for (let i = 0; i < n; i++) { const a = i * 4; const x = (P[a]! + P[a + 2]! * D) / cell + 1.5; const z = (P[a + 1]! + P[a + 3]! * D) / cell + 1.5; if (x < 0 || z < 0 || x >= M + 3 || z >= M + 3) continue; const u = x | 0; const v = z | 0; const f = x - u; const g = z - v; const k = v * R + u; F[k]! += (1 - f) * (1 - g); F[k + 1]! += f * (1 - g); F[k + R]! += (1 - f) * g; F[k + R + 1]! += f * g; }
    // The sun is half a degree wide, which softens the lines with depth; the least blur hides the grid of rays.
    for (let v = 2; v < M + 2; v++) for (let u = 2; u < M + 2; u++) { const k = v * R + u; B[k] = (F[k]! * 4 + (F[k - 1]! + F[k + 1]! + F[k - R]! + F[k + R]!) * 2 + F[k - R - 1]! + F[k - R + 1]! + F[k + R - 1]! + F[k + R + 1]!) / 16; }
    for (let v = 0; v < M; v++) for (let u = 0; u < M; u++) data[(q * M + v) * M + u] = Math.min(255, Math.round(255 * Math.sqrt(B[(v + 2) * R + u + 2]! / full / 16)));
  }
  return { version: ++count, n: [M, M, S], data, low: [o.centre[0] - side / 2, o.centre[1] - side / 2], side, level, deep: o.deep };
}
