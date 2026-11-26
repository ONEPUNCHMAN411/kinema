/**
 * Particles (UPGRADE-PLAN P9) with volumetric self-shadowing (P2). Kinema's own code; the ideas are
 * the standard ones of particle systems and of rendering particles as a lit volume.
 *
 * Deterministic and scrubbable: the state at time t is the simulation stepped from 0 at a fixed
 * step (`step`, default 1/120 s) with seeded births, so a frame renders the same whatever order the
 * frames are drawn in. A system caches its last state; asking for an earlier time re-runs from 0.
 *
 * Emitters: point, sphere, box, mesh surface (area-weighted), or a fixed list of points (from an
 * image with `pointsFromImage`, or a `formGrid`). Forces: gravity, drag (air resistance),
 * turbulence (curl of a seeded noise field, divergence-free so it swirls instead of bunching),
 * point attractors, follow-a-path, and flocking. Trails keep each particle's recent positions.
 * `volumeLight` computes per-particle light through the cloud's own density (self-shadowing), so a
 * dust cloud or nebula has a lit side and a dark core.
 */

import * as THREE from 'three';
import { createRandom } from '../math/random.ts';

export type Vec3 = [number, number, number];

export type EmitterShape =
  | { kind: 'point'; at: Vec3 }
  | { kind: 'sphere'; at: Vec3; radius: number; surface?: boolean }
  | { kind: 'box'; min: Vec3; max: Vec3 }
  | { kind: 'mesh'; geometry: THREE.BufferGeometry; matrix?: THREE.Matrix4 }
  | { kind: 'points'; points: Vec3[] };

export interface ParticleSpec {
  seed?: number | string;
  emitter: EmitterShape;
  /** Births per second (continuous), or `burst` births at time 0. */
  rate?: number;
  burst?: number;
  /** Stop emitting after this many seconds. Default: forever. */
  emitFor?: number;
  /** Lifetime in seconds, with +- jitter as a fraction. Default 2 s, 0.3. */
  life?: number;
  lifeJitter?: number;
  /** Initial velocity: direction (normalised), cone half-angle in degrees, speed and jitter. */
  direction?: Vec3;
  spread?: number;
  speed?: number;
  speedJitter?: number;
  /** For a 'points' emitter: start at rest exactly on the points (a Form-style grid). */
  still?: boolean;
  gravity?: Vec3;
  /** Air resistance: velocity decays by exp(-drag * dt). */
  drag?: number;
  turbulence?: { strength: number; scale: number; speed?: number };
  attractors?: Array<{ at: Vec3; strength: number; radius?: number }>;
  /** Pull particles onto a path and push them along it. */
  follow?: { path: (u: number) => Vec3; strength: number; flow?: number };
  flock?: { radius: number; separation: number; alignment: number; cohesion: number };
  /** Positions remembered per particle for trails. 0 for none. */
  trail?: number;
  /** Maximum live particles. Default 20000. */
  max?: number;
  step?: number;
}

export interface ParticleState {
  t: number;
  count: number;
  pos: Float32Array;
  vel: Float32Array;
  /** Age / lifetime, 0-1. */
  age: Float32Array;
  /** Stable id of each live particle (its birth index), for per-particle randomness. */
  id: Uint32Array;
  /** Trail positions, `trail` per particle, newest first (only when trail > 0). */
  trails: Float32Array | null;
}

// ---------------------------------------------------------------------------------- noise

function hash3(x: number, y: number, z: number, s: number): number {
  let n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(z, 1274126177) ^ Math.imul(s, 1442695041);
  n = Math.imul(n ^ (n >>> 13), 1274126177);
  return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
}

/** Smooth value noise in -1..1. */
export function noise3(x: number, y: number, z: number, seed = 0): number {
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z);
  const fx = x - xi, fy = y - yi, fz = z - zi;
  const s = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);
  const u = s(fx), v = s(fy), w = s(fz);
  const l = (a: number, b: number, t: number) => a + (b - a) * t;
  const c = (dx: number, dy: number, dz: number) => hash3(xi + dx, yi + dy, zi + dz, seed);
  return 2 * l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v), l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w) - 1;
}

