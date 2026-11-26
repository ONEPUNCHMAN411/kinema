/**
 * Pyro (UPGRADE-PLAN E4): a small, deterministic smoke-and-fire solver for blocking explosions and
 * fires in the live preview and the raster tier, ray-marched as a volume. Hero volumes still come
 * from Blender or the CC0 VDB library (E5, E7); this is the fast, scrubbable route.
 *
 * Solver (Stable Fluids, Stam 1999), on an N x N x N grid with fixed steps:
 *   sources -> combustion (fuel burns into heat and smoke) -> buoyancy (hot rises, smoke sinks)
 *   -> vorticity confinement (keeps the curls) -> advect velocity (semi-Lagrangian, trilinear)
 *   -> project (Jacobi pressure solve: divergence-free) -> advect density, temperature, fuel
 *   -> cooling and dissipation.
 * Like the particle system, state at time t is stepped from 0, cached, and re-run when scrubbing
 * backwards, so frames are the same in any order. A grid of 32-48 runs in a few ms per step on
 * the CPU. Rendering: density and temperature go into a 3D texture; the shader marches the box,
 * absorbs by density, emits blackbody colour by temperature, and darkens by a short march towards
 * the light (self-shadowing). A GPU solver (fragment shaders on 3D textures) is the next step for
 * bigger grids; the interface stays the same.
 */

import * as THREE from 'three';

export interface PyroSource {
  /** Centre in grid units (0..1 on each axis). */
  at: [number, number, number];
  radius: number;
  /** Emission per second while active. */
  fuel?: number;
  density?: number;
  temperature?: number;
  /** Upward push, grid lengths per second. */
  velocity?: [number, number, number];
  start?: number;
  stop?: number;
}

export interface PyroSpec {
  n?: number;
  sources: PyroSource[];
  /** Buoyancy from heat and weight of smoke. */
  buoyancy?: number;
  weight?: number;
  /** Heat and smoke released per unit of fuel burned; burn rate per second. */
  burnRate?: number;
  heatRelease?: number;
  smokeRelease?: number;
  /** Exponential decay rates per second. */
  cooling?: number;
  dissipation?: number;
  vorticity?: number;
  /** Solver time scale: run the sim faster at the start for a snappier blast (E7). */
  timeScale?: (t: number) => number;
  iterations?: number;
  step?: number;
}

export class PyroSim {
  readonly n: number;
  readonly spec: PyroSpec;
  t = 0;
  density: Float32Array;
  temperature: Float32Array;
  fuel: Float32Array;
  u: Float32Array;
  v: Float32Array;
  w: Float32Array;
  private tmp: Float32Array;
  private p: Float32Array;
  private div: Float32Array;

  constructor(spec: PyroSpec) {
    this.spec = spec;
    this.n = spec.n ?? 32;
    const size = this.n ** 3;
    this.density = new Float32Array(size);
    this.temperature = new Float32Array(size);
    this.fuel = new Float32Array(size);
    this.u = new Float32Array(size);
    this.v = new Float32Array(size);
    this.w = new Float32Array(size);
    this.tmp = new Float32Array(size);
    this.p = new Float32Array(size);
    this.div = new Float32Array(size);
  }

  private reset(): void {
    for (const a of [this.density, this.temperature, this.fuel, this.u, this.v, this.w]) a.fill(0);
    this.t = 0;
  }

  idx(x: number, y: number, z: number): number {
    const n = this.n;
    return (Math.min(n - 1, Math.max(0, z)) * n + Math.min(n - 1, Math.max(0, y))) * n + Math.min(n - 1, Math.max(0, x));
  }

