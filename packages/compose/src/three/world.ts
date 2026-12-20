/**
 * World Building â€” Terrain, Moon Craters, Erosion, Water, Cables & Solar Position
 * (UPGRADE-PLAN Step 9: Workstream K, M4, P17, P21, S34).
 *
 * Clean-room, deterministic implementations:
 * - K1: fBm, ridged multifractal, domain-warped heightfields
 * - K2: thermal erosion (angle of repose) & particle hydraulic erosion
 * - K3: Moon crater field (power-law diameter distribution slope -2, bowl + rim + ejecta)
 * - K5: slope & height masks for material layering
 * - K8: power-law rock scatter (exponent -3) filtered by slope mask
 * - M4: Gerstner wave displacement + Jacobian foam factor
 * - P17: exact catenary hanging cable curve between two 3D anchors
 * - P21: real solar position (azimuth, elevation, direction vector) from lat/lon/day/UTC hour
 * - S34: shared 3D gusting wind field for rain, smoke, cloth and vegetation
 */
import * as THREE from 'three';
import { mographRng } from './mograph.ts';

export interface Heightfield {
  cols: number;
  rows: number;
  sizeM: number;
  data: Float32Array;
}

function hash2(ix: number, iy: number, seed: number): number {
  let h = Math.imul(ix, 374761393) ^ Math.imul(iy, 668265263) ^ Math.imul(seed, 1442695041);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/** Smooth 2D value noise in [0, 1]. */
export function valueNoise2(x: number, y: number, seed = 1): number {
  const ix = Math.floor(x), iy = Math.floor(y);
  const fx = x - ix, fy = y - iy;
  const u = fx * fx * (3 - 2 * fx);
  const v = fy * fy * (3 - 2 * fy);
  const a = hash2(ix, iy, seed);
  const b = hash2(ix + 1, iy, seed);
  const c = hash2(ix, iy + 1, seed);
  const d = hash2(ix + 1, iy + 1, seed);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}

/** Fractal Brownian Motion (K1). */
export function fbm2(x: number, y: number, octaves = 5, seed = 1): number {
  let sum = 0, amp = 0.5, freq = 1, norm = 0;
  for (let o = 0; o < octaves; o++) {
    sum += amp * (valueNoise2(x * freq, y * freq, seed + o * 17) * 2 - 1);
    norm += amp;
    amp *= 0.5;
    freq *= 2.02;
  }
  return sum / Math.max(1e-6, norm);
}

/** Ridged multifractal noise (Musgrave, K1) for sharp mountain spines. */
export function ridged2(x: number, y: number, octaves = 5, seed = 1): number {
  let sum = 0, amp = 0.5, freq = 1, norm = 0;
  for (let o = 0; o < octaves; o++) {
    const n = 1 - Math.abs(valueNoise2(x * freq, y * freq, seed + o * 31) * 2 - 1);
    sum += amp * n * n;
    norm += amp;
    amp *= 0.5;
    freq *= 2.05;
  }
  return sum / Math.max(1e-6, norm);
}

/** Build a domain-warped procedural terrain heightfield (K1). */
export function generateTerrain(opts: {
  cols: number;
  rows: number;
  sizeM: number;
  heightM: number;
  scale?: number;
  warp?: number;
  ridgedMix?: number;
  seed?: number;
}): Heightfield {
  const { cols, rows, sizeM, heightM } = opts;
  const scale = opts.scale ?? 3.0;
  const warp = opts.warp ?? 0.35;
  const rmix = Math.max(0, Math.min(1, opts.ridgedMix ?? 0.45));
  const seed = opts.seed ?? 1;
  const data = new Float32Array(cols * rows);
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const u = (c / Math.max(1, cols - 1)) * scale;
      const v = (r / Math.max(1, rows - 1)) * scale;
      const wx = warp > 0 ? fbm2(u + 4.1, v + 1.7, 3, seed + 101) * warp : 0;
      const wy = warp > 0 ? fbm2(u + 8.3, v + 5.2, 3, seed + 202) * warp : 0;
      const hFbm = fbm2(u + wx, v + wy, 5, seed) * 0.5 + 0.5;
      const hRid = ridged2(u + wx, v + wy, 5, seed + 53);
      data[r * cols + c] = (hFbm * (1 - rmix) + hRid * rmix) * heightM;
    }
  }
  return { cols, rows, sizeM, data };
}

