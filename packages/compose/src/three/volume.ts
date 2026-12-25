/**
 * Smoke, fire, steam and explosions from `kin sim` in a scene.
 *
 *   const fire = gas(await simCache('cache/campfire'), { sun: { direction: [1, 2, 1], color: 0xffffff, intensity: 3 } });
 *   <CineCanvas prepare={(f) => fire.prepare(f / fps)} setup={(scene) => scene.add(fire.object)}
 *     update={({ frame }) => fire.set(frame / fps)} />
 *
 * Flames glow as hot soot does (Planck's law at the temperature the simulation found), smoke scatters the
 * sun, the sky and the light of its own fire, both hide what is behind them, and the smoke throws shadows on
 * the scene. `object` also holds a lamp that lights the scene as strongly as the flames shine.
 */
import * as THREE from 'three';
import type { GasData } from './film/film.ts';
import type { SimFrame, SimSource } from './sim.ts';

let versions = 0;

export interface GasLook {
  /** Share of light smoke gives back: 0.9 steam, 0.6 grey, 0.15 black oil smoke. Default grey. */
  smoke?: THREE.ColorRepresentation;
  /** How thick smoke of density 1 is: light left after a metre is exp(-this). Default 12. */
  thick?: number;
  /** Brightness of the flames; 1 is a flame of 1800 K about ten times brighter than white paper. */
  glow?: number;
  /** Temperature shift of the flames' colour in kelvins: up for whiter. */
  hotter?: number;
  sun?: { direction: [number, number, number]; color?: THREE.ColorRepresentation; intensity?: number };
  /** Light from all around, scene-linear. */
  sky?: THREE.ColorRepresentation; skyIntensity?: number;
  /** Strength of the light the fire throws on the scene; 1 is what the flames give. Default 1. */
  light?: number;
  /** Steps through the box. Default 144. */
  steps?: number;
  /** Shadows of smoke on the scene. Default true. */
  shadows?: boolean;
}
export interface GasObject { object: THREE.Group; lamp: THREE.PointLight; prepare(t: number): Promise<void>; set(t: number): void; dispose(): void }

/** What CineCanvas asks of an object that must be drawn after the solid scene, against its depth. */
export interface VolumeLayer { draw(renderer: THREE.WebGLRenderer, camera: THREE.PerspectiveCamera, depth: THREE.Texture, target: THREE.WebGLRenderTarget, sample: number): void; centre: THREE.Vector3; on: boolean }

const C2 = 1.4388e7; const BANDS = [610, 550, 465] as const;
/** Colour of a glowing body relative to the red of one at 1800 K: scene-linear, not normalised. */
export function glowing(kelvin: number): [number, number, number] { const r = (nm: number, t: number) => 1 / (nm ** 5 * (Math.exp(C2 / (nm * t)) - 1)); const one = r(610, 1800); return BANDS.map((b) => r(b, Math.max(300, kelvin)) / one) as [number, number, number]; }

const FIELD = /* glsl */ `
precision highp sampler3D;
uniform sampler3D tSmoke, tFire, tMotion; uniform vec3 uLow, uSize; uniform float uThick, uAhead, uSmokeTop, uFlameTop, uGlow, uHotter, uHasFire, uMotionTop;
vec3 where(vec3 p) { vec3 q = (p - uLow) / uSize; if (uAhead != 0.0 && uMotionTop > 0.0) q -= (texture(tMotion, q).rgb * 2.0 - 1.0) * uMotionTop * uAhead / uSize; return q; }
float smokeAt(vec3 q, float lod) { float v = textureLod(tSmoke, q, lod).r * uSmokeTop; return v * v; }
vec3 planck(float t) { vec3 e = 14388000.0 / (vec3(610.0, 550.0, 465.0) * max(t, 600.0)); vec3 s = vec3(1.0, 1.678, 3.885); return s * exp(-min(e - 13.104, 40.0)); }
vec3 fireAt(vec3 q, float lod) { if (uHasFire < 0.5) return vec3(0.0); vec2 f = textureLod(tFire, q, lod).rg; float a = f.r * uFlameTop; return a * a * planck(f.g * 2600.0 + 293.0 + uHotter) * uGlow; }
`;

