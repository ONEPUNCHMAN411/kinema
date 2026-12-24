/**
 * Simulations in a scene: liquids today, baked by `kin sim run` or worked out in the page.
 *
 *   const source = await simCache('assets/pour');             // or await simLive({ kind: 'liquid', ... })
 *   const water = liquid(source, { color: 0x7fc6d8 });
 *   <CineCanvas prepare={(f) => water.prepare(f / fps)}       // loads what this frame needs
 *     setup={(scene) => scene.add(water.object)}
 *     update={({ frame }) => water.set(frame / fps)} />
 *
 * A bake uses every core and may be any size; the page version runs on one core and suits small, quick
 * looks. Both are the same Rust code (crates/kinema-sim) and give the same drops.
 * Between baked frames everything moves on at its own speed, so motion blur is right.
 */
import * as THREE from 'three';
import type { GasData } from './film/film.ts';
import { SIMCORE } from './simcore.ts';
import { assetUrl } from './studio.ts';

export type SimBlock = { data: Float32Array | Uint32Array | Uint8Array | Int8Array; width: number; low: number[]; high: number[]; shape: number[] };
export interface SimFrame { blocks: Record<string, SimBlock>; facts: Record<string, unknown> }

/** Reads one uncompressed frame. Numbers stored in 16 bits come back as floats between their low and high. */
export function readSimFrame(b: Uint8Array): SimFrame {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  if (b.length < 8 || String.fromCharCode(b[0]!, b[1]!, b[2]!, b[3]!) !== 'KSF1') throw new Error('this is not a Kinema simulation frame');
  const size = v.getUint32(4, true); const head = JSON.parse(new TextDecoder().decode(b.subarray(8, 8 + size))) as { blocks: Array<{ name: string; type: string; width: number; low: number[]; high: number[]; shape: number[]; at: number; bytes: number }>; facts: Record<string, unknown> };
  const out: SimFrame = { blocks: {}, facts: head.facts };
  for (const k of head.blocks) {
    const raw = b.subarray(8 + size + k.at, 8 + size + k.at + k.bytes); const w = k.width; let data: SimBlock['data'];
    if (k.type === 'u8') data = raw; else if (k.type === 'v8') data = unguess(raw, k.shape as [number, number, number]); else if (k.type === 'i8') data = new Int8Array(raw.buffer, raw.byteOffset, raw.length);
    else if (k.type === 'u16') {
      const n = raw.length / 2; const f = new Float32Array(n); const last = new Uint16Array(w); const step = k.low.map((l, i) => (k.high[i]! - l) / 65535);
      for (let i = 0, c = 0; i < n; i++, c = c + 1 === w ? 0 : c + 1) { const z = raw[i]! | (raw[n + i]! << 8); last[c] = last[c]! + ((z >>> 1) ^ -(z & 1)); f[i] = k.low[c]! + last[c]! * step[c]!; }
      data = f;
    } else {
      const n = raw.length / 4; const f = new Uint32Array(n);
      for (let i = 0; i < n; i++) { const z = (raw[i]! | (raw[n + i]! << 8) | (raw[2 * n + i]! << 16) | (raw[3 * n + i]! << 24)) >>> 0; f[i] = (i >= w ? f[i - w]! : 0) + ((z >>> 1) ^ -(z & 1)); }
      data = f;
    }
    out.blocks[k.name] = { data, width: w, low: k.low, high: k.high, shape: k.shape };
  }
  return out;
}

// A volume keeps only how far each number is from what its neighbours promise; put the numbers back.
function unguess(raw: Uint8Array, [x, y, z]: [number, number, number]): Uint8Array {
  // One empty row and layer in front, so no neighbour needs a check.
  const w = x + 1; const s = w * (y + 1); const pad = new Uint8Array(s * (z + 1)); const out = new Uint8Array(x * y * z); let i = 0;
  for (let c = 1; c <= z; c++) for (let b = 1; b <= y; b++) { let p = c * s + b * w + 1; for (let a = 0; a < x; a++, p++, i++) { const r = raw[i]!; pad[p] = ((r >>> 1) ^ -(r & 1)) + pad[p - 1]! + pad[p - w]! + pad[p - s]! - pad[p - 1 - w]! - pad[p - 1 - s]! - pad[p - w - s]! + pad[p - 1 - w - s]!; out[i] = pad[p]!; } }
  return out;
}

async function inflate(b: ArrayBuffer | Uint8Array): Promise<Uint8Array> {
  return new Uint8Array(await new Response(new Response(b as BodyInit).body!.pipeThrough(new DecompressionStream('deflate'))).arrayBuffer());
}

export interface SimSource {
  fps: number; frames: number; kind: string;
  /** Load what is needed around a time, seconds. */
  prepare(t: number): Promise<void>;
  /** The loaded frame nearest to a time, and how far the time is from it. */
  near(t: number): { frame: SimFrame; index: number; ahead: number };
}

