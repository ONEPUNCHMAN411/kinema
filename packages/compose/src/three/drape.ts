/**
 * Cloth, strands and inflate (Workstream F, L4 rules). Kinema's own XPBD solver (Macklin, Mueller and
 * Chentanez 2016, "XPBD: position-based simulation of compliant constrained dynamics"):
 * - **cloth** (`bakeDrape`): stretch constraints on mesh edges, bending as distance across each
 *   interior edge, pins that can ride a moving transform, gusting and turbulent wind as drag on
 *   triangles, sphere, capsule and plane colliders with friction, and fabric presets;
 * - **strands** (`bakeStrands`): chains for hair locks, tassels and ropes, rooted on a moving transform;
 * - **inflate**: gas pressure on a closed mesh (a force on every face, proportional to how far the
 *   volume is below its target), so the fabric decides the shape: stiff Mylar pillows and crinkles,
 *   a stretchy balloon swells. (A hard volume constraint fought inextensible fabric and tore it.)
 *
 * Everything is a pure function of its inputs: fixed timestep, fixed substeps, fixed constraint order
 * and seeded wind, so a bake is identical every time (the determinism contract). Bake once in setup,
 * then `applyDrape` / `applyStrands` per frame. L4 rules followed: substeps (8 per frame) with 4 iterations
 * (measured: long hanging cloth needs iterations to stop stretching), collision thickness below the edge
 * length, gusts plus turbulence, damping only between neighbours (no floaty global damping).
 *
 * Every bake records per-frame stats (worst stretch, fastest point, speed jumps, gravity scale) that
 * canvases put in the motion manifest (`coverage[].sims`) for SIM-STRAIN, SIM-POP and SIM-SCALE.
 */
import * as THREE from 'three';
import { MarchingCubes } from 'three/examples/jsm/objects/MarchingCubes.js';

// ------------------------------------------------------------------------------------------ fabrics

/** Fabric numbers. `density` kg/m^2 (strands: kg/m); compliances in m/N (0 = rigid); `damping` per
 * second, applied only to motion between neighbouring points (so it calms jiggle without slowing a
 * fall or a swing: global damping is what makes cloth look floaty, L4); `drag` is the aerodynamic
 * coefficient (air resistance acts even without wind). Tuned by behaviour (drop and wind tests), not copied
 * from Blender's units (L4). */
export interface Fabric {
  density: number;
  stretch: number;
  bend: number;
  damping: number;
  drag: number;
}

export type FabricName = 'silk' | 'chiffon' | 'cotton' | 'brocade' | 'leather' | 'hair' | 'rope';

export const FABRICS: Record<FabricName, Fabric> = {
  silk: { density: 0.06, stretch: 4e-7, bend: 0.4, damping: 0.08, drag: 1.3 },
  chiffon: { density: 0.035, stretch: 1e-6, bend: 1.2, damping: 0.06, drag: 1.7 },
  cotton: { density: 0.15, stretch: 5e-7, bend: 0.04, damping: 0.3, drag: 1.0 },
  brocade: { density: 0.3, stretch: 2e-7, bend: 0.004, damping: 0.5, drag: 0.8 },
  leather: { density: 0.6, stretch: 0, bend: 0.0004, damping: 1.0, drag: 0.5 },
  // Strands (density per metre of strand).
  hair: { density: 0.004, stretch: 1e-6, bend: 0.6, damping: 0.4, drag: 0.04 },
  rope: { density: 0.08, stretch: 1e-7, bend: 0.02, damping: 0.6, drag: 0.08 },
};

// ------------------------------------------------------------------------------------------ inputs

export type Collider =
  | { type: 'sphere'; center: THREE.Vector3Tuple; radius: number }
  | { type: 'capsule'; a: THREE.Vector3Tuple; b: THREE.Vector3Tuple; radius: number }
  | { type: 'plane'; point: THREE.Vector3Tuple; normal: THREE.Vector3Tuple };

export interface WindOptions {
  /** Mean wind velocity, units per second. */
  velocity: THREE.Vector3Tuple;
  /** Gust strength 0-1: the speed swings by this fraction. Default 0.4. */
  gust?: number;
  /** Seconds between gust peaks. Default 2.5. */
  gustPeriod?: number;
  /** Spatial turbulence 0-1 (direction wobble that varies over the cloth). Default 0.3. */
  turbulence?: number;
  /** Turbulence feature size in units. Default 0.5. */
  turbulenceScale?: number;
}

export interface SimOptions {
  /** Frames per second of the bake. Default 30. */
  fps?: number;
  /** Substeps per frame (L4: 5+ for clothing). Default 8. */
  substeps?: number;
  /** Constraint iterations per substep. Default 4: measured on a hanging 16-row strip, 8 substeps x 4
   * iterations kept silk under 3% and cotton and leather near 1% stretch at about 1 ms a frame, while
   * 16-20 substeps x 1 still stretched silk 3-5% and made stiff leather unstable (18%). */
  iterations?: number;
  /** Metres per scene unit, for gravity and masses. Default 1. */
  metresPerUnit?: number;
  /** Gravity scale (1 = Earth). Set `stylisedTime` if not 1, or SIM-SCALE warns. Default 1. */
  gravity?: number;
  /** Declares deliberately non-physical timing (slow-motion cloth, dreamlike float). */
  stylisedTime?: boolean;
  wind?: WindOptions;
  /** Colliders; a function receives seconds, for moving bodies. */
  colliders?: Collider[] | ((t: number) => Collider[]);
  /** Collision skin in units (keep it below the edge length). Default 0.01. */
  thickness?: number;
  /** Friction 0-1 against colliders. Default 0.3. */
  friction?: number;
  /** Seed for wind turbulence. */
  seed?: number;
  /** A name for the manifest and checks. */
  name?: string;
}

export interface DrapeOptions extends SimOptions {
  fabric?: FabricName | Fabric;
  /** Which welded points are pinned: indices, or a test on the rest position. */
  pin?: number[] | ((p: THREE.Vector3, index: number) => boolean);
  /** The transform pinned points ride (rest positions are multiplied by it), per seconds. */
  pinMatrix?: (t: number) => THREE.Matrix4;
  /** Long-range tethers from each point to its nearest pin (default on when anything is pinned).
   * They stop long pinned cloth stretching under its own weight and wind; turn off for cloth that
   * should drape far from its pins along folds (tethers measure straight-line rest distance). */
  tethers?: boolean;
  /** Inflate a closed mesh: `pressure` is the target volume as a multiple of the rest volume (a number
   * or per seconds); `stiffness` is the gas pressure in pascals per unit of missing volume ratio
   * (default 15). Inflate runs 12 iterations by default: measured on a refined box, 4 iterations at
   * stiffness 60 stretched 24-76%, 12 at 15 kept it near 9% at the worst corner edge. Refine to about
   * a sixth of the part's width (`refineMesh`); denser meshes need more iterations. */
  inflate?: { pressure: number | ((t: number) => number); stiffness?: number };
}