const LIGHT = /* glsl */ `${FIELD}
varying vec2 vUv; uniform float uLayer; uniform vec3 uToSun; uniform float uStep;
void main() {
  vec3 q = vec3(vUv, uLayer); vec3 p = uLow + q * uSize; float sun = 0.0, sky = 0.0; float s = uStep;
  float t = s * 0.5; for (int i = 0; i < 40; i++) { vec3 r = q + uToSun * t / uSize; if (any(lessThan(r, vec3(0.0))) || any(greaterThan(r, vec3(1.0)))) break; sun += smokeAt(r, 1.0) * s; t += s; }
  // Sky: five directions over the upper half.
  for (int k = 0; k < 5; k++) { vec3 d = k == 0 ? vec3(0.0, 1.0, 0.0) : normalize(vec3(k == 1 ? 1.0 : k == 2 ? -1.0 : 0.0, 0.7, k == 3 ? 1.0 : k == 4 ? -1.0 : 0.0)); float a = 0.0; float u = s; for (int i = 0; i < 9; i++) { vec3 r = q + d * u / uSize; if (any(lessThan(r, vec3(0.0))) || any(greaterThan(r, vec3(1.0)))) break; a += smokeAt(r, 2.5) * s * 2.0; u += s * 2.0; } sky += exp(-a * uThick * 0.6) * 0.2; }
  gl_FragColor = vec4(sun * uThick, sky, 0.0, 1.0);
}`;

const DRAW = /* glsl */ `${FIELD}
varying vec2 vUv; uniform sampler3D tLight; uniform sampler2D tDepth; uniform mat4 uUnproject, uWorld; uniform vec3 uEye; uniform vec3 uSun, uToSun, uSky, uAlbedo; uniform float uSteps, uSeed, uPerspective; uniform vec2 uPixels;
vec2 hits(vec3 o, vec3 d) { vec3 a = (uLow - o) / d, b = (uLow + uSize - o) / d; vec3 n = min(a, b), f = max(a, b); return vec2(max(max(n.x, n.y), n.z), min(min(f.x, f.y), f.z)); }
void main() {
  float z = texture2D(tDepth, vUv).r; vec4 v = uUnproject * vec4(vUv * 2.0 - 1.0, z * 2.0 - 1.0, 1.0); vec3 end = (uWorld * vec4(v.xyz / v.w, 1.0)).xyz;
  vec4 w = uUnproject * vec4(vUv * 2.0 - 1.0, 0.0, 1.0); vec3 d = normalize((uWorld * vec4(normalize(w.xyz / w.w), 0.0)).xyz);
  vec2 h = hits(uEye, d); float far = min(h.y, z >= 1.0 ? 1e9 : dot(end - uEye, d)); float t = max(h.x, 0.0); if (far <= t) { gl_FragColor = vec4(0.0); return; }
  float s = length(uSize) / uSteps; vec2 px = gl_FragCoord.xy; float j = fract(52.9829189 * fract(dot(px + uSeed * 5.588238, vec2(0.06711056, 0.00583715))));
  t += s * j; vec3 sum = vec3(0.0); float left = 1.0; float c = dot(d, uToSun);
  // Forward light through thin smoke, an even glow from thick smoke.
  float g1 = 0.6, g2 = -0.2; float ph = mix((1.0 - g1 * g1) / pow(1.0 + g1 * g1 - 2.0 * g1 * c, 1.5), (1.0 - g2 * g2) / pow(1.0 + g2 * g2 - 2.0 * g2 * c, 1.5), 0.45);
  for (int i = 0; i < 400; i++) {
    if (t >= far || left < 0.004) break; vec3 q = where(uEye + d * t);
    if (textureLod(tSmoke, q, 3.0).r < 0.002 && (uHasFire < 0.5 || textureLod(tFire, q, 3.0).r < 0.002)) { t += s * 3.0; continue; }
    float m = smokeAt(q, 0.0); vec3 f = fireAt(q, 0.0); // What glows also hides: a large flame is not a window.
    float lit = textureLod(tFire, q, 0.0).r * uFlameTop * uHasFire; float a = (m + lit * lit * 0.35) * uThick;
    if (a > 1e-4 || uHasFire > 0.5) {
      vec4 l = texture(tLight, q); vec3 light = uSun * (ph * exp(-l.r) + 0.55 * exp(-l.r * 0.35) + 0.28 * exp(-l.r * 0.12)) * 0.25 + uSky * l.g;
      // Light of the fire inside the smoke: from near and from far, each size of blur standing for a distance.
      if (uHasFire > 0.5 && a > 1e-4) light += (fireAt(q, 3.0) * 0.5 + fireAt(q, 4.0) + fireAt(q, 5.0) * 1.6 + fireAt(q, 6.0) * 2.2) * 0.09 * length(uSize) * 0.25;
      float k = exp(-a * s); vec3 scatter = uAlbedo * light * (1.0 - k) * (m * uThick / max(a, 1e-6)); sum += left * (scatter + f * (a > 1e-3 ? (1.0 - k) / a : s)); left *= k;
    }
    t += s;
  }
  gl_FragColor = vec4(sum, 1.0 - left);
}`;

