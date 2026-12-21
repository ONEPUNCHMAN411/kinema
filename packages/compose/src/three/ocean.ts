/**
 * Open ocean from a measured wave spectrum.
 *
 *   const sea = ocean(renderer, { wind: 12, sky: state });
 *   scene.add(sea.object);                       // in setup
 *   sea.update(t, camera); sea.float(ship, { length: 40, width: 9 });   // every sample
 *
 * Waves follow the JONSWAP spectrum (Hasselmann et al. 1973) for the wind and the distance it has blown,
 * spread around the wind direction, plus an optional swell from a far storm. They are summed with fast
 * Fourier transforms in three patches of different size (after Tessendorf 2001), so there is detail from
 * hundreds of metres down to a few centimetres. Crests that fold over leave foam, which lingers.
 *
 * The transforms run on the CPU: every machine gets the same sea, and `heightAt` is exactly what is drawn.
 */
import * as THREE from 'three';
import { SkyPass, skyLight, type SkyState } from './sky.ts';
import type { DestroyBake, SimEvent } from './destruct.ts';

const G = 9.81;
const N = 256;

// ------------------------------------------------------------------------------------ sky as a light

export interface SkyEnvironment {
  /** Raw radiance in all directions, with mipmaps, without the sun's disc. */
  cube: THREE.CubeTexture;
  /** Ready for `scene.environment`: lights and reflects in every material. */
  texture: THREE.Texture;
  update(state: SkyState, eye?: THREE.Vector3): void;
  dispose(): void;
}

/**
 * The sky as an environment map. Use it instead of a hemisphere light: shade gets the right colour from
 * every side, and glossy things reflect real sky and clouds. Keep the directional light for the sun.
 */
export function skyEnvironment(renderer: THREE.WebGLRenderer, state: SkyState, size = 128): SkyEnvironment {
  const target = new THREE.WebGLCubeRenderTarget(size, { type: THREE.HalfFloatType, generateMipmaps: true, minFilter: THREE.LinearMipmapLinearFilter, colorSpace: THREE.NoColorSpace });
  const rig = new THREE.CubeCamera(1, 10, target); const pass = new SkyPass(); const pm = new THREE.PMREMGenerator(renderer); let soft: THREE.WebGLRenderTarget | null = null;
  const one = (v: number[]) => { const t = new THREE.DataTexture(new Float32Array(v), 1, 1, THREE.RGBAFormat, THREE.FloatType); t.needsUpdate = true; return t; }; const [nothing, far] = [one([0, 0, 0, 0]), one([1, 1, 1, 1])];
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), pass.material); quad.frustumCulled = false; const stage = new THREE.Scene(); stage.add(quad); const flat = new THREE.Camera(); const env: SkyEnvironment = {
    cube: target.texture, texture: target.texture,
    update(s, eye) {
      rig.position.copy(eye ?? new THREE.Vector3(0, 2, 0)); rig.coordinateSystem = renderer.coordinateSystem; rig.updateCoordinateSystem(); rig.updateMatrixWorld(true); const was = renderer.getRenderTarget(); const tone = renderer.toneMapping; renderer.toneMapping = THREE.NoToneMapping; target.texture.generateMipmaps = false;
      rig.children.slice(0, 6).forEach((c, i) => { pass.set({ ...s, disc: false }, c as THREE.PerspectiveCamera, 0, true, { air: 14, clouds: 32 }); pass.material.uniforms.tScene!.value = nothing; pass.material.uniforms.tDepth!.value = far; if (i === 5) target.texture.generateMipmaps = true; renderer.setRenderTarget(target, i); renderer.render(stage, flat); });
      soft?.dispose(); soft = pm.fromCubemap(target.texture); env.texture = soft.texture; renderer.setRenderTarget(was); renderer.toneMapping = tone;
    },
    dispose() { target.dispose(); soft?.dispose(); pm.dispose(); pass.dispose(); nothing.dispose(); far.dispose(); },
  };
  env.update(state); return env;
}

// --------------------------------------------------------------------------------------- the spectrum

export interface SeaState {
  /** Wind speed 10 m above the water, m/s. 5 is a light sea, 12 fresh, 20 a gale. Default 10. */
  wind?: number;
  /** Direction the waves travel, in the ground plane (x, z). */
  direction?: [number, number];
  /** Distance the wind has blown over water, km. Short fetch: small steep waves. Default 300. */
  fetch?: number;
  /** Water depth, metres. Default: deep. */
  depth?: number;
  /** Long waves from a far storm: height (metres), period (seconds) and direction. */
  swell?: { height: number; period: number; direction?: [number, number] };
  /** How sharp the crests are, 0 to 1.3. Default 1. */
  chop?: number;
  seed?: number;
}

