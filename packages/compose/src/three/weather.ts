/**
 * Weather as one system: rain, snow, fog, wet ground, splashes and lightning that agree with each other.
 *
 *   const w = weather({ kind: 'storm', wind: { direction: [1, 0.2], speed: 12 }, ground });
 *   <CineCanvas sky={(f) => w.sky(state, f / 24)} ... />
 *   scene.add(w.object); w.wet(street);          // in setup
 *   w.update(t, camera);                          // every sample
 *
 * Amounts are physical. Rain is given in millimetres per hour: drop sizes follow Marshall and Palmer
 * (1948), fall speeds Atlas et al. (1973), and the same number sets how far one can see. Drops are drawn
 * as the streak they make while the shutter is open, so they look right at any shutter and frame rate.
 *
 * Everything is a pure function of time and the options.
 */
import * as THREE from 'three';
import { Lightning, strikeIndex, strikeIntensity, type StrikeOptions } from './energy.ts';
import { skyLight, type SkyState } from './sky.ts';

export type WeatherKind = 'clear' | 'fog' | 'drizzle' | 'rain' | 'storm' | 'snow' | 'blizzard';

export interface WeatherOptions {
  kind: WeatherKind;
  /** Rain or melted snow, millimetres per hour. Drizzle 1, rain 8, downpour 40. */
  rate?: number;
  /** Metres one can see through the fog alone. */
  visibility?: number;
  /** Top of the ground fog, metres. */
  fogHeight?: number;
  wind?: { direction?: [number, number]; speed?: number };
  /** Ground height, for splashes. */
  ground?: (x: number, z: number) => number;
  /** Strikes. Default: on for 'storm'. `at` is where bolts land, scene units. */
  lightning?: false | (StrikeOptions & { at?: [number, number, number]; cloud?: number });
  /** How plainly drops show, 1 is the bare physics. Films light and thicken their rain; default 1.8, blizzard 5. */
  presence?: number;
  /** Most drops or flakes drawn. Default 60,000. */
  max?: number;
  /** Shutter and frame rate, to draw streaks of the right length. */
  fps?: number; shutter?: number; samples?: number;
  seed?: number;
}

const KINDS: Record<WeatherKind, { rate: number; see: number; top: number; cover: number; wind: number; snow: boolean }> = {
  clear: { rate: 0, see: Infinity, top: 100, cover: 0, wind: 3, snow: false }, fog: { rate: 0, see: 120, top: 40, cover: 0.3, wind: 1, snow: false },
  drizzle: { rate: 1, see: 4000, top: 400, cover: 0.85, wind: 3, snow: false }, rain: { rate: 9, see: 6000, top: 600, cover: 0.92, wind: 5, snow: false }, storm: { rate: 35, see: 2500, top: 900, cover: 0.97, wind: 12, snow: false },
  snow: { rate: 1.6, see: 1500, top: 500, cover: 0.93, wind: 2, snow: true }, blizzard: { rate: 6, see: 160, top: 300, cover: 0.98, wind: 15, snow: true },
};

/** Speed at which a drop of this diameter (mm) falls, m/s. */
export const fallSpeed = (mm: number): number => Math.max(0.1, 9.65 - 10.3 * Math.exp(-0.6 * mm));
/** Drops per cubic metre larger than `mm` at a rain rate (mm/h). */
export const dropsLarger = (mm: number, rate: number): number => { const l = 4.1 * rate ** -0.21; return (8000 / l) * Math.exp(-l * mm); };
/** Light lost per metre in rain or snow (Atlas 1953 for rain; snow hides about ten times more). */
export const dimming = (rate: number, snow: boolean): number => (rate > 0 ? (snow ? 3.6 : 0.365) * rate ** 0.63 * 1e-3 : 0);