/** Curl of three offset noise fields: a divergence-free swirl. */
export function curlNoise(x: number, y: number, z: number, seed = 0): Vec3 {
  const e = 0.01;
  const n = (dx: number, dy: number, dz: number, k: number) => noise3(x + dx, y + dy, z + dz, seed + k * 101);
  const dFz_dy = (n(0, e, 0, 2) - n(0, -e, 0, 2)) / (2 * e);
  const dFy_dz = (n(0, 0, e, 1) - n(0, 0, -e, 1)) / (2 * e);
  const dFx_dz = (n(0, 0, e, 0) - n(0, 0, -e, 0)) / (2 * e);
  const dFz_dx = (n(e, 0, 0, 2) - n(-e, 0, 0, 2)) / (2 * e);
  const dFy_dx = (n(e, 0, 0, 1) - n(-e, 0, 0, 1)) / (2 * e);
  const dFx_dy = (n(0, e, 0, 0) - n(0, -e, 0, 0)) / (2 * e);
  return [dFz_dy - dFy_dz, dFx_dz - dFz_dx, dFy_dx - dFx_dy];
}

// ---------------------------------------------------------------------------------- emitters

/** Points where an image is brighter than `threshold` (0-1), one every `step` pixels, centred, y up. */
export function pointsFromImage(rgba: Uint8Array | Uint8ClampedArray, width: number, height: number, opts: { step?: number; threshold?: number; scale?: number } = {}): Vec3[] {
  const step = Math.max(1, opts.step ?? 4);
  const thr = (opts.threshold ?? 0.5) * 255;
  const k = opts.scale ?? 1 / Math.max(width, height);
  const out: Vec3[] = [];
  for (let y = 0; y < height; y += step) {
    for (let x = 0; x < width; x += step) {
      const i = (y * width + x) * 4;
      const lum = 0.2126 * rgba[i]! + 0.7152 * rgba[i + 1]! + 0.0722 * rgba[i + 2]!;
      if (lum >= thr && rgba[i + 3]! > 0) out.push([(x - width / 2) * k, (height / 2 - y) * k, 0]);
    }
  }
  return out;
}

/** A regular grid of points (the Form look): nx * ny * nz points filling `size`, centred. */
export function formGrid(nx: number, ny: number, nz: number, size: Vec3): Vec3[] {
  const out: Vec3[] = [];
  for (let k = 0; k < nz; k++)
    for (let j = 0; j < ny; j++)
      for (let i = 0; i < nx; i++)
        out.push([
          nx > 1 ? (i / (nx - 1) - 0.5) * size[0] : 0,
          ny > 1 ? (j / (ny - 1) - 0.5) * size[1] : 0,
          nz > 1 ? (k / (nz - 1) - 0.5) * size[2] : 0,
        ]);
  return out;
}

function meshSampler(geometry: THREE.BufferGeometry, matrix?: THREE.Matrix4) {
  const g = geometry.index ? geometry.toNonIndexed() : geometry;
  const p = g.getAttribute('position') as THREE.BufferAttribute;
  const tris = Math.floor(p.count / 3);
  const cum = new Float64Array(tris);
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
  let acc = 0;
  for (let t = 0; t < tris; t++) {
    a.fromBufferAttribute(p, t * 3);
    b.fromBufferAttribute(p, t * 3 + 1);
    c.fromBufferAttribute(p, t * 3 + 2);
    if (matrix) {
      a.applyMatrix4(matrix);
      b.applyMatrix4(matrix);
      c.applyMatrix4(matrix);
    }
    acc += b.clone().sub(a).cross(c.clone().sub(a)).length() / 2;
    cum[t] = acc;
  }
  return (r: () => number): Vec3 => {
    const x = r() * acc;
    let lo = 0, hi = tris - 1;
    while (lo < hi) {
      const m = (lo + hi) >> 1;
      if (cum[m]! < x) lo = m + 1;
      else hi = m;
    }
    a.fromBufferAttribute(p, lo * 3);
    b.fromBufferAttribute(p, lo * 3 + 1);
    c.fromBufferAttribute(p, lo * 3 + 2);
    let u = r(), v = r();
    if (u + v > 1) {
      u = 1 - u;
      v = 1 - v;
    }
    const q = a.clone().addScaledVector(b.clone().sub(a), u).addScaledVector(c.clone().sub(a), v);
    if (matrix) q.applyMatrix4(matrix);
    return [q.x, q.y, q.z];
  };
}

