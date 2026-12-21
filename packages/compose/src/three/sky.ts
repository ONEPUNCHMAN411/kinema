/**
 * Physical sky, atmosphere and volumetric clouds, from the ground to space.
 *
 * The air is Earth's: Rayleigh scattering, haze (Mie) and ozone in a 100 km shell, with multiple
 * scattering from a small lookup table (after Hillaire 2020, "A Scalable and Production Ready Sky and
 * Atmosphere Rendering Technique"; constants from Bruneton and Neyret 2008). Sunset red, twilight blue,
 * hazy distance and the blue limb from orbit all come from the same numbers; nothing is painted.
 *
 * Clouds are a real layer of varying water density, ray-marched with sunlight attenuated through them
 * and several orders of scattering approximated (after Schneider 2015 and Wrenninge 2013), so they have
 * silver edges, dark bases and soft cores, and a camera can fly through them.
 *
 * The pass runs on every accumulation sample against the scene's depth: objects go behind, inside and
 * in front of cloud, distance fades them into the air, and motion blur and defocus apply to it all.
 *
 *   <CineCanvas sky={() => ({ sun: { elevation: 6, azimuth: 220 }, clouds: { coverage: 0.5 } })} ... />
 *   const l = skyLight(state)   // matching colours for the scene's own lights
 *
 * Light scale: diffuse white in full sun is about 1.0.
 */
import * as THREE from 'three';

export interface CloudState {
  /** Share of the sky covered, 0 to 1. */
  coverage?: number;
  /** Bottom and top of the layer, metres above the ground. */
  base?: number;
  top?: number;
  /** Water thickness. 1 is an ordinary fair-weather cloud. */
  density?: number;
  /** 0 is flat stratus, 0.5 cumulus, 1 towers. */
  type?: number;
  /** Metres the layer has drifted, [x, z]: animate it for wind. */
  drift?: [number, number];
  /** Slow change of shape, seconds-like units. */
  evolve?: number;
  /** Size of the shapes: 2 makes clouds twice as large. */
  scale?: number;
  /** Shadow of the clouds on the scene, 0 to 1. */
  shadow?: number;
}

export interface SkyState {
  /** Degrees above the horizon, and clockwise from north (-z). Or a direction towards the sun. */
  sun: { elevation: number; azimuth?: number } | THREE.Vector3;
  /** Haze: 1 is a clear day, 3 a humid one, 8 smog. */
  haze?: number;
  /** Ozone, 1 is Earth. It keeps twilight blue. */
  ozone?: number;
  /** Colour of the ground seen past the scene and lighting the air. */
  ground?: THREE.ColorRepresentation;
  /** Sunlight above the air. 4 puts diffuse white near 1. */
  brightness?: number;
  /** Metres per scene unit. */
  metres?: number;
  /** Height of the scene's y = 0 above sea level, metres. */
  altitude?: number;
  /** Show the sun's disc. Default true. */
  disc?: boolean;
  clouds?: CloudState | null;
  /** Fog near the ground: light lost per metre (3 / visibility), thinning out over `height` metres. */
  fog?: { density: number; height?: number };
  /** Lightning inside the clouds: where, and how bright (1 lights the clouds like day). */
  flash?: { direction: THREE.Vector3; strength: number };
}

/** Steps along the view ray. The clouds' count is per accumulation sample; samples add up. */
export interface SkyQuality { air?: number; clouds?: number }

const RG = 6360; // km
const RT = 6460;
const RAY = [5.802e-3, 13.558e-3, 33.1e-3] as const; // per km, at sea level
const MIE_S = 3.996e-3;
const MIE_A = 4.4e-3;
const OZONE = [0.65e-3, 1.881e-3, 0.085e-3] as const;
type V3 = [number, number, number];

function airAt(h: number, haze: number, ozone: number): { scatter: V3; mie: number; extinct: V3 } {
  const r = Math.exp(-h / 8);
  const m = Math.exp(-h / 1.2) * haze;
  const o = Math.max(0, 1 - Math.abs(h - 25) / 15) * ozone;
  return {
    scatter: [RAY[0] * r, RAY[1] * r, RAY[2] * r],
    mie: MIE_S * m,
    extinct: [0, 1, 2].map((i) => RAY[i]! * r + (MIE_S + MIE_A) * m + OZONE[i]! * o) as V3,
  };
}

/** Distance to the outer edge of a sphere of radius `to`, from radius r along cosine mu. */
const exit = (r: number, mu: number, to: number) => -r * mu + Math.sqrt(Math.max(0, r * r * (mu * mu - 1) + to * to));
const hitsGround = (r: number, mu: number) => mu < 0 && r * r * (mu * mu - 1) + RG * RG >= 0;

/** Light left after leaving the atmosphere from radius r (km) along mu; 0 when the planet is in the way. */
export function airTransmittance(r: number, mu: number, haze = 1, ozone = 1, steps = 40): V3 {
  if (hitsGround(r, mu)) return [0, 0, 0];
  const d = exit(r, mu, RT);
  const sum: V3 = [0, 0, 0];
  for (let i = 0; i < steps; i++) {
    const t = ((i + 0.5) / steps) * d;
    const e = airAt(Math.sqrt(r * r + t * t + 2 * r * mu * t) - RG, haze, ozone).extinct;
    for (let c = 0; c < 3; c++) sum[c]! += (e[c]! * d) / steps;
  }
  return sum.map((v) => Math.exp(-v)) as V3;
}

const TW = 256, TH = 64, MS = 32;
const H = Math.sqrt(RT * RT - RG * RG);

interface Tables { transmittance: Float32Array; multiple: Float32Array }
const tableCache = new Map<string, Tables>();