function rng(seed: number): () => number {
  let a = (seed * 2654435761) >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

export interface Weather {
  object: THREE.Group;
  /** What the sky should look like in this weather: cover, fog and the flash of lightning at time t. */
  sky(state: SkyState, t: number): SkyState;
  /** Wet one object, or everything under it: darker, glossier, with puddles on level ground. `amount` 0 to 1. */
  wet(object: THREE.Object3D, o?: { amount?: number; puddles?: number; /** Snow lying on it, 0 to 1. Default: some in snow. */ snow?: number }): void;
  update(t: number, camera: THREE.PerspectiveCamera): void;
  /** Brightness of the lightning at a time, 0 to 1. Use it on sound and on anything that should react. */
  flash(t: number): number;
  drops: number;
}

const FALL_VERT = /* glsl */ `
attribute vec4 aAt; attribute vec2 aSize; uniform vec3 uBox, uEye, uWind; uniform float uT, uOpen, uPixel, uSnow; varying vec2 vP; varying float vA;
void main() {
  // One box of drops around the camera; whatever leaves on one side comes back on the other.
  vec3 v = uWind * mix(1.0, 0.92, uSnow) + vec3(0.0, -aSize.y, 0.0); vec3 p = aAt.xyz * uBox + v * uT;
  if (uSnow > 0.5) { float a = aAt.w * 6.2832; p += vec3(sin(uT * (0.9 + aAt.w) + a), 0.35 * sin(uT * 1.7 + a * 3.0), cos(uT * (0.7 + 0.8 * aAt.w) + a * 2.0)) * 0.22; }
  p = mod(p - uEye + uBox * 0.5, uBox) - uBox * 0.5 + uEye; vec3 toEye = uEye - p; float d = max(length(toEye), 0.05); vec3 trail = v * uOpen; float wide = max(aSize.x, d * uPixel * 1.15);
  vec3 along = trail * 0.5 * 1.7 + normalize(v) * wide * 0.5 * mix(0.0, 1.0, uSnow); vec3 side = cross(normalize(along), toEye / d); side = length(side) < 1e-3 ? vec3(1.0, 0.0, 0.0) : normalize(side);
  // Thinner than a pixel: draw a pixel, and let less light through in proportion.
  vA = aSize.x / wide / 1.7; float len = length(along); vA *= mix(1.0, aSize.x / max(aSize.x, len * 2.0), uSnow); vA *= smoothstep(0.25, 0.9, d) * smoothstep(0.5, 0.42, max(abs(p.x - uEye.x) / uBox.x, abs(p.z - uEye.z) / uBox.z)); vP = position.xy;
  gl_Position = projectionMatrix * viewMatrix * vec4(p + along * position.y + side * position.x * wide * 0.5, 1.0); }`;

export function weather(o: WeatherOptions): Weather {
  const k = KINDS[o.kind]; const rate = o.rate ?? k.rate; const r = rng(o.seed ?? 1); const speed = o.wind?.speed ?? k.wind; const [dx, dz] = o.wind?.direction ?? [1, 0.3]; const dl = Math.hypot(dx, dz) || 1; const wind = new THREE.Vector3((dx / dl) * speed, 0, (dz / dl) * speed); const object = new THREE.Group(); object.name = 'weather'; const max = o.max ?? 60000; const open = ((o.shutter ?? 180) / 360 / (o.fps ?? 24)) / (o.samples ?? 12);
  const bolt = o.lightning === false || (o.kind !== 'storm' && !o.lightning) ? null : { every: 2.6, strokes: 3, start: 0.6, seed: o.seed ?? 1, ...(o.lightning || {}) }; const flash = (t: number) => (bolt ? strikeIntensity(t, bolt) : 0); const sigma = 3 / Math.max(1, o.visibility ?? k.see) + dimming(rate, k.snow);
  const lit = { uLight: { value: new THREE.Color(0.5, 0.52, 0.55) }, uFlash: { value: 0 } }; let drops = 0; let fall: THREE.ShaderMaterial | null = null; let splash: THREE.ShaderMaterial | null = null; let wetT = { value: 0 }; const rain = { value: k.snow ? 0 : Math.min(1, rate / 12) }; const strikes = bolt ? new Lightning({ from: [0, bolt.cloud ?? 700, 0], to: [0, 0, 0], seed: bolt.seed, start: bolt.start, every: bolt.every, strokes: bolt.strokes, decay: bolt.decay, width: 0.55, glow: 9, light: 0, lights: 0, resolution: new THREE.Vector2(1920, 1080) }) : null; if (strikes) object.add(strikes);
  if (rate > 0) {
    // Only drops the lens can tell apart: the box is as large as the budget allows, the rest is in the fog.
    const least = k.snow ? 1.2 : 0.9; const per = k.snow ? 45 * rate ** 0.7 : dropsLarger(least, rate); const side = Math.max(9, Math.min(44, Math.cbrt((max / per) * 2.2))); const box = new THREE.Vector3(side, side / 2.2, side); const n = Math.min(max, Math.round(per * box.x * box.y * box.z)); const at = new Float32Array(n * 4); const size = new Float32Array(n * 2); const l = 4.1 * rate ** -0.21; drops = n;
    for (let i = 0; i < n; i++) { at.set([r(), r(), r(), r()], i * 4); if (k.snow) { const mm = 3 + 9 * r() ** 2.2; size.set([mm / 1000, 0.8 + 0.06 * mm], i * 2); } else { const mm = Math.min(6, least - Math.log(1 - r()) / l); size.set([mm / 1000, fallSpeed(mm)], i * 2); } }
    const g = new THREE.InstancedBufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], 3)); g.setIndex([0, 1, 2, 0, 2, 3]); g.setAttribute('aAt', new THREE.InstancedBufferAttribute(at, 4)); g.setAttribute('aSize', new THREE.InstancedBufferAttribute(size, 2)); g.instanceCount = n;
    fall = new THREE.ShaderMaterial({ transparent: true, depthWrite: false, side: THREE.DoubleSide, uniforms: { ...lit, uBox: { value: box }, uEye: { value: new THREE.Vector3() }, uWind: { value: wind }, uT: { value: 0 }, uMore: { value: o.presence ?? (o.kind === 'blizzard' ? 5 : 1.8) }, uOpen: { value: open }, uPixel: { value: 0.001 }, uSnow: { value: k.snow ? 1 : 0 } }, vertexShader: FALL_VERT,
      // A drop is a tiny lens: it shows the bright sky upside down. A flake scatters light from all round.
      fragmentShader: /* glsl */ `precision highp float; uniform vec3 uLight; uniform float uFlash, uSnow, uMore; varying vec2 vP; varying float vA; void main() { float e = 1.0 - smoothstep(uSnow > 0.5 ? 0.35 : 0.5, 1.0, abs(vP.x)); if (uSnow > 0.5) e *= 1.0 - smoothstep(0.5, 1.0, abs(vP.y)); float a = min(0.95, e * vA * mix(0.55, 0.95, uSnow) * uMore); if (a < 0.002) discard; gl_FragColor = vec4(uLight * mix(1.3, 1.9, uSnow) * (1.0 + 9.0 * uFlash), a); }` });
    const m = new THREE.Mesh(g, fall); m.name = k.snow ? 'snow' : 'rain'; m.frustumCulled = false; m.renderOrder = 30; m.userData.kinemaVfx = { group: 'weather', layer: k.snow ? 'snow' : 'rain' }; object.add(m);
    if (!k.snow && rate > 2) {
      // Splashes: a small crown and a ring where drops land, each a tenth of a second long.
      const c = Math.min(16000, Math.round(900 * rate ** 0.75)); const field = 18; const ground = o.ground ?? (() => 0); const pos = new Float32Array(c * 4); const misc = new Float32Array(c * 2); for (let i = 0; i < c; i++) { const d = field * r() ** 0.75; const a = r() * 6.2832; pos.set([Math.cos(a) * d, 0, Math.sin(a) * d, r()], i * 4); misc.set([0.006 + 0.016 * r() ** 2, 0.09 + 0.09 * r()], i * 2); }
      const s = new THREE.InstancedBufferGeometry(); s.setAttribute('position', new THREE.Float32BufferAttribute([-1, 0, 0, 1, 0, 0, 1, 1, 0, -1, 1, 0], 3)); s.setIndex([0, 1, 2, 0, 2, 3]); const where = new THREE.InstancedBufferAttribute(new Float32Array(c * 3), 3); where.setUsage(THREE.DynamicDrawUsage); s.setAttribute('aAt', where); s.setAttribute('aMisc', new THREE.InstancedBufferAttribute(misc, 2)); s.setAttribute('aAge', new THREE.InstancedBufferAttribute(new Float32Array(c), 1)); s.instanceCount = c;
      splash = new THREE.ShaderMaterial({ transparent: true, depthWrite: false, side: THREE.DoubleSide, uniforms: { ...lit, uPixel: fall.uniforms.uPixel! }, vertexShader: /* glsl */ `attribute vec3 aAt; attribute vec2 aMisc; attribute float aAge; uniform float uPixel; varying vec2 vP; varying float vK; varying float vA; void main() { vK = aAge; vP = position.xy; vec3 e = cameraPosition - aAt; float d = length(e); vec3 side = normalize(cross(vec3(0.0, 1.0, 0.0), e)); float w = aMisc.x * (0.5 + 1.6 * sqrt(aAge)), h = aMisc.x * 2.6 * 4.0 * aAge * (1.0 - aAge) + 0.002; float ww = max(w, d * uPixel), hh = max(h, d * uPixel); vA = min(1.0, (w * h) / (ww * hh)); gl_Position = projectionMatrix * viewMatrix * vec4(aAt + side * position.x * ww + vec3(0.0, position.y * hh, 0.0), 1.0); }`,
        fragmentShader: /* glsl */ `precision highp float; uniform vec3 uLight; uniform float uFlash; varying vec2 vP; varying float vK, vA; void main() { float a = 0.0; for (int i = 0; i < 6; i++) { float k = float(i), side = (k - 2.5) / 2.5, up = 0.55 + 0.4 * fract(k * 0.618 + 0.2); vec2 at = vec2(side * (0.25 + 0.7 * vK), up * 4.0 * vK * (1.0 - vK)); vec2 d = (vP - at) * vec2(1.0, 0.8); a += 1.0 - smoothstep(0.03, 0.11, length(d)); } a += 0.55 * (1.0 - smoothstep(0.0, 0.12, vP.y)) * (1.0 - smoothstep(0.55, 1.0, abs(vP.x))); a = min(a, 1.0) * (1.0 - vK * vK) * vA * 0.5; if (a < 0.003) discard; gl_FragColor = vec4(uLight * (1.0 + 9.0 * uFlash), a); }` });
      const q = new THREE.Mesh(s, splash); q.name = 'splashes'; q.frustumCulled = false; q.renderOrder = 29; q.userData = { pos, misc, field, ground, where, kinemaVfx: { group: 'weather', layer: 'splash' } }; object.add(q);
    }
  }
  const hash = (a: number, b: number) => { const s = Math.sin(a * 127.1 + b * 311.7) * 43758.5453; return s - Math.floor(s); }; let shown = -2; const target = bolt?.at ?? [0, 0, -900];
  const strikeAt = (n: number): [number, number, number] => [target[0] + (hash(n, 1) - 0.5) * 500 * (bolt?.at ? 0 : 1), target[1], target[2] - (bolt?.at ? 0 : hash(n, 2) * 500)];
  return {
    object, drops, flash,
    sky(state, t) {
      const f = flash(t); const c = state.clouds; const cover = Math.max(c?.coverage ?? 0, k.cover); const l = skyLight(state); lit.uLight.value.copy(l.sky).multiplyScalar(l.skyIntensity / Math.PI).add(l.sun.clone().multiplyScalar((l.sunIntensity * 0.12) / Math.PI)); const n = bolt ? Math.max(0, strikeIndex(t, bolt)) : 0; const at = strikeAt(n);
      return { ...state, clouds: cover > 0 ? { base: k.rate > 5 ? 750 : 1300, top: 3200, type: 0.35, ...c, coverage: cover } : c, fog: { density: sigma, height: o.fogHeight ?? k.top, ...(state.fog ?? {}) }, flash: f > 0.002 ? { direction: new THREE.Vector3(at[0], (bolt!.cloud ?? 700) * 0.9, at[2]).normalize(), strength: f * 3.2 } : undefined };
    },
    wet(root, w = {}) { root.traverse((x) => { const m = (x as THREE.Mesh).material; for (const y of Array.isArray(m) ? m : m ? [m] : []) if (y instanceof THREE.MeshStandardMaterial) wetMaterial(y, { amount: w.amount ?? 1, puddles: w.puddles ?? 0.5, snow: w.snow ?? (k.snow ? 0.75 : 0), rain, time: wetT }); }); },
    update(t, camera) {
      camera.updateMatrixWorld(); const px = (2 * Math.tan((camera.fov * Math.PI) / 360)) / 1080; wetT.value = t; lit.uFlash.value = flash(t); if (fall) { fall.uniforms.uT!.value = t; fall.uniforms.uPixel!.value = px; (fall.uniforms.uEye!.value as THREE.Vector3).setFromMatrixPosition(camera.matrixWorld); }
      const q = object.getObjectByName('splashes') as THREE.Mesh | undefined;
      if (q) { const { pos, misc, field, ground, where } = q.userData as { pos: Float32Array; misc: Float32Array; field: number; ground: (x: number, z: number) => number; where: THREE.InstancedBufferAttribute }; const ex = camera.matrixWorld.elements[12]!; const ez = camera.matrixWorld.elements[14]!; const ages = q.geometry.getAttribute('aAge') as THREE.InstancedBufferAttribute; const c = misc.length / 2; const wrap = (v: number, e: number) => { const s = field * 2; return e + ((((v - e) % s) + s * 1.5) % s) - field; };
        for (let i = 0; i < c; i++) { const life = misc[i * 2 + 1]!; const turn = t / life + pos[i * 4 + 3]!; const n = Math.floor(turn); ages.setX(i, turn - n); const x = wrap(pos[i * 4]! + hash(i, n) * 37, ex); const z = wrap(pos[i * 4 + 2]! + hash(n, i) * 41, ez); where.setXYZ(i, x, ground(x, z), z); } ages.needsUpdate = true; where.needsUpdate = true; }
      if (strikes && bolt) { const n = strikeIndex(t, bolt); if (n !== shown) { shown = n; const [x, y, z] = strikeAt(Math.max(0, n)); strikes.opts.from = [x + (hash(n, 5) - 0.5) * 200, bolt.cloud ?? 700, z]; strikes.opts.to = [x, y, z]; } strikes.update(t); }
    },
  };
}