const wave = (k: number, d: number) => Math.sqrt(G * k * Math.tanh(Math.min(20, k * d)));
/** JONSWAP energy per rad/s for one frequency. */
export function jonswap(w: number, wind: number, fetchM: number): number {
  const a = 0.076 * ((wind * wind) / (fetchM * G)) ** 0.22; const wp = 22 * ((G * G) / (wind * fetchM)) ** (1 / 3); const s = w <= wp ? 0.07 : 0.09; const r = Math.exp(-((w - wp) ** 2) / (2 * s * s * wp * wp));
  return ((a * G * G) / w ** 5) * Math.exp(-1.25 * (wp / w) ** 4) * 3.3 ** r;
}

interface Patch { size: number; idx: Int32Array; kx: Float32Array; kz: Float32Array; k: Float32Array; w: Float32Array; ar: Float32Array; ai: Float32Array; br: Float32Array; bi: Float32Array; slope: number; h: Float32Array; dx: Float32Array; dz: Float32Array }

// In-place inverse FFT (no scaling) of a square complex field.
const BIT = new Uint16Array(N); const LOG = Math.log2(N); for (let i = 0; i < N; i++) { let r = 0; for (let b = 0; b < LOG; b++) if (i & (1 << b)) r |= 1 << (LOG - 1 - b); BIT[i] = r; }
const COS = new Float32Array(N / 2); const SIN = new Float32Array(N / 2); for (let i = 0; i < N / 2; i++) { COS[i] = Math.cos((2 * Math.PI * i) / N); SIN[i] = Math.sin((2 * Math.PI * i) / N); }
function lines(re: Float32Array, im: Float32Array): void {
  for (let row = 0; row < N; row++) {
    const o = row * N; for (let i = 0; i < N; i++) { const j = BIT[i]!; if (j > i) { let t = re[o + i]!; re[o + i] = re[o + j]!; re[o + j] = t; t = im[o + i]!; im[o + i] = im[o + j]!; im[o + j] = t; } }
    for (let len = 2; len <= N; len <<= 1) { const half = len >> 1; const step = N / len; for (let s = 0; s < N; s += len) for (let k = 0; k < half; k++) { const c = COS[k * step]!; const d = SIN[k * step]!; const a = o + s + k; const b = a + half; const xr = re[b]! * c - im[b]! * d; const xi = re[b]! * d + im[b]! * c; re[b] = re[a]! - xr; im[b] = im[a]! - xi; re[a]! += xr; im[a]! += xi; } }
  }
}
function flip(a: Float32Array): void { for (let i = 0; i < N; i++) for (let j = i + 1; j < N; j++) { const t = a[i * N + j]!; a[i * N + j] = a[j * N + i]!; a[j * N + i] = t; } }
export function inverseFft(re: Float32Array, im: Float32Array): void { lines(re, im); flip(re); flip(im); lines(re, im); flip(re); flip(im); }

/** The sea without any drawing: spectra, heights and foam. `ocean` draws one; use this alone for physics. */
export class Sea {
  readonly patches: Patch[] = [];
  /** Average height of the highest third of waves, metres; length of the main waves, metres; share of water that breaks. */
  readonly stats: { significantHeight: number; peakLength: number; whitecaps: number };
  readonly chop: number; time = Number.NaN; private readonly re = new Float32Array(N * N); private readonly im = new Float32Array(N * N);
  /** Trace of the squeeze that starts foam; found so the right share of the sea breaks. */
  readonly foamAt: number;