/** The two lookup tables: transmittance to the sun, and light scattered more than once. */
export function skyTables(haze: number, ozone: number, ground: V3): Tables {
  const key = [haze, ozone, ...ground].map((v) => v.toFixed(4)).join();
  const hit = tableCache.get(key);
  if (hit) return hit;
  const transmittance = new Float32Array(TW * TH * 4);
  for (let y = 0; y < TH; y++) {
    const rho = (y / (TH - 1)) * H;
    const r = Math.sqrt(rho * rho + RG * RG);
    for (let x = 0; x < TW; x++) {
      // Bruneton's mapping: more texels near the horizon, where the light changes fastest.
      const [lo, hi] = [RT - r, rho + H];
      const d = lo + (x / (TW - 1)) * (hi - lo);
      const mu = d === 0 ? 1 : Math.min(1, Math.max(-1, (H * H - rho * rho - d * d) / (2 * r * d)));
      const sum: V3 = [0, 0, 0];
      for (let i = 0; i < 40; i++) {
        const t = ((i + 0.5) / 40) * d;
        const e = airAt(Math.max(0, Math.sqrt(r * r + t * t + 2 * r * mu * t) - RG), haze, ozone).extinct;
        for (let c = 0; c < 3; c++) sum[c]! += (e[c]! * d) / 40;
      }
      transmittance.set([...sum.map((v) => Math.exp(-v)), 1], (y * TW + x) * 4);
    }
  }
  const sunAt = (r: number, mu: number, c: number): number => {
    if (hitsGround(r, mu)) return 0;
    const rho = Math.sqrt(Math.max(0, r * r - RG * RG));
    const d = exit(r, mu, RT);
    const x = ((d - (RT - r)) / (rho + H - (RT - r))) * (TW - 1);
    const y = Math.min(TH - 1, Math.round((rho / H) * (TH - 1)));
    return transmittance[(y * TW + Math.min(TW - 1, Math.max(0, Math.round(x)))) * 4 + c]!;
  };
  const multiple = new Float32Array(MS * MS * 4);
  const dirs: V3[] = Array.from({ length: 64 }, (_, i) => {
    const z = 1 - (2 * (i + 0.5)) / 64; const a = i * 2.399963229728653; const s = Math.sqrt(1 - z * z);
    return [s * Math.cos(a), z, s * Math.sin(a)];
  });
  for (let y = 0; y < MS; y++) {
    const r = RG + 0.01 + (y / (MS - 1)) * (RT - RG - 0.02);
    for (let x = 0; x < MS; x++) {
      const muS = (x / (MS - 1)) * 2 - 1;
      const sun: V3 = [Math.sqrt(1 - muS * muS), muS, 0];
      const second: V3 = [0, 0, 0]; const again: V3 = [0, 0, 0];
      for (const w of dirs) {
        const ground2 = hitsGround(r, w[1]);
        const end = ground2 ? -r * w[1] - Math.sqrt(r * r * (w[1] * w[1] - 1) + RG * RG) : exit(r, w[1], RT);
        const through: V3 = [1, 1, 1];
        const dt = end / 20;
        for (let i = 0; i < 20; i++) {
          const t = (i + 0.5) * dt;
          const rr = Math.sqrt(r * r + t * t + 2 * r * w[1] * t);
          const cosS = (r * sun[1] + t * (w[0] * sun[0] + w[1] * sun[1])) / rr;
          const a = airAt(rr - RG, haze, ozone);
          for (let c = 0; c < 3; c++) {
            const s = a.scatter[c]! + a.mie; const e = Math.max(1e-9, a.extinct[c]!); const step = Math.exp(-e * dt);
            const part = through[c]! * (s * (1 - step)) / e;
            second[c]! += (part * sunAt(rr, cosS, c)) / (4 * Math.PI) / 64;
            again[c]! += part / 64;
            through[c]! *= step;
          }
        }
        if (ground2) {
          const cosS = (r * sun[1] + end * (w[0] * sun[0] + w[1] * sun[1])) / RG;
          for (let c = 0; c < 3; c++) second[c]! += (through[c]! * sunAt(RG + 0.001, cosS, c) * Math.max(0, cosS) * ground[c]!) / Math.PI / 64;
        }
      }
      // Every further bounce is the same share again: a geometric series.
      for (let c = 0; c < 3; c++) multiple[(y * MS + x) * 4 + c] = second[c]! / (1 - Math.min(0.99, again[c]!));
      multiple[(y * MS + x) * 4 + 3] = 1;
    }
  }
  const made = { transmittance, multiple };
  if (tableCache.size > 24) tableCache.delete(tableCache.keys().next().value!);
  tableCache.set(key, made);
  return made;
}

export function sunDirection(sun: SkyState['sun']): THREE.Vector3 {
  if (sun instanceof THREE.Vector3) return sun.clone().normalize();
  const e = THREE.MathUtils.degToRad(sun.elevation); const a = THREE.MathUtils.degToRad(sun.azimuth ?? 180);
  return new THREE.Vector3(Math.cos(e) * Math.sin(a), Math.sin(e), -Math.cos(e) * Math.cos(a));
}

export interface SkyLight {
  direction: THREE.Vector3;
  /** For a DirectionalLight: colour (largest channel 1) and intensity. */
  sun: THREE.Color; sunIntensity: number;
  /** For a HemisphereLight: colours and intensity. */
  sky: THREE.Color; ground: THREE.Color; skyIntensity: number;
  /** An `exposure` for `post`: what a camera would choose, still letting night be darker than day. */
  exposure: number;
}