function source(kind: string, fps: number, frames: number, load: (i: number) => Promise<SimFrame>): SimSource {
  const kept = new Map<number, SimFrame>(); const at = (t: number) => Math.min(frames - 1, Math.max(0, Math.round(t * fps)));
  return {
    kind, fps, frames,
    async prepare(t) {
      // The shutter may reach into the frames before and after.
      const want = [...new Set([at(t), at(t - 0.6 / fps), at(t + 0.6 / fps)])].sort((a, b) => a - b);
      for (const k of kept.keys()) if (!want.includes(k)) kept.delete(k);
      for (const i of want) if (!kept.has(i)) kept.set(i, await load(i));
    },
    near(t) {
      const want = at(t); let best = -1; for (const k of kept.keys()) if (best < 0 || Math.abs(k - want) < Math.abs(best - want)) best = k;
      if (best < 0) throw new Error('no simulation frame is loaded: pass `prepare` to the canvas, as in the example at the top of sim.ts');
      const held = t * fps > frames - 1 || t < 0 ? 0 : t - best / fps;
      return { frame: kept.get(best)!, index: best, ahead: Math.max(-0.75 / fps, Math.min(0.75 / fps, held)) };
    },
  };
}

/** A folder written by `kin sim run`. */
export async function simCache(folder: string): Promise<SimSource> {
  const dir = /^[a-z]+:/i.test(folder) ? folder.replace(/\/$/, '') : assetUrl(folder.replace(/\/$/, '')); const r = await fetch(`${dir}/cache.json`).catch(() => null);
  if (!r?.ok) throw new Error(`${dir}/cache.json is not there: bake it with \`kin sim run <spec.json> --out <that folder>\``);
  const c = await r.json() as { schema: string; kind: string; fps: number; frames: number; done?: boolean };
  if (c.schema !== 'kinema.sim/1') throw new Error(`${dir}/cache.json is not a Kinema simulation`);
  return source(c.kind, c.fps, c.frames, async (i) => { const f = await fetch(`${dir}/${String(i).padStart(4, '0')}.ksf`).catch(() => null); if (!f?.ok) throw new Error(`frame ${i} of ${dir} ${c.done === false ? 'is not baked yet: wait for kin sim to get there' : 'is missing: run the bake again'}`); return readSimFrame(await inflate(await f.arrayBuffer())); });
}

interface Core { memory: WebAssembly.Memory; sim_room(n: number): number; sim_open(p: number, n: number): number; sim_advance(id: number, t: number): void; sim_frame(id: number): number; sim_out(): number; sim_out_len(): number; sim_close(id: number): void }
let core: Promise<Core> | null = null;
/** The Rust core, loaded once. */
let compiled: Promise<WebAssembly.Module> | null = null;
/** The simulation core, compiled; workers start their own from it. */
export function simModule(): Promise<WebAssembly.Module> { return (compiled ??= (async () => { const raw = Uint8Array.from(atob(SIMCORE), (c) => c.charCodeAt(0)); return WebAssembly.compile(await inflate(raw) as BufferSource); })()); }
export function simCore(): Promise<Core> { return (core ??= (async () => { const m = await simModule(); return (await WebAssembly.instantiate(m, {})).exports as unknown as Core; })()); }

/**
 * Works a simulation out in the page, on one core: for quick looks and small scenes. A frame needs every
 * frame before it, so keep it under some 60,000 drops, or bake with `kin sim run`.
 */
export async function simLive(spec: { kind: string; fps?: number; seconds?: number; warm?: number } & Record<string, unknown>): Promise<SimSource> {
  const c = await simCore(); const fps = spec.fps ?? 24; const warm = spec.warm ?? 0; const frames = Math.round((spec.seconds ?? 4) * fps) + 1; const text = new TextEncoder().encode(JSON.stringify(spec));
  const start = () => { const p = c.sim_room(text.length); new Uint8Array(c.memory.buffer, p, text.length).set(text); const id = c.sim_open(p, text.length); if (id < 0) throw new Error(`simulation: ${new TextDecoder().decode(new Uint8Array(c.memory.buffer, c.sim_out(), c.sim_out_len()).slice())}`); return id; };
  let [id, last] = [start(), -1];
  return source(spec.kind, fps, frames, async (i) => { if (i < last) { c.sim_close(id); id = start(); last = -1; } for (let k = last + 1; k <= i; k++) c.sim_advance(id, warm + k / fps); last = i; const n = c.sim_frame(id); return readSimFrame(new Uint8Array(c.memory.buffer, c.sim_out(), n).slice()); });
}

// ------------------------------------------------------------------------------------------ liquids

export interface LiquidLook {
  /** Film renderer: how many fine droplets each drop of spray stands for, 6 to 12 for big water seen from afar. Default 0: every drop is one clear drop, right for a glass of water. */
  mist?: number;
  /** Share of light the bubbles in white water keep at each turn. Default 0.9995; 0.97 is a little greyer and renders several times faster. */
  white?: number;
  /** What is left of white light after `clear` metres. Water: a pale blue-green over metres. */
  color?: THREE.ColorRepresentation;
  /** Distance over which light takes the colour, metres. Default 2 (water); honey 0.02, milk: see `opaque`. */
  clear?: number;
  /** 0 clear glass-like water, 1 paint or milk: light scatters back instead of passing. */
  opaque?: number;
  roughness?: number;
  /** Bending of light: water 1.333, oil 1.47, honey 1.49. */
  ior?: number;
  /** Colour of foam and spray. */
  foam?: THREE.ColorRepresentation;
  /** Width of a foam bubble and a drop of spray, metres. Default from the cell of the simulation. */
  grain?: number;
  /** Light scattered inside, turns per metre: apple juice 5, honey 30, milk 2000. Film renderer only; the other one uses `opaque`. */
  cloud?: number;
  /** Seconds one sample of the canvas stands for: shutter / fps / samples. Default 1 / 2 / 24 / 12. */
  sample?: number;
}