export interface StrandOptions extends SimOptions {
  fabric?: FabricName | Fabric;
  /** Root points and initial directions (units), one strand each. */
  roots: THREE.Vector3Tuple[];
  directions: THREE.Vector3Tuple[];
  /** Strand length in units, and segments per strand. Defaults 0.5 and 12. */
  length?: number | number[];
  segments?: number;
  /** The transform the roots ride, per seconds. */
  rootMatrix?: (t: number) => THREE.Matrix4;
}

export interface SimFrameStats {
  /** Worst stretch of any stretch constraint, as a fraction of rest length. */
  maxStrain: number;
  /** The 98th-percentile edge stretch: what the eye reads (corners of an inflated box always peak). */
  strainP98: number;
  /** Fastest point, units per second. */
  maxSpeed: number;
}

export interface SimBake {
  /** The frame where the solver produced non-finite values (the rest hold the last good frame). */
  failedAt?: number;
  kind: 'cloth' | 'strands' | 'inflate';
  name: string;
  fps: number;
  frames: number;
  /** Positions per frame (welded points, xyz). */
  positions: Float32Array[];
  stats: SimFrameStats[];
  /** Gravity actually used, in units/s^2, and what Earth gravity is in these units. */
  gravityUnits: number;
  earthUnits: number;
  stylisedTime: boolean;
}

// ------------------------------------------------------------------------------------------ solver

/** A seeded 3D value noise in [-1, 1] (deterministic, no dependency). */
function noise3(x: number, y: number, z: number, seed: number): number {
  const h = (i: number, j: number, k: number) => {
    let n = (i * 374761393 + j * 668265263 + k * 2147483647 + seed * 974634511) | 0;
    n = Math.imul(n ^ (n >>> 13), 1274126177);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
  };
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z);
  const xf = x - xi, yf = y - yi, zf = z - zi;
  const s = (t: number) => t * t * (3 - 2 * t);
  const u = s(xf), v = s(yf), w = s(zf);
  const l = (a: number, b: number, t: number) => a + (b - a) * t;
  const c = (dx: number, dy: number, dz: number) => h(xi + dx, yi + dy, zi + dz);
  const r = l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v), l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w);
  return r * 2 - 1;
}

class Xpbd {
  n: number;
  x: Float64Array;
  p: Float64Array;
  v: Float64Array;
  w: Float64Array;
  rest: Float64Array;
  // Distance constraints.
  ci: number[] = [];
  cj: number[] = [];
  cl: number[] = [];
  ca: number[] = [];
  stretchCount = 0;
  // Aerodynamic elements: triangles (cloth) or segments (strands), with areas in m^2 / lengths in m.
  tris: number[] = [];
  segs: number[] = [];
  segWidth = 0;
  // Volume (inflate).
  vol: { tris: number[]; rest: number; pressure: number | ((t: number) => number); stiffness: number } | null = null;
  pinned: number[] = [];
  // Long-range attachments (Kim, Chentanez and Mueller 2012): each free point may not get further from
  // its nearest pin than its rest distance; stops long cloth sagging out where iterations cannot reach.
  ti: number[] = [];
  tp: number[] = [];
  tl: number[] = [];

  constructor(rest: Float64Array) {
    this.n = rest.length / 3;
    this.rest = rest;
    this.x = Float64Array.from(rest);
    this.p = Float64Array.from(rest);
    this.v = new Float64Array(rest.length);
    this.w = new Float64Array(this.n);
  }

  addDistance(i: number, j: number, alpha: number): void {
    const dx = this.rest[3 * i]! - this.rest[3 * j]!, dy = this.rest[3 * i + 1]! - this.rest[3 * j + 1]!, dz = this.rest[3 * i + 2]! - this.rest[3 * j + 2]!;
    this.ci.push(i);
    this.cj.push(j);
    this.cl.push(Math.hypot(dx, dy, dz));
    this.ca.push(alpha);
  }

  volume(pos: Float64Array, tris: number[]): number {
    let v = 0;
    for (let t = 0; t < tris.length; t += 3) {
      const a = 3 * tris[t]!, b = 3 * tris[t + 1]!, c = 3 * tris[t + 2]!;
      v += pos[a]! * (pos[b + 1]! * pos[c + 2]! - pos[b + 2]! * pos[c + 1]!) - pos[a + 1]! * (pos[b]! * pos[c + 2]! - pos[b + 2]! * pos[c]!) + pos[a + 2]! * (pos[b]! * pos[c + 1]! - pos[b + 1]! * pos[c]!);
    }
    return v / 6;
  }
}

function resolveColliders(c: SimOptions['colliders'], t: number): Collider[] {
  return typeof c === 'function' ? c(t) : c ?? [];
}

function fabricOf(f: FabricName | Fabric | undefined, fallback: FabricName): Fabric {
  return typeof f === 'string' ? FABRICS[f] : f ?? FABRICS[fallback];
}