// ---------------------------------------------------------------------------------- the system

export class ParticleSystem {
  readonly spec: ParticleSpec;
  private state: ParticleState;
  private born = 0;
  private readonly sampleMesh: ((r: () => number) => Vec3) | null;
  private readonly seedNum: number;

  constructor(spec: ParticleSpec) {
    this.spec = spec;
    this.sampleMesh = spec.emitter.kind === 'mesh' ? meshSampler(spec.emitter.geometry, spec.emitter.matrix) : null;
    this.seedNum = Math.floor(createRandom(spec.seed ?? 'particles')() * 2 ** 31);
    this.state = this.empty();
  }

  private empty(): ParticleState {
    const max = this.spec.max ?? 20000;
    const tr = this.spec.trail ?? 0;
    this.born = 0;
    return { t: 0, count: 0, pos: new Float32Array(max * 3), vel: new Float32Array(max * 3), age: new Float32Array(max), id: new Uint32Array(max), trails: tr > 0 ? new Float32Array(max * tr * 3) : null };
  }

  /** Births that should exist by time t (seeded, so they never depend on the frame order). */
  private birthsBy(t: number): number {
    const s = this.spec;
    const pts = s.emitter.kind === 'points' ? s.emitter.points.length : 0;
    let n = (s.burst ?? 0) + (s.still ? pts : 0);
    if (s.rate) n += Math.floor(Math.min(t, s.emitFor ?? Infinity) * s.rate + 1e-9);
    return n;
  }