/**
 * Thin-walled glass: a tumbler, a tank, a window. It reflects, darkens towards its edges and lets everything
 * behind it show, liquids included (a `transmission` material cannot: it only sees solid things). Thick,
 * solid glass that bends light still wants MeshPhysicalMaterial with `transmission`.
 */
export function thinGlass(tint: THREE.ColorRepresentation = 0xe8f4f0, roughness = 0.03): THREE.MeshPhysicalMaterial {
  const m = new THREE.MeshPhysicalMaterial({ color: tint, roughness, metalness: 0, ior: 1.5, transparent: true, depthWrite: false, side: THREE.DoubleSide, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor, premultipliedAlpha: true });
  m.onBeforeCompile = (s) => { s.fragmentShader = s.fragmentShader.replace('#include <opaque_fragment>', /* glsl */ `
    float edge = pow(1.0 - abs(dot(normalize(vViewPosition), normal)), 5.0); float mirror = 0.04 + 0.96 * edge; vec3 seen = totalSpecular; float wall = 0.03 + 0.22 * edge;
    gl_FragColor = vec4(seen + totalDiffuse * wall * 0.35, clamp(mirror * 0.6 + wall, 0.0, 1.0));`).replace('#include <premultiplied_alpha_fragment>', ''); };
  m.userData.film = { thin: true };
  return m;
}

/** Where a floor is wet, 0 to 255 a cell, as the simulation saw it. */
export interface DampMap { data: Uint8Array; at: number; low: [number, number]; cell: number; cells: [number, number] }

/**
 * Ground that gets wet where the water of `water` has been: darker, and glossy while water stands on it.
 * Bake with `"damp": {"at": <height of the floor>}` in the spec. The film renderer does this by itself for
 * every material; this is the same look for CineCanvas.
 */
export function dampGround<T extends THREE.MeshStandardMaterial>(m: T, water: { object: THREE.Object3D }): T {
  const map = { value: new THREE.DataTexture(new Uint8Array([0]), 1, 1, THREE.RedFormat) as THREE.Texture }; const box = { value: new THREE.Vector4(0, 0, 1, 1) }; const at = { value: new THREE.Vector2(0, 0) }; let last: DampMap | null = null;
  m.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, { uDamp: map, uDampBox: box, uDampAt: at });
    s.vertexShader = `varying vec3 vDampAt;\n${s.vertexShader}`.replace('#include <begin_vertex>', '#include <begin_vertex>\nvDampAt = (modelMatrix * vec4(transformed, 1.0)).xyz;');
    s.fragmentShader = `uniform sampler2D uDamp; uniform vec4 uDampBox; uniform vec2 uDampAt; varying vec3 vDampAt;\n${s.fragmentShader}`
      .replace('#include <roughnessmap_fragment>', `#include <roughnessmap_fragment>
        vec2 dampUv = (vDampAt.xz - uDampBox.xy) * uDampBox.zw; float damp = all(greaterThan(dampUv, vec2(0.0))) && all(lessThan(dampUv, vec2(1.0))) && abs(vDampAt.y - uDampAt.x) < uDampAt.y ? texture2D(uDamp, dampUv).r : 0.0;
        diffuseColor.rgb = mix(diffuseColor.rgb, pow(diffuseColor.rgb, vec3(1.35)) * 0.78, smoothstep(0.05, 0.6, damp)); roughnessFactor = mix(roughnessFactor, 0.08, smoothstep(0.35, 0.95, damp));`);
  };
  m.onBeforeRender = () => {
    const d = water.object.userData.damp as DampMap | undefined; if (!d || d === last) return; last = d; map.value.dispose(); const t = new THREE.DataTexture(d.data as Uint8Array<ArrayBuffer>, d.cells[0], d.cells[1], THREE.RedFormat); t.minFilter = t.magFilter = THREE.LinearFilter; t.unpackAlignment = 1; t.needsUpdate = true; map.value = t;
    box.value.set(d.low[0], d.low[1], 1 / (d.cells[0] * d.cell), 1 / (d.cells[1] * d.cell)); at.value.set(d.at, d.cell * 1.5);
  };
  return m;
}

export interface LiquidObject { object: THREE.Group; skin: THREE.Mesh; flecks: THREE.Mesh; prepare(t: number): Promise<void>; /** `pace`: seconds of the simulation that pass in a second of the film, 0.1 for ten times slow motion. Blur follows it. */ set(t: number, pace?: number): void; dispose(): void }

const MOVE = { decl: 'attribute vec3 aVelocity; uniform float uAhead;\n', body: '\ntransformed += aVelocity * uAhead;' };