/** Runs a prepared solver for `frames` frames and records positions and stats. */
function run(
  s: Xpbd,
  o: SimOptions,
  frames: number,
  fab: Fabric,
  kind: SimBake['kind'],
  pinTargets: (t: number, out: Float64Array) => void,
): SimBake {
  const fps = o.fps ?? 30;
  const sub = Math.max(1, Math.round(o.substeps ?? 8));
  const iters = Math.max(1, Math.round(o.iterations ?? (kind === 'inflate' ? 12 : 4)));
  const mpu = o.metresPerUnit ?? 1;
  const earth = 9.81 / mpu;
  const g = earth * (o.gravity ?? 1);
  const thick = o.thickness ?? 0.01;
  const fric = o.friction ?? 0.3;
  const seed = o.seed ?? 1;
  const h = 1 / fps / sub;
  const damp = 1 - Math.exp(-fab.damping * h);
  const wind = o.wind;
  const pinPos = new Float64Array(s.n * 3);
  const positions: Float32Array[] = [];
  const stats: SimFrameStats[] = [];
  const force = new Float64Array(s.n * 3);
  const rhoAir = 1.2;

  const aero = fab.drag > 0;
  const windAt = (x: number, y: number, z: number, t: number, out: number[]) => {
    if (!wind) {
      out[0] = out[1] = out[2] = 0;
      return;
    }
    const period = wind.gustPeriod ?? 2.5;
    const gust = 1 + (wind.gust ?? 0.4) * (0.6 * Math.sin((2 * Math.PI * t) / period) + 0.4 * noise3(t / period, 0.5, 0.5, seed + 7));
    const tb = wind.turbulence ?? 0.3;
    const sc = wind.turbulenceScale ?? 0.5;
    const sp = Math.hypot(...wind.velocity);
    const q = t * 0.7;
    out[0] = wind.velocity[0] * gust + tb * sp * noise3(x / sc + q, y / sc, z / sc, seed);
    out[1] = wind.velocity[1] * gust + tb * sp * 0.5 * noise3(x / sc, y / sc + q, z / sc, seed + 1);
    out[2] = wind.velocity[2] * gust + tb * sp * noise3(x / sc, y / sc, z / sc + q, seed + 2);
  };

  const wv = [0, 0, 0];
  let t = 0;
  for (let f = 0; f < frames; f++) {
    let frameStrain = 0;
    if (f > 0) {
      for (let k = 0; k < sub; k++) {
        t += h;
        pinTargets(t, pinPos);
        const cols = resolveColliders(o.colliders, t);
        // External forces: gravity and aerodynamic drag from the wind (on triangles or segments).
        force.fill(0);
        if (aero) {
          for (let e = 0; e < s.tris.length; e += 3) {
            const a = s.tris[e]!, b = s.tris[e + 1]!, c = s.tris[e + 2]!;
            const ax = s.x[3 * a]!, ay = s.x[3 * a + 1]!, az = s.x[3 * a + 2]!;
            const e1x = s.x[3 * b]! - ax, e1y = s.x[3 * b + 1]! - ay, e1z = s.x[3 * b + 2]! - az;
            const e2x = s.x[3 * c]! - ax, e2y = s.x[3 * c + 1]! - ay, e2z = s.x[3 * c + 2]! - az;
            let nx = e1y * e2z - e1z * e2y, ny = e1z * e2x - e1x * e2z, nz = e1x * e2y - e1y * e2x;
            const len = Math.sqrt(nx * nx + ny * ny + nz * nz);
            if (len === 0) continue;
            const areaM2 = (len / 2) * mpu * mpu;
            nx /= len; ny /= len; nz /= len;
            const cx = (ax + s.x[3 * b]! + s.x[3 * c]!) / 3, cy = (ay + s.x[3 * b + 1]! + s.x[3 * c + 1]!) / 3, cz = (az + s.x[3 * b + 2]! + s.x[3 * c + 2]!) / 3;
            windAt(cx, cy, cz, t, wv);
            const rvx = wv[0]! - (s.v[3 * a]! + s.v[3 * b]! + s.v[3 * c]!) / 3;
            const rvy = wv[1]! - (s.v[3 * a + 1]! + s.v[3 * b + 1]! + s.v[3 * c + 1]!) / 3;
            const rvz = wv[2]! - (s.v[3 * a + 2]! + s.v[3 * b + 2]! + s.v[3 * c + 2]!) / 3;
            const vnU = rvx * nx + rvy * ny + rvz * nz;
            const vn = vnU * mpu;
            // Pressure drag on the face: 0.5 rho Cd A |vn| vn, in newtons, converted back to units.
            const fmag = (0.5 * rhoAir * fab.drag * areaM2 * Math.abs(vn) * vn) / mpu / 3;
            // Skin friction along the face (what streams a sash out downwind): Cf = 0.01 Cd, about a flat
            // plate's ratio; 0.1 pulled the sash straight and killed its flutter.
            const tx = rvx - vnU * nx, ty = rvy - vnU * ny, tz = rvz - vnU * nz;
            const vt = Math.sqrt(tx * tx + ty * ty + tz * tz) * mpu;
            const ft = (0.5 * rhoAir * 0.01 * fab.drag * areaM2 * vt) / 3; // times the tangential velocity in units
            for (const i of [a, b, c]) {
              force[3 * i] += fmag * nx + ft * tx;
              force[3 * i + 1] += fmag * ny + ft * ty;
              force[3 * i + 2] += fmag * nz + ft * tz;
            }
          }
          for (let e = 0; e < s.segs.length; e += 2) {
            const a = s.segs[e]!, b = s.segs[e + 1]!;
            const dx = s.x[3 * b]! - s.x[3 * a]!, dy = s.x[3 * b + 1]! - s.x[3 * a + 1]!, dz = s.x[3 * b + 2]! - s.x[3 * a + 2]!;
            const L = Math.sqrt(dx * dx + dy * dy + dz * dz);
            if (L === 0) continue;
            const tx = dx / L, ty = dy / L, tz = dz / L;
            windAt((s.x[3 * a]! + s.x[3 * b]!) / 2, (s.x[3 * a + 1]! + s.x[3 * b + 1]!) / 2, (s.x[3 * a + 2]! + s.x[3 * b + 2]!) / 2, t, wv);
            let rvx = wv[0]! - (s.v[3 * a]! + s.v[3 * b]!) / 2, rvy = wv[1]! - (s.v[3 * a + 1]! + s.v[3 * b + 1]!) / 2, rvz = wv[2]! - (s.v[3 * a + 2]! + s.v[3 * b + 2]!) / 2;
            const along = rvx * tx + rvy * ty + rvz * tz;
            rvx -= along * tx; rvy -= along * ty; rvz -= along * tz;
            const sp = Math.sqrt(rvx * rvx + rvy * rvy + rvz * rvz) * mpu;
            const k = (0.5 * rhoAir * fab.drag * L * mpu * sp) / 2; // per end, times relative velocity (m/s)
            for (const i of [a, b]) {
              force[3 * i] += k * rvx;
              force[3 * i + 1] += k * rvy;
              force[3 * i + 2] += k * rvz;
            }
          }
        }
        // Inflate: gas pressure on every face, P = stiffness x (target volume / volume - 1), in pascals.
        if (s.vol) {
          const target = (typeof s.vol.pressure === 'function' ? s.vol.pressure(t) : s.vol.pressure) * s.vol.rest;
          const V = s.volume(s.x, s.vol.tris);
          const P = s.vol.stiffness * (V > 1e-15 ? target / V - 1 : 0);
          const T = s.vol.tris;
          for (let e = 0; e < T.length; e += 3) {
            const a = T[e]!, b = T[e + 1]!, c = T[e + 2]!;
            const e1x = s.x[3 * b]! - s.x[3 * a]!, e1y = s.x[3 * b + 1]! - s.x[3 * a + 1]!, e1z = s.x[3 * b + 2]! - s.x[3 * a + 2]!;
            const e2x = s.x[3 * c]! - s.x[3 * a]!, e2y = s.x[3 * c + 1]! - s.x[3 * a + 1]!, e2z = s.x[3 * c + 2]! - s.x[3 * a + 2]!;
            // Half the cross product is the area vector (units^2); in m^2 times P gives newtons, /mpu for units.
            const k = (P * mpu * mpu) / 2 / mpu / 3;
            const fx = (e1y * e2z - e1z * e2y) * k, fy = (e1z * e2x - e1x * e2z) * k, fz = (e1x * e2y - e1y * e2x) * k;
            for (const i of [a, b, c]) {
              force[3 * i] += fx;
              force[3 * i + 1] += fy;
              force[3 * i + 2] += fz;
            }
          }
        }
        // Predict.
        for (let i = 0; i < s.n; i++) {
          const wi = s.w[i]!;
          const o3 = 3 * i;
          if (wi === 0) {
            s.p[o3] = pinPos[o3]!;
            s.p[o3 + 1] = pinPos[o3 + 1]!;
            s.p[o3 + 2] = pinPos[o3 + 2]!;
            continue;
          }
          s.v[o3] += h * force[o3]! * wi;
          s.v[o3 + 1] += h * (force[o3 + 1]! * wi - g);
          s.v[o3 + 2] += h * force[o3 + 2]! * wi;
          s.p[o3] = s.x[o3]! + h * s.v[o3]!;
          s.p[o3 + 1] = s.x[o3 + 1]! + h * s.v[o3 + 1]!;
          s.p[o3 + 2] = s.x[o3 + 2]! + h * s.v[o3 + 2]!;
        }
        for (let it = 0; it < iters; it++) {
          // Distance constraints (stretch, then bend), Gauss-Seidel in a fixed order.
          for (let c = 0; c < s.ci.length; c++) {
            const i = s.ci[c]!, j = s.cj[c]!;
            const wi = s.w[i]!, wj = s.w[j]!;
            const ws = wi + wj;
            if (ws === 0) continue;
            const dx = s.p[3 * i]! - s.p[3 * j]!, dy = s.p[3 * i + 1]! - s.p[3 * j + 1]!, dz = s.p[3 * i + 2]! - s.p[3 * j + 2]!;
            const L = Math.sqrt(dx * dx + dy * dy + dz * dz);
            if (L < 1e-12) continue;
            const C = L - s.cl[c]!;
            const dl = -C / (ws + s.ca[c]! / (h * h));
            const sx = (dl * dx) / L, sy = (dl * dy) / L, sz = (dl * dz) / L;
            s.p[3 * i] += wi * sx; s.p[3 * i + 1] += wi * sy; s.p[3 * i + 2] += wi * sz;
            s.p[3 * j] -= wj * sx; s.p[3 * j + 1] -= wj * sy; s.p[3 * j + 2] -= wj * sz;
          }
          // Tethers (unilateral): pull a point back only when it is further from its pin than at rest.
          for (let c = 0; c < s.ti.length; c++) {
            const i = s.ti[c]!, j = s.tp[c]!;
            const dx = s.p[3 * i]! - s.p[3 * j]!, dy = s.p[3 * i + 1]! - s.p[3 * j + 1]!, dz = s.p[3 * i + 2]! - s.p[3 * j + 2]!;
            const L = Math.sqrt(dx * dx + dy * dy + dz * dz);
            const max = s.tl[c]!;
            if (L > max && L > 1e-12) {
              const k = (L - max) / L;
              s.p[3 * i] -= dx * k;
              s.p[3 * i + 1] -= dy * k;
              s.p[3 * i + 2] -= dz * k;
            }
          }
          // Colliders: push out to the skin, with friction on the tangential motion.
          for (const col of cols) {
            for (let i = 0; i < s.n; i++) {
              if (s.w[i] === 0) continue;
              const o3 = 3 * i;
              let nx = 0, ny = 0, nz = 0, depth = 0;
              const px = s.p[o3]!, py = s.p[o3 + 1]!, pz = s.p[o3 + 2]!;
              if (col.type === 'plane') {
                const [qx, qy, qz] = col.point;
                const nl = Math.hypot(...col.normal);
                nx = col.normal[0] / nl; ny = col.normal[1] / nl; nz = col.normal[2] / nl;
                depth = thick - ((px - qx) * nx + (py - qy) * ny + (pz - qz) * nz);
              } else {
                let cx: number, cy: number, cz: number;
                if (col.type === 'sphere') {
                  [cx, cy, cz] = col.center;
                } else {
                  const [ax, ay, az] = col.a;
                  const [bx, by, bz] = col.b;
                  const abx = bx - ax, aby = by - ay, abz = bz - az;
                  const tt = Math.min(1, Math.max(0, ((px - ax) * abx + (py - ay) * aby + (pz - az) * abz) / (abx * abx + aby * aby + abz * abz || 1)));
                  cx = ax + tt * abx; cy = ay + tt * aby; cz = az + tt * abz;
                }
                const dx = px - cx, dy = py - cy, dz = pz - cz;
                const d = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1e-9;
                nx = dx / d; ny = dy / d; nz = dz / d;
                depth = col.radius + thick - d;
              }
              if (depth <= 0) continue;
              s.p[o3] = px + nx * depth;
              s.p[o3 + 1] = py + ny * depth;
              s.p[o3 + 2] = pz + nz * depth;
              // Friction: remove a share of this substep's tangential travel.
              const mx = s.p[o3]! - s.x[o3]!, my = s.p[o3 + 1]! - s.x[o3 + 1]!, mz = s.p[o3 + 2]! - s.x[o3 + 2]!;
              const mn = mx * nx + my * ny + mz * nz;
              s.p[o3] -= fric * (mx - mn * nx);
              s.p[o3 + 1] -= fric * (my - mn * ny);
              s.p[o3 + 2] -= fric * (mz - mn * nz);
            }
          }
        }
        // Velocities from positions, then commit.
        for (let i = 0; i < 3 * s.n; i++) {
          s.v[i] = (s.p[i]! - s.x[i]!) / h;
          s.x[i] = s.p[i]!;
        }
        // Internal damping: shrink the relative velocity along each stretch edge (momentum-preserving).
        if (damp > 0) {
          for (let c = 0; c < s.stretchCount; c++) {
            const i = s.ci[c]!, j = s.cj[c]!;
            const wi = s.w[i]!, wj = s.w[j]!;
            const ws = wi + wj;
            if (ws === 0) continue;
            let dx = s.x[3 * j]! - s.x[3 * i]!, dy = s.x[3 * j + 1]! - s.x[3 * i + 1]!, dz = s.x[3 * j + 2]! - s.x[3 * i + 2]!;
            const L = Math.sqrt(dx * dx + dy * dy + dz * dz);
            if (L < 1e-12) continue;
            dx /= L; dy /= L; dz /= L;
            const rv = (s.v[3 * j]! - s.v[3 * i]!) * dx + (s.v[3 * j + 1]! - s.v[3 * i + 1]!) * dy + (s.v[3 * j + 2]! - s.v[3 * i + 2]!) * dz;
            const imp = (damp * rv) / ws;
            s.v[3 * i] += wi * imp * dx; s.v[3 * i + 1] += wi * imp * dy; s.v[3 * i + 2] += wi * imp * dz;
            s.v[3 * j] -= wj * imp * dx; s.v[3 * j + 1] -= wj * imp * dy; s.v[3 * j + 2] -= wj * imp * dz;
          }
        }
      }
    } else {
      pinTargets(0, pinPos);
      for (let i = 0; i < s.n; i++) {
        if (s.w[i] === 0) {
          s.x[3 * i] = pinPos[3 * i]!;
          s.x[3 * i + 1] = pinPos[3 * i + 1]!;
          s.x[3 * i + 2] = pinPos[3 * i + 2]!;
        }
      }
    }
    const strains = new Float64Array(s.stretchCount);
    for (let c = 0; c < s.stretchCount; c++) {
      const i = s.ci[c]!, j = s.cj[c]!;
      const L = Math.sqrt((s.x[3 * i]! - s.x[3 * j]!) * (s.x[3 * i]! - s.x[3 * j]!) + (s.x[3 * i + 1]! - s.x[3 * j + 1]!) * (s.x[3 * i + 1]! - s.x[3 * j + 1]!) + (s.x[3 * i + 2]! - s.x[3 * j + 2]!) * (s.x[3 * i + 2]! - s.x[3 * j + 2]!));
      strains[c] = Math.abs(L - s.cl[c]!) / (s.cl[c]! || 1);
      frameStrain = Math.max(frameStrain, strains[c]!);
    }
    strains.sort();
    const p98 = strains.length ? strains[Math.min(strains.length - 1, Math.floor(0.98 * strains.length))]! : 0;
    let maxSpeed = 0;
    for (let i = 0; i < s.n; i++) maxSpeed = Math.max(maxSpeed, Math.sqrt((s.v[3 * i]!) * (s.v[3 * i]!) + (s.v[3 * i + 1]!) * (s.v[3 * i + 1]!) + (s.v[3 * i + 2]!) * (s.v[3 * i + 2]!)));
    const finite = Number.isFinite(frameStrain) && Number.isFinite(maxSpeed) && s.x.every(Number.isFinite);
    if (!finite) {
      // Hold the last good frame for the rest of the bake; the record says it failed (SIM-POP error).
      const last = positions[positions.length - 1] ?? Float32Array.from(s.rest);
      for (let k = f; k < frames; k++) {
        positions.push(last);
        stats.push({ maxStrain: stats[stats.length - 1]?.maxStrain ?? 0, strainP98: stats[stats.length - 1]?.strainP98 ?? 0, maxSpeed: 0 });
      }
      return { kind, name: o.name ?? kind, fps, frames, positions, stats, gravityUnits: g, earthUnits: earth, stylisedTime: !!o.stylisedTime, failedAt: f };
    }
    positions.push(Float32Array.from(s.x));
    stats.push({ maxStrain: frameStrain, strainP98: p98, maxSpeed });
  }
  return { kind, name: o.name ?? kind, fps, frames, positions, stats, gravityUnits: g, earthUnits: earth, stylisedTime: !!o.stylisedTime };
}