  private spawn(index: number, birthT: number, st: ParticleState): void {
    const s = this.spec;
    const max = s.max ?? 20000;
    if (st.count >= max) return;
    const r = createRandom(`${this.seedNum}:${index}`);
    let p: Vec3;
    const e = s.emitter;
    switch (e.kind) {
      case 'point':
        p = [...e.at];
        break;
      case 'sphere': {
        const z = 2 * r() - 1, a = r() * Math.PI * 2, rr = Math.sqrt(1 - z * z);
        const rad = e.surface ? e.radius : e.radius * Math.cbrt(r());
        p = [e.at[0] + rr * Math.cos(a) * rad, e.at[1] + rr * Math.sin(a) * rad, e.at[2] + z * rad];
        break;
      }
      case 'box':
        p = [e.min[0] + r() * (e.max[0] - e.min[0]), e.min[1] + r() * (e.max[1] - e.min[1]), e.min[2] + r() * (e.max[2] - e.min[2])];
        break;
      case 'mesh':
        p = this.sampleMesh!(r);
        break;
      case 'points':
        p = [...e.points[index % e.points.length]!];
        break;
    }
    const dir = new THREE.Vector3(...(s.direction ?? [0, 1, 0])).normalize();
    const spread = ((s.spread ?? 15) * Math.PI) / 180;
    // A direction in the cone around `dir`.
    const cosT = 1 - r() * (1 - Math.cos(spread));
    const sinT = Math.sqrt(1 - cosT * cosT);
    const phi = r() * Math.PI * 2;
    const helper = Math.abs(dir.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
    const t1 = helper.clone().cross(dir).normalize();
    const t2 = dir.clone().cross(t1);
    const d = dir.clone().multiplyScalar(cosT).addScaledVector(t1, sinT * Math.cos(phi)).addScaledVector(t2, sinT * Math.sin(phi));
    const speed = s.still ? 0 : (s.speed ?? 1) * (1 + (s.speedJitter ?? 0.2) * (2 * r() - 1));
    const life = (s.life ?? 2) * (1 + (s.lifeJitter ?? 0.3) * (2 * r() - 1));
    const i = st.count++;
    st.pos.set(p, i * 3);
    st.vel.set([d.x * speed, d.y * speed, d.z * speed], i * 3);
    st.id[i] = index;
    // Age is stored as elapsed/life; carry the part of the step after the birth.
    st.age[i] = Math.max(0, (st.t - birthT) / Math.max(1e-6, life));
    (st as ParticleState & { life?: Float32Array }).life ??= new Float32Array(st.age.length);
    (st as ParticleState & { life: Float32Array }).life[i] = life;
    if (st.trails) {
      const tr = s.trail!;
      for (let k = 0; k < tr; k++) st.trails.set(p, (i * tr + k) * 3);
    }
  }

  private stepOnce(dt: number, st: ParticleState): void {
    const s = this.spec;
    const n = st.count;
    const life = (st as ParticleState & { life: Float32Array }).life;
    const g = s.gravity ?? [0, 0, 0];
    const drag = Math.exp(-(s.drag ?? 0) * dt);
    const tu = s.turbulence;
    const tr = s.trail ?? 0;
    // Flocking: a uniform grid over the neighbourhood radius.
    let cells: Map<string, number[]> | null = null;
    if (s.flock) {
      cells = new Map();
      const cs = s.flock.radius;
      for (let i = 0; i < n; i++) {
        const key = `${Math.floor(st.pos[i * 3]! / cs)},${Math.floor(st.pos[i * 3 + 1]! / cs)},${Math.floor(st.pos[i * 3 + 2]! / cs)}`;
        (cells.get(key) ?? cells.set(key, []).get(key)!).push(i);
      }
    }
    for (let i = 0; i < n; i++) {
      const o = i * 3;
      let vx = st.vel[o]!, vy = st.vel[o + 1]!, vz = st.vel[o + 2]!;
      const x = st.pos[o]!, y = st.pos[o + 1]!, z = st.pos[o + 2]!;
      if (s.still && !tu && !s.attractors && !s.follow) continue;
      vx += g[0] * dt;
      vy += g[1] * dt;
      vz += g[2] * dt;
      if (tu) {
        const c = curlNoise(x / tu.scale, y / tu.scale, z / tu.scale + st.t * (tu.speed ?? 0.3), this.seedNum);
        vx += c[0] * tu.strength * dt;
        vy += c[1] * tu.strength * dt;
        vz += c[2] * tu.strength * dt;
      }
      for (const a of s.attractors ?? []) {
        const dx = a.at[0] - x, dy = a.at[1] - y, dz = a.at[2] - z;
        const d = Math.hypot(dx, dy, dz) + 1e-6;
        const fall = a.radius ? Math.max(0, 1 - d / a.radius) : 1;
        const f = (a.strength * fall * dt) / d;
        vx += dx * f;
        vy += dy * f;
        vz += dz * f;
      }
      if (s.follow) {
        // Nearest of 64 samples along the path, pulled towards it and pushed along its tangent.
        let best = 0, bd = Infinity;
        for (let k = 0; k <= 64; k++) {
          const q = s.follow.path(k / 64);
          const d = (q[0] - x) ** 2 + (q[1] - y) ** 2 + (q[2] - z) ** 2;
          if (d < bd) {
            bd = d;
            best = k / 64;
          }
        }
        const q = s.follow.path(best);
        const q2 = s.follow.path(Math.min(1, best + 1 / 64));
        const tl = Math.hypot(q2[0] - q[0], q2[1] - q[1], q2[2] - q[2]) + 1e-9;
        const flow = s.follow.flow ?? 1;
        vx += ((q[0] - x) * s.follow.strength + ((q2[0] - q[0]) / tl) * flow) * dt;
        vy += ((q[1] - y) * s.follow.strength + ((q2[1] - q[1]) / tl) * flow) * dt;
        vz += ((q[2] - z) * s.follow.strength + ((q2[2] - q[2]) / tl) * flow) * dt;
      }
      if (s.flock && cells) {
        const f = s.flock;
        const cs = f.radius;
        let sx = 0, sy = 0, sz = 0, ax = 0, ay = 0, az = 0, cx = 0, cy = 0, cz = 0, m = 0;
        const bx = Math.floor(x / cs), by = Math.floor(y / cs), bz = Math.floor(z / cs);
        for (let ix = -1; ix <= 1; ix++)
          for (let iy = -1; iy <= 1; iy++)
            for (let iz = -1; iz <= 1; iz++) {
              for (const j of cells.get(`${bx + ix},${by + iy},${bz + iz}`) ?? []) {
                if (j === i) continue;
                const dx = st.pos[j * 3]! - x, dy = st.pos[j * 3 + 1]! - y, dz = st.pos[j * 3 + 2]! - z;
                const d2 = dx * dx + dy * dy + dz * dz;
                if (d2 > cs * cs || d2 === 0) continue;
                sx -= dx / d2;
                sy -= dy / d2;
                sz -= dz / d2;
                ax += st.vel[j * 3]!;
                ay += st.vel[j * 3 + 1]!;
                az += st.vel[j * 3 + 2]!;
                cx += dx;
                cy += dy;
                cz += dz;
                m++;
              }
            }
        if (m > 0) {
          vx += (sx * f.separation + (ax / m - vx) * f.alignment + (cx / m) * f.cohesion) * dt;
          vy += (sy * f.separation + (ay / m - vy) * f.alignment + (cy / m) * f.cohesion) * dt;
          vz += (sz * f.separation + (az / m - vz) * f.alignment + (cz / m) * f.cohesion) * dt;
        }
      }
      vx *= drag;
      vy *= drag;
      vz *= drag;
      st.vel[o] = vx;
      st.vel[o + 1] = vy;
      st.vel[o + 2] = vz;
      if (st.trails && tr > 0) {
        st.trails.copyWithin((i * tr + 1) * 3, i * tr * 3, (i * tr + tr - 1) * 3);
        st.trails.set([x, y, z], i * tr * 3);
      }
      st.pos[o] = x + vx * dt;
      st.pos[o + 1] = y + vy * dt;
      st.pos[o + 2] = z + vz * dt;
    }
    // Age, and remove the dead by swapping in the last particle (a still Form grid never dies).
    if (!s.still) {
      for (let i = 0; i < st.count; i++) {
        st.age[i] = st.age[i]! + dt / Math.max(1e-6, life[i]!);
        if (st.age[i]! >= 1) {
          const last = --st.count;
          if (i !== last) {
            st.pos.copyWithin(i * 3, last * 3, last * 3 + 3);
            st.vel.copyWithin(i * 3, last * 3, last * 3 + 3);
            st.age[i] = st.age[last]!;
            st.id[i] = st.id[last]!;
            life[i] = life[last]!;
            if (st.trails) st.trails.copyWithin(i * tr * 3, last * tr * 3, (last + 1) * tr * 3);
          }
          i--;
        }
      }
    }
  }

  /** The state at time t (seconds). */
  at(t: number): ParticleState {
    const dt = this.spec.step ?? 1 / 120;
    if (t < this.state.t - 1e-9) this.state = this.empty();
    const st = this.state;
    while (st.t < t - 1e-9) {
      const h = Math.min(dt, t - st.t);
      const want = this.birthsBy(st.t + h);
      while (this.born < want) {
        const rate = this.spec.rate ?? 0;
        const before = (this.spec.burst ?? 0) + (this.spec.still && this.spec.emitter.kind === 'points' ? this.spec.emitter.points.length : 0);
        const bt = this.born < before || rate === 0 ? 0 : (this.born - before) / rate;
        this.spawn(this.born++, bt, st);
      }
      this.stepOnce(h, st);
      st.t += h;
    }
    if (t === 0 && this.born === 0) {
      const want = this.birthsBy(0);
      while (this.born < want) this.spawn(this.born++, 0, st);
    }
    return st;
  }
}

// ---------------------------------------------------------------------------------- P2: light

export interface VolumeLightOptions {
  /** Direction the light travels (from the light into the cloud). */
  lightDir: Vec3;
  /**
   * Optical depth for the deepest particles (95th percentile of density in front of them), so the
   * look does not change with the particle count. Default 3 (the core gets about 5% of the light).
   */
  opacity?: number;
  /** Absolute extinction per particle per cell instead of `opacity`. */
  density?: number;
  /** Grid resolution along the longest side. Default 48. */
  resolution?: number;
  /** Light that still reaches the darkest particle (multiple scattering stand-in). Default 0.08. */
  ambient?: number;
}

/**
 * Per-particle light through the cloud's own density (P2, self-shadowing): particles are splatted
 * into a grid, and each one marches towards the light, summing the density in front of it.
 * Returns a factor in ambient..1 per live particle.
 */
export function volumeLight(st: Pick<ParticleState, 'count' | 'pos'>, o: VolumeLightOptions): Float32Array {
  const n = st.count;
  const out = new Float32Array(n).fill(1);
  if (n === 0) return out;
  let lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < n; i++)
    for (let k = 0; k < 3; k++) {
      lo[k] = Math.min(lo[k]!, st.pos[i * 3 + k]!);
      hi[k] = Math.max(hi[k]!, st.pos[i * 3 + k]!);
    }
  const span = Math.max(1e-6, ...hi.map((h, k) => h - lo[k]!));
  const res = o.resolution ?? 48;
  const cell = span / res;
  lo = lo.map((v) => v - cell);
  hi = hi.map((v) => v + cell);
  const dims = hi.map((h, k) => Math.max(1, Math.ceil((h - lo[k]!) / cell)));
  const grid = new Float32Array(dims[0]! * dims[1]! * dims[2]!);
  const idx = (x: number, y: number, z: number) => (z * dims[1]! + y) * dims[0]! + x;
  const cellOf = (p: number, k: number) => Math.floor((p - lo[k]!) / cell);
  for (let i = 0; i < n; i++) {
    const x = cellOf(st.pos[i * 3]!, 0), y = cellOf(st.pos[i * 3 + 1]!, 1), z = cellOf(st.pos[i * 3 + 2]!, 2);
    grid[idx(x, y, z)]! += 1;
  }
  const L = new THREE.Vector3(...o.lightDir).normalize().negate(); // towards the light
  const amb = o.ambient ?? 0.08;
  const stepLen = cell;
  const raw = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    let px = st.pos[i * 3]! + L.x * stepLen, py = st.pos[i * 3 + 1]! + L.y * stepLen, pz = st.pos[i * 3 + 2]! + L.z * stepLen;
    let tau = 0;
    for (;;) {
      const x = cellOf(px, 0), y = cellOf(py, 1), z = cellOf(pz, 2);
      if (x < 0 || y < 0 || z < 0 || x >= dims[0]! || y >= dims[1]! || z >= dims[2]!) break;
      tau += grid[idx(x, y, z)]!;
      px += L.x * stepLen;
      py += L.y * stepLen;
      pz += L.z * stepLen;
    }
    raw[i] = tau;
  }
  let k = o.density ?? 0;
  if (o.density === undefined) {
    const sorted = Array.from(raw).sort((a, b) => a - b);
    const deep = sorted[Math.min(n - 1, Math.floor(n * 0.95))]!;
    k = deep > 0 ? (o.opacity ?? 3) / deep : 0;
  }
  for (let i = 0; i < n; i++) out[i] = amb + (1 - amb) * Math.exp(-raw[i]! * k);
  return out;
}