/** Flecks as balls. Sizes are uneven as in nature: many fine, few large. */
function drops(p: Float32Array, v: Float32Array, look: Uint8Array, grain: number, ahead: number, own?: SimBlock) {
  const n = p.length / 3; const centres = new Float32Array(n * 3); const radii = new Float32Array(n); const kinds = new Uint8Array(n);
  for (let i = 0; i < n; i++) { for (let k = 0; k < 3; k++) centres[i * 3 + k] = p[i * 3 + k]! + v[i * 3 + k]! * ahead; const s = Math.sin(i * 12.9898 + 78.233) * 43758.5453; const h = s - Math.floor(s); const kind = look[i * 3 + 1]!; kinds[i] = kind < 64 ? 0 : kind < 192 ? 1 : 2; radii[i] = grain * 0.22 * (1 + 3.2 * h * h * h * h) * Math.cbrt(look[i * 3]! / 255) * (kinds[i] === 0 ? 0.8 : 1.1); const known = own ? own.data[i]! : 0; if (known > 0) radii[i] = (known / 255) * own!.high[0]!; }
  return { centres, speeds: v, radii, kinds };
}

/** Spray too fine for the bake: each drop in the air stands for `many` smaller ones that fly close together. One clear bead shows the sea upside down and looks dark; a crowd of them throws light every way, which is why real spray is white. */
function crowd(v: Float32Array, one: { centres: Float32Array; radii: Float32Array; kinds: Uint8Array }, many: number) {
  let n = 0; for (const k of one.kinds) if (k === 0) n++; const centres = new Float32Array(n * many * 3); const speeds = new Float32Array(n * many * 3); const radii = new Float32Array(n * many); const odd = (a: number) => { const s = Math.sin(a) * 43758.5453; return s - Math.floor(s); }; let o = 0; const small = 0.85 / Math.cbrt(many);
  for (let i = 0; i < one.kinds.length; i++) { if (one.kinds[i] !== 0) continue; const r = one.radii[i]!; const [x, y, z] = [v[i * 3]!, v[i * 3 + 1]!, v[i * 3 + 2]!]; const fast = Math.hypot(x, y, z) || 1; for (let j = 0; j < many; j++, o++) { const k = i * 7.13 + j * 91.7; const out = 3.4 * r * Math.cbrt(odd(k + 1.1)); const h = 2 * odd(k + 2.3) - 1; const a = 6.2831853 * odd(k + 3.7); const c = Math.sqrt(1 - h * h); const long = (6 * r * (odd(k + 5.9) - 0.5)) / fast; centres[o * 3] = one.centres[i * 3]! + out * c * Math.cos(a) + x * long; centres[o * 3 + 1] = one.centres[i * 3 + 1]! + out * h + y * long; centres[o * 3 + 2] = one.centres[i * 3 + 2]! + out * c * Math.sin(a) + z * long; speeds[o * 3] = x; speeds[o * 3 + 1] = y; speeds[o * 3 + 2] = z; radii[o] = r * small * (0.55 + 0.9 * odd(k + 7.7) ** 2); } }
  return { centres, speeds, radii };
}

/** Bubbles in the way: look through the water behind this point and lay what a white wall would show here over it, as much as the bubbles hide. */
const MILK = /* glsl */ `
if (uMilkTop > 0.0) {
  float far = 0.6 * max(uMilkSize.y, min(uMilkSize.x, uMilkSize.z)); vec3 way = refract(normalize(vMilkWay), normalize(cross(dFdx(vMilkAt), dFdy(vMilkAt)) * (gl_FrontFacing ? 1.0 : -1.0)), 0.75); if (dot(way, way) < 0.5) way = normalize(vMilkWay);
  float turned = 0.0; float jog = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))); for (int i = 0; i < 20; i++) { float f = (float(i) + jog) / 20.0; vec3 q = (vMilkAt + way * far * f * f - uMilkLow) / uMilkSize; if (any(lessThan(q, vec3(0.0))) || any(greaterThan(q, vec3(1.0)))) break; float m = texture(uMilk, q).r * uMilkTop; turned += m * m * far * 2.0 * f / 20.0; }
  float hides = 0.75 * turned / (1.0 + 0.75 * turned); totalDiffuse = mix(totalDiffuse, reflectedLight.directDiffuse + reflectedLight.indirectDiffuse, hides);
}
`;
let milks = 0;