/** Positions at a fractional frame, blended between the two baked frames around it. */
export function framePositions(bake: SimBake, frame: number, out?: Float32Array): Float32Array {
  const fc = Math.min(bake.frames - 1, Math.max(0, frame));
  const f0 = Math.floor(fc);
  const f1 = Math.min(bake.frames - 1, f0 + 1);
  const t = fc - f0;
  const a = bake.positions[f0]!, b = bake.positions[f1]!;
  const o = out ?? new Float32Array(a.length);
  for (let i = 0; i < a.length; i++) o[i] = a[i]! + (b[i]! - a[i]!) * t;
  return o;
}

// ------------------------------------------------------------------------------------------ cloth

export interface DrapeMesh {
  /** Welded rest positions. */
  rest: Float64Array;
  /** For each vertex of the source geometry, its welded point. */
  map: Uint32Array;
  /** Triangles over welded points. */
  tris: number[];
}

/** Weld a geometry by position (UV seams and hard edges share one simulated point). */
export function weldGeometry(geometry: THREE.BufferGeometry, tolerance = 1e-6): DrapeMesh {
  const pos = geometry.attributes.position as THREE.BufferAttribute;
  const keys = new Map<string, number>();
  const rest: number[] = [];
  const map = new Uint32Array(pos.count);
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    const k = `${Math.round(x / tolerance)},${Math.round(y / tolerance)},${Math.round(z / tolerance)}`;
    let id = keys.get(k);
    if (id === undefined) {
      id = rest.length / 3;
      keys.set(k, id);
      rest.push(x, y, z);
    }
    map[i] = id;
  }
  const tris: number[] = [];
  const idx = geometry.index;
  const count = idx ? idx.count : pos.count;
  for (let t = 0; t < count; t += 3) {
    const a = map[idx ? idx.getX(t) : t]!, b = map[idx ? idx.getX(t + 1) : t + 1]!, c = map[idx ? idx.getX(t + 2) : t + 2]!;
    if (a !== b && b !== c && c !== a) tris.push(a, b, c);
  }
  return { rest: Float64Array.from(rest), map, tris };
}