/** Colours and strengths for the scene's own lights, so objects are lit by the sky they stand under. */
export function skyLight(state: SkyState): SkyLight {
  const direction = sunDirection(state.sun);
  const haze = state.haze ?? 1; const ozone = state.ozone ?? 1; const e0 = state.brightness ?? 4;
  const g = new THREE.Color(state.ground ?? 0x4a4436);
  const r = RG + Math.max(0.001, (state.altitude ?? 0) / 1000);
  // The disc is half a degree wide: averaging over it keeps sunset from switching off in one frame.
  const direct: V3 = [0, 0, 0];
  for (let i = -2; i <= 2; i++) airTransmittance(r, Math.sin(Math.asin(direction.y) + (i * 0.267 * Math.PI) / 360), haze, ozone).forEach((v, c) => { direct[c]! += (v * e0) / 5; });
  const { multiple } = skyTables(haze, ozone, [g.r, g.g, g.b]);
  const sky: V3 = [0, 0, 0];
  const n = 48;
  for (let i = 0; i < n; i++) {
    // Cosine-weighted directions over the upper half: what an upward surface receives.
    const u = (i + 0.5) / n; const a = i * 2.399963229728653; const s = Math.sqrt(u); const y = Math.sqrt(1 - u);
    const w: V3 = [s * Math.cos(a), y, s * Math.sin(a)];
    const end = exit(r, y, RT); const nu = w[0] * direction.x + y * direction.y + w[2] * direction.z;
    const through: V3 = [1, 1, 1]; let last = 0;
    for (let k = 0; k < 16; k++) {
      const t = end * ((k + 0.5) / 16) ** 2; const edge = end * ((k + 1) / 16) ** 2; const dt = edge - last; last = edge;
      const rr = Math.sqrt(r * r + t * t + 2 * r * y * t); const cosS = (r * direction.y + t * nu) / rr;
      const air = airAt(rr - RG, haze, ozone); const sun = airTransmittance(rr, cosS, haze, ozone, 12);
      const m = (Math.min(MS - 1, Math.round(((rr - RG) / (RT - RG)) * (MS - 1))) * MS + Math.round(((cosS + 1) / 2) * (MS - 1))) * 4;
      const pr = (3 / (16 * Math.PI)) * (1 + nu * nu); const q = 1 + 0.64 - 1.6 * nu; const pm = (3 / (8 * Math.PI)) * ((1 - 0.64) * (1 + nu * nu)) / ((2 + 0.64) * q ** 1.5);
      for (let c = 0; c < 3; c++) {
        const e = Math.max(1e-9, air.extinct[c]!); const step = Math.exp(-e * dt);
        const s2 = sun[c]! * (air.scatter[c]! * pr + air.mie * pm) + multiple[m + c]! * (air.scatter[c]! + air.mie);
        sky[c]! += (through[c]! * s2 * (1 - step)) / e * e0 * Math.PI / n;
        through[c]! *= step;
      }
    }
  }
  const cover = state.clouds ? (state.clouds.coverage ?? 0.4) : 0;
  const white = (v: V3): [THREE.Color, number] => { const k = Math.max(...v, 1e-6); return [new THREE.Color(v[0] / k, v[1] / k, v[2] / k), k]; };
  // An overcast sky turns blue light and sun into grey light from everywhere.
  const veil = Math.min(1, Math.max(0, cover - 0.6) / 0.32);
  // Fog takes light out of the beam and gives about half of it back from all sides.
  const held = state.fog ? Math.exp((-state.fog.density * (state.fog.height ?? 100)) / Math.max(0.06, direction.y)) : 1;
  const down = sky.map((v, c) => v + (0.35 * veil + 0.5 * (1 - veil) * (1 - held)) * direct[c]! * Math.max(0.1, direction.y)) as V3;
  const [skyC, skyI] = white(down); const [sunC, sunI] = white(direct);
  const up = [g.r, g.g, g.b].map((v, c) => v * (direct[c]! * Math.max(0, direction.y) + down[c]!)) as V3;
  const [groundC, groundI] = white(up);
  const lit = [0.2126, 0.7152, 0.0722].reduce((sum, k, c) => sum + k * ((1 - 0.97 * veil) * held * direct[c]! * Math.max(0, direction.y) + down[c]!), 0) / Math.PI;
  const exposure = Math.min(400, Math.max(0.5, (0.7 / Math.max(lit, 1e-5)) ** 0.6));
  return { direction, exposure, sun: sunC, sunIntensity: sunI * (1 - 0.97 * veil) * held, sky: skyC, ground: groundC.multiplyScalar(groundI / Math.max(skyI, 1e-6)), skyIntensity: skyI };
}

// ------------------------------------------------------------------------------------- cloud noise

const wrap = (v: number, n: number) => ((v % n) + n) % n;
function hash3(x: number, y: number, z: number, s: number): number {
  let h = Math.imul(x, 0x8da6b343) ^ Math.imul(y, 0xd8163841) ^ Math.imul(z, 0xcb1ab31f) ^ Math.imul(s, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995); h ^= h >>> 15;
  return (h >>> 0) / 4294967296;
}

/** Tiling inverted Worley noise: 1 at a feature point, 0 far from any. */
function worley(n: number, cells: number, seed: number): Float32Array {
  const pts = new Float32Array(cells ** 3 * 3);
  for (let i = 0; i < cells ** 3; i++) for (let c = 0; c < 3; c++) pts[i * 3 + c] = hash3(i, c, seed, 7);
  const out = new Float32Array(n ** 3);
  for (let z = 0, at = 0; z < n; z++) for (let y = 0; y < n; y++) for (let x = 0; x < n; x++, at++) {
    const [px, py, pz] = [((x + 0.5) / n) * cells, ((y + 0.5) / n) * cells, ((z + 0.5) / n) * cells];
    const [cx, cy, cz] = [Math.floor(px), Math.floor(py), Math.floor(pz)];
    let best = 9;
    for (let k = -1; k <= 1; k++) for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) {
      const id = ((wrap(cz + k, cells) * cells + wrap(cy + j, cells)) * cells + wrap(cx + i, cells)) * 3;
      const dx = cx + i + pts[id]! - px; const dy = cy + j + pts[id + 1]! - py; const dz = cz + k + pts[id + 2]! - pz;
      best = Math.min(best, dx * dx + dy * dy + dz * dz);
    }
    out[at] = 1 - Math.min(1, Math.sqrt(best));
  }
  return out;
}