// The shadow map gets the depth at which each ray of light is stopped, picked by chance: averaged over the
// samples of a picture that is exactly how much light gets through.
const SHADOW_VS = 'varying vec3 vWorld; void main() { vec4 w = modelMatrix * vec4(position, 1.0); vWorld = w.xyz; gl_Position = projectionMatrix * viewMatrix * w; }';
const SHADOW_FS = /* glsl */ `#include <packing>
${FIELD}
varying vec3 vWorld; uniform vec3 uToSun; uniform float uSeed; uniform mat4 uLightMatrix;
void main() {
  vec3 d = -uToSun; vec3 q = fract(vec3(gl_FragCoord.xy, uSeed * 7.13) * vec3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); float want = -log(max(1e-5, 1.0 - fract((q.x + q.y) * q.z)));
  float s = length(uSize) / 48.0; float t = s * fract((q.x + q.z) * q.y); float a = 0.0;
  for (int i = 0; i < 48; i++) { vec3 r = (vWorld + d * t - uLow) / uSize; if (any(lessThan(r, vec3(-0.01))) || any(greaterThan(r, vec3(1.01)))) break; a += smokeAt(r, 1.0) * uThick * s; if (a > want) break; t += s; }
  if (a <= want) discard;
  vec4 e = projectionMatrixCopy * viewMatrix * vec4(vWorld + d * t, 1.0); float z = e.z / e.w * 0.5 + 0.5; gl_FragDepth = z; gl_FragColor = packDepthToRGBA(z);
}`.replace('uniform mat4 uLightMatrix;', 'uniform mat4 projectionMatrixCopy;');

const box3 = (n: [number, number, number], data: Uint8Array, format: THREE.PixelFormat, mips: boolean) => { const t = new THREE.Data3DTexture(data, ...n); t.format = format; t.type = THREE.UnsignedByteType; t.minFilter = mips ? THREE.LinearMipmapLinearFilter : THREE.LinearFilter; t.magFilter = THREE.LinearFilter; t.generateMipmaps = mips; t.unpackAlignment = 1; t.wrapS = t.wrapT = t.wrapR = THREE.ClampToEdgeWrapping; t.needsUpdate = true; return t; };