/**
 * Split every edge longer than `maxEdge` (units) until none is, keeping a closed mesh closed: the split
 * is decided per edge, so the two triangles that share an edge always agree (no T-junctions, unlike
 * three's TessellateModifier, which splits each triangle on its own). Returns an indexed geometry of
 * the welded surface (positions only; normals recomputed).
 */
export function refineMesh(geometry: THREE.BufferGeometry, maxEdge: number, maxPasses = 10): THREE.BufferGeometry {
  const w = weldGeometry(geometry);
  const pos = Array.from(w.rest);
  let tris = w.tris.slice();
  const len = (a: number, b: number) => Math.hypot(pos[3 * a]! - pos[3 * b]!, pos[3 * a + 1]! - pos[3 * b + 1]!, pos[3 * a + 2]! - pos[3 * b + 2]!);
  for (let pass = 0; pass < maxPasses; pass++) {
    const mid = new Map<string, number>();
    const key = (a: number, b: number) => (a < b ? `${a}_${b}` : `${b}_${a}`);
    for (let t = 0; t < tris.length; t += 3) {
      for (let k = 0; k < 3; k++) {
        const a = tris[t + k]!, b = tris[t + ((k + 1) % 3)]!;
        const kk = key(a, b);
        if (!mid.has(kk) && len(a, b) > maxEdge) {
          mid.set(kk, pos.length / 3);
          pos.push((pos[3 * a]! + pos[3 * b]!) / 2, (pos[3 * a + 1]! + pos[3 * b + 1]!) / 2, (pos[3 * a + 2]! + pos[3 * b + 2]!) / 2);
        }
      }
    }
    if (mid.size === 0) break;
    const out: number[] = [];
    for (let t = 0; t < tris.length; t += 3) {
      const v = [tris[t]!, tris[t + 1]!, tris[t + 2]!];
      const m = [0, 1, 2].map((k) => mid.get(key(v[k]!, v[(k + 1) % 3]!)));
      const n = m.filter((x) => x !== undefined).length;
      if (n === 0) out.push(v[0]!, v[1]!, v[2]!);
      else if (n === 3) {
        const [ab, bc, ca] = m as number[];
        out.push(v[0]!, ab!, ca!, ab!, v[1]!, bc!, ca!, bc!, v[2]!, ab!, bc!, ca!);
      } else if (n === 1) {
        const k = m.findIndex((x) => x !== undefined);
        const a = v[k]!, b = v[(k + 1) % 3]!, c = v[(k + 2) % 3]!, x = m[k]!;
        out.push(a, x, c, x, b, c);
      } else {
        // Two split edges: the unsplit one is k; fan the quad from its far corner.
        const k = m.findIndex((x) => x === undefined);
        const a = v[k]!, b = v[(k + 1) % 3]!, c = v[(k + 2) % 3]!;
        const bc = m[(k + 1) % 3]!, ca = m[(k + 2) % 3]!;
        out.push(ca, bc, c, a, b, bc, a, bc, ca);
      }
    }
    tris = out;
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(Float32Array.from(pos), 3));
  g.setIndex(tris);
  g.computeVertexNormals();
  return g;
}

/**
 * A closed balloon shell for flat shapes (glyphs from `glyphShapes`, logos): the shapes' 2D distance
 * field, extruded to `depth` and rounded by `round`, turned into an even triangle mesh by marching
 * cubes with cells of about `cell` units. Extruded text has long sliver triangles that no cloth solver
 * handles; this is what inflating text should start from.
 */