/** Tiling gradient noise, about -0.8 to 0.8. */
function gradient(n: number, cells: number, seed: number): Float32Array {
  const g = (ix: number, iy: number, iz: number, dx: number, dy: number, dz: number) => {
    const u = hash3(wrap(ix, cells), wrap(iy, cells), wrap(iz, cells), seed); const v = hash3(wrap(iz, cells), wrap(ix, cells), wrap(iy, cells), seed + 91);
    const z = 1 - 2 * u; const s = Math.sqrt(1 - z * z); const a = v * Math.PI * 2;
    return s * Math.cos(a) * dx + s * Math.sin(a) * dy + z * dz;
  };
  const f = (t: number) => t * t * t * (t * (t * 6 - 15) + 10); const mix = (a: number, b: number, t: number) => a + (b - a) * t;
  const out = new Float32Array(n ** 3);
  for (let z = 0, at = 0; z < n; z++) for (let y = 0; y < n; y++) for (let x = 0; x < n; x++, at++) {
    const [px, py, pz] = [((x + 0.5) / n) * cells, ((y + 0.5) / n) * cells, ((z + 0.5) / n) * cells];
    const [i, j, k] = [Math.floor(px), Math.floor(py), Math.floor(pz)]; const [a, b, c] = [px - i, py - j, pz - k]; const [u, v, w] = [f(a), f(b), f(c)];
    const e = (di: number, dj: number, dk: number) => g(i + di, j + dj, k + dk, a - di, b - dj, c - dk);
    out[at] = mix(mix(mix(e(0, 0, 0), e(1, 0, 0), u), mix(e(0, 1, 0), e(1, 1, 0), u), v), mix(mix(e(0, 0, 1), e(1, 0, 1), u), mix(e(0, 1, 1), e(1, 1, 1), u), v), w);
  }
  return out;
}

let cloudData: Uint8Array | undefined;
const CN = 64;
/** R: billowy base shape (Perlin-Worley). G: fine Worley detail. B: slow gradient noise for weather. */
export function cloudNoise(): { size: number; data: Uint8Array } {
  if (cloudData === undefined) {
    const p = [4, 8, 16].map((c, i) => gradient(CN, c, 11 + i)); const w = [4, 8, 16, 28].map((c, i) => worley(CN, c, 31 + i));
    cloudData = new Uint8Array(CN ** 3 * 4);
    for (let i = 0; i < CN ** 3; i++) {
      const perlin = 0.5 + 0.75 * (p[0]![i]! + 0.5 * p[1]![i]! + 0.25 * p[2]![i]!);
      const billow = w[0]![i]! * 0.625 + w[1]![i]! * 0.25 + w[2]![i]! * 0.125;
      const base = Math.min(1, Math.max(0, (perlin - (billow - 1)) / (1 - (billow - 1)) * 0.62 + billow * 0.38));
      const fine = w[1]![i]! * 0.5 + w[2]![i]! * 0.3 + w[3]![i]! * 0.2;
      cloudData.set([base, fine, 0.5 + 0.75 * p[0]![i]!, 1].map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255)), i * 4);
    }
  }
  return { size: CN, data: cloudData };
}

// ----------------------------------------------------------------------------------------- shader