// ---------------------------------------------------------------------------------- drawing

export interface PointsLook {
  /** World size of a point. Default 0.05. */
  size?: number;
  /** Colour over life (start, end). */
  color?: [THREE.ColorRepresentation, THREE.ColorRepresentation];
  /** Opacity over life: fade in and out fractions. Default 0.1, 0.3. */
  fadeIn?: number;
  fadeOut?: number;
  additive?: boolean;
  /** Opacity of one particle. Volumes (dust, nebulae) read from many faint points: 0.1-0.4. Default 1. */
  alpha?: number;
  /** Soft round sprites (a Gaussian falloff). Default true; false draws hard squares. */
  soft?: boolean;
  /** Self-shadowing light (P2). */
  light?: VolumeLightOptions;
}

/**
 * THREE.Points for a system; call `update(t)` each frame. Colours carry life fades and, with
 * `light`, the self-shadowing factor. Additive blending for sparks and embers; normal for dust.
 */
let sprite: THREE.DataTexture | null = null;

/** A 64 px Gaussian dot (white, alpha falls off to the edge), shared by every soft point. */
export function softSprite(): THREE.DataTexture {
  if (sprite) return sprite;
  const n = 64;
  const data = new Uint8Array(n * n * 4);
  for (let y = 0; y < n; y++)
    for (let x = 0; x < n; x++) {
      const dx = (x + 0.5) / n - 0.5, dy = (y + 0.5) / n - 0.5;
      const a = Math.exp(-(dx * dx + dy * dy) / (2 * 0.16 * 0.16)) * Math.max(0, 1 - Math.hypot(dx, dy) * 2);
      data.set([255, 255, 255, Math.round(a * 255)], (y * n + x) * 4);
    }
  sprite = new THREE.DataTexture(data, n, n, THREE.RGBAFormat);
  sprite.needsUpdate = true;
  return sprite;
}