/** The skin of a liquid with its foam, spray and bubbles. Lit by the scene like any other object. */
export function liquid(src: SimSource, look: LiquidLook = {}): LiquidObject {
  const color = new THREE.Color(look.color ?? 0x8fd0dc); const opaque = look.opaque ?? 0; const ahead = { value: 0 }; const seed = { value: 0 }; const share = { value: look.sample ?? 1 / 576 }; const grain = { value: look.grain ?? 0.01 };
  const mat = new THREE.MeshPhysicalMaterial({ color: opaque > 0 ? color.clone().lerp(new THREE.Color(1, 1, 1), 0) : 0xffffff, roughness: look.roughness ?? 0.02, metalness: 0, ior: look.ior ?? 1.333, transmission: 1 - opaque, thickness: 1, attenuationColor: color, attenuationDistance: look.clear ?? 2, specularIntensity: 1 });
  // Air beaten into the water, where the bake found any: a box of numbers that says how strongly it turns light aside, per metre (its root).
  const none = new THREE.Data3DTexture(new Uint8Array(1), 1, 1, 1); none.format = THREE.RedFormat; none.needsUpdate = true; const air = { uMilk: { value: none }, uMilkLow: { value: new THREE.Vector3() }, uMilkSize: { value: new THREE.Vector3(1, 1, 1) }, uMilkTop: { value: 0 } };
  // Light crosses as much liquid as lies behind each point, not one thickness for all.
  mat.onBeforeCompile = (s) => {
    s.uniforms.uAhead = ahead; Object.assign(s.uniforms, air);
    s.vertexShader = MOVE.decl + 'attribute float aDepth; varying float vDepth; varying vec3 vMilkAt, vMilkWay; uniform vec3 uMilkLow, uMilkSize;\n' + s.vertexShader.replace('#include <begin_vertex>', `#include <begin_vertex>${MOVE.body}\nvDepth = aDepth; vMilkAt = transformed; vMilkWay = transformed - (inverse(modelViewMatrix) * vec4(0.0, 0.0, 0.0, 1.0)).xyz;`);
    s.fragmentShader = 'varying float vDepth; varying vec3 vMilkAt, vMilkWay; uniform highp sampler3D uMilk; uniform vec3 uMilkLow, uMilkSize; uniform float uMilkTop;\n' + s.fragmentShader.replace('#include <transmission_fragment>', THREE.ShaderChunk.transmission_fragment.replace('material.thickness = thickness;', 'material.thickness = thickness * vDepth;') + MILK)
      // Light bent past the edge of the picture: read back into it, or the rim would be drawn out in stripes.
      .replace('#include <transmission_pars_fragment>', THREE.ShaderChunk.transmission_pars_fragment.replaceAll('refractionCoords /= 2.0;', 'refractionCoords /= 2.0; refractionCoords = 1.0 - abs(1.0 - mod(refractionCoords + 2.0, 2.0));'));
  };
  const skin = new THREE.Mesh(new THREE.BufferGeometry(), mat); skin.frustumCulled = false; skin.name = 'liquid'; skin.receiveShadow = true; skin.castShadow = opaque > 0.5;
  if (skin.castShadow) { skin.customDepthMaterial = new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking }); skin.customDepthMaterial.onBeforeCompile = (s) => { s.uniforms.uAhead = ahead; s.vertexShader = MOVE.decl + s.vertexShader.replace('#include <begin_vertex>', `#include <begin_vertex>${MOVE.body}`); }; }

  // Flecks: small round cards that face the eye, solid where a per-sample coin toss says so. The average of
  // the samples is smooth, needs no sorting, and shows through the liquid.
  const quad = new THREE.InstancedBufferGeometry(); quad.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], 3)); quad.setAttribute('normal', new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1], 3)); quad.setIndex([0, 1, 2, 0, 2, 3]);
  const white = new THREE.MeshStandardMaterial({ color: look.foam ?? 0xf2f6f8, roughness: 0.45, metalness: 0 });
  white.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, { uAhead: ahead, uSeed: seed, uShare: share, uGrain: grain });
    s.vertexShader = `attribute vec3 aAt; attribute vec3 aVelocity; attribute vec3 aLook; uniform float uAhead, uShare, uGrain; varying vec2 vCard; varying vec2 vStretch; varying float vSolid; varying vec3 vSide, vUpward; varying float vId;\n${s.vertexShader}`
      .replace('#include <beginnormal_vertex>', 'vec3 objectNormal = vec3(0.0, 0.0, 1.0);')
      .replace('#include <project_vertex>', /* glsl */ `
        float h = fract(sin(dot(aAt, vec3(127.1, 311.7, 74.7))) * 43758.5453);
        float kind = aLook.y; // 0 spray, 0.5 foam, 1 bubble
        float size = uGrain * mix(0.35, 1.0, h * h) * (kind < 0.25 ? mix(0.5, 0.9, aLook.z) : kind < 0.75 ? 1.0 : 0.6);
        vec4 mvPosition = modelViewMatrix * vec4(aAt + aVelocity * uAhead, 1.0);
        vec3 v = (modelViewMatrix * vec4(aVelocity, 0.0)).xyz * uShare * 0.5;
        // Never thinner than a pixel: thinner drops are drawn wider and fainter.
        float pixel = -mvPosition.z / (projectionMatrix[1][1] * 540.0) * 0.75;
        float r = max(size, pixel); vSolid = aLook.x * min(1.0, (size * size) / (r * r)) * (kind < 0.25 ? 0.85 : kind < 0.75 ? mix(0.35, 0.95, aLook.z) : 0.4);
        float l = length(v.xy); vec2 d = l > 1e-7 ? v.xy / l : vec2(1.0, 0.0);
        vStretch = vec2(1.0 + l / r, 1.0); vSolid /= 1.0 + 0.6 * l / r; vCard = position.xy * vStretch; vId = h;
        vec2 o = position.x * d * (r + l) + position.y * vec2(-d.y, d.x) * r;
        mvPosition.xy += o; vSide = vec3(d, 0.0); vUpward = vec3(-d.y, d.x, 0.0);
        gl_Position = projectionMatrix * mvPosition; transformed = aAt;`);
    s.fragmentShader = `uniform float uSeed; varying vec2 vCard; varying vec2 vStretch; varying float vSolid; varying vec3 vSide, vUpward; varying float vId;\n${s.fragmentShader}`
      .replace('#include <clipping_planes_fragment>', /* glsl */ `#include <clipping_planes_fragment>
        vec2 c = vec2(sign(vCard.x) * max(0.0, abs(vCard.x) - (vStretch.x - 1.0)), vCard.y); float rr = dot(c, c); if (rr > 1.0) discard;
        vec3 q = fract(vec3(gl_FragCoord.xy, vId * 977.0 + uSeed * 13.7) * vec3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); float coin = fract((q.x + q.y) * q.z);
        if (coin > vSolid * smoothstep(1.0, 0.55, rr)) discard;`)
      .replace('#include <normal_fragment_begin>', 'float faceDirection = 1.0; vec3 normal = normalize(vSide * c.x + vUpward * c.y + vec3(0.0, 0.0, 1.0) * sqrt(max(0.0, 1.0 - rr)) + vec3(0.0, 0.0, 0.35)); vec3 nonPerturbedNormal = normal;')
      // Light wanders through foam: its shaded side is far from black.
      .replace('#include <opaque_fragment>', 'outgoingLight += diffuseColor.rgb * 0.18 * (reflectedLight.indirectDiffuse / max(vec3(1e-4), diffuseColor.rgb));\n#include <opaque_fragment>');
  };
  const flecks = new THREE.Mesh(quad, white); flecks.frustumCulled = false; flecks.name = 'flecks'; flecks.receiveShadow = true;
  // For the film renderer: the skin moves with its own speed, and the flecks are real drops and bubbles.
  let kept: SimFrame | null = null; let count = 0; skin.userData.film = { velocity: 'aVelocity', ahead: () => ahead.value, rank: 1, scatter: look.cloud ?? opaque * 1500, milk: color };
  flecks.userData.water = mat; flecks.userData.film = { drops: () => { const [p, v, l, r] = ['fleck.points', 'fleck.velocity', 'fleck.look', 'fleck.radius'].map((k) => kept?.blocks[k]); return p && v && l && p.data.length ? { ...drops(p.data as Float32Array, v.data as Float32Array, l.data as Uint8Array, grain.value, ahead.value, r), version: count } : null; } };
  // Light turned aside once in a while, but mostly onwards: what the bake gives counts turns to any side, hence 1.67.
  const cloud = new THREE.Object3D(); cloud.name = 'air in the water'; let box: GasData | null = null; cloud.userData.film = { gas: () => box };
  const many = Math.round(look.mist ?? 0); const mist = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshStandardMaterial({ color: 0xf4f7f8, roughness: 1 })); mist.name = 'mist'; mist.frustumCulled = false; const parts = () => { const [p, v, l, r] = ['fleck.points', 'fleck.velocity', 'fleck.look', 'fleck.radius'].map((k) => kept?.blocks[k]); return p && v && l && p.data.length ? { p: p.data as Float32Array, v: v.data as Float32Array, l: l.data as Uint8Array, all: drops(p.data as Float32Array, v.data as Float32Array, l.data as Uint8Array, grain.value, ahead.value, r) } : null; };
  if (many > 0) { mist.userData.film = { balls: () => { const q = parts(); return q ? { ...crowd(q.v, q.all, many), tones: 0.02, version: count } : null; } }; flecks.userData.film = { drops: () => { const q = parts(); if (!q) return null; const keep = [...q.all.kinds.keys()].filter((i) => q.all.kinds[i] !== 0); const of = (a: Float32Array) => { const b = new Float32Array(keep.length * 3); keep.forEach((i, j) => { b[j * 3] = a[i * 3]!; b[j * 3 + 1] = a[i * 3 + 1]!; b[j * 3 + 2] = a[i * 3 + 2]!; }); return b; }; return { centres: of(q.all.centres), speeds: of(q.v), radii: Float32Array.from(keep, (i) => q.all.radii[i]!), kinds: Uint8Array.from(keep, (i) => q.all.kinds[i]!), version: count }; } }; }
  const object = new THREE.Group(); object.add(skin, flecks, cloud); if (many > 0) object.add(mist); let shown = -1; let paced = 1;
  const whiten = (f: SimFrame) => {
    const m = f.blocks.milk; if (air.uMilk.value !== none) air.uMilk.value.dispose(); if (!m) { air.uMilk.value = none; air.uMilkTop.value = 0; box = null; return; }
    const [low, high] = (f.facts['milk.box'] as [number[], number[]]).map((v) => new THREE.Vector3(...v)) as [THREE.Vector3, THREE.Vector3]; const n = m.shape as [number, number, number]; const t = new THREE.Data3DTexture(m.data as Uint8Array, ...n); t.format = THREE.RedFormat; t.minFilter = t.magFilter = THREE.LinearFilter; t.unpackAlignment = 1; t.needsUpdate = true;
    air.uMilk.value = t; air.uMilkLow.value.copy(low); air.uMilkSize.value.copy(high).sub(low); air.uMilkTop.value = m.high[0]!; box = { version: 5e6 + ++milks, n, smoke: m.data as Uint8Array, fire: null, low, size: high.clone().sub(low), thick: 1.67, albedo: new THREE.Color().setScalar(look.white ?? 0.9995), glow: 0, hotter: 0, smokeTop: m.high[0]!, flameTop: 0 };
  };
  const give = (g: THREE.BufferGeometry, f: SimFrame, name: string, as: string, make: (b: SimBlock) => THREE.BufferAttribute) => { const b = f.blocks[name]; if (b) g.setAttribute(as, make(b)); };
  return {
    object, skin, flecks, prepare: (t) => src.prepare(t),
    set(t, pace = 1) {
      const { frame: found, index, ahead: a } = src.near(t); const slow = Math.max(1e-6, pace); ahead.value = a / slow; seed.value = (Math.abs(Math.sin(t * 9176.3 + 0.7)) * 9301) % 251;
      if (index === shown && slow === paced) return; paced = slow;
      // Slow motion: everything moves as much slower, and the step from the nearest frame is as much longer.
      const eased = (b: SimBlock | undefined) => (b ? { ...b, data: (b.data as Float32Array).map((v) => v * slow) } : b); const frame: SimFrame = slow === 1 ? found : { ...found, blocks: Object.fromEntries(Object.entries(found.blocks).map(([n, b]) => [n, n === 'skin.velocity' || n === 'fleck.velocity' ? eased(b)! : b])) };
      shown = index; kept = frame; count++; whiten(frame); const wet = frame.blocks.damp; object.userData.damp = wet ? { data: wet.data, ...(frame.facts.damp as object) } : undefined;
      skin.geometry.dispose(); const g = skin.geometry = new THREE.BufferGeometry(); const plain = (b: SimBlock) => new THREE.BufferAttribute(b.data, b.width);
      give(g, frame, 'skin.points', 'position', plain); give(g, frame, 'skin.normals', 'normal', (b) => new THREE.BufferAttribute(b.data, 3, true)); give(g, frame, 'skin.velocity', 'aVelocity', plain); give(g, frame, 'skin.depth', 'aDepth', plain);
      const faces = frame.blocks['skin.faces']; if (faces) g.setIndex(new THREE.BufferAttribute(faces.data, 1)); skin.visible = (faces?.data.length ?? 0) > 0;
      const p = frame.blocks['fleck.points']; const n = p ? p.data.length / 3 : 0; flecks.visible = n > 0; quad.instanceCount = n;
      if (n > 0) { const inst = (b: SimBlock, unit = false) => { const q = new THREE.InstancedBufferAttribute(b.data, b.width, unit); return q; }; quad.dispose(); quad.setAttribute('aAt', inst(p!)); quad.setAttribute('aVelocity', inst(frame.blocks['fleck.velocity']!)); quad.setAttribute('aLook', inst(frame.blocks['fleck.look']!, true)); }
    },
    dispose() { skin.geometry.dispose(); quad.dispose(); mat.dispose(); white.dispose(); air.uMilk.value.dispose(); },
  };
}