const FRAG = /* glsl */ `
precision highp float;
precision highp sampler3D;
uniform sampler2D tScene, tDepth, tSun, tMulti;
uniform sampler3D tNoise;
uniform mat4 uUnproject;     // clip to view
uniform mat3 uTurn;          // view to world, rotation only
uniform vec3 uEye;          // scene units
uniform float uMetres, uAltitude;
uniform vec3 uSunDir, uGround;
uniform float uVeil;         // how much of the sun an overcast layer keeps from the air below it
uniform float uHaze, uOzone, uE0, uDisc, uGlow, uJitter;
uniform int uAir, uCloudSteps;
uniform vec4 uCloud;        // coverage, density per metre, type, shadow
uniform vec2 uLayer;        // base, top, metres
uniform vec4 uDrift;        // x, z, evolve, 1 / scale
uniform vec2 uFog;           // loss per metre at the ground, height
uniform vec3 uFogSky, uFogSun;
uniform vec4 uFlash;         // direction, strength
varying vec2 vUv;
const float RG = 6360.0, RT = 6460.0, H = ${H.toFixed(6)}, PI = 3.14159265;
const vec3 RAY = vec3(${RAY.join(', ')});
const vec3 O3 = vec3(${OZONE.join(', ')});

// White noise per pixel (PCG): what the samples do not average away reads as fine grain, not a pattern.
float hash(vec2 p) {
  uvec2 v = uvec2(p) * 1664525u + 1013904223u;
  v.x += v.y * 1664525u; v.y += v.x * 1664525u; v ^= v >> 16u; v.x += v.y * 1664525u;
  return float((v.x ^ (v.x >> 16u)) >> 8u) / 16777216.0;
}

vec3 sunThrough(float r, float mu) {
  float g = r * r * (mu * mu - 1.0) + RG * RG;
  float rho = sqrt(max(0.0, r * r - RG * RG));
  float d = max(0.0, -r * mu + sqrt(max(0.0, r * r * (mu * mu - 1.0) + RT * RT)));
  float x = (d - (RT - r)) / max(1e-4, rho + H - (RT - r));
  vec2 uv = vec2(clamp(x, 0.0, 1.0) * ${(TW - 1).toFixed(1)} + 0.5, rho / H * ${(TH - 1).toFixed(1)} + 0.5) / vec2(${TW.toFixed(1)}, ${TH.toFixed(1)});
  // The planet's edge cuts the sun's disc gradually.
  float horizon = -sqrt(max(0.0, 1.0 - RG * RG / (r * r)));
  return texture2D(tSun, uv).rgb * smoothstep(horizon - 0.0047, horizon + 0.0047, mu);
}
vec3 multi(float r, float mu) {
  return texture2D(tMulti, (vec2(mu * 0.5 + 0.5, (r - RG) / (RT - RG)) * ${(MS - 1).toFixed(1)} + 0.5) / ${MS.toFixed(1)}).rgb;
}
void air(float h, out vec3 rayleigh, out float mie, out vec3 extinct) {
  rayleigh = RAY * exp(-h / 8.0);
  float m = exp(-h / 1.2) * uHaze;
  mie = ${MIE_S} * m;
  extinct = rayleigh + vec3(${(MIE_S + MIE_A).toFixed(6)} * m) + O3 * (max(0.0, 1.0 - abs(h - 25.0) / 15.0) * uOzone);
}
float phaseM(float nu) { return 3.0 / (8.0 * PI) * (0.36 * (1.0 + nu * nu)) / (2.64 * pow(1.64 - 1.6 * nu, 1.5)); }

/** Air light between two distances (km) from height r0 (km from the centre), and what passes through. */
vec3 airLight(float r0, float mu, float nu, float from, float to, int steps, float j, out vec3 through) {
  vec3 sum = vec3(0.0); through = vec3(1.0);
  float pr = 3.0 / (16.0 * PI) * (1.0 + nu * nu), pm = phaseM(nu);
  float last = from;
  for (int i = 0; i < 64; i++) {
    if (i >= steps) break;
    // Steps grow with distance: the air near the camera matters most.
    float a = float(i) / float(steps), b = float(i + 1) / float(steps);
    float edge = from + (to - from) * b * b;
    float t = mix(from + (to - from) * a * a, edge, 0.2 + 0.6 * j);
    float dt = edge - last; last = edge;
    float r = sqrt(max(RG * RG, r0 * r0 + t * t + 2.0 * r0 * mu * t));
    float muS = clamp((r0 * uSunDir.y + t * nu) / r, -1.0, 1.0);
    vec3 ray, ext; float mie; air(r - RG, ray, mie, ext);
    float under = uVeil * (1.0 - smoothstep(uLayer.x, uLayer.y, (r - RG) * 1000.0));
    vec3 many = multi(r, muS);
    // Under a closed layer the light has been through cloud: dimmer, and grey from every side.
    many = mix(many, vec3(dot(many, vec3(0.2126, 0.7152, 0.0722)) * 0.5) + sunThrough(r, muS) * max(muS, 0.0) * 0.06, under);
    vec3 s = sunThrough(r, muS) * (1.0 - under) * (ray * pr + vec3(mie * pm)) + many * (mix(ray, vec3(ray.g), under * 0.75) + vec3(mie));
    vec3 step_ = exp(-ext * dt);
    sum += through * s * (1.0 - step_) / max(ext, vec3(1e-9));
    through *= step_;
  }
  return sum * uE0;
}

float remap(float v, float a, float b, float c, float d) { return c + (v - a) * (d - c) / (b - a); }

/** Water density 0..1 at a point: xz in metres, h the height share within the layer. */
float cloudAt(vec3 p, float h, float fine) {
  if (h <= 0.0 || h >= 1.0) return 0.0;
  vec3 q = vec3(p.x + uDrift.x, p.y, p.z + uDrift.y) * uDrift.w;
  float weather = texture(tNoise, vec3(q.x / 38000.0, 0.37, q.z / 38000.0)).b * 0.65 + texture(tNoise, vec3(q.z / 13000.0, 0.71, q.x / 13000.0)).b * 0.35;
  float cover = clamp(uCloud.x + (weather - 0.5) * 1.5 * (1.0 - abs(2.0 * uCloud.x - 1.0) * 0.7), 0.0, 1.0);
  if (cover <= 0.01) return 0.0;
  // Stratus fills the lower part, cumulus rounds off, towers use the whole height and spread on top.
  float topAt = mix(0.28, mix(0.65, 1.0, smoothstep(0.5, 1.0, uCloud.z)), smoothstep(0.0, 0.5, uCloud.z)) * mix(0.6, 1.0, cover);
  float shape = smoothstep(0.0, 0.08, h) * (1.0 - smoothstep(topAt * 0.45, topAt, h));
  float base = texture(tNoise, vec3(q.x, q.y + uDrift.z * 6.0, q.z) / 5200.0).r;
  float d = clamp(remap(base * shape, 1.0 - cover * 0.82, 1.0, 0.0, 1.0), 0.0, 1.0) * cover;
  if (d <= 0.0 || fine <= 0.0) return d;
  // Wispy at the base, billowing above: detail eats into the edges only.
  vec3 k = vec3(q.x, q.y + uDrift.z * 15.0, q.z);
  float n = texture(tNoise, k / 1150.0).g * 0.7 + texture(tNoise, k.zxy / 310.0).g * 0.3;
  n = mix(1.0 - n, n, clamp(h * 6.0, 0.0, 1.0));
  return clamp(remap(d, n * 0.38 * (1.0 - d * 0.6) * fine, 1.0, 0.0, 1.0), 0.0, 1.0);
}
float layerShare(float alt) { return (alt - uLayer.x) / (uLayer.y - uLayer.x); }
/** Height above the ground (m) after t metres, with the planet's curve. */
float heightAt(float alt, float dy, float t) { return alt + t * dy + t * t * (1.0 - dy * dy) / (2.0 * RG * 1000.0 + 2.0 * alt); }

float toSun(vec3 p, float alt, int steps) {
  float sum = 0.0, t = 0.0, stepM = (uLayer.y - uLayer.x) * 0.035;
  for (int i = 0; i < 7; i++) {
    if (i >= steps) break;
    float d = stepM * (1.0 + float(i) * 0.9);
    float at = t + d * 0.5;
    sum += cloudAt(p + uSunDir * at, layerShare(heightAt(alt, uSunDir.y, at)), i < 3 ? 1.0 : 0.0) * d; t += d;
  }
  return sum * uCloud.y;
}
float hg(float nu, float g) { return (1.0 - g * g) / (4.0 * PI * pow(1.0 + g * g - 2.0 * g * nu, 1.5)); }

/** Cloud light and what passes through. dist is the light-weighted distance (m). */
vec4 clouds(vec3 eye, float alt, vec3 rd, float maxT, float nu, float j, out float dist) {
  dist = 0.0;
  // Where the ray is inside the layer: solve the curved height for both edges.
  float k = (1.0 - rd.y * rd.y) / (2.0 * RG * 1000.0 + 2.0 * alt);
  float a = 0.0, b = 0.0;
  {
    vec2 c = alt - uLayer; vec2 disc = rd.y * rd.y - 4.0 * k * c;
    vec2 s = sqrt(max(disc, 0.0));
    bool flat_ = k < 1e-11;
    vec2 up = flat_ ? -c / rd.y : (-rd.y + s) / (2.0 * k);
    vec2 dn = flat_ ? -c / rd.y : (-rd.y - s) / (2.0 * k);
    if (alt < uLayer.x) { a = up.x; b = up.y; }
    else if (alt > uLayer.y) { if (rd.y >= 0.0 || disc.y < 0.0) return vec4(0.0, 0.0, 0.0, 1.0); a = dn.y; b = disc.x > 0.0 ? dn.x : up.y; }
    else { a = 0.0; b = (rd.y < 0.0 && disc.x > 0.0) ? dn.x : up.y; }
  }
  a = max(a, 0.0); b = min(min(b, maxT), a + 90000.0);
  if (b <= a || a > 220000.0) return vec4(0.0, 0.0, 0.0, 1.0);
  float phase0 = mix(hg(nu, 0.82), hg(nu, -0.28), 0.28), phase1 = mix(hg(nu, 0.41), hg(nu, -0.14), 0.28), phase2 = mix(hg(nu, 0.2), hg(nu, -0.07), 0.28);
  vec3 light = vec3(0.0); float through = 1.0, weight = 0.0;
  // Steps start small at the camera and grow with distance, as detail on screen shrinks.
  float quality = 64.0 / float(uCloudSteps);
  float least = max((uLayer.y - uLayer.x) * 0.012, 18.0) * quality, growth = 0.022 * quality;
  float t = a + max(least, a * growth) * j; bool seeking = true;
  for (int i = 0; i < 260; i++) {
    if (t >= b || through < 0.008) break;
    float dd = max(least, t * growth);
    float here = heightAt(alt, rd.y, t);
    vec3 p = vec3(eye.x + rd.x * t, here, eye.z + rd.z * t);
    float h = layerShare(here);
    float sharp = 1.0 - smoothstep(9000.0, 45000.0, t);
    // The plain shape bounds the detailed one, so clear air is crossed cheaply without missing any.
    if (seeking) {
      if (cloudAt(p, h, 0.0) <= 0.0) { t += dd * 1.6; continue; }
      seeking = false; t = max(a + dd * j * 0.5, t - dd * 1.6 * (0.4 + 0.6 * j)); continue;
    }
    float d = cloudAt(p, h, sharp);
    if (d <= 0.0) { if (cloudAt(p, h, 0.0) <= 0.0) seeking = true; t += dd; continue; }
    float ext = d * uCloud.y;
    float tau = toSun(p, here, 6);
    float r = RG + here * 0.001;
    vec3 sun = sunThrough(r, uSunDir.y) * uE0;
    // Orders of scattering, each softer and reaching deeper. The last is light that has lost all
    // direction: it is what makes thick cloud white (about three quarters of sunlight comes back).
    float s = phase0 * exp(-tau) + 0.6 * phase1 * exp(-tau * 0.4) + 0.45 * phase2 * exp(-tau * 0.13) + 0.118 * exp(-tau * 0.035) * (0.12 + 0.88 * max(uSunDir.y, 0.0));
    vec3 above = multi(r, uSunDir.y) * uE0 * 4.0 * PI;
    vec3 below = uGround * sunThrough(RG + 0.001, uSunDir.y) * uE0 * max(uSunDir.y, 0.0) / PI;
    vec3 amb = above * (0.10 + 0.24 * h) + below * (1.0 - h) * 0.18;
    vec3 source = sun * s + amb;
    float pass_ = exp(-ext * dd);
    float w = through * (1.0 - pass_);
    light += source * w; dist += t * w; weight += w; through *= pass_;
    t += dd;
  }
  dist = weight > 0.0 ? dist / weight : 0.0;
  return vec4(light, through);
}

void main() {
  vec4 scene = texture2D(tScene, vUv);
  float z = texture2D(tDepth, vUv).x;
  // Rays from the camera's rotation alone: subtracting world positions loses the horizon at orbit height.
  vec4 far = uUnproject * vec4(vUv * 2.0 - 1.0, 1.0, 1.0);
  vec3 rd = uTurn * normalize(far.xyz / far.w);
  bool open_ = z >= 0.9999999;
  vec4 hit = uUnproject * vec4(vUv * 2.0 - 1.0, z * 2.0 - 1.0, 1.0);
  float surface = open_ ? 1e12 : length(hit.xyz / hit.w) * uMetres; // metres
  vec3 eye = uEye * uMetres;
  float alt = max(uEye.y * uMetres + uAltitude, 1.0);
  float r0 = RG + alt * 0.001, mu = rd.y, nu = dot(rd, uSunDir);
  float j = fract(hash(gl_FragCoord.xy) + uJitter);

  // The part of the ray inside the air, km.
  float g = r0 * r0 * (mu * mu - 1.0);
  float outer = g + RT * RT;
  // Past the scene, what was drawn is smoke, dust, glass or glow in front of the sky; the sky goes behind it.
  vec4 front = open_ ? scene : vec4(0.0);
  vec3 col = open_ ? vec3(0.0) : scene.rgb, through = vec3(1.0), inscatter = vec3(0.0);
  float ground = (mu < 0.0 && g + RG * RG >= 0.0) ? -r0 * mu - sqrt(g + RG * RG) : -1.0;
  float from = 0.0, to = 0.0;
  if (outer > 0.0) {
    from = max(0.0, r0 > RT ? -r0 * mu - sqrt(outer) : 0.0);
    to = -r0 * mu + sqrt(outer);
    if (ground > 0.0) to = min(to, ground);
    to = min(to, surface * 0.001);
  }
  bool inAir = to > from;
  if (open_) {
    if (ground > 0.0) {
      // Bare ground past the scene.
      float r = RG + 0.001; float muS = clamp((r0 * uSunDir.y + ground * nu) / RG, -1.0, 1.0);
      col += uGround * (sunThrough(r, muS) * max(muS, 0.0) / PI + multi(r, max(muS, -0.2)) * 2.0) * uE0;
    } else if (uDisc > 0.0) {
      // 0.267 degrees of radius, darker at the limb. Capped: its real brightness overflows the buffer.
      float edge = acos(clamp(nu, -1.0, 1.0)) / 0.00466;
      if (edge < 1.15) col += vec3(300.0 * uE0) * sqrt(max(0.0, 1.0 - 0.75 * min(edge * edge, 1.0))) * (1.0 - smoothstep(0.92, 1.08, edge)) * uGlow;
    }
  } else if (uCloud.w > 0.0 && uCloud.x > 0.0 && uSunDir.y > 0.02) {
    vec3 p = eye + rd * surface; float ph = heightAt(alt, rd.y, surface);
    if (ph < uLayer.y) {
      float t0 = max(0.0, (uLayer.x - ph) / uSunDir.y), t1 = (uLayer.y - ph) / uSunDir.y, tau = 0.0;
      for (int i = 0; i < 6; i++) { float t = mix(t0, t1, (float(i) + j) / 6.0); tau += cloudAt(vec3(p.x + uSunDir.x * t, ph + uSunDir.y * t, p.z + uSunDir.z * t), layerShare(ph + uSunDir.y * t), 0.0) * (t1 - t0) / 6.0; }
      col *= mix(1.0, 0.3 + 0.7 * exp(-tau * uCloud.y * 0.6), uCloud.w);
    }
  }
  if (inAir) inscatter = airLight(r0, mu, nu, from, to, uAir, j, through) * uGlow;
  col = col * through + inscatter;

  if (uCloud.x > 0.0) {
    float dist; vec4 c = clouds(eye, alt, rd, min(surface, ground > 0.0 ? ground * 1000.0 : 1e12), nu, j, dist);
    if (c.a < 0.999) {
      // Air in front of the cloud stays in front of it; air behind it is hidden with everything else.
      vec3 t; vec3 near = airLight(r0, mu, nu, 0.0, dist * 0.001, max(uAir / 2, 6), j, t) * uGlow;
      col = near * (1.0 - c.a) + c.rgb * t * uGlow + col * c.a;
    }
  }
  if (uFlash.w > 0.0) { float near_ = max(dot(rd, uFlash.xyz), 0.0); col += vec3(0.62, 0.7, 1.0) * uFlash.w * (open_ ? 0.16 + 0.9 * pow(near_, 18.0) : 0.0) * smoothstep(-0.02, 0.06, rd.y) * uGlow; }
  vec3 fogged = col;
  if (uFog.x > 0.0) {
    // Fog thins with height; its total along the ray has an exact answer.
    float far_ = min(surface, ground > 0.0 ? ground * 1000.0 : 60000.0), h = uFog.y, y0 = max(eye.y, 0.0), dy = rd.y * far_; float held = abs(dy) < 0.01 * h ? far_ * exp(-y0 / h) : h / rd.y * (exp(-y0 / h) - exp(-max(y0 + dy, 0.0) / h)); float tau = uFog.x * max(held, 0.0), t_ = exp(-tau);
    float ph = (1.0 - 0.49) / (4.0 * PI * pow(1.0 + 0.49 - 1.4 * nu, 1.5)); vec3 glow_ = uFogSky + uFogSun * ph + vec3(0.62, 0.7, 1.0) * uFlash.w * 0.35; fogged = col * t_ + glow_ * (1.0 - t_) * uGlow;
  }
  // Rain, smoke and bolts in front of open sky are near: the fog is behind them.
  vec3 seen_ = front.rgb + fogged * (1.0 - clamp(front.a, 0.0, 1.0));
  gl_FragColor = vec4(min(seen_, vec3(1500.0)), open_ ? 1.0 : scene.a);
}`;