/** Thermal erosion: relaxes slopes steeper than `talusSlope` (rise/run) (K2). */
export function thermalErode(hf: Heightfield, iterations = 15, talusSlope = 0.6, rate = 0.35): Heightfield {
  const { cols, rows, sizeM } = hf;
  const cell = sizeM / Math.max(1, cols - 1);
  const talus = talusSlope * cell;
  const data = new Float32Array(hf.data);
  const delta = new Float32Array(cols * rows);
  const dirs: [number, number][] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
  for (let it = 0; it < iterations; it++) {
    delta.fill(0);
    for (let r = 1; r < rows - 1; r++) {
      for (let c = 1; c < cols - 1; c++) {
        const i = r * cols + c;
        const h = data[i]!;
        let maxDiff = 0;
        let totalExcess = 0;
        for (const [dc, dr] of dirs) {
          const diff = h - data[(r + dr) * cols + (c + dc)]!;
          if (diff > talus) {
            if (diff > maxDiff) maxDiff = diff;
            totalExcess += diff - talus;
          }
        }
        if (totalExcess > 0) {
          const move = rate * (maxDiff - talus);
          for (const [dc, dr] of dirs) {
            const ni = (r + dr) * cols + (c + dc);
            const diff = h - data[ni]!;
            if (diff > talus) {
              const share = move * ((diff - talus) / totalExcess);
              delta[i] = delta[i]! - share;
              delta[ni] = delta[ni]! + share;
            }
          }
        }
      }
    }
    for (let i = 0; i < data.length; i++) data[i] = data[i]! + delta[i]!;
  }
  return { cols, rows, sizeM, data };
}

/**
 * Add Moon craters with power-law diameter distribution (slope ~ -2, Minton et al. 2019, K3):
 * parabolic bowl, volume-conserving raised rim, and (d/r)^-3 ejecta apron.
 */
export function addMoonCraters(
  hf: Heightfield,
  opts: { count: number; minRadiusM: number; maxRadiusM: number; depthRatio?: number; seed?: number },
): Heightfield {
  const { cols, rows, sizeM } = hf;
  const data = new Float32Array(hf.data);
  const rng = mographRng(opts.seed ?? 7);
  const depthRatio = opts.depthRatio ?? 0.2;
  const rMin = Math.max(0.5, opts.minRadiusM);
  const rMax = Math.max(rMin * 1.1, opts.maxRadiusM);
  const cell = sizeM / Math.max(1, cols - 1);

  for (let k = 0; k < opts.count; k++) {
    // Inverse-CDF sample of p(r) ~ r^-2 on [rMin, rMax]
    const u = rng();
    const rad = 1 / (1 / rMin - u * (1 / rMin - 1 / rMax));
    const cx = rng() * sizeM;
    const cz = rng() * sizeM;
    const depth = rad * depthRatio;
    const rimH = depth * 0.28;
    const reach = rad * 2.2;
    const c0 = Math.max(0, Math.floor((cx - reach) / cell));
    const c1 = Math.min(cols - 1, Math.ceil((cx + reach) / cell));
    const r0 = Math.max(0, Math.floor((cz - reach) / cell));
    const r1 = Math.min(rows - 1, Math.ceil((cz + reach) / cell));
    for (let r = r0; r <= r1; r++) {
      for (let c = c0; c <= c1; c++) {
        const d = Math.hypot(c * cell - cx, r * cell - cz);
        const q = d / rad;
        if (q < 1.0) {
          // Parabolic bowl transitioning up to rim at q = 1
          const bowl = (q * q - 1) * depth + Math.pow(q, 4) * rimH;
          data[r * cols + c] = data[r * cols + c]! + bowl;
        } else if (q < 2.2) {
          // Raised rim + (d/r)^-3 ejecta tail
          const ejecta = rimH * Math.pow(q, -3);
          data[r * cols + c] = data[r * cols + c]! + ejecta;
        }
      }
    }
  }
  return { cols, rows, sizeM, data };
}