  constructor(o: SeaState = {}) {
    const U = Math.max(0.5, o.wind ?? 10); const F = Math.max(1, o.fetch ?? 300) * 1000; const depth = o.depth ?? 4000; this.chop = o.chop ?? 1; const [wx, wz] = o.direction ?? [1, 0]; const wd = Math.atan2(wz, wx); let a = ((o.seed ?? 1) * 2654435761) >>> 0; const rnd = () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; const bell = () => Math.sqrt(-2 * Math.log(1 - rnd())) * Math.cos(2 * Math.PI * rnd());
    // The published fits for the spectrum and for wave height disagree by about 30%; height is what was measured, so it wins.
    const law = Math.min((0.0016 * Math.sqrt((G * F) / (U * U)) * U * U) / G, 0.0246 * U * U); const wp = Math.max(22 * ((G * G) / (U * F)) ** (1 / 3), (0.86 * G) / U); const peak = (2 * Math.PI * G) / (wp * wp); const sw = o.swell; const swW = sw ? (2 * Math.PI) / sw.period : 0; const swL = sw ? (2 * Math.PI * G) / (swW * swW) : 0; const first = Math.min(2400, Math.max(40, Math.max(peak, swL) * 5)); const sizes = [first, first / 7.13, first / 7.13 / 6.71];
    const swd = sw?.direction ? Math.atan2(sw.direction[1], sw.direction[0]) : wd + 0.6; const wind = (w: number, th: number) => {
      // Waves at the peak run with the wind; shorter ones spread wider (Mitsuyasu 1975, Hasselmann 1980).
      const s = w > wp ? 9.77 * (w / wp) ** -2.5 : 6.97 * (w / wp) ** 5; const p = Math.max(0.6, Math.min(16, s)); let c = SPREAD.get(Math.round(p * 20)); if (c === undefined) { let sum = 0; for (let i = 0; i < 180; i++) sum += Math.abs(Math.cos(((i / 180) * 2 * Math.PI) / 2)) ** (2 * Math.round(p * 20) / 20); c = 180 / (sum * 2 * Math.PI); SPREAD.set(Math.round(p * 20), c); }
      return jonswap(w, U, F) * fit * c * Math.abs(Math.cos((th - wd) / 2)) ** (2 * Math.round(p * 20) / 20) * (w < wp * 0.4 ? 0 : 1); };
    const swell = (w: number, th: number) => { if (!sw) return 0; const sg = 0.06 * swW; const e = (sw.height ** 2 / 16 / (sg * Math.sqrt(2 * Math.PI))) * Math.exp(-((w - swW) ** 2) / (2 * sg * sg)); const d = Math.atan2(Math.sin(th - swd), Math.cos(th - swd)); return (e * Math.exp((-d * d) / (2 * 0.12 ** 2))) / (0.12 * Math.sqrt(2 * Math.PI)); };
    let raw = 0; for (let w = wp * 0.4; w < wp * 12; w += wp * 0.004) raw += jonswap(w, U, F) * wp * 0.004; const fit = law ** 2 / 16 / raw; let m0 = 0; const low = (i: number) => (i === 0 ? 0 : ((2 * Math.PI) / sizes[i]!) * 6);
    sizes.forEach((L, i) => {
      const dk = (2 * Math.PI) / L; const lo = low(i); const hi = i < 2 ? low(i + 1) : Math.PI * N / L * 0.98; const keep: number[] = []; const amp = new Float32Array(N * N); const xr = new Float32Array(N * N); const xi = new Float32Array(N * N); let slope = 0; const K = (n: number) => (n < N / 2 ? n : n - N) * dk;
      for (let z = 0; z < N; z++) for (let x = 0; x < N; x++) { const at = z * N + x; const [kx, kz] = [K(x), K(z)]; const k = Math.hypot(kx, kz); xr[at] = bell(); xi[at] = bell(); if (k < Math.max(1e-6, lo) || k >= hi) continue; const w = wave(k, depth); const th = Math.atan2(kz, kx); const kd = Math.min(20, k * depth); const cg = (w / (2 * k)) * (1 + (2 * kd) / Math.sinh(Math.max(1e-6, 2 * kd))); const shallow = Math.tanh(kd) ** 2; const S = ((wind(w, th) * shallow + swell(w, th)) * cg) / k * Math.exp(-((k * 0.012) ** 2)); if (!(S > 0)) continue; amp[at] = Math.sqrt((S * dk * dk) / 2); m0 += S * dk * dk; slope += S * dk * dk * k * k; keep.push(at); }
      const set = new Set(keep); for (const at of [...keep]) { const x = at % N; const z = (at - x) / N; const m = ((N - z) % N) * N + ((N - x) % N); if (!set.has(m)) { set.add(m); keep.push(m); } } const M = keep.length; const p: Patch = { size: L, idx: new Int32Array(keep), kx: new Float32Array(M), kz: new Float32Array(M), k: new Float32Array(M), w: new Float32Array(M), ar: new Float32Array(M), ai: new Float32Array(M), br: new Float32Array(M), bi: new Float32Array(M), slope, h: new Float32Array(N * N), dx: new Float32Array(N * N), dz: new Float32Array(N * N) };
      keep.forEach((at, j) => { const x = at % N; const z = (at - x) / N; const m = ((N - z) % N) * N + ((N - x) % N); p.kx[j] = K(x); p.kz[j] = K(z); p.k[j] = Math.max(1e-6, Math.hypot(p.kx[j]!, p.kz[j]!)); p.w[j] = wave(p.k[j]!, depth); const f = Math.SQRT1_2; p.ar[j] = xr[at]! * amp[at]! * f; p.ai[j] = xi[at]! * amp[at]! * f; p.br[j] = xr[m]! * amp[m]! * f; p.bi[j] = -xi[m]! * amp[m]! * f; }); this.patches.push(p);
    });
    // Share of the sea covered by breaking crests at this wind (Monahan and O'Muircheartaigh 1980).
    const white = Math.min(0.12, 3.84e-6 * U ** 3.41); this.stats = { significantHeight: 4 * Math.sqrt(m0), peakLength: Math.max(peak, swL), whitecaps: white };
    const [s0, s1] = [this.squeeze(0, 0), this.squeeze(1, 0)]; const all = new Float32Array(16384); for (let i = 0; i < all.length; i++) all[i] = s0[(i * 7919) % (N * N)]! + s1[(i * 104729) % (N * N)]!; all.sort(); this.foamAt = Math.min(-0.12, all[Math.floor(all.length * Math.max(0.0005, white * 0.8))]!);
  }