const VERT = /* glsl */ `varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }`;

/** The full-screen pass CineCanvas runs after each sample when `sky` is set. */
export class SkyPass {
  readonly material: THREE.ShaderMaterial;
  private readonly sunTex: THREE.DataTexture;
  private readonly multiTex: THREE.DataTexture;
  private readonly noise: THREE.Data3DTexture;
  private key = ''; private lightKey = ''; private light: SkyLight | null = null;

  constructor() {
    const table = (w: number, h: number) => {
      const t = new THREE.DataTexture(new Uint16Array(w * h * 4), w, h, THREE.RGBAFormat, THREE.HalfFloatType);
      t.minFilter = t.magFilter = THREE.LinearFilter; t.wrapS = t.wrapT = THREE.ClampToEdgeWrapping; t.colorSpace = THREE.NoColorSpace;
      return t;
    };
    this.sunTex = table(TW, TH); this.multiTex = table(MS, MS);
    const n = cloudNoise();
    this.noise = new THREE.Data3DTexture(n.data, n.size, n.size, n.size);
    this.noise.format = THREE.RGBAFormat; this.noise.type = THREE.UnsignedByteType;
    this.noise.minFilter = this.noise.magFilter = THREE.LinearFilter;
    this.noise.wrapS = this.noise.wrapT = this.noise.wrapR = THREE.RepeatWrapping; this.noise.needsUpdate = true;
    const v = (value: unknown) => ({ value });
    this.material = new THREE.ShaderMaterial({
      vertexShader: VERT, fragmentShader: FRAG, depthTest: false, depthWrite: false,
      uniforms: {
        tScene: v(null), tDepth: v(null), tSun: v(this.sunTex), tMulti: v(this.multiTex), tNoise: v(this.noise),
        uUnproject: v(new THREE.Matrix4()), uTurn: v(new THREE.Matrix3()), uVeil: v(0), uEye: v(new THREE.Vector3()), uMetres: v(1), uAltitude: v(0),
        uSunDir: v(new THREE.Vector3(0, 1, 0)), uGround: v(new THREE.Color()), uHaze: v(1), uOzone: v(1), uE0: v(4), uDisc: v(1), uGlow: v(1), uJitter: v(0),
        uAir: v(24), uCloudSteps: v(64), uCloud: v(new THREE.Vector4()), uLayer: v(new THREE.Vector2(1500, 3500)), uDrift: v(new THREE.Vector4(0, 0, 0, 1)),
        uFog: v(new THREE.Vector2(0, 100)), uFogSky: v(new THREE.Vector3()), uFogSun: v(new THREE.Vector3()), uFlash: v(new THREE.Vector4()),
      },
    });
  }