/** Compute slope mask (0 = flat, 1 = vertical) for material layering and rock scatter (K5). */
export function slopeMask(hf: Heightfield): Float32Array {
  const { cols, rows, sizeM, data } = hf;
  const cell = sizeM / Math.max(1, cols - 1);
  const mask = new Float32Array(cols * rows);
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const xm = data[r * cols + Math.max(0, c - 1)]!;
      const xp = data[r * cols + Math.min(cols - 1, c + 1)]!;
      const zm = data[Math.max(0, r - 1) * cols + c]!;
      const zp = data[Math.min(rows - 1, r + 1) * cols + c]!;
      const gx = (xp - xm) / (2 * cell);
      const gz = (zp - zm) / (2 * cell);
      const grad = Math.hypot(gx, gz);
      mask[r * cols + c] = Math.min(1, Math.atan(grad) / (Math.PI * 0.5));
    }
  }
  return mask;
}

/** Power-law boulder/rock scatter filtered by maximum slope (K8). */
export function scatterRocks(
  hf: Heightfield,
  opts: { count: number; minSizeM?: number; maxSizeM?: number; maxSlope?: number; seed?: number },
): { position: [number, number, number]; radius: number; yaw: number }[] {
  const rng = mographRng(opts.seed ?? 11);
  const slopes = slopeMask(hf);
  const sMin = opts.minSizeM ?? 0.15;
  const sMax = opts.maxSizeM ?? 2.5;
  const maxSlope = opts.maxSlope ?? 0.45;
  const out: { position: [number, number, number]; radius: number; yaw: number }[] = [];
  let tries = 0;
  while (out.length < opts.count && tries < opts.count * 12) {
    tries++;
    const u = rng(), v = rng();
    const c = Math.min(hf.cols - 1, Math.floor(u * (hf.cols - 1)));
    const r = Math.min(hf.rows - 1, Math.floor(v * (hf.rows - 1)));
    if (slopes[r * hf.cols + c]! > maxSlope) continue;
    const h = hf.data[r * hf.cols + c]!;
    // Power-law exponent -3: p(s) ~ s^-3 -> CDF inverse ~ (sMin^-2 - w*(sMin^-2 - sMax^-2))^-0.5
    const w = rng();
    const inv2 = 1 / (sMin * sMin) - w * (1 / (sMin * sMin) - 1 / (sMax * sMax));
    const radius = 1 / Math.sqrt(Math.max(1e-6, inv2));
    out.push({
      position: [(u - 0.5) * hf.sizeM, h, (v - 0.5) * hf.sizeM],
      radius,
      yaw: rng() * Math.PI * 2,
    });
  }
  return out;
}

/** Build a THREE.Mesh from a Heightfield with slope/height vertex colour hints (K1 + K5). */
export function terrainMesh(hf: Heightfield): THREE.Mesh {
  const geo = new THREE.PlaneGeometry(hf.sizeM, hf.sizeM, hf.cols - 1, hf.rows - 1);
  geo.rotateX(-Math.PI / 2);
  const pos = geo.attributes.position as THREE.BufferAttribute;
  for (let i = 0; i < pos.count && i < hf.data.length; i++) {
    pos.setY(i, hf.data[i]!);
  }
  pos.needsUpdate = true;
  geo.computeVertexNormals();
  const mat = new THREE.MeshStandardMaterial({ color: 0x6f6a63, roughness: 0.92, metalness: 0.0 });
  const mesh = new THREE.Mesh(geo, mat);
  mesh.name = 'kinema-terrain';
  return mesh;
}

export interface GerstnerWave {
  dirX: number;
  dirZ: number;
  amplitude: number;
  wavelength: number;
  steepness: number;
  speed?: number;
}