// ------------------------------------------------------------------------------------------ grains and soft things

export interface GrainLook {
  material?: THREE.MeshStandardMaterial;
  /** Width of a grain in metres, and how many are drawn for each one simulated. Coarse sand 0.001. */
  size?: number; many?: number;
  /** How much shades differ from grain to grain, 0 to 1. Default 0.3. */
  tones?: number;
  /** Only heaps with this `tag`. */
  tag?: number;
}
export interface GrainObject { object: THREE.InstancedMesh; prepare(t: number): Promise<void>; set(t: number): void; dispose(): void }

/** Sand, snow and gravel as separate grains. The film renderer draws true balls, millions if need be. */
export function grains(src: SimSource, look: GrainLook = {}): GrainObject {
  const many = Math.max(1, Math.round(look.many ?? 8)); const mat = look.material ?? new THREE.MeshStandardMaterial({ color: 0xc9b183, roughness: 0.9 }); const object = new THREE.InstancedMesh(new THREE.IcosahedronGeometry(1, 0), mat, 1); object.count = 0; object.frustumCulled = false; object.castShadow = object.receiveShadow = true; object.name = 'grains';
  let shown = -1; let version = 0; let now: { centres: Float32Array; speeds: Float32Array; radii: Float32Array } | null = null; let ahead = 0; let base: Float32Array | null = null; const rnd = (i: number) => { let x = Math.imul(i ^ (i >>> 16), 0x45d9f3b); x = Math.imul(x ^ (x >>> 16), 0x45d9f3b); return ((x ^ (x >>> 16)) >>> 0) / 4294967296; };
  const build = (f: SimFrame) => {
    const [p, v, id, l] = ['grain.points', 'grain.velocity', 'grain.id', 'grain.look'].map((k) => f.blocks[k]) as [SimBlock, SimBlock, SimBlock, SimBlock]; const gap = f.facts.spacing as number; const size = look.size ?? gap * 0.9; const keep: number[] = []; const n0 = p.data.length / 3; for (let i = 0; i < n0; i++) if (look.tag === undefined || l.data[i * 2]! === look.tag) keep.push(i); const n = keep.length * many; const c = new Float32Array(n * 3); const s = new Float32Array(n * 3); const r = new Float32Array(n);
    // Every grain keeps its own place beside the one that was simulated, so nothing flickers.
    keep.forEach((i, a) => { const k = id.data[i]! * many; for (let j = 0; j < many; j++) { const o = a * many + j; const q = (k + j) * 5; for (let e = 0; e < 3; e++) { c[o * 3 + e] = p.data[i * 3 + e]! + (many > 1 ? (rnd(q + e) - 0.5) * gap * 1.5 : 0); s[o * 3 + e] = v.data[i * 3 + e]!; } r[o] = size * 0.5 * (0.6 + 0.8 * rnd(q + 3) ** 2); } }); now = { centres: c, speeds: s, radii: r }; base = c;
  };
  object.userData.film = { balls: () => (now ? { ...now, centres: ahead ? now.centres.map((x, i) => x + now!.speeds[i]! * ahead) : now.centres, tones: look.tones ?? 0.3, version } : null) };
  return {
    object, prepare: (t) => src.prepare(t),
    set(t) {
      const n = src.near(t); ahead = n.ahead; if (n.index !== shown) { shown = n.index; version++; build(n.frame); }
      // The quick renderer gets as many as it can carry.
      const most = Math.min(now!.radii.length, 120_000); const skip = Math.max(1, Math.ceil(now!.radii.length / most)); const count = Math.floor(now!.radii.length / skip); if (object.instanceMatrix.count < count) { object.instanceMatrix = new THREE.InstancedBufferAttribute(new Float32Array(count * 16), 16); } const m = object.instanceMatrix.array as Float32Array; const grow = Math.cbrt(skip); for (let i = 0; i < count; i++) { const j = i * skip; const r = now!.radii[j]! * grow; const o = i * 16; m[o] = m[o + 5] = m[o + 10] = r; m[o + 15] = 1; for (let e = 0; e < 3; e++) m[o + 12 + e] = base![j * 3 + e]! + now!.speeds[j * 3 + e]! * ahead; } object.count = count; object.instanceMatrix.needsUpdate = true;
    },
    dispose() { object.geometry.dispose(); object.dispose(); },
  };
}