export function balloonGeometry(shapes: THREE.Shape[], opts: { depth?: number; cell?: number; round?: number } = {}): THREE.BufferGeometry {
  const depth = opts.depth ?? 0.12;
  const half = depth / 2;
  const round = opts.round ?? depth * 0.3;
  const loops: THREE.Vector2[][] = [];
  for (const sh of shapes) {
    const pts = sh.extractPoints(12);
    loops.push(pts.shape, ...pts.holes);
  }
  const all = loops.flat();
  const lo = new THREE.Vector2(Math.min(...all.map((p) => p.x)), Math.min(...all.map((p) => p.y)));
  const hi = new THREE.Vector2(Math.max(...all.map((p) => p.x)), Math.max(...all.map((p) => p.y)));
  const pad = depth + round;
  const size = Math.max(hi.x - lo.x, hi.y - lo.y, depth) + 2 * pad;
  const cell = opts.cell ?? size / 64;
  const n = Math.min(160, Math.max(16, Math.ceil(size / cell)));
  const cx = (lo.x + hi.x) / 2, cy = (lo.y + hi.y) / 2;
  // 2D signed distance on the grid's XY plane (even-odd inside test over every loop).
  const sd2 = new Float32Array(n * n);
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const x = cx + ((i / (n - 1)) * 2 - 1) * (size / 2);
      const y = cy + ((j / (n - 1)) * 2 - 1) * (size / 2);
      let best = Infinity;
      let inside = false;
      for (const L of loops) {
        for (let k = 0, m = L.length - 1; k < L.length; m = k++) {
          const a = L[m]!, b = L[k]!;
          if (a.y > y !== b.y > y && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
          const abx = b.x - a.x, aby = b.y - a.y;
          const t = Math.max(0, Math.min(1, ((x - a.x) * abx + (y - a.y) * aby) / (abx * abx + aby * aby || 1)));
          const dx = x - a.x - t * abx, dy = y - a.y - t * aby;
          best = Math.min(best, dx * dx + dy * dy);
        }
      }
      sd2[j * n + i] = (inside ? -1 : 1) * Math.sqrt(best);
    }
  }
  const mc = new MarchingCubes(n, new THREE.MeshBasicMaterial(), false, false, 400000);
  mc.isolation = 0;
  for (let k = 0; k < n; k++) {
    const z = ((k / (n - 1)) * 2 - 1) * (size / 2);
    for (let j = 0; j < n; j++) {
      for (let i = 0; i < n; i++) {
        // A rounded slab: the 2D distance combined with the slab's |z|, then rounded.
        const qx = sd2[j * n + i]! + round, qz = Math.abs(z) - half + round;
        const sd = Math.hypot(Math.max(qx, 0), Math.max(qz, 0)) + Math.min(Math.max(qx, qz), 0) - round;
        mc.field[i + j * n + k * n * n] = -sd;
      }
    }
  }
  mc.update();
  const count = (mc as unknown as { count: number }).count;
  const src = (mc as unknown as { positionArray: Float32Array }).positionArray;
  const pos = new Float32Array(count * 3);
  for (let v = 0; v < count; v++) {
    pos[3 * v] = cx + src[3 * v]! * (size / 2) * ((n - 1) / n) ;
    pos[3 * v + 1] = cy + src[3 * v + 1]! * (size / 2) * ((n - 1) / n);
    pos[3 * v + 2] = src[3 * v + 2]! * (size / 2) * ((n - 1) / n);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  const w = weldGeometry(g, cell * 0.15);
  const out = new THREE.BufferGeometry();
  out.setAttribute('position', new THREE.BufferAttribute(Float32Array.from(w.rest), 3));
  out.setIndex(w.tris);
  out.computeVertexNormals();
  return out;
}

/**
 * Bake cloth on `geometry` (its local space, in units) for `frames` frames. With `inflate` the mesh
 * must be closed. Returns the bake and the weld map for `applyDrape`.
 */
export function bakeDrape(geometry: THREE.BufferGeometry, frames: number, opts: DrapeOptions = {}): SimBake & { mesh: DrapeMesh } {
  const mesh = weldGeometry(geometry);
  const fab = fabricOf(opts.fabric, 'cotton');
  const s = new Xpbd(mesh.rest);
  const mpu = opts.metresPerUnit ?? 1;
  // Masses: a third of each triangle's area times the areal density.
  const mass = new Float64Array(s.n);
  for (let t = 0; t < mesh.tris.length; t += 3) {
    const [a, b, c] = [mesh.tris[t]!, mesh.tris[t + 1]!, mesh.tris[t + 2]!];
    const r = mesh.rest;
    const e1 = [r[3 * b]! - r[3 * a]!, r[3 * b + 1]! - r[3 * a + 1]!, r[3 * b + 2]! - r[3 * a + 2]!];
    const e2 = [r[3 * c]! - r[3 * a]!, r[3 * c + 1]! - r[3 * a + 1]!, r[3 * c + 2]! - r[3 * a + 2]!];
    const area = (Math.hypot(e1[1]! * e2[2]! - e1[2]! * e2[1]!, e1[2]! * e2[0]! - e1[0]! * e2[2]!, e1[0]! * e2[1]! - e1[1]! * e2[0]!) / 2) * mpu * mpu;
    for (const i of [a, b, c]) mass[i] += (area * fab.density) / 3;
  }
  for (let i = 0; i < s.n; i++) s.w[i] = mass[i]! > 0 ? 1 / mass[i]! : 0;
  // Pins.
  const pinned = new Set<number>();
  if (Array.isArray(opts.pin)) opts.pin.forEach((i) => pinned.add(i));
  else if (opts.pin) {
    const v = new THREE.Vector3();
    for (let i = 0; i < s.n; i++) if (opts.pin(v.set(mesh.rest[3 * i]!, mesh.rest[3 * i + 1]!, mesh.rest[3 * i + 2]!), i)) pinned.add(i);
  }
  for (const i of pinned) s.w[i] = 0;
  s.pinned = [...pinned].sort((a, b) => a - b);
  // Stretch on every edge (once), then bending across every interior edge.
  const edgeTris = new Map<string, number[]>();
  for (let t = 0; t < mesh.tris.length; t += 3) {
    const tri = [mesh.tris[t]!, mesh.tris[t + 1]!, mesh.tris[t + 2]!];
    for (let k = 0; k < 3; k++) {
      const a = tri[k]!, b = tri[(k + 1) % 3]!, opp = tri[(k + 2) % 3]!;
      const key = a < b ? `${a}_${b}` : `${b}_${a}`;
      const list = edgeTris.get(key);
      if (list) list.push(opp);
      else edgeTris.set(key, [opp]);
    }
  }
  const sortedEdges = [...edgeTris.keys()].sort();
  for (const key of sortedEdges) {
    const [a, b] = key.split('_').map(Number) as [number, number];
    s.addDistance(a, b, fab.stretch / mpu);
  }
  s.stretchCount = s.ci.length;
  for (const key of sortedEdges) {
    const opp = edgeTris.get(key)!;
    if (opp.length === 2) s.addDistance(opp[0]!, opp[1]!, fab.bend / mpu);
  }
  s.tris = mesh.tris;
  if (s.pinned.length > 0 && opts.tethers !== false) {
    const slack = 1.02; // 2% allowance so tethers never fight the stretch constraints at rest
    for (let i = 0; i < s.n; i++) {
      if (s.w[i] === 0) continue;
      let best = -1;
      let bd = Infinity;
      for (const j of s.pinned) {
        const dx = mesh.rest[3 * i]! - mesh.rest[3 * j]!, dy = mesh.rest[3 * i + 1]! - mesh.rest[3 * j + 1]!, dz = mesh.rest[3 * i + 2]! - mesh.rest[3 * j + 2]!;
        const dd = dx * dx + dy * dy + dz * dz;
        if (dd < bd) {
          bd = dd;
          best = j;
        }
      }
      s.ti.push(i);
      s.tp.push(best);
      s.tl.push(Math.sqrt(bd) * slack);
    }
  }
  if (opts.inflate && s.volume(mesh.rest, mesh.tris) < 0) {
    for (let t = 0; t < mesh.tris.length; t += 3) [mesh.tris[t + 1], mesh.tris[t + 2]] = [mesh.tris[t + 2]!, mesh.tris[t + 1]!];
  }
  if (opts.inflate) {
    s.vol = { tris: mesh.tris, rest: s.volume(mesh.rest, mesh.tris), pressure: opts.inflate.pressure, stiffness: opts.inflate.stiffness ?? 15 };
  }
  const m = new THREE.Matrix4();
  const v = new THREE.Vector3();
  const pinTargets = (t: number, out: Float64Array) => {
    if (opts.pinMatrix) m.copy(opts.pinMatrix(t));
    for (const i of s.pinned) {
      v.set(mesh.rest[3 * i]!, mesh.rest[3 * i + 1]!, mesh.rest[3 * i + 2]!);
      if (opts.pinMatrix) v.applyMatrix4(m);
      out[3 * i] = v.x;
      out[3 * i + 1] = v.y;
      out[3 * i + 2] = v.z;
    }
  };
  const bake = run(s, opts, frames, fab, opts.inflate ? 'inflate' : 'cloth', pinTargets);
  return { ...bake, mesh };
}