  /** Trilinear sample of a field at grid coordinates (cell centres at integers). */
  sample(f: Float32Array, x: number, y: number, z: number): number {
    const n = this.n;
    x = Math.min(n - 1.001, Math.max(0, x));
    y = Math.min(n - 1.001, Math.max(0, y));
    z = Math.min(n - 1.001, Math.max(0, z));
    const x0 = Math.floor(x), y0 = Math.floor(y), z0 = Math.floor(z);
    const fx = x - x0, fy = y - y0, fz = z - z0;
    const i = (a: number, b: number, c: number) => f[(c * n + b) * n + a]!;
    const l = (a: number, b: number, t: number) => a + (b - a) * t;
    return l(l(l(i(x0, y0, z0), i(x0 + 1, y0, z0), fx), l(i(x0, y0 + 1, z0), i(x0 + 1, y0 + 1, z0), fx), fy), l(l(i(x0, y0, z0 + 1), i(x0 + 1, y0, z0 + 1), fx), l(i(x0, y0 + 1, z0 + 1), i(x0 + 1, y0 + 1, z0 + 1), fx), fy), fz);
  }

  private advect(f: Float32Array, dt: number): void {
    const n = this.n;
    const k = dt * n;
    for (let z = 0; z < n; z++)
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++) {
          const i = (z * n + y) * n + x;
          this.tmp[i] = this.sample(f, x - this.u[i]! * k, y - this.v[i]! * k, z - this.w[i]! * k);
        }
    f.set(this.tmp);
  }

  /** Make the velocity field divergence-free (Jacobi iterations on the pressure Poisson equation). */
  project(iterations = this.spec.iterations ?? 24): void {
    const n = this.n;
    const { u, v, w, p, div } = this;
    const h = 1 / n;
    for (let z = 0; z < n; z++)
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++) {
          const i = (z * n + y) * n + x;
          div[i] = -0.5 * h * (u[this.idx(x + 1, y, z)]! - u[this.idx(x - 1, y, z)]! + v[this.idx(x, y + 1, z)]! - v[this.idx(x, y - 1, z)]! + w[this.idx(x, y, z + 1)]! - w[this.idx(x, y, z - 1)]!);
        }
    p.fill(0);
    for (let k = 0; k < iterations; k++) {
      for (let z = 0; z < n; z++)
        for (let y = 0; y < n; y++)
          for (let x = 0; x < n; x++) {
            const i = (z * n + y) * n + x;
            this.tmp[i] = (div[i]! + p[this.idx(x - 1, y, z)]! + p[this.idx(x + 1, y, z)]! + p[this.idx(x, y - 1, z)]! + p[this.idx(x, y + 1, z)]! + p[this.idx(x, y, z - 1)]! + p[this.idx(x, y, z + 1)]!) / 6;
          }
      p.set(this.tmp);
    }
    for (let z = 0; z < n; z++)
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++) {
          const i = (z * n + y) * n + x;
          u[i] = u[i]! - (0.5 * (p[this.idx(x + 1, y, z)]! - p[this.idx(x - 1, y, z)]!)) / h;
          v[i] = v[i]! - (0.5 * (p[this.idx(x, y + 1, z)]! - p[this.idx(x, y - 1, z)]!)) / h;
          w[i] = w[i]! - (0.5 * (p[this.idx(x, y, z + 1)]! - p[this.idx(x, y, z - 1)]!)) / h;
        }
  }

  /** Mean absolute divergence of the velocity field (per cell, grid units). */
  divergence(): number {
    const n = this.n;
    let s = 0;
    for (let z = 1; z < n - 1; z++)
      for (let y = 1; y < n - 1; y++)
        for (let x = 1; x < n - 1; x++)
          s += Math.abs(0.5 * (this.u[this.idx(x + 1, y, z)]! - this.u[this.idx(x - 1, y, z)]! + this.v[this.idx(x, y + 1, z)]! - this.v[this.idx(x, y - 1, z)]! + this.w[this.idx(x, y, z + 1)]! - this.w[this.idx(x, y, z - 1)]!));
    return s / (n - 2) ** 3;
  }

  private vorticityConfinement(dt: number, eps: number): void {
    const n = this.n;
    const { u, v, w } = this;
    const wx = new Float32Array(n ** 3), wy = new Float32Array(n ** 3), wz = new Float32Array(n ** 3), mag = new Float32Array(n ** 3);
    for (let z = 0; z < n; z++)
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++) {
          const i = (z * n + y) * n + x;
          wx[i] = 0.5 * (w[this.idx(x, y + 1, z)]! - w[this.idx(x, y - 1, z)]! - v[this.idx(x, y, z + 1)]! + v[this.idx(x, y, z - 1)]!);
          wy[i] = 0.5 * (u[this.idx(x, y, z + 1)]! - u[this.idx(x, y, z - 1)]! - w[this.idx(x + 1, y, z)]! + w[this.idx(x - 1, y, z)]!);
          wz[i] = 0.5 * (v[this.idx(x + 1, y, z)]! - v[this.idx(x - 1, y, z)]! - u[this.idx(x, y + 1, z)]! + u[this.idx(x, y - 1, z)]!);
          mag[i] = Math.hypot(wx[i]!, wy[i]!, wz[i]!);
        }
    for (let z = 0; z < n; z++)
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++) {
          const i = (z * n + y) * n + x;
          let gx = 0.5 * (mag[this.idx(x + 1, y, z)]! - mag[this.idx(x - 1, y, z)]!);
          let gy = 0.5 * (mag[this.idx(x, y + 1, z)]! - mag[this.idx(x, y - 1, z)]!);
          let gz = 0.5 * (mag[this.idx(x, y, z + 1)]! - mag[this.idx(x, y, z - 1)]!);
          const gl = Math.hypot(gx, gy, gz) + 1e-9;
          gx /= gl;
          gy /= gl;
          gz /= gl;
          u[i] = u[i]! + eps * dt * (gy * wz[i]! - gz * wy[i]!);
          v[i] = v[i]! + eps * dt * (gz * wx[i]! - gx * wz[i]!);
          w[i] = w[i]! + eps * dt * (gx * wy[i]! - gy * wx[i]!);
        }
  }

  private stepOnce(dt: number): void {
    const s = this.spec;
    const n = this.n;
    // Sources.
    for (const src of s.sources) {
      if (this.t < (src.start ?? 0) || this.t > (src.stop ?? Infinity)) continue;
      const cx = src.at[0] * n, cy = src.at[1] * n, cz = src.at[2] * n, r = src.radius * n;
      for (let z = Math.floor(cz - r); z <= Math.ceil(cz + r); z++)
        for (let y = Math.floor(cy - r); y <= Math.ceil(cy + r); y++)
          for (let x = Math.floor(cx - r); x <= Math.ceil(cx + r); x++) {
            if (x < 0 || y < 0 || z < 0 || x >= n || y >= n || z >= n) continue;
            const d = Math.hypot(x - cx, y - cy, z - cz) / Math.max(r, 1e-6);
            if (d > 1) continue;
            const k = (1 - d * d) * dt;
            const i = (z * n + y) * n + x;
            this.fuel[i] = this.fuel[i]! + (src.fuel ?? 0) * k;
            this.density[i] = this.density[i]! + (src.density ?? 0) * k;
            this.temperature[i] = this.temperature[i]! + (src.temperature ?? 0) * k;
            const vel = src.velocity ?? [0, 0, 0];
            this.u[i] = this.u[i]! + vel[0] * k;
            this.v[i] = this.v[i]! + vel[1] * k;
            this.w[i] = this.w[i]! + vel[2] * k;
          }
    }
    // Combustion, buoyancy.
    const burn = s.burnRate ?? 4;
    for (let i = 0; i < n ** 3; i++) {
      const b = Math.min(this.fuel[i]!, this.fuel[i]! * burn * dt);
      this.fuel[i] = this.fuel[i]! - b;
      this.temperature[i] = this.temperature[i]! + b * (s.heatRelease ?? 3);
      this.density[i] = this.density[i]! + b * (s.smokeRelease ?? 0.6);
      this.v[i] = this.v[i]! + ((s.buoyancy ?? 0.6) * this.temperature[i]! - (s.weight ?? 0.05) * this.density[i]!) * dt;
    }
    if ((s.vorticity ?? 2) > 0) this.vorticityConfinement(dt, s.vorticity ?? 2);
    for (const f of [this.u, this.v, this.w]) this.advect(f, dt);
    this.project();
    for (const f of [this.density, this.temperature, this.fuel]) this.advect(f, dt);
    const cool = Math.exp(-(s.cooling ?? 1.5) * dt);
    const dis = Math.exp(-(s.dissipation ?? 0.1) * dt);
    for (let i = 0; i < n ** 3; i++) {
      this.temperature[i] = this.temperature[i]! * cool;
      this.density[i] = this.density[i]! * dis;
    }
  }

  /** Advance to time t (seconds); scrubbing back re-runs from 0. */
  at(t: number): this {
    const dt = this.spec.step ?? 1 / 30;
    if (t < this.t - 1e-9) this.reset();
    while (this.t < t - 1e-9) {
      const h = Math.min(dt, t - this.t);
      const scale = this.spec.timeScale ? this.spec.timeScale(this.t) : 1;
      this.stepOnce(h * scale);
      this.t += h;
    }
    return this;
  }

  total(f: Float32Array): number {
    let s = 0;
    for (const v of f) s += v;
    return s;
  }
}