  /** Load a state. `emits` is false for the diffuse and specular passes, where air only takes light away. */
  set(state: SkyState, camera: THREE.PerspectiveCamera, sample: number, emits: boolean, quality: SkyQuality = {}): void {
    const u = this.material.uniforms as Record<string, { value: any }>;
    const haze = Math.max(0, state.haze ?? 1); const ozone = Math.max(0, state.ozone ?? 1);
    const g = new THREE.Color(state.ground ?? 0x4a4436);
    const key = [haze, ozone, g.r, g.g, g.b].map((x) => x.toFixed(4)).join();
    if (key !== this.key) {
      this.key = key;
      const t = skyTables(haze, ozone, [g.r, g.g, g.b]);
      for (const [tex, data] of [[this.sunTex, t.transmittance], [this.multiTex, t.multiple]] as const) {
        const into = tex.image.data as unknown as Uint16Array;
        for (let i = 0; i < data.length; i++) into[i] = THREE.DataUtils.toHalfFloat(data[i]!);
        tex.needsUpdate = true;
      }
    }
    camera.updateMatrixWorld();
    u.uUnproject!.value.copy(camera.projectionMatrixInverse);
    u.uTurn!.value.setFromMatrix4(new THREE.Matrix4().extractRotation(camera.matrixWorld));
    u.uEye!.value.setFromMatrixPosition(camera.matrixWorld);
    u.uMetres!.value = state.metres ?? 1; u.uAltitude!.value = state.altitude ?? 0;
    u.uSunDir!.value.copy(sunDirection(state.sun)); u.uGround!.value.copy(g);
    u.uHaze!.value = haze; u.uOzone!.value = ozone; u.uE0!.value = state.brightness ?? 4;
    u.uDisc!.value = state.disc === false ? 0 : 1; u.uGlow!.value = emits ? 1 : 0;
    // Golden-ratio offsets: every sample looks between the last ones, so steps blur into smoothness.
    u.uJitter!.value = (sample * 0.6180339887498949) % 1;
    u.uAir!.value = Math.min(64, quality.air ?? 24); u.uCloudSteps!.value = Math.min(128, quality.clouds ?? 64);
    const c = state.clouds;
    const base = c?.base ?? 1500;
    u.uVeil!.value = c ? THREE.MathUtils.smoothstep(c.coverage ?? 0.4, 0.6, 1) : 0;
    u.uCloud!.value.set(c ? THREE.MathUtils.clamp(c.coverage ?? 0.4, 0, 1) : 0, 0.045 * (c?.density ?? 1), THREE.MathUtils.clamp(c?.type ?? 0.5, 0, 1), c?.shadow ?? 1);
    u.uLayer!.value.set(base, Math.max(base + 100, c?.top ?? base + 2000));
    const fog = state.fog?.density ?? 0; u.uFog!.value.set(fog, Math.max(1, state.fog?.height ?? 100)); const fl = state.flash; if (fl) u.uFlash!.value.set(fl.direction.x, fl.direction.y, fl.direction.z, fl.strength); else u.uFlash!.value.set(0, 1, 0, 0);
    if (fog > 0) {
      const d = u.uSunDir!.value as THREE.Vector3; const lk = [key, d.x, d.y, state.brightness ?? 4, c?.coverage ?? 0].join(); if (lk !== this.lightKey) { this.lightKey = lk; this.light = skyLight(state); }
      const l = this.light!; u.uFogSky!.value.set(l.sky.r, l.sky.g, l.sky.b).multiplyScalar((l.skyIntensity * 0.95) / Math.PI); u.uFogSun!.value.set(l.sun.r, l.sun.g, l.sun.b).multiplyScalar(l.sunIntensity * 0.9);
    }
    u.uDrift!.value.set(c?.drift?.[0] ?? 0, c?.drift?.[1] ?? 0, c?.evolve ?? 0, 1 / Math.max(0.05, c?.scale ?? 1));
  }

  dispose(): void { this.material.dispose(); this.sunTex.dispose(); this.multiTex.dispose(); this.noise.dispose(); }
}