export interface SoftObject { object: THREE.Mesh; prepare(t: number): Promise<void>; set(t: number): void; dispose(): void }
/**
 * A soft body from a grains simulation: `name` is "body0" for the first heap given a mesh (its own faces and
 * texture places come back bent), or "soft", "mud", "snow" for a skin laid around that stuff.
 */
export function softBody(src: SimSource, name: string, material: THREE.Material, uv?: THREE.BufferAttribute): SoftObject {
  const object = new THREE.Mesh(new THREE.BufferGeometry(), material); object.frustumCulled = false; object.castShadow = object.receiveShadow = true; object.name = name; let shown = -1; let ahead = 0; object.userData.film = { velocity: 'aVelocity', ahead: () => ahead, ...((material as THREE.MeshPhysicalMaterial).transmission > 0.5 ? { rank: 1 } : {}) };
  return {
    object, prepare: (t) => src.prepare(t),
    set(t) {
      const { frame, index, ahead: a } = src.near(t); ahead = a; if (index === shown) return; shown = index; const p = frame.blocks[`${name}.points`]; const f = frame.blocks[`${name}.faces`]; object.visible = !!p && !!f; if (!p || !f) { if (!Object.keys(frame.blocks).some((k) => k.startsWith(name))) throw new Error(`this simulation has no "${name}"; it has ${[...new Set(Object.keys(frame.blocks).map((k) => k.split('.')[0]))].join(', ')}`); return; }
      object.geometry.dispose(); const g = object.geometry = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.BufferAttribute(p.data, 3)); g.setIndex(new THREE.BufferAttribute(f.data, 1)); g.setAttribute('aVelocity', new THREE.BufferAttribute(frame.blocks[`${name}.velocity`]?.data ?? new Float32Array(p.data.length), 3)); if (uv) g.setAttribute('uv', uv); const n = frame.blocks[`${name}.normals`]; if (n) g.setAttribute('normal', new THREE.BufferAttribute(n.data, 3, true)); else g.computeVertexNormals();
    },
    dispose() { object.geometry.dispose(); },
  };
}
/** A geometry as the `mesh` form of a shape in a simulation spec, with doubled points joined so it is closed. */
export function meshForm(g: THREE.BufferGeometry): { mesh: { points: number[]; faces: number[] } } {
  const p = g.attributes.position!; const at = new Map<string, number>(); const points: number[] = []; const of = new Uint32Array(p.count); for (let i = 0; i < p.count; i++) { const k = [p.getX(i), p.getY(i), p.getZ(i)]; const key = k.map((v) => Math.round(v * 1e5)).join(); let j = at.get(key); if (j === undefined) { j = points.length / 3; at.set(key, j); points.push(...k); } of[i] = j; } const n = g.index ? g.index.count : p.count; const faces: number[] = []; for (let i = 0; i < n; i += 3) { const [a, b, c] = [0, 1, 2].map((k) => of[g.index ? g.index.getX(i + k) : i + k]!) as [number, number, number]; if (a !== b && b !== c && a !== c) faces.push(a, b, c); } return { mesh: { points, faces } };
}