/** Write frame `frame` of a cloth bake into `target` (the geometry that was baked) and tag it. */
export function applyDrape(target: THREE.Mesh, bake: SimBake & { mesh: DrapeMesh }, frame: number): void {
  const f = Math.min(bake.frames - 1, Math.max(0, Math.round(frame)));
  const src = framePositions(bake, frame);
  const pos = target.geometry.attributes.position as THREE.BufferAttribute;
  for (let i = 0; i < pos.count; i++) {
    const k = bake.mesh.map[i]!;
    pos.setXYZ(i, src[3 * k]!, src[3 * k + 1]!, src[3 * k + 2]!);
  }
  pos.needsUpdate = true;
  // Area-weighted normals per welded point, so seams and non-indexed meshes shade smoothly.
  const T = bake.mesh.tris;
  const wn = new Float32Array(src.length);
  for (let e = 0; e < T.length; e += 3) {
    const a = 3 * T[e]!, b = 3 * T[e + 1]!, c = 3 * T[e + 2]!;
    const e1x = src[b]! - src[a]!, e1y = src[b + 1]! - src[a + 1]!, e1z = src[b + 2]! - src[a + 2]!;
    const e2x = src[c]! - src[a]!, e2y = src[c + 1]! - src[a + 1]!, e2z = src[c + 2]! - src[a + 2]!;
    const nx = e1y * e2z - e1z * e2y, ny = e1z * e2x - e1x * e2z, nz = e1x * e2y - e1y * e2x;
    for (const v of [a, b, c]) {
      wn[v] += nx;
      wn[v + 1] += ny;
      wn[v + 2] += nz;
    }
  }
  let nor = target.geometry.attributes.normal as THREE.BufferAttribute | undefined;
  if (!nor || nor.count !== pos.count) {
    nor = new THREE.BufferAttribute(new Float32Array(pos.count * 3), 3);
    target.geometry.setAttribute('normal', nor);
  }
  for (let i = 0; i < pos.count; i++) {
    const k = 3 * bake.mesh.map[i]!;
    const l = Math.hypot(wn[k]!, wn[k + 1]!, wn[k + 2]!) || 1;
    nor.setXYZ(i, wn[k]! / l, wn[k + 1]! / l, wn[k + 2]! / l);
  }
  nor.needsUpdate = true;
  target.geometry.computeBoundingSphere();
  tagSim(target, bake, f);
}

// ------------------------------------------------------------------------------------------ strands

/** Bake strands (hair locks, tassels, ropes) growing from `roots` along `directions`. */
export function bakeStrands(frames: number, opts: StrandOptions): SimBake & { strands: number; points: number } {
  const fab = fabricOf(opts.fabric, 'hair');
  const segs = Math.max(2, Math.round(opts.segments ?? 12));
  const mpu = opts.metresPerUnit ?? 1;
  const rest: number[] = [];
  opts.roots.forEach((r, k) => {
    const d = new THREE.Vector3(...opts.directions[k]!).normalize();
    const len = Array.isArray(opts.length) ? opts.length[k] ?? 0.5 : opts.length ?? 0.5;
    for (let i = 0; i <= segs; i++) rest.push(r[0] + d.x * (len * i) / segs, r[1] + d.y * (len * i) / segs, r[2] + d.z * (len * i) / segs);
  });
  const s = new Xpbd(Float64Array.from(rest));
  const per = segs + 1;
  for (let k = 0; k < opts.roots.length; k++) {
    const len = Array.isArray(opts.length) ? opts.length[k] ?? 0.5 : opts.length ?? 0.5;
    const segMass = ((len / segs) * mpu * fab.density);
    for (let i = 0; i < per; i++) s.w[k * per + i] = i === 0 ? 0 : 1 / segMass;
    // The first two points are pinned so the strand leaves the root in its direction.
    s.w[k * per + 1] = 0;
    for (let i = 0; i < segs; i++) {
      s.addDistance(k * per + i, k * per + i + 1, fab.stretch / mpu);
      s.segs.push(k * per + i, k * per + i + 1);
    }
  }
  s.stretchCount = s.ci.length;
  for (let k = 0; k < opts.roots.length; k++) for (let i = 0; i + 2 < per; i++) s.addDistance(k * per + i, k * per + i + 2, fab.bend / mpu);
  s.pinned = [];
  for (let k = 0; k < opts.roots.length; k++) s.pinned.push(k * per, k * per + 1);
  // Tethers from every point to its strand's root (a strand cannot be longer than it is).
  for (let k = 0; k < opts.roots.length; k++) {
    const len = Array.isArray(opts.length) ? opts.length[k] ?? 0.5 : opts.length ?? 0.5;
    for (let i = 2; i < per; i++) {
      s.ti.push(k * per + i);
      s.tp.push(k * per);
      s.tl.push(((len * i) / segs) * 1.01);
    }
  }
  const m = new THREE.Matrix4();
  const v = new THREE.Vector3();
  const pinTargets = (t: number, out: Float64Array) => {
    if (opts.rootMatrix) m.copy(opts.rootMatrix(t));
    for (const i of s.pinned) {
      v.set(s.rest[3 * i]!, s.rest[3 * i + 1]!, s.rest[3 * i + 2]!);
      if (opts.rootMatrix) v.applyMatrix4(m);
      out[3 * i] = v.x;
      out[3 * i + 1] = v.y;
      out[3 * i + 2] = v.z;
    }
  };
  const bake = run(s, opts, frames, fab, 'strands', pinTargets);
  return { ...bake, strands: opts.roots.length, points: per };
}