export function particlePoints(system: ParticleSystem, look: PointsLook = {}): { points: THREE.Points; update(t: number): ParticleState } {
  const max = system.spec.max ?? 20000;
  const geo = new THREE.BufferGeometry();
  const pos = new THREE.BufferAttribute(new Float32Array(max * 3), 3);
  const col = new THREE.BufferAttribute(new Float32Array(max * 4), 4);
  geo.setAttribute('position', pos);
  geo.setAttribute('color', col);
  const mat = new THREE.PointsMaterial({ size: look.size ?? 0.05, vertexColors: true, transparent: true, depthWrite: false, blending: look.additive ? THREE.AdditiveBlending : THREE.NormalBlending });
  if (look.soft !== false) mat.map = softSprite();
  const alphaScale = look.alpha ?? 1;
  const points = new THREE.Points(geo, mat);
  points.frustumCulled = false;
  points.userData.kinemaVfx = { group: 'vfx', layer: 'particles' };
  const c0 = new THREE.Color(look.color?.[0] ?? 0xffffff);
  const c1 = new THREE.Color(look.color?.[1] ?? look.color?.[0] ?? 0xffffff);
  const c = new THREE.Color();
  return {
    points,
    update(t: number) {
      const st = system.at(t);
      const lit = look.light ? volumeLight(st, look.light) : null;
      const fi = look.fadeIn ?? 0.1, fo = look.fadeOut ?? 0.3;
      for (let i = 0; i < st.count; i++) {
        pos.setXYZ(i, st.pos[i * 3]!, st.pos[i * 3 + 1]!, st.pos[i * 3 + 2]!);
        const a = st.age[i]!;
        const alpha = Math.min(1, a / Math.max(1e-6, fi), (1 - a) / Math.max(1e-6, fo));
        c.copy(c0).lerp(c1, a);
        const l = lit ? lit[i]! : 1;
        col.setXYZW(i, c.r * l, c.g * l, c.b * l, Math.max(0, alpha) * alphaScale);
      }
      geo.setDrawRange(0, st.count);
      pos.needsUpdate = true;
      col.needsUpdate = true;
      return st;
    },
  };
}