  /** Fill one complex transform: the real part of the result is field A, the imaginary part field B. */
  private transform(p: Patch, t: number, pick: (j: number, hr: number, hi: number, out: Float32Array) => void): void {
    const { re, im } = this; re.fill(0); im.fill(0); const o = new Float32Array(4); const M = p.idx.length;
    for (let j = 0; j < M; j++) { const c = Math.cos(p.w[j]! * t); const s = Math.sin(p.w[j]! * t); const hr = p.ar[j]! * c + p.ai[j]! * s + p.br[j]! * c - p.bi[j]! * s; const hi = p.ai[j]! * c - p.ar[j]! * s + p.bi[j]! * c + p.br[j]! * s; pick(j, hr, hi, o); re[p.idx[j]!] = o[0]! - o[3]!; im[p.idx[j]!] = o[1]! + o[2]!; }
    inverseFft(re, im);
  }
  /** How much the surface is squeezed together at one time: strongly negative where a crest folds. */
  squeeze(patch: number, t: number): Float32Array { const p = this.patches[patch]!; const l = this.chop; this.transform(p, t, (j, hr, hi, o) => { const k = -p.k[j]! * l; o[0] = k * hr; o[1] = k * hi; o[2] = 0; o[3] = 0; }); return this.re.slice(); }
  /** Move the sea to time t. `slopes` receives what drawing needs: slope x, slope z, squeeze x, squeeze z, per patch. */
  set(t: number, slopes?: Float32Array[]): void {
    if (t === this.time && !slopes) return; this.time = t; const l = this.chop; const n = N * N;
    this.patches.forEach((p, c) => {
      this.transform(p, t, (j, hr, hi, o) => { const u = (l * p.kx[j]!) / p.k[j]!; o[0] = hr; o[1] = hi; o[2] = -u * hi; o[3] = u * hr; }); p.h.set(this.re); p.dx.set(this.im); const s = slopes?.[c];
      this.transform(p, t, (j, hr, hi, o) => { const u = (l * p.kz[j]!) / p.k[j]!; const v = (-l * p.kx[j]! * p.kx[j]!) / p.k[j]!; o[0] = -u * hi; o[1] = u * hr; o[2] = v * hr; o[3] = v * hi; }); p.dz.set(this.re); if (!s) return; for (let i = 0; i < n; i++) s[i * 4 + 2] = this.im[i]!;
      this.transform(p, t, (j, hr, hi, o) => { const [x, z] = [p.kx[j]!, p.kz[j]!]; o[0] = -x * hi; o[1] = x * hr; o[2] = -z * hi; o[3] = z * hr; }); for (let i = 0; i < n; i++) { s[i * 4] = this.re[i]!; s[i * 4 + 1] = this.im[i]!; }
      this.transform(p, t, (j, hr, hi, o) => { const v = (-l * p.kz[j]! * p.kz[j]!) / p.k[j]!; o[0] = v * hr; o[1] = v * hi; o[2] = 0; o[3] = 0; }); for (let i = 0; i < n; i++) s[i * 4 + 3] = this.re[i]!;
    });
  }
  /** Where the water that rests at (x, z) is now: sideways shift and height. `min` skips waves shorter than it. */
  moved(x: number, z: number, min = 0): [number, number, number] {
    let [dx, h, dz] = [0, 0, 0]; for (const p of this.patches) { if (p.size / 30 < min && p !== this.patches[0]) continue; const u = (((x / p.size) % 1) + 1) % 1 * N; const v = (((z / p.size) % 1) + 1) % 1 * N; const i = Math.floor(u); const j = Math.floor(v); const [f, g] = [u - i, v - j]; const [i0, i1, j0, j1] = [i % N, (i + 1) % N, (j % N) * N, ((j + 1) % N) * N]; const b = (a: Float32Array) => (a[j0 + i0]! * (1 - f) + a[j0 + i1]! * f) * (1 - g) + (a[j1 + i0]! * (1 - f) + a[j1 + i1]! * f) * g; dx += b(p.dx); h += b(p.h); dz += b(p.dz); } return [dx, h, dz];
  }
  /** Height of the water above the point (x, z). Crests lean, so the water there came from somewhere else: find it. */
  heightAt(x: number, z: number, min = 0): number { let [a, b] = [x, z]; for (let i = 0; i < 6; i++) { const [dx, , dz] = this.moved(a, b, min); a += (x - a - dx) * 0.8; b += (z - b - dz) * 0.8; } return this.moved(a, b, min)[1]; }
}
const SPREAD = new Map<number, number>();