const RIPPLES = /* glsl */ `
float wh(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float wn(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(wh(i), wh(i + vec2(1, 0)), f.x), mix(wh(i + vec2(0, 1)), wh(i + vec2(1, 1)), f.x), f.y); }
float wf(vec2 p) { return 0.5 * wn(p) + 0.27 * wn(p * 2.1 + 7.0) + 0.15 * wn(p * 4.3 + 3.0) + 0.08 * wn(p * 9.1); }
/** Slope of the rings that drops leave: every cell holds one ring that grows and dies, then starts elsewhere. */
vec2 rings(vec2 p, float t) { vec2 s = vec2(0.0); for (int k = 0; k < 2; k++) { vec2 q = p * (k == 0 ? 5.0 : 8.3) + float(k) * 3.7, c = floor(q); for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) { vec2 i = c + vec2(x, y); float a = t * (1.6 + 0.8 * wh(i + 2.0)) + wh(i), n = floor(a), age = a - n; vec2 o = i + 0.2 + 0.6 * vec2(wh(i + n), wh(i - n)), d = q - o; float r = length(d), w = r - age * 0.95; s += d / max(r, 1e-3) * sin(w * 26.0) * exp(-w * w * 60.0) * (1.0 - age) * (1.0 - age); } } return s; }`;