const VERT = /* glsl */ `
varying vec3 vLocal;
void main() { vLocal = position + 0.5; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`;

const FRAG = /* glsl */ `
precision highp sampler3D;
uniform sampler3D uField; uniform vec3 uCamLocal; uniform vec3 uLightLocal; uniform float uDensity; uniform float uEmission;
uniform float uTempMax; uniform int uSteps; uniform float uTime; uniform float uDetail;
varying vec3 vLocal;
float h3(vec3 p) { p = fract(p * 0.3183099 + 0.1); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float n3(vec3 x) { vec3 i = floor(x); vec3 f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(h3(i), h3(i + vec3(1,0,0)), f.x), mix(h3(i + vec3(0,1,0)), h3(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(h3(i + vec3(0,0,1)), h3(i + vec3(1,0,1)), f.x), mix(h3(i + vec3(0,1,1)), h3(i + vec3(1,1,1)), f.x), f.y), f.z); }
float fbm(vec3 p) { float a = 0.5, s = 0.0; for (int i = 0; i < 4; i++) { s += a * n3(p); p = p * 2.07 + vec3(3.1, 1.7, 5.3); a *= 0.5; } return s; }
vec3 blackbody(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 c = mix(vec3(0.0), vec3(1.0, 0.25, 0.02), smoothstep(0.05, 0.35, t));
  c = mix(c, vec3(1.0, 0.62, 0.18), smoothstep(0.35, 0.7, t));
  return mix(c, vec3(1.0, 0.92, 0.75), smoothstep(0.7, 1.0, t));
}
vec2 hitBox(vec3 ro, vec3 rd) {
  vec3 inv = 1.0 / rd; vec3 t0 = (vec3(0.0) - ro) * inv; vec3 t1 = (vec3(1.0) - ro) * inv;
  vec3 tmin = min(t0, t1); vec3 tmax = max(t0, t1);
  return vec2(max(max(tmin.x, tmin.y), tmin.z), min(min(tmax.x, tmax.y), tmax.z));
}
void main() {
  vec3 rd = normalize(vLocal - uCamLocal);
  vec2 hit = hitBox(uCamLocal, rd);
  float t0 = max(hit.x, 0.0);
  float len = hit.y - t0;
  if (len <= 0.0) discard;
  float dt = 1.7320508 / float(uSteps);
  vec3 col = vec3(0.0); float trans = 1.0;
  for (int i = 0; i < 256; i++) {
    if (i >= uSteps) break;
    float t = t0 + (float(i) + 0.5) * dt;
    if (t > hit.y || trans < 0.01) break;
    vec3 p = uCamLocal + rd * t;
    vec4 f = texture(uField, p);
    // Noise upres (E7): detail finer than the grid, drifting upwards with the smoke.
    float detail = mix(1.0, smoothstep(0.25, 0.75, fbm(p * 9.0 - vec3(0.0, uTime * 0.6, 0.0))) * 2.0, uDetail);
    float d = f.r * uDensity * detail;
    float temp = f.g / uTempMax * mix(1.0, detail, 0.5);
    if (d > 0.0005 || temp > 0.02) {
      // Short march towards the light for self-shadowing.
      float sh = 0.0;
      for (int k = 1; k <= 6; k++) sh += texture(uField, p + uLightLocal * float(k) * 0.05).r;
      float lit = exp(-sh * uDensity * 0.05 * 6.0);
      vec3 smoke = vec3(0.35, 0.33, 0.31) * (0.15 + 0.85 * lit);
      float a = 1.0 - exp(-d * dt);
      col += trans * (smoke * a + blackbody(temp) * temp * uEmission * dt);
      trans *= 1.0 - a;
    }
  }
  gl_FragColor = vec4(col, 1.0 - trans);
}`;