// ------------------------------------------------------------------------------------------- drawing

export interface OceanOptions extends SeaState {
  sky: SkyState;
  /** Colour that comes back up out of the water. Default: open Atlantic. Tropical shallows: 0x1f8f92. */
  water?: THREE.ColorRepresentation;
  foam?: number;
  /** Height of the calm surface in the scene. */
  level?: number;
  /** Share of the grid: 1 is 0.7 million points. Use 1.6 for 4K. */
  detail?: number;
  environment?: SkyEnvironment;
}
export interface Ocean {
  object: THREE.Mesh; sea: Sea; environment: SkyEnvironment;
  /** Call every sample, after the camera has moved. */
  update(t: number, camera: THREE.PerspectiveCamera): void;
  heightAt(x: number, z: number): number;
  /** Sit a hull on the water: height, pitch and roll from the water under it. Waves shorter than the hull do not move it. */
  float(hull: THREE.Object3D, o: { length: number; width: number; draught?: number; heading?: number }): void;
  /** Crests that throw spray during a shot, as events for `dust` (white, short life). */
  spray(o: { frames: number; fps: number; area: { x: number; z: number; radius: number }; amount?: number }): Pick<DestroyBake, 'events' | 'ground' | 'fps'>;
}

const half = (into: Uint16Array, from: Float32Array) => { const { toHalfFloat } = THREE.DataUtils; for (let i = 0; i < from.length; i++) into[i] = toHalfFloat(Math.max(-65000, Math.min(65000, from[i]!))); };