/**
 * A tube mesh for strand bakes (`radius` at the root, tapering to `tip` x radius), updated in place by
 * `applyStrands`. `sides` around each tube.
 */
export function strandMesh(bake: SimBake & { strands: number; points: number }, material: THREE.Material, radius = 0.01, tip = 0.25, sides = 6): THREE.Mesh {
  const ring = sides + 1;
  const verts = bake.strands * bake.points * ring;
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(verts * 3), 3));
  g.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(verts * 3), 3));
  const uv = new Float32Array(verts * 2);
  const idx: number[] = [];
  for (let s = 0; s < bake.strands; s++) {
    for (let i = 0; i < bake.points; i++) {
      for (let j = 0; j < ring; j++) {
        const v = (s * bake.points + i) * ring + j;
        uv[2 * v] = j / sides;
        uv[2 * v + 1] = i / (bake.points - 1);
        if (i + 1 < bake.points && j < sides) {
          const a = v, b = v + ring, c = v + ring + 1, d = v + 1;
          idx.push(a, b, d, b, c, d);
        }
      }
    }
  }
  g.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  g.setIndex(idx);
  const mesh = new THREE.Mesh(g, material);
  mesh.userData.kinemaStrandTube = { radius, tip, sides };
  applyStrands(mesh, bake, 0);
  return mesh;
}

/** Pose a `strandMesh` at frame `frame` of its bake (tubes with parallel-transported frames). */
export function applyStrands(mesh: THREE.Mesh, bake: SimBake & { strands: number; points: number }, frame: number): void {
  const f = Math.min(bake.frames - 1, Math.max(0, Math.round(frame)));
  const src = framePositions(bake, frame);
  const { radius, tip, sides } = mesh.userData.kinemaStrandTube as { radius: number; tip: number; sides: number };
  const pos = mesh.geometry.attributes.position as THREE.BufferAttribute;
  const nor = mesh.geometry.attributes.normal as THREE.BufferAttribute;
  const ring = sides + 1;
  const P = new THREE.Vector3(), T = new THREE.Vector3(), N = new THREE.Vector3(), B = new THREE.Vector3(), prevT = new THREE.Vector3(), tmp = new THREE.Vector3();
  for (let s = 0; s < bake.strands; s++) {
    for (let i = 0; i < bake.points; i++) {
      const k = s * bake.points + i;
      P.set(src[3 * k]!, src[3 * k + 1]!, src[3 * k + 2]!);
      const a = Math.max(0, i - 1), b = Math.min(bake.points - 1, i + 1);
      T.set(src[3 * (s * bake.points + b)]! - src[3 * (s * bake.points + a)]!, src[3 * (s * bake.points + b) + 1]! - src[3 * (s * bake.points + a) + 1]!, src[3 * (s * bake.points + b) + 2]! - src[3 * (s * bake.points + a) + 2]!).normalize();
      if (i === 0) {
        N.set(Math.abs(T.y) < 0.9 ? 0 : 1, Math.abs(T.y) < 0.9 ? 1 : 0, 0).cross(T).normalize();
      } else {
        // Parallel transport: rotate the previous normal by the change in tangent.
        tmp.copy(prevT).cross(T);
        if (tmp.lengthSq() > 1e-12) N.applyAxisAngle(tmp.normalize(), Math.acos(Math.min(1, Math.max(-1, prevT.dot(T)))));
      }
      prevT.copy(T);
      B.copy(T).cross(N).normalize();
      const r = radius * (1 - (1 - tip) * (i / (bake.points - 1)));
      for (let j = 0; j < ring; j++) {
        const ang = (j / sides) * Math.PI * 2;
        const cx = Math.cos(ang), sx = Math.sin(ang);
        const nx = N.x * cx + B.x * sx, ny = N.y * cx + B.y * sx, nz = N.z * cx + B.z * sx;
        const v = k * ring + j;
        pos.setXYZ(v, P.x + nx * r, P.y + ny * r, P.z + nz * r);
        nor.setXYZ(v, nx, ny, nz);
      }
    }
  }
  pos.needsUpdate = true;
  nor.needsUpdate = true;
  mesh.geometry.computeBoundingSphere();
  tagSim(mesh, bake, f);
}

// ------------------------------------------------------------------------------------------ manifest

export interface SimRecord {
  name: string;
  kind: SimBake['kind'];
  frame: number;
  /** This frame's 98th-percentile stretch, the worst of that over the bake, and the single worst edge. */
  strain: number;
  maxStrain: number;
  peakEdgeStrain: number;
  /** Fastest point now (units/s), and the biggest frame-to-frame jump in the fastest speed so far. */
  speed: number;
  popRatio: number;
  /** Gravity used vs Earth gravity in these units (1 = physical). */
  gravityRatio: number;
  stylisedTime: boolean;
  /** The solver blew up at this frame (positions held from the frame before). */
  failedAt?: number;
}

function tagSim(obj: THREE.Object3D, bake: SimBake, f: number): void {
  let maxStrain = 0;
  let peak = 0;
  let pop = 1;
  for (let i = 0; i <= f; i++) {
    maxStrain = Math.max(maxStrain, bake.stats[i]!.strainP98);
    peak = Math.max(peak, bake.stats[i]!.maxStrain);
    if (i > 0) {
      const a = bake.stats[i - 1]!.maxSpeed, b = bake.stats[i]!.maxSpeed;
      // Speed jumps only count once the motion is not trivially small.
      if (b > 0.05 * (bake.earthUnits / 9.81)) pop = Math.max(pop, b / Math.max(a, 0.05 * (bake.earthUnits / 9.81)));
    }
  }
  const rec: SimRecord = {
    name: bake.name,
    kind: bake.kind,
    frame: f,
    strain: round4(bake.stats[f]!.strainP98),
    maxStrain: round4(maxStrain),
    peakEdgeStrain: round4(peak),
    speed: round4(bake.stats[f]!.maxSpeed),
    popRatio: round4(pop),
    gravityRatio: round4(bake.gravityUnits / bake.earthUnits),
    stylisedTime: bake.stylisedTime,
    ...(bake.failedAt !== undefined ? { failedAt: bake.failedAt } : {}),
  };
  obj.userData.kinemaSim = rec;
}

const round4 = (x: number) => Math.round(x * 1e4) / 1e4;

/** Every simulated object's record, for the motion manifest (`coverage[].sims`). */
export function simInventory(scene: THREE.Object3D): SimRecord[] {
  const out: SimRecord[] = [];
  scene.traverse((o) => {
    if (o.userData.kinemaSim && o.visible) out.push(o.userData.kinemaSim as SimRecord);
  });
  return out;
}

/** A short stable hash of a bake's positions (for determinism checks). */
export function bakeHash(bake: SimBake): string {
  let h = 2166136261 >>> 0;
  for (const f of bake.positions) {
    const u = new Uint32Array(f.buffer, f.byteOffset, f.length);
    for (let i = 0; i < u.length; i++) h = Math.imul(h ^ u[i]!, 16777619) >>> 0;
  }
  return h.toString(16).padStart(8, '0');
}