/** A baked or live gas simulation, lit and glowing. */
/** The same gas turned about the origin, laid out again in a box that stands straight, as the film renderer walks through it. By quarter turns nothing is lost; otherwise it is read between its cells. */
export function turnGas(g: GasData, turn: THREE.Quaternion, version: number): GasData {
  const cell = [0, 1, 2].map((k) => g.size.getComponent(k) / g.n[k]!); const box = new THREE.Box3(); for (let i = 0; i < 8; i++) box.expandByPoint(new THREE.Vector3(g.low.x + (i & 1 ? g.size.x : 0), g.low.y + (i & 2 ? g.size.y : 0), g.low.z + (i & 4 ? g.size.z : 0)).applyQuaternion(turn));
  const back = new THREE.Matrix4().makeRotationFromQuaternion(turn.clone().invert()).elements; const size = box.getSize(new THREE.Vector3()); /* A cell of the new box is as long as the old ones were in that direction. */ const n = [0, 1, 2].map((k) => { const l = Math.hypot(back[k * 4]! * cell[0]!, back[k * 4 + 1]! * cell[1]!, back[k * 4 + 2]! * cell[2]!); return Math.max(1, Math.round(size.getComponent(k) / l)); }) as [number, number, number];
  const smoke = new Uint8Array(n[0] * n[1] * n[2]); const fire = g.fire ? new Uint8Array(smoke.length * 2) : null; const [a, b, c] = g.n; const w = [size.x / n[0], size.y / n[1], size.z / n[2]] as const;
  // How far one steps in the old cells for one step in the new.
  const by = (k: number, j: number) => (back[k * 4 + j]! * w[k]!) / cell[j]!; const D = [0, 1, 2].map((k) => [by(k, 0), by(k, 1), by(k, 2)] as const); const first = [0, 1, 2].map((j) => { const p = [box.min.x + 0.5 * w[0], box.min.y + 0.5 * w[1], box.min.z + 0.5 * w[2]]; return (back[j]! * p[0]! + back[4 + j]! * p[1]! + back[8 + j]! * p[2]! - g.low.getComponent(j)) / cell[j]! - 0.5; });
  const at = (from: Uint8Array, many: number, off: number, x: number, y: number, z: number): number => { const [i, j, k] = [Math.floor(x), Math.floor(y), Math.floor(z)]; const [u, v, t] = [x - i, y - j, z - k]; let s = 0; for (let q = 0; q < 8; q++) { const [e, f, h] = [i + (q & 1), j + ((q >> 1) & 1), k + (q >> 2)]; if (e < 0 || f < 0 || h < 0 || e >= a || f >= b || h >= c) continue; const m = (q & 1 ? u : 1 - u) * (q & 2 ? v : 1 - v) * (q & 4 ? t : 1 - t); if (m > 1e-4) s += m * from[((h * b + f) * a + e) * many + off]!; } return Math.round(s); };
  for (let z = 0, p = 0; z < n[2]; z++) for (let y = 0; y < n[1]; y++) for (let x = 0; x < n[0]; x++, p++) { const X = first[0]! + x * D[0]![0] + y * D[1]![0] + z * D[2]![0]; const Y = first[1]! + x * D[0]![1] + y * D[1]![1] + z * D[2]![1]; const Z = first[2]! + x * D[0]![2] + y * D[1]![2] + z * D[2]![2]; if (X < -0.99 || Y < -0.99 || Z < -0.99 || X > a || Y > b || Z > c) continue; smoke[p] = at(g.smoke, 1, 0, X, Y, Z); if (fire) { const f = at(g.fire!, 2, 0, X, Y, Z); if (f) { fire[p * 2] = f; /* How hot it is, from the nearest: warmth is not thinned by the cold beside it. */ const i = Math.min(a - 1, Math.max(0, Math.round(X))) + a * (Math.min(b - 1, Math.max(0, Math.round(Y))) + b * Math.min(c - 1, Math.max(0, Math.round(Z)))); fire[p * 2 + 1] = g.fire![i * 2 + 1]!; } } }
  return { ...g, version, n, smoke, fire, low: box.min.clone(), size };
}
export function gas(src: SimSource, look: GasLook = {}): GasObject {
  const nothing = box3([1, 1, 1], new Uint8Array(4), THREE.RGBAFormat, false); const toSun = new THREE.Vector3(...(look.sun?.direction ?? [0.4, 1, 0.3])).normalize(); const sun = new THREE.Color(look.sun?.color ?? 0xffffff).multiplyScalar(look.sun?.intensity ?? (look.sun ? 3 : 0)); const sky = new THREE.Color(look.sky ?? 0xffffff).multiplyScalar(look.skyIntensity ?? (look.sky === undefined ? 0.25 : 1));
  const shared: Record<string, THREE.IUniform> = { tSmoke: { value: nothing }, tFire: { value: nothing }, tMotion: { value: nothing }, uLow: { value: new THREE.Vector3() }, uSize: { value: new THREE.Vector3(1, 1, 1) }, uThick: { value: look.thick ?? 12 }, uAhead: { value: 0 }, uSmokeTop: { value: 0 }, uFlameTop: { value: 0 }, uGlow: { value: 110 * (look.glow ?? 1) }, uHotter: { value: look.hotter ?? 0 }, uHasFire: { value: 0 }, uMotionTop: { value: 0 }, uToSun: { value: toSun }, uSeed: { value: 0 } };
  const flat = 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }'; const make = (fs: string, more: Record<string, THREE.IUniform>) => new THREE.ShaderMaterial({ vertexShader: flat, fragmentShader: fs, uniforms: { ...shared, ...more }, depthTest: false, depthWrite: false, blending: THREE.NoBlending, toneMapped: false });
  const lit = make(LIGHT, { uLayer: { value: 0 }, uStep: { value: 0.1 } }); const draw = make(DRAW, { tLight: { value: nothing }, tDepth: { value: null }, uUnproject: { value: new THREE.Matrix4() }, uWorld: { value: new THREE.Matrix4() }, uEye: { value: new THREE.Vector3() }, uSun: { value: sun }, uSky: { value: sky }, uAlbedo: { value: new THREE.Color(look.smoke ?? 0x9c9894) }, uSteps: { value: look.steps ?? 144 }, uPerspective: { value: 1 }, uPixels: { value: new THREE.Vector2() } });
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), lit); quad.frustumCulled = false; const stage = new THREE.Scene(); stage.add(quad); const eye = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1); let light: THREE.WebGL3DRenderTarget | null = null; let stale = true; let shown = -1; let empty = true;
  const object = new THREE.Group(); object.name = 'gas'; const lamp = new THREE.PointLight(0xff8a3c, 0, 0, 2); lamp.name = 'firelight'; object.add(lamp);
  const cage = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial({ colorWrite: false, depthWrite: false })); cage.castShadow = look.shadows !== false && look.sun !== undefined; cage.frustumCulled = false; cage.name = 'gas shadow'; const caster = new THREE.ShaderMaterial({ vertexShader: SHADOW_VS, fragmentShader: SHADOW_FS, uniforms: { ...shared, projectionMatrixCopy: { value: new THREE.Matrix4() } }, side: THREE.FrontSide }); cage.customDepthMaterial = caster;
  cage.onBeforeShadow = (_r, _o, _c, shadowCamera) => { caster.uniforms.projectionMatrixCopy!.value.copy((shadowCamera as THREE.Camera).projectionMatrix); caster.side = THREE.FrontSide; caster.uniformsNeedUpdate = true; };
  if (cage.castShadow) object.add(cage);
  const layer: VolumeLayer = {
    centre: new THREE.Vector3(), on: true,
    draw(r, camera, depth, target, sample) {
      if (empty) { r.setRenderTarget(target); r.setClearColor(0, 0); r.clear(true, false, false); return; }
      if (stale) {
        const n = shared.tSmoke!.value.image as { width: number; height: number; depth: number }; const [x, y, z] = [n.width, n.height, n.depth].map((v) => Math.max(4, Math.min(80, Math.ceil(v / 2)))) as [number, number, number];
        if (!light || light.width !== x || light.height !== y || light.depth !== z) { light?.dispose(); light = new THREE.WebGL3DRenderTarget(x, y, z, { type: THREE.HalfFloatType, format: THREE.RGBAFormat, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter, depthBuffer: false, generateMipmaps: false }); }
        lit.uniforms.uStep!.value = (shared.uSize!.value as THREE.Vector3).length() / 40; quad.material = lit; const was = shared.uAhead!.value as number; shared.uAhead!.value = 0; for (let i = 0; i < z; i++) { lit.uniforms.uLayer!.value = (i + 0.5) / z; r.setRenderTarget(light, i); r.render(stage, eye); } shared.uAhead!.value = was; draw.uniforms.tLight!.value = light.texture; stale = false;
      }
      shared.uSeed!.value = sample; const u = draw.uniforms; u.tDepth!.value = depth; u.uUnproject!.value.copy(camera.projectionMatrix).invert(); u.uWorld!.value.copy(camera.matrixWorld); u.uEye!.value.setFromMatrixPosition(camera.matrixWorld); quad.material = draw; r.setRenderTarget(target); r.render(stage, eye);
    },
  };
  object.userData.kinemaVolume = layer; lamp.userData.film = false; cage.userData.film = false;
  let turned: { key: string; data: GasData } | null = null; let data: GasData | null = null; // The film renderer draws it where the object stands, at the size it is given (evenly) and as it is turned.
  object.userData.film = { gas: () => { if (empty || !data) return null; object.updateWorldMatrix(true, false); const at = new THREE.Vector3(); const k = new THREE.Vector3(); const q = new THREE.Quaternion(); object.matrixWorld.decompose(at, q, k); let d = data; if (Math.abs(q.w) < 0.999999) { const key = `${data.version}:${q.toArray().map((v) => v.toFixed(5)).join()}`; if (turned?.key !== key) turned = { key, data: turnGas(data, q, ++versions) }; d = turned.data; } return at.lengthSq() === 0 && k.x === 1 ? d : { ...d, low: d.low.clone().multiplyScalar(k.x).add(at), size: d.size.clone().multiplyScalar(k.x), thick: d.thick / k.x }; } };
  const free = () => { for (const k of ['tSmoke', 'tFire', 'tMotion']) { const t = shared[k]!.value as THREE.Texture; if (t !== nothing) t.dispose(); shared[k]!.value = nothing; } };
  const show = (f: SimFrame) => {
    free(); data = null; const s = f.blocks.smoke; empty = !s; layer.on = !empty; lamp.intensity = 0; cage.visible = !empty; if (!s) return;
    const n = s.shape as [number, number, number]; const [lo, hi] = f.facts['smoke.box'] as [[number, number, number], [number, number, number]]; const low = shared.uLow!.value as THREE.Vector3; const size = shared.uSize!.value as THREE.Vector3; low.set(...lo); size.set(...hi).sub(low); layer.centre.copy(low).addScaledVector(size, 0.5); cage.position.copy(layer.centre); cage.scale.copy(size); cage.updateMatrixWorld();
    shared.tSmoke!.value = box3(n, s.data as Uint8Array, THREE.RedFormat, true); shared.uSmokeTop!.value = s.high[0]; const [fl, he] = [f.blocks.flame, f.blocks.heat]; shared.uHasFire!.value = fl && he ? 1 : 0;
    data = { version: ++versions, n, smoke: s.data as Uint8Array, fire: null, low: low.clone(), size: size.clone(), thick: shared.uThick!.value as number, albedo: draw.uniforms.uAlbedo!.value as THREE.Color, glow: shared.uGlow!.value as number, hotter: shared.uHotter!.value as number, smokeTop: s.high[0]!, flameTop: fl?.high[0] ?? 0 };
    if (fl && he) { const both = data.fire = new Uint8Array(fl.data.length * 2); for (let i = 0; i < fl.data.length; i++) { both[i * 2] = fl.data[i]!; both[i * 2 + 1] = he.data[i]!; } shared.tFire!.value = box3(n, both, THREE.RGFormat, true); shared.uFlameTop!.value = fl.high[0]; }
    const m = f.blocks.motion; shared.uMotionTop!.value = 0; if (m) { const q = new Uint8Array((m.data.length / 3) * 4); for (let i = 0; i < m.data.length / 3; i++) for (let k = 0; k < 3; k++) q[i * 4 + k] = m.data[i * 3 + k]! + 128; shared.tMotion!.value = box3(m.shape as [number, number, number], q, THREE.RGBAFormat, false); shared.uMotionTop!.value = f.facts['motion.top'] as number; }
    const fire = f.facts.fire as { power: number; at: [number, number, number]; tall: number; kelvin: number } | undefined; if (fire) { const c = glowing(fire.kelvin + (look.hotter ?? 0)); lamp.position.set(fire.at[0], fire.at[1] + fire.tall, fire.at[2]); lamp.color.setRGB(1, c[1] / c[0], c[2] / c[0]); lamp.intensity = fire.power * (shared.uGlow!.value as number) * (look.light ?? 1); }
  };
  return {
    object, lamp, prepare: (t) => src.prepare(t),
    set(t) { const { frame, index, ahead } = src.near(t); shared.uAhead!.value = ahead; if (index !== shown) { shown = index; stale = true; show(frame); } },
    dispose() { free(); light?.dispose(); lit.dispose(); draw.dispose(); caster.dispose(); nothing.dispose(); },
  };
}

/** The volumes in a scene, far ones first. */
export function volumesOf(scene: THREE.Scene, camera: THREE.Camera): VolumeLayer[] { const out: VolumeLayer[] = []; scene.traverseVisible((o) => { const v = o.userData.kinemaVolume as VolumeLayer | undefined; if (v?.on) out.push(v); }); const e = new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld); return out.sort((a, b) => b.centre.distanceToSquared(e) - a.centre.distanceToSquared(e)); }