export function ocean(renderer: THREE.WebGLRenderer, o: OceanOptions): Ocean {
  const sea = new Sea(o); const env = o.environment ?? skyEnvironment(renderer, o.sky); const light = skyLight(o.sky); const n = N * N; const level = o.level ?? 0;
  const tex = () => { const t = new THREE.DataTexture(new Uint16Array(n * 4), N, N, THREE.RGBAFormat, THREE.HalfFloatType); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.magFilter = THREE.LinearFilter; t.minFilter = THREE.LinearMipmapLinearFilter; t.generateMipmaps = true; t.anisotropy = 8; t.colorSpace = THREE.NoColorSpace; return t; };
  const [shift, slope, past] = [[tex(), tex(), tex()], [tex(), tex(), tex()], [tex(), tex()]]; const slopes = [0, 1, 2].map(() => new Float32Array(n * 4)); const work = new Float32Array(n * 4);
  const caught = sea.patches.reduce((s, p) => s + p.slope, 0); const U = o.wind ?? 10; const fine = Math.max(0.0015, 0.003 + 0.00512 * U - caught); // slopes too small to draw widen the highlight (Cox and Munk 1954)
  const E = light.sunIntensity; const uni = {
    uShift: { value: shift }, uSlope: { value: slope }, uPast: { value: past }, uSize: { value: new THREE.Vector3(...(sea.patches.map((p) => p.size) as [number, number, number])) }, uEye: { value: new THREE.Vector3() }, uFan: { value: new THREE.Vector4() }, uReach: { value: new THREE.Vector2(0.4, 30000) }, uCells: { value: new THREE.Vector2() }, uLevel: { value: level },
    uSky: { value: env.cube }, uSun: { value: light.direction }, uSunC: { value: light.sun.clone().multiplyScalar(E) }, uAmb: { value: light.sky.clone().multiplyScalar(light.skyIntensity) }, uWater: { value: new THREE.Color(o.water ?? 0x17607a) }, uFoam: { value: new THREE.Vector4(sea.foamAt, o.foam ?? 1, sea.stats.whitecaps, 0) }, uAge: { value: new THREE.Vector4() }, uFine: { value: fine }, uHs: { value: Math.max(0.05, sea.stats.significantHeight) },
  };
  const mat = new THREE.ShaderMaterial({ uniforms: uni, side: THREE.DoubleSide, vertexShader: /* glsl */ `
uniform sampler2D uShift[3]; uniform vec3 uSize, uEye; uniform vec4 uFan; uniform vec2 uReach, uCells; uniform float uLevel; varying vec2 vRest; varying vec3 vW; varying float vH;
void main() {
  // A fan around the camera: rings grow with distance, so cells stay about the same size on screen.
  float a = uFan.x + position.x * uFan.y, r = uReach.x * (pow(uReach.y / uReach.x, position.y) - (1.0 - position.y)); vec2 rest = uEye.xz + vec2(sin(a), cos(a)) * r; float cell = max(r * uFan.y * uCells.x, r * uCells.y);
  vec3 d = vec3(0.0); d += textureLod(uShift[0], rest / uSize.x, max(0.0, log2(cell * 256.0 / uSize.x))).xyz; d += textureLod(uShift[1], rest / uSize.y, max(0.0, log2(cell * 256.0 / uSize.y))).xyz; d += textureLod(uShift[2], rest / uSize.z, max(0.0, log2(cell * 256.0 / uSize.z))).xyz;
  vec3 w = vec3(rest.x + d.x, uLevel + d.y - r * r / 12742000.0, rest.y + d.z); vRest = rest; vW = w; vH = d.y; gl_Position = projectionMatrix * viewMatrix * vec4(w, 1.0); }`,
    fragmentShader: /* glsl */ `precision highp float; precision highp samplerCube;
uniform sampler2D uShift[3], uSlope[3], uPast[2]; uniform vec3 uSize, uSun, uSunC, uAmb, uWater; uniform vec4 uFoam, uAge; uniform float uFine, uHs; uniform samplerCube uSky; varying vec2 vRest; varying vec3 vW; varying float vH;
float h2(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float n2(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(h2(i), h2(i + vec2(1, 0)), f.x), mix(h2(i + vec2(0, 1)), h2(i + vec2(1, 1)), f.x), f.y); }
float cells(vec2 p) { vec2 i = floor(p), f = fract(p); float a = 9.0, b = 9.0; for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) { vec2 c = vec2(x, y); vec2 o = vec2(h2(i + c), h2(i + c + 19.7)); float d = length(c + o - f); if (d < a) { b = a; a = d; } else b = min(b, d); } return b - a; }
/** Foam is a net of bubbles: closed where fresh, opening into lace as it dies. */
float lace(vec2 p) { vec2 w = vec2(n2(p * 0.7), n2(p * 0.7 + 9.0)) * 1.3; float a = 1.0 - smoothstep(0.0, 0.42, cells(p * 0.9 + w)), b = 1.0 - smoothstep(0.0, 0.45, cells(p * 2.7 + w * 2.0)), c = 1.0 - smoothstep(0.0, 0.5, cells(p * 8.0 + w * 3.0)); return clamp(0.45 * a + 0.35 * b + 0.25 * c + 0.3 * (n2(p * 0.35) - 0.5), 0.0, 1.0); }
void main() {
  vec4 s0 = texture2D(uSlope[0], vRest / uSize.x), s1 = texture2D(uSlope[1], vRest / uSize.y), s2 = texture2D(uSlope[2], vRest / uSize.z); vec4 s = s0 + s1 + s2;
  vec2 g = s.xy / max(vec2(0.25), 1.0 + s.zw); vec3 nrm = normalize(vec3(-g.x, 1.0, -g.y)); vec3 toEye = cameraPosition - vW; float dist = length(toEye); vec3 v = toEye / dist; if (dot(nrm, v) < 0.02) nrm = normalize(nrm + v * (0.02 - dot(nrm, v)));
  // Slopes lost to distance: the mean of the squares minus the square of the mean.
  float lost = max(0.0, texture2D(uShift[0], vRest / uSize.x).w - dot(s0.xy, s0.xy)) + max(0.0, texture2D(uShift[1], vRest / uSize.y).w - dot(s1.xy, s1.xy)) + max(0.0, texture2D(uShift[2], vRest / uSize.z).w - dot(s2.xy, s2.xy)); float m2 = uFine + lost; float a2 = clamp(m2, 0.0008, 0.35), rough = sqrt(a2);
  float side = sqrt(a2 * 0.5); // spread per axis
  float nv = max(dot(nrm, v), 0.02), nl = max(dot(nrm, uSun), 0.0); float F = 0.02 + 0.98 * pow(1.0 - nv, 5.0 * exp(-2.69 * side)) / (1.0 + 22.7 * pow(side, 1.5));
  vec3 r = reflect(-v, nrm); r.y = abs(r.y) + 0.02 * rough; vec3 mirror = textureLod(uSky, normalize(r), clamp(log2(1.0 + rough * 40.0), 0.0, 6.0)).rgb;
  // Sun glitter: facets tilted just right, spread by the slopes that are too small to see.
  vec3 hv = normalize(v + uSun); float nh = max(dot(nrm, hv), 1e-3), t2 = (1.0 - nh * nh) / (nh * nh); float D = exp(-t2 / a2) / (3.14159 * a2 * nh * nh * nh * nh); float fh = 0.02 + 0.98 * pow(1.0 - max(dot(v, hv), 0.0), 5.0); float shadow = 1.0 / (1.0 + 0.5 * rough * (sqrt(1.0 - nv * nv) / nv + sqrt(max(0.0, 1.0 - nl * nl)) / max(nl, 0.05))); vec3 glitter = nl > 0.0 ? uSunC * min(fh * D * shadow / (4.0 * nv), 400.0) : vec3(0.0);
  // Light that went in and came back: from above everywhere, and straight through thin crests.
  float crest = max(0.0, vH / uHs + 0.25); vec3 body = uWater * uWater * (uSunC * max(uSun.y, 0.0) * 0.9 + uAmb) * 0.32 * (0.6 + 0.4 * nrm.y); vec3 flat_ = normalize(vec3(uSun.x, 0.0, uSun.z) + 1e-4); body += uWater * uSunC * 0.11 * crest * pow(max(0.0, dot(flat_, -normalize(vec3(v.x, 0.0, v.z) + 1e-4))) * 0.8 + 0.2, 4.0) * pow(0.5 - 0.5 * dot(uSun, nrm), 2.0); body += uWater * uAmb * 0.05 * crest;
  // Foam: the present and four moments in the past, each fading.
  vec4 q = texture2D(uPast[0], vRest / uSize.x) + texture2D(uPast[1], vRest / uSize.y); float squeeze = s0.z + s0.w + s1.z + s1.w + 0.35 * (s2.z + s2.w); float w = 0.16; float now = smoothstep(uFoam.x + w, uFoam.x - w, squeeze); vec4 old = smoothstep(vec4(uFoam.x + w), vec4(uFoam.x - w), q) * uAge; float amount = clamp(max(now, max(max(old.x, old.y), max(old.z, old.w))) * uFoam.y, 0.0, 1.0);
  float seen = smoothstep(260.0, 40.0, dist); float net = mix(0.5, lace(vRest * 1.15), seen); float foam = smoothstep(1.0 - amount, 1.0 - amount + mix(0.9, 0.35, seen), net + amount * 0.25) * smoothstep(0.02, 0.2, amount); foam = clamp(foam, 0.0, 0.96);
  vec3 col = mirror * F + body * (1.0 - F) + glitter; vec3 white = vec3(0.78, 0.8, 0.8) * (uSunC * (0.25 * max(uSun.y, 0.0) + 0.75 * nl) + uAmb) * 0.3183 * (0.75 + 0.25 * net); gl_FragColor = vec4(mix(col, white, foam), 1.0); }` });
  const A = Math.round(1100 * Math.sqrt(o.detail ?? 1)); const B = Math.round(640 * Math.sqrt(o.detail ?? 1)); const g = new THREE.BufferGeometry(); const P = new Float32Array((A + 1) * (B + 1) * 3); let at = 0; for (let j = 0; j <= B; j++) for (let i = 0; i <= A; i++) { P[at++] = (i / A) * 2 - 1; P[at++] = j / B; P[at++] = 0; } const I = new Uint32Array(A * B * 6); at = 0; for (let j = 0; j < B; j++) for (let i = 0; i < A; i++) { const a = j * (A + 1) + i; I.set([a, a + 1, a + A + 1, a + 1, a + A + 2, a + A + 1], at); at += 6; } g.setAttribute('position', new THREE.BufferAttribute(P, 3)); g.setIndex(new THREE.BufferAttribute(I, 1)); uni.uCells.value.set(2 / A, Math.log(30000 / 0.4) / B);
  const object = new THREE.Mesh(g, mat); object.name = 'ocean'; object.frustumCulled = false; let drawn = Number.NaN; let key = Number.NaN; const STEP = 0.5; const memory = new Map<number, [Float32Array, Float32Array]>(); const dir = new THREE.Vector3();
  return {
    object, sea, environment: env,
    update(t, camera) {
      // Four moments per film frame are enough to blur moving water.
      const q = Math.round(t * 96) / 96;
      if (q !== drawn) {
        drawn = q; sea.set(q, slopes); sea.patches.forEach((p, c) => { const s = slopes[c]!; for (let i = 0; i < n; i++) { work[i * 4] = p.dx[i]!; work[i * 4 + 1] = p.h[i]!; work[i * 4 + 2] = p.dz[i]!; work[i * 4 + 3] = s[i * 4]! ** 2 + s[i * 4 + 1]! ** 2; } half(shift[c]!.image.data as unknown as Uint16Array, work); shift[c]!.needsUpdate = true; half(slope[c]!.image.data as unknown as Uint16Array, s); slope[c]!.needsUpdate = true; });
        const k = Math.floor(q / STEP); if (k !== key) { key = k; const four = [0, 1, 2, 3].map((j) => { const m = k - j; let e = memory.get(m); if (!e) { e = [sea.squeeze(0, m * STEP), sea.squeeze(1, m * STEP)]; memory.set(m, e); if (memory.size > 8) memory.delete(memory.keys().next().value!); } return e; }); past.forEach((x, c) => { for (let i = 0; i < n; i++) for (let j = 0; j < 4; j++) work[i * 4 + j] = four[j]![c]![i]!; half(x.image.data as unknown as Uint16Array, work); x.needsUpdate = true; }); }
        const age = (j: number) => { const a = q - (k - j) * STEP; return Math.max(0, 1 - a / (4 * STEP)) * 0.85; }; uni.uAge.value.set(age(0), age(1), age(2), age(3));
      }
      camera.updateMatrixWorld(); camera.getWorldDirection(dir); uni.uEye.value.setFromMatrixPosition(camera.matrixWorld); const wide = Math.atan(Math.tan((camera.fov * Math.PI) / 360) * camera.aspect); const steep = Math.abs(dir.y) > 0.6; uni.uFan.value.set(steep ? 0 : Math.atan2(dir.x, dir.z), steep ? Math.PI : Math.min(Math.PI, wide * 1.35 + 0.25), 0, 0);
    },
    heightAt: (x, z) => level + sea.heightAt(x, z),
    float(hull, f) { const a = f.heading ?? 0; const [fx, fz] = [Math.sin(a), Math.cos(a)]; const { x, z } = hull.position; const min = f.width * 0.8; const at2 = (u: number, v: number) => sea.heightAt(x + fx * u * f.length * 0.4 + fz * v * f.width * 0.4, z + fz * u * f.length * 0.4 - fx * v * f.width * 0.4, min); const [bow, stern, left, right, mid] = [at2(1, 0), at2(-1, 0), at2(0, 1), at2(0, -1), at2(0, 0)]; hull.position.y = level - (f.draught ?? 0) + (bow + stern + left + right + mid * 2) / 6; hull.rotation.set(-Math.atan2(bow - stern, f.length * 0.8), a, Math.atan2(left - right, f.width * 0.8), 'YXZ'); },
    spray(s) {
      const events: SimEvent[] = []; const L = sea.patches[1]!.size; const cells = N; const need = sea.foamAt * 1.05; const every = 0.125; const start = -1.5; let seed = 7; const r = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }; const was = sea.time; const wind = o.direction ?? [1, 0.0]; const wl = Math.hypot(...wind) || 1;
      for (let t = start; t < s.frames / s.fps; t += every) { const a = sea.squeeze(1, t); const b = sea.squeeze(0, t); sea.set(t); for (let tries = 0; tries < 26000; tries++) { const [px, pz] = [s.area.x + (r() * 2 - 1) * s.area.radius, s.area.z + (r() * 2 - 1) * s.area.radius]; const idx = (z: number, x: number, size: number) => Math.floor((((z / size) % 1) + 1) % 1 * cells) * cells + Math.floor((((x / size) % 1) + 1) % 1 * cells); if (a[idx(pz, px, L)]! + b[idx(pz, px, sea.patches[0]!.size)]! > need || r() > 0.16 * (s.amount ?? 1)) continue; const [dx, h, dz] = sea.moved(px, pz); events.push({ t: t + r() * every, kind: 'break', at: [px + dx, level + h + 0.1, pz + dz], velocity: [(wind[0] / wl) * U * 0.9, 1.4 + r() * U * 0.12, (wind[1] / wl) * U * 0.9], size: 0.1 + 0.4 * r() }); } }
      if (Number.isFinite(was)) sea.set(was); return { events, ground: null, fps: s.fps };
    },
  };
}