export interface PyroLook {
  /** Light direction in world space (towards the light). */
  light?: THREE.Vector3;
  density?: number;
  emission?: number;
  /** Temperature shown as white-hot. Default: the field's own maximum at the first upload. */
  tempMax?: number;
  steps?: number;
  /** Noise detail added below the grid resolution, 0-1. Default 0.8. */
  detail?: number;
}

/** A unit box (scale and place it) that draws a PyroSim; call `update(t, camera)` each frame. */
export function pyroVolume(sim: PyroSim, look: PyroLook = {}): { mesh: THREE.Mesh; update(t: number, camera: THREE.Camera): void } {
  const n = sim.n;
  // Half floats: linear filtering of 3D float textures is not guaranteed everywhere (software GL).
  const data = new Uint16Array(n ** 3 * 4);
  const tex = new THREE.Data3DTexture(data, n, n, n);
  tex.format = THREE.RGBAFormat;
  tex.type = THREE.HalfFloatType;
  tex.minFilter = tex.magFilter = THREE.LinearFilter;
  tex.unpackAlignment = 1;
  const mat = new THREE.ShaderMaterial({
    vertexShader: VERT,
    fragmentShader: FRAG,
    uniforms: {
      uField: { value: tex }, uCamLocal: { value: new THREE.Vector3() }, uLightLocal: { value: new THREE.Vector3(0, 1, 0) },
      uTime: { value: 0 }, uDetail: { value: look.detail ?? 0.8 },
      uDensity: { value: look.density ?? 24 }, uEmission: { value: look.emission ?? 6 }, uTempMax: { value: look.tempMax ?? 1 }, uSteps: { value: look.steps ?? 96 },
    },
    transparent: true,
    depthWrite: false,
    side: THREE.BackSide,
  });
  const mesh = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), mat);
  mesh.userData.kinemaVfx = { group: 'vfx', layer: 'volume' };
  const inv = new THREE.Matrix4();
  const cam = new THREE.Vector3();
  let tempMax = look.tempMax;
  return {
    mesh,
    update(t: number, camera: THREE.Camera) {
      sim.at(t);
      mat.uniforms.uTime!.value = t;
      let hot = 0;
      for (let i = 0; i < n ** 3; i++) {
        data[i * 4] = THREE.DataUtils.toHalfFloat(sim.density[i]!);
        data[i * 4 + 1] = THREE.DataUtils.toHalfFloat(sim.temperature[i]!);
        data[i * 4 + 2] = THREE.DataUtils.toHalfFloat(sim.fuel[i]!);
        hot = Math.max(hot, sim.temperature[i]!);
      }
      if (tempMax === undefined && hot > 0) tempMax = hot;
      mat.uniforms.uTempMax!.value = Math.max(1e-3, tempMax ?? 1);
      tex.needsUpdate = true;
      mesh.updateMatrixWorld();
      inv.copy(mesh.matrixWorld).invert();
      cam.copy(camera.position).applyMatrix4(inv).addScalar(0.5);
      mat.uniforms.uCamLocal!.value.copy(cam);
      const l = (look.light ?? new THREE.Vector3(0.4, 1, 0.3)).clone().transformDirection(inv).normalize();
      mat.uniforms.uLightLocal!.value.copy(l);
    },
  };
}