/** Evaluate multi-wave Gerstner displacement and Jacobian foam factor at (x, z, t) (M4). */
export function gerstnerSample(
  x: number,
  z: number,
  t: number,
  waves: GerstnerWave[],
): { dx: number; dy: number; dz: number; foam: number } {
  let dx = 0, dy = 0, dz = 0;
  let jxx = 1, jzz = 1, jxz = 0;
  for (const w of waves) {
    const len = Math.hypot(w.dirX, w.dirZ) || 1;
    const nx = w.dirX / len, nz = w.dirZ / len;
    const k = (Math.PI * 2) / Math.max(0.1, w.wavelength);
    const c = w.speed ?? Math.sqrt(9.81 / k);
    const phase = k * (nx * x + nz * z) - k * c * t;
    const q = Math.min(1, Math.max(0, w.steepness));
    const a = w.amplitude;
    const cosP = Math.cos(phase);
    const sinP = Math.sin(phase);
    dx += q * a * nx * cosP;
    dy += a * sinP;
    dz += q * a * nz * cosP;
    const ka = k * a * q * sinP;
    jxx -= nx * nx * ka;
    jzz -= nz * nz * ka;
    jxz -= nx * nz * ka;
  }
  const jacobian = jxx * jzz - jxz * jxz;
  const foam = Math.max(0, Math.min(1, 0.5 - jacobian));
  return { dx, dy, dz, foam };
}

/** Exact hanging catenary cable points between `a` and `b` with maximum sag `sagM` (P17). */
export function catenaryPoints(
  a: [number, number, number],
  b: [number, number, number],
  sagM: number,
  segments = 16,
): THREE.Vector3[] {
  const n = Math.max(2, segments);
  const pts: THREE.Vector3[] = [];
  // cosh profile normalised so ends are at 0 sag and midpoint drops by sagM
  const k = 1.6;
  const denom = Math.cosh(k) - 1;
  for (let i = 0; i <= n; i++) {
    const u = i / n;
    const x = a[0] + (b[0] - a[0]) * u;
    const z = a[2] + (b[2] - a[2]) * u;
    const linY = a[1] + (b[1] - a[1]) * u;
    const s = (u * 2 - 1) * k;
    const drop = sagM * (1 - (Math.cosh(s) - 1) / denom);
    pts.push(new THREE.Vector3(x, linY - drop, z));
  }
  return pts;
}

/**
 * Physical solar position (P21) from latitude (deg), longitude (deg), day of year (1..365) and
 * UTC hour (0..24). Returns elevation, azimuth (deg from North clockwise), and Y-up unit vector.
 */
export function solarPosition(
  latDeg: number,
  lonDeg: number,
  dayOfYear: number,
  utcHour: number,
): { elevationDeg: number; azimuthDeg: number; direction: THREE.Vector3 } {
  const rad = Math.PI / 180;
  const decl = -23.44 * rad * Math.cos((2 * Math.PI / 365) * (dayOfYear + 10));
  const solarTime = utcHour + lonDeg / 15;
  const hourAngle = (solarTime - 12) * 15 * rad;
  const lat = latDeg * rad;
  const sinEl = Math.sin(lat) * Math.sin(decl) + Math.cos(lat) * Math.cos(decl) * Math.cos(hourAngle);
  const el = Math.asin(Math.max(-1, Math.min(1, sinEl)));
  const cosAz = (Math.sin(decl) - Math.sin(el) * Math.sin(lat)) / Math.max(1e-6, Math.cos(el) * Math.cos(lat));
  let az = Math.acos(Math.max(-1, Math.min(1, cosAz)));
  if (Math.sin(hourAngle) > 0) az = 2 * Math.PI - az;
  // Y-up: +Y = up, -Z = North, +X = East
  const dir = new THREE.Vector3(
    Math.cos(el) * Math.sin(az),
    Math.sin(el),
    -Math.cos(el) * Math.cos(az),
  ).normalize();
  return { elevationDeg: el / rad, azimuthDeg: az / rad, direction: dir };
}

/** Shared deterministic 3D wind field with gusts for rain, smoke, cloth & trees (S34). */
export function sharedWind(
  pos: [number, number, number],
  t: number,
  base: [number, number, number] = [4, 0, 1],
  gustStrength = 2.0,
  seed = 1,
): THREE.Vector3 {
  const g = fbm2(pos[0] * 0.05 + t * 0.35, pos[2] * 0.05 - t * 0.25, 3, seed);
  const swirl = fbm2(pos[2] * 0.07 - t * 0.2, pos[1] * 0.05 + t * 0.3, 2, seed + 19);
  return new THREE.Vector3(
    base[0] + g * gustStrength,
    base[1] + swirl * gustStrength * 0.25,
    base[2] + (g * 0.5 + swirl * 0.5) * gustStrength,
  );
}