/** Rain on a standard material. Water darkens rough stone, fills its pores to a gloss, and pools where it is level. */
export function wetMaterial(m: THREE.MeshStandardMaterial, o: { amount: number; puddles: number; snow?: number; rain: { value: number }; time: { value: number } }): void {
  if (m.userData.kinemaWet) { Object.assign(m.userData.kinemaWet, { amount: o.amount, puddles: o.puddles, snow: o.snow ?? 0 }); return; }
  const u = { uWet: { value: o.amount }, uPool: { value: o.puddles }, uLying: { value: o.snow ?? 0 }, uRainNow: o.rain, uWetT: o.time }; const before = m.onBeforeCompile; const key = m.customProgramCacheKey(); m.userData.kinemaWet = { set amount(v: number) { u.uWet.value = v; }, set puddles(v: number) { u.uPool.value = v; }, set snow(v: number) { u.uLying.value = v; } };
  m.onBeforeCompile = (s, renderer) => {
    before?.call(m, s, renderer); Object.assign(s.uniforms, u);
    s.vertexShader = s.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vWetP; varying vec3 vWetN;').replace('#include <project_vertex>', '#include <project_vertex>\n{ vec4 wp = vec4(transformed, 1.0); vec3 wn_ = objectNormal;\n#ifdef USE_BATCHING\nwp = batchingMatrix * wp; wn_ = mat3(batchingMatrix) * wn_;\n#endif\n#ifdef USE_INSTANCING\nwp = instanceMatrix * wp; wn_ = mat3(instanceMatrix) * wn_;\n#endif\nvWetP = (modelMatrix * wp).xyz; vWetN = normalize(mat3(modelMatrix) * wn_); }');
    s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\nvarying vec3 vWetP, vWetN; uniform float uWet, uPool, uLying, uRainNow, uWetT; float wetPool = 0.0, lying = 0.0; ${RIPPLES}`)
      .replace('#include <roughnessmap_fragment>', `#include <roughnessmap_fragment>
{ float up = smoothstep(0.35, 0.95, vWetN.y); float lie = wf(vWetP.xz * 0.42) + 0.22 * (wf(vWetP.xz * 2.6) - 0.5); wetPool = uWet * smoothstep(0.985, 0.999, vWetN.y) * smoothstep(1.0 - uPool * 0.72, 1.0 - uPool * 0.72 + 0.075, lie + 0.28); float damp_ = uWet * mix(0.55, 1.0, up); float pores = smoothstep(0.25, 0.8, roughnessFactor) * (1.0 - metalnessFactor_wet());
  diffuseColor.rgb *= mix(1.0, 0.45 + 0.3 * dot(diffuseColor.rgb, vec3(0.33)), damp_ * pores); diffuseColor.rgb *= mix(1.0, 0.8, wetPool); roughnessFactor = mix(roughnessFactor, min(roughnessFactor, 0.32 + 0.14 * wn(vWetP.xz * 23.0)), damp_); roughnessFactor = mix(roughnessFactor, 0.035, wetPool);
  // Snow lies where it can: level tops first, then slopes as it deepens, thin and patchy at its edge.
  lying = smoothstep(1.02 - uLying, 1.3 - uLying, vWetN.y + 0.34 * (wf(vWetP.xz * 3.1 + vWetP.y) - 0.5) + 0.1 * (wn(vWetP.xz * 38.0) - 0.5)) * step(0.001, uLying); diffuseColor.rgb = mix(diffuseColor.rgb, vec3(0.86, 0.89, 0.94) * (0.93 + 0.1 * wn(vWetP.xz * 9.0)), lying); roughnessFactor = mix(roughnessFactor, 0.85, lying); }`)
      .replace('float metalnessFactor_wet()', 'float metalnessFactor_wet()')
      .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
{ vec2 sl = wetPool > 0.01 && uRainNow > 0.0 ? rings(vWetP.xz, uWetT) * 0.16 * uRainNow * smoothstep(26.0, 6.0, length(vViewPosition)) : vec2(0.0); vec3 flat_ = normalize((viewMatrix * vec4(-sl.x, 1.0, -sl.y, 0.0)).xyz); normal = normalize(mix(normal, flat_, wetPool)); }`)
      .replace('void main() {', 'float metalnessFactor_wet() { return metalness; }\nvoid main() {');
  };
  m.customProgramCacheKey = () => `${key}|wet`; m.needsUpdate = true;
}
