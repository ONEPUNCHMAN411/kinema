/**
 * The film renderer: traces light through a three.js scene on the graphics card (WebGPU compute).
 *
 * It reads ordinary meshes, instances, skinned figures, standard and physical materials, lights and an
 * environment, plus Kinema's liquids, drops, smoke and fire, and follows light through all of them: bent by
 * water and glass, coloured by depth, scattered in smoke, thrown by flames, focused into caustics by a photon
 * pass. Use it through <FilmCanvas>. Raster-only materials (ShaderMaterial) are left out, with a note.
 */
import * as THREE from 'three';
import { bentSun, type SunUnder } from './caustics.ts';
import { Growers, type Tree } from './growers.ts';
import { simCore, type DampMap } from '../sim.ts';
import type { GPU, GPUBindGroup, GPUBindGroupEntry, GPUBindGroupLayout, GPUBindGroupLayoutEntry, GPUBuffer, GPUBufferBindingType, GPUComputePipeline, GPUDevice, GPUTexture, GPUTextureFormat, GPUTextureSampleType } from './gpu.ts';
import { FILM_WGSL } from './shader.ts';
import { subdivide } from '../geo.ts';
import { raise } from './raise.ts';
import { Denoiser } from './denoise.ts';
import type { Keep } from './packet.ts';
import { ASKED, Pages, TABLE } from './pages.ts';
import { DENOISE_WEIGHTS } from './denoiseWeights.ts';

/** What an object may say about itself in `userData.film`; `false` leaves it out. */
export interface FilmHint {
  /** Attribute with the speed of each point, metres a second, and how far the stored points lie behind. */
  velocity?: string; ahead?: () => number;
  /** Walls without thickness: a tumbler, a window, a soap bubble. */
  thin?: boolean;
  /** Which of two things that fill the same place wins, the higher one. Glass 5, liquids 1, air bubbles 10. */
  rank?: number;
  /** Light turned aside in the material, per metre, and the share that survives each turn. */
  scatter?: number; milk?: THREE.Color;
  /** Drops: centres, speeds, radii and kind (0 water drop, 1 foam bubble, 2 bubble of air in the liquid). */
  drops?: () => { centres: Float32Array; speeds: Float32Array; radii: Float32Array; kinds: Uint8Array | Float32Array; version: number } | null;
  /** Solid grains: sand, snow, gravel. Balls of the object's own material; `tones` is how much their shades differ, 0 to 1. */
  balls?: () => { centres: Float32Array; speeds: Float32Array; radii: Float32Array; tones: number; version: number } | null;
  /** Hair: `per` points for every strand, one after the other, the thickness of each strand, how its shade differs and whether it is grey. */
  strands?: () => { points: Float32Array; per: number; thick: Float32Array; shade?: Float32Array; version: number } | null;
  /** Rounds the mesh so many times before it is drawn; edges sharper than `edge` degrees stay. */
  finer?: number; edge?: number;
  /** Real height from a picture (the material's displacementMap when not given): metres from black to white, on a mesh cut to `detail` metres. */
  height?: { map?: THREE.Texture; by: number; mid?: number; detail?: number };
  /** A mesh made for the place it is seen from: cut fine near by, coarse far off. Called for every picture, so keep what still holds. */
  shape?: (eye: { at: THREE.Vector3; pixel: number; cone?: THREE.Frustum } | null) => THREE.BufferGeometry;
  /** How far light wanders under the surface, metres, for red, green and blue: skin, wax, marble, milk. */
  under?: [number, number, number];
  /** Water with the camera in or over it: whether the eye is inside, how much its haze scatters per metre, and the sun under its waves. */
  pool?: (eye: { at: THREE.Vector3; pixel: number } | null, sun: THREE.Vector3 | null) => { inside: boolean; haze?: number; light?: SunUnder | null } | null;
  /** Leaves, paper, thin cloth: the share of light that goes through, against the colour it throws back. */
  through?: [number, number, number];
  /** Something else to draw in its place; it stands where this stands. */
  instead?: () => THREE.Object3D;
  /** Smoke and fire. */
  gas?: () => GasData | null;
  /** Seen by the camera only. Shadows and bounced light use something simpler that is `hidden`: leaves cost a tenth that way. */
  direct?: boolean;
  /** Not seen by the camera directly, but there for light. */
  hidden?: boolean;
  /** Size of a lamp in metres, or half the angle of a sun in radians. */
  radius?: number;
  /** Stands for something in real footage, a floor or a wall: only the shadow that falls on it is drawn, and it still throws light back at things. */
  catcher?: boolean;
}
export interface GasData { version: number; n: [number, number, number]; smoke: Uint8Array; fire: Uint8Array | null; low: THREE.Vector3; size: THREE.Vector3; thick: number; albedo: THREE.Color; glow: number; hotter: number; smokeTop: number; flameTop: number; /** How much light keeps its way when a droplet turns it, 0 to 0.95; left out, that of smoke. */ forward?: number; /** Small billows cut out of the rim: a pattern that repeats, two numbers a cell, how often it repeats along each side, and how deep it cuts. */ rim?: { n: number; data: Uint8Array; times: [number, number, number]; deep: number } }
export interface FilmLens { aperture: number; focus: number; blades?: number; squeeze?: number; catEye?: number; /** How much the lens bends straight lines: `k1` of a camera from `kin footage camera`. */ bend?: number }
/** What a picture is made of besides its light. */
export interface FilmLayers {
  /** Light by what the eye met first: thrown back evenly, mirrored, through glass, in smoke, glowing. Three numbers a pixel; they add up to the picture. */
  kinds?: Record<'diffuse' | 'specular' | 'through' | 'volume' | 'emission', Float32Array>;
  /** How far the mean light of a pixel may still be off (one standard deviation of its brightness). */
  noise?: Float32Array;
  /** Light by lamp: `ambient`, `glow`, and each light's `userData.kinemaGroup`, else `rest`. They add up to the picture. */
  groups?: Record<string, Float32Array>;
  /** The shadow caught by `catcher` things: how much light is left, and in what share of the pixel. */
  shade?: Float32Array;
  /** Light that new lamps throw on `catcher` things. It is in the picture too, and lies over the footage instead of hiding it. */
  cast?: Float32Array;
  /** Pixels to the next frame, x right and y up, and the distance along the view. */
  motion?: Float32Array;
  /** Names seen in a pixel and their share, most often first: six pairs. */
  names?: { ids: Float32Array; counts: Float32Array };
  /** Light by distance: how many places each pixel has, then nearest, farthest, cover and colour of each, front to back. */
  deep?: { counts: Uint8Array; samples: Float32Array };
}
export interface FilmPicture { width: number; height: number; light: Float32Array; albedo: Float32Array; normal: Float32Array; samples: number; layers: FilmLayers }
export interface FilmWants { kinds?: boolean; groups?: boolean; motion?: boolean; names?: (o: THREE.Object3D) => number; /** Places a pixel has for depth, 2 to 16. */ deep?: number; /** Nothing behind the scene: where it is open, the picture is see-through. */ open?: boolean }
/** Where everything is on the next frame, for the movement layer. */
export interface FilmNext { models: Map<THREE.Object3D, THREE.Matrix4>; copies: Map<THREE.Object3D, Float32Array>; view: THREE.Matrix4; seconds: number }
export function nextOf(scene: THREE.Scene, camera: THREE.Camera, seconds: number): FilmNext { scene.updateMatrixWorld(true); camera.updateMatrixWorld(true); const models = new Map<THREE.Object3D, THREE.Matrix4>(); const copies = new Map<THREE.Object3D, Float32Array>(); scene.traverse((o) => { models.set(o, o.matrixWorld.clone()); const im = o as THREE.InstancedMesh; if (im.isInstancedMesh) copies.set(o, Float32Array.from(im.instanceMatrix.array)); }); return { models, copies, view: new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, new THREE.Matrix4().copy(camera.matrixWorld).invert()), seconds }; }

interface Blas { nodes: Uint32Array; tris: Float32Array; attrs: Uint32Array; motion: Uint32Array | null; /** Colour of each corner, when the material asks for it. */ colors?: Uint32Array | null; kind: number; count: number; box: THREE.Box3; key: string; points: Float32Array | null; at: { node: number; tri: number; attr: number; motion: number; color?: number } }
interface Placed { blas: Blas; matrix: THREE.Matrix4; mat: number; flags: number; tint: THREE.Color; glow: number; of?: THREE.Object3D; copy?: number }

const f32 = new Float32Array(1); const u32 = new Uint32Array(f32.buffer);
const half = (v: number) => { f32[0] = v; const x = u32[0]!; const s = (x >>> 16) & 0x8000; let e = ((x >>> 23) & 255) - 112; const m = x & 0x7fffff; if (e <= 0) { if (e < -10) return s; return s | ((m | 0x800000) >> (14 - e)); } if (e > 30) return s | 0x7bff; return s | (e << 10) | (m >> 13); };
const packOct = (x: number, y: number, z: number) => { const l = Math.abs(x) + Math.abs(y) + Math.abs(z) || 1; let a = x / l; let b = y / l; if (z < 0) { const c = (1 - Math.abs(b)) * (a >= 0 ? 1 : -1); b = (1 - Math.abs(a)) * (b >= 0 ? 1 : -1); a = c; } const q = (v: number) => Math.round(Math.max(-1, Math.min(1, v)) * 32767) & 0xffff; return (q(a) | (q(b) << 16)) >>> 0; };
const lum = (c: THREE.Color) => 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
/** Light of a glowing body at 610 nm against one at 1800 K. */
const shine = (k: number) => Math.exp(-23586.9 * (1 / Math.max(600, k) - 1 / 1800));

/** Points of a figure in its pose: face shapes first, then bones. */
export function posed(mesh: THREE.Mesh, out: Float32Array) {
  const g = mesh.geometry; const pos = g.attributes.position as THREE.BufferAttribute; const n = pos.count; for (let i = 0; i < n; i++) { out[i * 3] = pos.getX(i); out[i * 3 + 1] = pos.getY(i); out[i * 3 + 2] = pos.getZ(i); }
  const shapes = g.morphAttributes.position; const inf = mesh.morphTargetInfluences; if (shapes && inf) shapes.forEach((a, k) => { const w = inf[k] ?? 0; if (w === 0) return; const v = (a as THREE.BufferAttribute).array; const plain = v instanceof Float32Array && v.length === n * 3; for (let i = 0; i < n; i++) { const [x, y, z] = plain ? [v[i * 3]!, v[i * 3 + 1]!, v[i * 3 + 2]!] : [a.getX(i), a.getY(i), a.getZ(i)]; if (!g.morphTargetsRelative) { out[i * 3]! += w * (x - pos.getX(i)); out[i * 3 + 1]! += w * (y - pos.getY(i)); out[i * 3 + 2]! += w * (z - pos.getZ(i)); } else { out[i * 3]! += w * x; out[i * 3 + 1]! += w * y; out[i * 3 + 2]! += w * z; } } });
  const s = mesh as THREE.SkinnedMesh; if (!s.isSkinnedMesh) return; s.skeleton.update(); const b = s.skeleton.boneMatrices as Float32Array; const [ji, jw] = [g.attributes.skinIndex!, g.attributes.skinWeight!]; const [bm, bi] = [s.bindMatrix.elements, s.bindMatrixInverse.elements];
  for (let i = 0; i < n; i++) { const [x0, y0, z0] = [out[i * 3]!, out[i * 3 + 1]!, out[i * 3 + 2]!]; const x = bm[0]! * x0 + bm[4]! * y0 + bm[8]! * z0 + bm[12]!; const y = bm[1]! * x0 + bm[5]! * y0 + bm[9]! * z0 + bm[13]!; const z = bm[2]! * x0 + bm[6]! * y0 + bm[10]! * z0 + bm[14]!; let [px, py, pz] = [0, 0, 0]; for (let k = 0; k < 4; k++) { const w = jw.getComponent(i, k); if (w === 0) continue; const o = ji.getComponent(i, k) * 16; px += w * (b[o]! * x + b[o + 4]! * y + b[o + 8]! * z + b[o + 12]!); py += w * (b[o + 1]! * x + b[o + 5]! * y + b[o + 9]! * z + b[o + 13]!); pz += w * (b[o + 2]! * x + b[o + 6]! * y + b[o + 10]! * z + b[o + 14]!); } out[i * 3] = bi[0]! * px + bi[4]! * py + bi[8]! * pz + bi[12]!; out[i * 3 + 1] = bi[1]! * px + bi[5]! * py + bi[9]! * pz + bi[13]!; out[i * 3 + 2] = bi[2]! * px + bi[6]! * py + bi[10]! * pz + bi[14]!; }
}
/** Smooth normals of points and faces; `same` names points that count as one. */
export function turned(p: Float32Array, f: Uint32Array, same: Uint32Array | null): Float32Array {
  const n = new Float32Array(p.length); for (let i = 0; i < f.length; i += 3) { const [a, b, c] = [f[i]! * 3, f[i + 1]! * 3, f[i + 2]! * 3]; const [ux, uy, uz, vx, vy, vz] = [p[b]! - p[a]!, p[b + 1]! - p[a + 1]!, p[b + 2]! - p[a + 2]!, p[c]! - p[a]!, p[c + 1]! - p[a + 1]!, p[c + 2]! - p[a + 2]!]; const x = uy * vz - uz * vy; const y = uz * vx - ux * vz; const z = ux * vy - uy * vx; for (let k = 0; k < 3; k++) { const q = (same ? same[f[i + k]!]! : f[i + k]!) * 3; n[q]! += x; n[q + 1]! += y; n[q + 2]! += z; } }
  if (same) for (let i = 0; i < same.length; i++) { const q = same[i]! * 3; if (q !== i * 3) { n[i * 3] = n[q]!; n[i * 3 + 1] = n[q + 1]!; n[i * 3 + 2] = n[q + 2]!; } } for (let i = 0; i < n.length; i += 3) { const l = Math.hypot(n[i]!, n[i + 1]!, n[i + 2]!) || 1; n[i]! /= l; n[i + 1]! /= l; n[i + 2]! /= l; } return n;
}

/** Share of light a mirror of a given roughness returns when only one bounce between its bumps is counted: 16 angles by 16 roughnesses. */
const KEPT = (() => {
  const out = new Float32Array(256); const L = (c: number, a: number) => 0.5 * (Math.sqrt(1 + a * a * Math.max(0, 1 / (c * c) - 1)) - 1); const n = 24;
  for (let j = 0; j < 16; j++) for (let i = 0; i < 16; i++) { const a = Math.max((j / 15) ** 2, 0.0009); const c = Math.max(i / 15, 0.02); const v = [Math.sqrt(1 - c * c), 0, c] as const; let sum = 0;
    for (let p = 0; p < n; p++) for (let q = 0; q < n; q++) { const w = [a * v[0], 0, v[2]]; const l = Math.hypot(...w); const phi = (2 * Math.PI * (p + 0.5)) / n; const z = (1 - (q + 0.5) / n) * (1 + w[2]! / l) - w[2]! / l; const s = Math.sqrt(Math.max(0, 1 - z * z)); let h = [a * (s * Math.cos(phi) + w[0]! / l), a * s * Math.sin(phi), Math.max(0, z + w[2]! / l)]; const m = Math.hypot(...h); h = h.map((x) => x / m); const d = v[0] * h[0]! + v[2] * h[2]!; const oz = 2 * d * h[2]! - v[2]; if (oz > 0) sum += (1 + L(c, a)) / (1 + L(c, a) + L(oz, a)); }
    out[j * 16 + i] = Math.max(0.2, sum / (n * n)); }
  return out;
})();

/** Share of light from above that water throws back. */
const fresnelTop = (c: number): number => { const t = Math.sqrt(1 - (1 - c * c) / 1.777); const a = (c - 1.333 * t) / (c + 1.333 * t); const b = (1.333 * c - t) / (1.333 * c + t); return (a * a + b * b) / 2; };
export class FilmTracer {
  private core!: Awaited<ReturnType<typeof simCore>>; private device!: GPUDevice; private layout!: GPUBindGroupLayout; private pipes!: Record<'eye' | 'wipe' | 'shoot', GPUComputePipeline>;
  private buffers: Partial<Record<string, GPUBuffer>> = {}; private textures: Record<string, GPUTexture> = {}; private bind: GPUBindGroup | null = null; private uniform = new ArrayBuffer(608); private trees = new Map<string, Blas>(); private laid = ''; private pages!: Pages; private pagesAt = -1; private gasKey = ''; private envKey = ''; private envCdf = new Float32Array(0); private envSize: [number, number] = [0, 0]; private lost: string | null = null; readonly notes = new Set<string>(); private seedOf = 0;
  width = 0; height = 0; samples = 0;

  static async create(): Promise<FilmTracer> {
    const g = (navigator as Navigator & { gpu?: GPU }).gpu; const a = g ? await g.requestAdapter({ powerPreference: 'high-performance' }) : null;
    if (!a) throw new Error('the film renderer needs WebGPU, and this browser offers none. Use Chrome 113 or newer');
    const t = new FilmTracer(); t.core = await simCore(); const l = a.limits; t.room = Math.min(l.maxBufferSize!, l.maxStorageBufferBindingSize!) - 4096;
    t.device = await a.requestDevice({ requiredLimits: { maxBufferSize: l.maxBufferSize!, maxStorageBufferBindingSize: l.maxStorageBufferBindingSize!, maxTextureDimension3D: l.maxTextureDimension3D! } });
    t.device.lost.then((i) => { t.lost = i.message || i.reason; }).catch(() => {}); t.device.onuncapturederror = (e) => { t.lost ??= e.error.message; };
    const V = 4; const buf = (binding: number, type: GPUBufferBindingType): GPUBindGroupLayoutEntry => ({ binding, visibility: V, buffer: { type } }); const vol = (binding: number, sampleType: GPUTextureSampleType = 'float'): GPUBindGroupLayoutEntry => ({ binding, visibility: V, texture: { sampleType, viewDimension: '3d' } });
    t.layout = t.device.createBindGroupLayout({ entries: [buf(0, 'uniform'), ...[1, 2, 3, 4, 5].map((i) => buf(i, 'read-only-storage')), ...[6, 7, 8].map((i) => buf(i, 'storage')), { binding: 9, visibility: V, texture: { sampleType: 'unfilterable-float' } }, { binding: 10, visibility: V, texture: { viewDimension: '2d-array' } }, { binding: 12, visibility: V, sampler: {} }, vol(13), vol(14), vol(15, 'unfilterable-float'), vol(16), vol(17), vol(18, 'unfilterable-float'), vol(20)] });
    const module = t.device.createShaderModule({ code: FILM_WGSL }); const bad = (await module.getCompilationInfo()).messages.filter((m) => m.type === 'error'); if (bad.length) throw new Error(`film shader: ${bad.slice(0, 4).map((m) => `${m.lineNum}:${m.linePos} ${m.message}`).join('; ')}`);
    const layout = t.device.createPipelineLayout({ bindGroupLayouts: [t.layout] }); const make = (entryPoint: string) => t.device.createComputePipelineAsync({ layout, compute: { module, entryPoint } }); const [eye, wipe, shoot] = await Promise.all([make('eye'), make('wipe'), make('shoot')]); t.pipes = { eye: eye!, wipe: wipe!, shoot: shoot! };
    t.buffer('u', 608, 0x48); t.buffer('heads', (1048576 + TABLE + ASKED) * 4, 0x8c); t.pages = new Pages(t.device, 1024, l.maxTextureArrayLayers ?? 256); t.buffer('photons', 64, 0x80); t.volume('caus', [1, 1, 1], 'r8unorm', new Uint8Array(1)); for (const n of ['smoke0', 'fire0', 'most0', 'smoke1', 'fire1', 'most1']) t.volume(n, [1, 1, 1], n.startsWith('smoke') ? 'r8unorm' : n.startsWith('fire') ? 'rg8unorm' : 'r32float', new Uint8Array(4)); t.setEnv(null, 1); return t;
  }

  private buffer(name: string, size: number, usage: number): GPUBuffer { const s = Math.max(16, Math.ceil(size / 16) * 16); const old = this.buffers[name]; if (old && old.size >= s) return old; old?.destroy(); this.bind = null; return (this.buffers[name] = this.device.createBuffer({ size: old ? Math.ceil((s * 1.2) / 16) * 16 : s, usage })); }
  private turns: Record<string, number> = {}; private put(name: string, v: ArrayBufferView, at = 0) { this.turns[name] = (this.turns[name] ?? 0) + 1; const began = performance.now(); this.send(name, v, at); this.spent.send += performance.now() - began; }
  private send(name: string, v: ArrayBufferView, at: number) { const b = this.buffer(name, at + v.byteLength, 0x8c); this.device.queue.writeBuffer(b, at, v.buffer as ArrayBuffer, v.byteOffset, v.byteLength); }
  private volume(name: string, n: [number, number, number], format: GPUTextureFormat, data: Uint8Array | Float32Array) {
    this.solid[name] = { n, format, data };
    this.textures[name]?.destroy(); const t = this.device.createTexture({ size: n, dimension: '3d', format, usage: 6 }); const b = format === 'r8unorm' ? 1 : format === 'rg8unorm' ? 2 : 4; this.device.queue.writeTexture({ texture: t }, data, { bytesPerRow: n[0] * b, rowsPerImage: n[1] }, n); this.textures[name] = t; this.bind = null;
  }

  /** Light from all around: rows from the top down, RGBA floats. */
  setEnv(env: { width: number; height: number; data: Float32Array } | null, _strength: number) {
    const e = env ?? { width: 1, height: 1, data: new Float32Array(4) }; this.around = e; const [w, h] = [e.width, e.height]; this.textures.env?.destroy(); const t = this.device.createTexture({ size: [w, h], format: 'rgba32float', usage: 6 }); this.device.queue.writeTexture({ texture: t }, e.data, { bytesPerRow: w * 16 }, [w, h]); this.textures.env = t; this.bind = null;
    this.envSize = env ? [w, h] : [0, 0]; const cdf = new Float32Array(env ? h + 1 + h * (w + 1) : 0); this.envCdf = cdf; if (!env) return; let total = 0; const rows = new Float64Array(h);
    for (let y = 0; y < h; y++) { const s = Math.sin(((y + 0.5) / h) * Math.PI); let sum = 0; const at = h + 1 + y * (w + 1); const row = new Float64Array(w); for (let x = 0; x < w; x++) { const i = (y * w + x) * 4; const v = Math.max(1e-6, 0.2126 * e.data[i]! + 0.7152 * e.data[i + 1]! + 0.0722 * e.data[i + 2]!); row[x] = v; sum += v; } let a = 0; for (let x = 0; x < w; x++) { cdf[at + x] = a / sum; a += row[x]!; } cdf[at + w] = 1; rows[y] = sum * s; total += sum * s; }
    let a = 0; for (let y = 0; y < h; y++) { cdf[y] = a / total; a += rows[y]!; } cdf[h] = 1;
  }

  private hold(a: Float32Array | Uint32Array): [number, number] { const p = (this.core as unknown as { sim_hold(n: number): number }).sim_hold(a.byteLength); (a instanceof Float32Array ? new Float32Array(this.core.memory.buffer, p, a.length) : new Uint32Array(this.core.memory.buffer, p, a.length)).set(a as never); return [p, a.byteLength]; }
  /** Milliseconds the last scene took: cutting surfaces to size, search trees, sending to the card. */
  spent = { cut: 0, trees: 0, send: 0, all: 0 };
  private tree(kind: 'faces' | 'boxes', a: Float32Array, faces?: Uint32Array, v?: Float32Array, time = 0, leaf = 4): Tree { const began = performance.now(); try { return this.grow(kind, a, faces, v, time, leaf); } finally { this.spent.trees += performance.now() - began; } }
  private collect: Array<{ key: string; p: Float32Array; f: Uint32Array }> | null = null; private grown = new Map<string, Tree>(); private growers: Promise<Growers | null> | null = null; private readonly blank: Blas = { nodes: new Uint32Array(8), tris: new Float32Array(0), attrs: new Uint32Array(0), motion: null, colors: null, kind: 0, count: 0, box: new THREE.Box3(), key: 'blank', points: null, at: { node: 0, tri: 0, attr: 0, motion: 0 } };
  /** Grows the trees of large meshes on all cores; `sync` with the same scene then finds them ready. */
  async warm(scene: THREE.Scene, shutter: number, textureSize?: number): Promise<void> {
    const jobs: NonNullable<typeof this.collect> = []; this.collect = jobs; try { this.sync(scene, shutter, textureSize); } finally { this.collect = null; } if (!jobs.length) return; const began = performance.now(); const g = await (this.growers ??= Growers.create()); if (!g) return;
    this.grown.clear(); const once = new Map(jobs.map((j) => [j.key, j])); await Promise.all([...once.values()].map(async (j) => { this.grown.set(j.key, await g.grow(j.p, j.f)); })); this.spent.trees += performance.now() - began;
  }
  private grow(kind: 'faces' | 'boxes', a: Float32Array, faces?: Uint32Array, v?: Float32Array, time = 0, leaf = 4): Tree {
    const c = this.core as unknown as { sim_drop(p: number, n: number): void; tree_faces(p: number, n: number, f: number, m: number, v: number, t: number, leaf: number): number; tree_boxes(p: number, n: number, leaf: number): number; sim_out(): number }; const held: Array<[number, number]> = []; const h = (x: Float32Array | Uint32Array) => { const r = this.hold(x); held.push(r); return r[0]; };
    if (kind === 'faces') { const [p, f, q] = [h(a), h(faces!), v ? h(v) : 0]; c.tree_faces(p, a.length / 3, f, faces!.length / 3, q, time, leaf); } else c.tree_boxes(h(a), a.length / 6, leaf); for (const [p, n] of held) c.sim_drop(p, n);
    const at = c.sim_out(); const m = this.core.memory.buffer; const n = new DataView(m).getUint32(at, true); const raw = new Uint8Array(m); return { nodes: new Uint32Array(raw.slice(at + 4, at + 4 + n * 32).buffer), order: new Uint32Array(raw.slice(at + 4 + n * 32, at + this.core.sim_out_len()).buffer) };
  }

  private shaped = new Map<string, { g: THREE.BufferGeometry; eye: THREE.Vector3 | null }>();
  /** Where the picture is taken from and how wide a pixel is one unit away: relief is cut only as fine as it shows. */
  air: [number, number, number, number] = [0, 0, 0, 0];
  eye: { at: THREE.Vector3; pixel: number; cone?: THREE.Frustum } | null = null;
  /** The mesh as it is drawn: rounder, and raised by its height picture. */
  private made(mesh: THREE.Mesh, h: FilmHint): THREE.BufferGeometry { if (h.shape) { const a = performance.now(); const g = h.shape(this.eye); this.spent.cut += performance.now() - a; return g; } const m = mesh.material as THREE.MeshStandardMaterial; const by = h.height?.by ?? (m.displacementMap ? m.displacementScale : 0); const map = h.height?.map ?? m.displacementMap ?? null; const lift = by !== 0 && map !== null; const g = mesh.geometry; if ((!h.finer && !lift) || (mesh as THREE.SkinnedMesh).isSkinnedMesh) return g; const s = new THREE.Vector3().setFromMatrixScale(mesh.matrixWorld); const k = `${g.uuid}:${(g.attributes.position as THREE.BufferAttribute).version}:${h.finer ?? 0}:${lift ? `${map!.uuid}:${map!.version}:${by}:${map!.repeat.toArray()}:${map!.offset.toArray()}:${h.height?.detail ?? ''}:${h.height?.mid ?? ''}:${s.x.toFixed(3)}` : ''}`; const box = lift && this.eye ? (g.boundingBox ?? (g.computeBoundingBox(), g.boundingBox!)) : null; const eye = box ? this.eye!.at.clone().applyMatrix4(mesh.matrixWorld.clone().invert()) : null; const old = this.shaped.get(k); if (old && (!eye || !old.eye || old.eye.distanceTo(eye) <= 0.15 * box!.distanceToPoint(eye))) return old.g; let o: THREE.BufferGeometry; { o = h.finer ? subdivide(g, h.finer, h.edge ?? 40) : g; if (lift) { const { geometry, notes } = raise(o, map!, by / (s.x || 1), { mid: h.height?.mid ?? -(m.displacementBias || 0) / (by || 1), detail: (h.height?.detail ?? 0) / (s.x || 1), eye: eye ? { at: eye, fine: this.eye!.pixel * 1.6 } : undefined }); o = geometry; for (const n of notes) this.notes.add(`${mesh.name || 'a mesh'}: ${n}`); } if (this.shaped.size > 60) { const f = this.shaped.keys().next().value!; this.shaped.delete(f); } this.shaped.set(k, { g: o, eye }); } return o; }
  private faces(mesh: THREE.Mesh, hint: FilmHint, shutter: number): Blas | null {
    const g = this.made(mesh, hint); const last = hint.velocity && this.again ? this.lastOf.get(mesh.uuid) : undefined; if (last) return last; const pos = g.attributes.position; if (!pos || pos.count === 0) return null; const skin = (mesh as THREE.SkinnedMesh).isSkinnedMesh || (g.morphAttributes.position?.length ?? 0) > 0; const ahead = hint.velocity ? hint.ahead?.() ?? 0 : 0;
    const ver = (a?: THREE.BufferAttribute | THREE.InterleavedBufferAttribute | null) => (a ? (a as THREE.BufferAttribute).version ?? 0 : 0); const key = `${g.uuid}:${ver(pos as THREE.BufferAttribute)}:${ver(g.index)}:${ver(g.attributes.color)}:${hint.velocity ? `${ahead.toFixed(6)}:${shutter.toFixed(5)}` : ''}:${skin ? this.poseOf(mesh) : ''}`; const old = this.trees.get(key); if (old) return old; const mine = hint.velocity ? mesh.uuid : '';
    const n = pos.count; let p = new Float32Array(n * 3); const vel = hint.velocity ? g.attributes[hint.velocity] : undefined; const v = vel ? (vel.array as Float32Array) : null;
    if (skin) posed(mesh, p); else if ((pos as THREE.BufferAttribute).array instanceof Float32Array && !(pos as THREE.InterleavedBufferAttribute).isInterleavedBufferAttribute) p.set((pos as THREE.BufferAttribute).array.subarray(0, n * 3) as Float32Array); else for (let i = 0; i < n; i++) p.set([pos.getX(i), pos.getY(i), pos.getZ(i)], i * 3);
    if (v && ahead) for (let i = 0; i < n * 3; i++) p[i] = p[i]! + v[i]! * ahead; let f: Uint32Array; const range = g.drawRange; if (g.index) f = Uint32Array.from(g.index.array); else { f = new Uint32Array(n - (n % 3)); for (let i = 0; i < f.length; i++) f[i] = i; } if (range.count !== Infinity) f = f.slice(range.start, range.start + range.count); if (f.length < 3) return null;
    let nrm = g.attributes.normal; if (!nrm || skin) nrm = new THREE.BufferAttribute(turned(p, f, skin && nrm ? this.weld(g) : null), 3); const uv = g.attributes.uv; const paint = (Array.isArray(mesh.material) ? mesh.material[0] : mesh.material as THREE.Material | undefined)?.vertexColors ? g.attributes.color : undefined; const byte = (x: number) => Math.round(255 * Math.sqrt(Math.min(1, Math.max(0, x)))); const col = paint ? Uint32Array.from({ length: n }, (_, i) => (byte(paint.getX(i)) | (byte(paint.getY(i)) << 8) | (byte(paint.getZ(i)) << 16) | (255 << 24)) >>> 0) : null; if (this.collect && !v && f.length > 45_000) { this.collect.push({ key, p, f }); return this.blank; }
    const t = this.grown.get(key) ?? this.tree('faces', p, f, v ?? undefined, shutter); this.grown.delete(key); const m = t.order.length; const tris = new Float32Array(m * 12); const attrs = new Uint32Array(m * 6); const motion = v ? new Float32Array(m * 9) : null; const colors = col ? new Uint32Array(m * 3) : null; const oct = new Uint32Array(n); for (let i = 0; i < n; i++) oct[i] = packOct(nrm.getX(i), nrm.getY(i), nrm.getZ(i)); const uvs = new Uint32Array(n); if (uv) for (let i = 0; i < n; i++) uvs[i] = (half(uv.getX(i)) | (half(uv.getY(i)) << 16)) >>> 0;
    const box = new THREE.Box3(); box.min.fromArray(new Float32Array(t.nodes.buffer, 0, 3)); box.max.fromArray(new Float32Array(t.nodes.buffer, 16, 3));
    for (let i = 0; i < m; i++) { const j = t.order[i]! * 3; const [a, b, c] = [f[j]! * 3, f[j + 1]! * 3, f[j + 2]! * 3]; const o = i * 12; for (let k = 0; k < 3; k++) { tris[o + k] = p[a + k]!; tris[o + 4 + k] = p[b + k]! - p[a + k]!; tris[o + 8 + k] = p[c + k]! - p[a + k]!; if (motion) { motion[i * 9 + k] = v![a + k]!; motion[i * 9 + 3 + k] = v![b + k]!; motion[i * 9 + 6 + k] = v![c + k]!; } } const q = i * 6; attrs[q] = oct[a / 3]!; attrs[q + 1] = oct[b / 3]!; attrs[q + 2] = oct[c / 3]!; attrs[q + 3] = uvs[a / 3]!; attrs[q + 4] = uvs[b / 3]!; attrs[q + 5] = uvs[c / 3]!; if (colors) { colors[i * 3] = col![a / 3]!; colors[i * 3 + 1] = col![b / 3]!; colors[i * 3 + 2] = col![c / 3]!; } }
    return this.keep({ nodes: t.nodes, tris, attrs, motion: motion ? new Uint32Array(motion.buffer) : null, colors, kind: 0, count: m, box, key, points: null, at: { node: 0, tri: 0, attr: 0, motion: 0 } }, mine);
  }
  private drops(uuid: string, d: NonNullable<ReturnType<NonNullable<FilmHint['drops']>>>, slice: [number, number]): Blas {
    // Boxes only as long as a drop flies in this slice of the exposure: fast spray would else be one tangle.
    const [t0, t1] = slice; const key = `${uuid}:${d.version}:${t0.toFixed(6)}:${t1.toFixed(6)}`; const old = this.trees.get(key); if (old) return old; const n = d.radii.length; const b = new Float32Array(n * 6);
    for (let i = 0; i < n; i++) for (let k = 0; k < 3; k++) { const [c, r, v] = [d.centres[i * 3 + k]!, d.radii[i]!, d.speeds[i * 3 + k]!]; b[i * 6 + k] = c - r + Math.min(v * t0, v * t1); b[i * 6 + 3 + k] = c + r + Math.max(v * t0, v * t1); }
    const t = this.tree('boxes', b); const tris = new Float32Array(n * 8); for (let i = 0; i < n; i++) { const j = t.order[i]!; tris.set([d.centres[j * 3]!, d.centres[j * 3 + 1]!, d.centres[j * 3 + 2]!, d.radii[j]!, d.speeds[j * 3]!, d.speeds[j * 3 + 1]!, d.speeds[j * 3 + 2]!, d.kinds[j]!], i * 8); }
    const box = new THREE.Box3(); box.min.fromArray(new Float32Array(t.nodes.buffer, 0, 3)); box.max.fromArray(new Float32Array(t.nodes.buffer, 16, 3)); return this.keep({ nodes: t.nodes, tris, attrs: new Uint32Array(0), motion: null, kind: 1, count: n, box, key, points: null, at: { node: 0, tri: 0, attr: 0, motion: 0 } }, uuid);
  }
  private hairs(uuid: string, d: NonNullable<ReturnType<NonNullable<FilmHint['strands']>>>): Blas {
    const key = `${uuid}:s${d.version}`; const old = this.trees.get(key); if (old) return old; const { points: p, per } = d; const n = d.thick.length; const m = n * (per - 1); const b = new Float32Array(m * 6); const r = (i: number, k: number) => 0.5 * d.thick[i]! * (1 - 0.65 * Math.max(0, (k / (per - 1) - 0.55) / 0.45));
    for (let i = 0, s = 0; i < n; i++) for (let k = 0; k < per - 1; k++, s++) { const j = (i * per + k) * 3; const [q, w] = [r(i, k), r(i, k + 1)]; for (let e = 0; e < 3; e++) { const [a, c] = [p[j + e]!, p[j + 3 + e]!]; b[s * 6 + e] = Math.min(a - q, c - w); b[s * 6 + 3 + e] = Math.max(a + q, c + w); } }
    const t = this.tree('boxes', b); const tris = new Float32Array(m * 8); const attrs = new Uint32Array(m); for (let s = 0; s < m; s++) { const g = t.order[s]!; const i = Math.floor(g / (per - 1)); const k = g - i * (per - 1); const j = (i * per + k) * 3; tris[s * 8] = p[j]!; tris[s * 8 + 1] = p[j + 1]!; tris[s * 8 + 2] = p[j + 2]!; tris[s * 8 + 3] = r(i, k); tris[s * 8 + 4] = p[j + 3]!; tris[s * 8 + 5] = p[j + 4]!; tris[s * 8 + 6] = p[j + 5]!; tris[s * 8 + 7] = r(i, k + 1); attrs[s] = (half(d.shade ? d.shade[i * 2]! : 0) | (half(d.shade ? d.shade[i * 2 + 1]! : 0) << 16)) >>> 0; }
    const box = new THREE.Box3(); box.min.fromArray(new Float32Array(t.nodes.buffer, 0, 3)); box.max.fromArray(new Float32Array(t.nodes.buffer, 16, 3)); return this.keep({ nodes: t.nodes, tris, attrs, motion: null, kind: 2, count: m, box, key, points: null, at: { node: 0, tri: 0, attr: 0, motion: 0 } }, uuid);
  }
  /** What a posed figure looks like now, as a number: the same pose needs no new tree. */
  private poseOf(mesh: THREE.Mesh): string { let h = 2166136261; const eat = (a: ArrayLike<number>) => { for (let i = 0; i < a.length; i++) { f32[0] = a[i]!; h = Math.imul(h ^ u32[0]!, 16777619); h ^= h >>> 13; } }; const s = mesh as THREE.SkinnedMesh; if (s.isSkinnedMesh) { s.skeleton.update(); eat(s.skeleton.boneMatrices as Float32Array); eat(s.bindMatrixInverse.elements); } if (mesh.morphTargetInfluences) eat(mesh.morphTargetInfluences); return (h >>> 0).toString(36); }
  /** Points that are one point split by a seam of the picture share a normal; those of a hard edge do not. */
  private weld(g: THREE.BufferGeometry): Uint32Array { let w = this.welds.get(g); if (w) return w; const [p, n] = [g.attributes.position!, g.attributes.normal!]; w = new Uint32Array(p.count); const seen = new Map<string, number>(); for (let i = 0; i < p.count; i++) { const k = `${Math.round(p.getX(i) * 1e5)},${Math.round(p.getY(i) * 1e5)},${Math.round(p.getZ(i) * 1e5)},${Math.round(n.getX(i) * 8)},${Math.round(n.getY(i) * 8)},${Math.round(n.getZ(i) * 8)}`; const o = seen.get(k); if (o === undefined) { seen.set(k, i); w[i] = i; } else w[i] = o; } this.welds.set(g, w); return w; }
  private keep(b: Blas, of = ''): Blas { this.trees.set(b.key, b); if (of) this.lastOf.set(of, b); return b; }

  private again = false; private lastOf = new Map<string, Blas>(); private welds = new WeakMap<THREE.BufferGeometry, Uint32Array>(); private ballsOf = new Map<string, NonNullable<ReturnType<NonNullable<FilmHint['balls']>>>>(); private shades = new Map<string, Float32Array>(); private dropsOf = new Map<string, NonNullable<ReturnType<NonNullable<FilmHint['drops']>>>>();
  /** Take in the scene as it stands. `shutter`: seconds the shutter is open to either side of the frame. */
  sync(scene: THREE.Scene, shutter: number, textureSize = 16384, again = false, slice: [number, number] = [-shutter, shutter]) {
    // Again: another moment of the same shutter. What moves by its own speeds is already in place for all of it.
    this.again = again;
    this.seedOf++; scene.updateMatrixWorld(true); const placed: Placed[] = []; const mats: number[] = []; const matOf = new Map<string, number>(); const lights: number[] = []; const gases: GasData[] = []; const smokes: THREE.Object3D[] = []; const bends = new THREE.Box3(); const used = new Set<string>(); const say = (s: string) => { this.notes.add(s); }; const black = new THREE.Color(0, 0, 0);
    const mapIndex = (t: THREE.Texture | null | undefined): number => (t && !this.collect ? this.pages.id(t, textureSize) : -1);
    const row = (o: { base?: THREE.Color; rough?: number; metal?: number; ior?: number; glass?: number; coat?: number; glow?: THREE.Color; coatRough?: number; absorb?: [number, number, number]; scatter?: number; maps?: [number, number, number, number]; uv?: [number, number, number, number]; milk?: THREE.Color; sheen?: number; thin?: number; rank?: number; bump?: number; cut?: number }) => { const b = o.base ?? new THREE.Color(1, 1, 1); const g = o.glow ?? black; const m = o.milk ?? b; mats.push(b.r, b.g, b.b, o.rough ?? 0, o.metal ?? 0, o.ior ?? 1.5, o.glass ?? 0, o.coat ?? 0, g.r, g.g, g.b, o.coatRough ?? 0, ...(o.absorb ?? [0, 0, 0]), o.scatter ?? 0, ...(o.maps ?? [-1, -1, -1, -1]), ...(o.uv ?? [1, 1, 0, 0]), m.r, m.g, m.b, o.sheen ?? 0, o.thin ?? 0, o.rank ?? 2, o.bump ?? 1, o.cut ?? -1); return mats.length / 32 - 1; };
    const absorbOf = (c: THREE.Color, d: number): [number, number, number] => (Number.isFinite(d) && d > 0 ? [c.r, c.g, c.b].map((v) => -Math.log(Math.max(1e-4, Math.min(1, v))) / d) as [number, number, number] : [0, 0, 0]);
    const material = (m: THREE.Material, h: FilmHint): number => {
      const key = `${m.uuid}:${h.thin ?? ''}:${h.rank ?? ''}:${h.under ?? ''}:${h.through ?? ''}`; const old = matOf.get(key); if (old !== undefined) return old; const p = m as THREE.MeshPhysicalMaterial & { emissiveMap?: THREE.Texture | null }; let id: number; const t = p.map ?? p.normalMap ?? p.roughnessMap ?? null; const uv: [number, number, number, number] = t ? [t.repeat.x, t.repeat.y, t.offset.x, t.offset.y] : [1, 1, 0, 0];
      if ((m as THREE.MeshBasicMaterial).isMeshBasicMaterial) { const e = p.color; id = row({ base: black, rough: 1, ior: 1, glow: e, maps: [-1, -1, -1, mapIndex(p.map)], uv, thin: m.side === THREE.DoubleSide ? 2 : 0 }); }
      else if ((m as THREE.MeshStandardMaterial).isMeshStandardMaterial || (m as THREE.MeshLambertMaterial).isMeshLambertMaterial || (m as THREE.MeshPhongMaterial).isMeshPhongMaterial) {
        const glass = (p.transmission ?? 0) > 0.5 || h.thin ? 1 : 0; const thin = h.thin || (glass && !(p.thickness > 0) && h.rank === undefined) ? 1 : 0; const glow = new THREE.Color().copy(p.emissive ?? black).multiplyScalar(p.emissiveIntensity ?? 1);
        id = row({ base: p.color, rough: p.roughness ?? 1, metal: p.metalness ?? 0, ior: p.ior ?? 1.5, glass, coat: p.clearcoat ?? 0, coatRough: p.clearcoatRoughness ?? 0, glow, absorb: h.through ? h.through : h.under ? h.under : glass && !thin ? absorbOf(p.attenuationColor ?? new THREE.Color(1, 1, 1), p.attenuationDistance ?? Infinity) : [0, 0, 0], scatter: h.scatter ?? 0, milk: h.milk ?? p.color, maps: [mapIndex(p.map), mapIndex(p.roughnessMap ?? p.metalnessMap), mapIndex(p.normalMap), mapIndex(p.emissiveMap)], uv, sheen: p.sheen ?? 0, thin: h.through ? 4 : h.under ? 3 : thin || (lum(glow) > 0 && m.side === THREE.DoubleSide ? 2 : 0), rank: h.rank ?? (glass ? 5 : 2), bump: p.normalScale?.x ?? 1, cut: m.alphaTest > 0 ? m.alphaTest : -1 });
      } else { say(`${m.type} has no film version; the object is left out`); id = -1; }
      matOf.set(key, id); return id;
    };
    const amb = { sky: new THREE.Color(0, 0, 0), ground: new THREE.Color(0, 0, 0) }; const place = new THREE.Vector3(); const aim = new THREE.Vector3(); const suns: number[][] = [];
    const wets: DampMap[] = []; scene.traverseVisible((o) => { const wet = o.userData.damp as DampMap | undefined; if (wet) wets.push(wet); }); const damp = wets[0];
    this.start = 0; this.lit = null; this.catches = false; let sunny: { to: THREE.Vector3; colour: THREE.Color } | null = null; const groups: string[] = ['ambient', 'glow']; const groupOf = (o: THREE.Object3D) => { const n = (o.userData.kinemaGroup as string | undefined) || 'rest'; let i = groups.indexOf(n); if (i < 0) { if (groups.length > 7) { say('more than six groups of lamps: the others are counted with the last'); return 7; } i = groups.length; groups.push(n); } return i; }; scene.traverseVisible((o) => { const l = o as THREE.DirectionalLight; if (l.isDirectionalLight && l.intensity > 0) { const to = new THREE.Vector3().setFromMatrixPosition(l.matrixWorld).sub(new THREE.Vector3().setFromMatrixPosition(l.target.matrixWorld)).normalize(); const colour = l.color.clone().multiplyScalar(l.intensity); if (!sunny || lum(colour) > lum((sunny as { colour: THREE.Color }).colour)) sunny = { to, colour }; } });
    const each = (o: THREE.Object3D): void => { if (!o.visible) return; const own = (o.userData.film as FilmHint | false | undefined); if (own && own.instead) { const q = own.instead(); q.matrixAutoUpdate = false; q.matrix.copy(o.matrixWorld); q.updateMatrixWorld(true); each(q); return; } one(o); for (const c of o.children) each(c); };
    const one = (o: THREE.Object3D): void => {
      if (o.userData.film === false) return; const mh = ((o as THREE.Mesh).material as THREE.Material | undefined)?.userData?.film as FilmHint | false | undefined; if (mh === false) return; const h = { ...mh, ...(o.userData.film as FilmHint | undefined) } as FilmHint; if (h.gas) { const g = h.gas(); if (g) { if (gases.length < 2) { gases.push(g); smokes.push(o); } else say('more than two gases at once: the others are left out'); } return; }
      if (h.drops) {
        const d = this.again ? this.dropsOf.get(o.uuid) : h.drops(); if (!d || d.radii.length === 0) return; this.dropsOf.set(o.uuid, d); const id = mats.length / 32; const w = (o as THREE.Mesh).userData.water as THREE.MeshPhysicalMaterial | undefined; const c = w ? absorbOf(w.attenuationColor, w.attenuationDistance) : [0, 0, 0] as [number, number, number]; row({ ior: w?.ior ?? 1.333, glass: 1, absorb: c, rank: 0.5 }); row({ ior: w?.ior ?? 1.333, glass: 1, thin: 1 }); row({ ior: 1.0001, glass: 1, rank: 10 });
        const b = this.drops(o.uuid, d, slice); used.add(b.key); placed.push({ blas: b, matrix: o.matrixWorld.clone(), mat: id, flags: 0, tint: new THREE.Color(1, 1, 1), glow: 0, of: o }); return;
      }
      if (h.balls) {
        const d = this.again ? this.ballsOf.get(o.uuid) : h.balls(); if (!d || d.radii.length === 0) return; this.ballsOf.set(o.uuid, d); const mm = (o as THREE.Mesh).material as THREE.Material; const id = material(mm, {}); if (id < 0) return; const n = d.radii.length; let k = this.shades.get(o.uuid); if (!k || k.length !== n) { k = new Float32Array(n); for (let i = 0; i < n; i++) { const v = Math.sin(i * 78.233 + 3.1) * 43758.5453; k[i] = (v - Math.floor(v)) * 0.999 * d.tones; } this.shades.set(o.uuid, k); }
        // Most grains lie still: one tree for the whole exposure does.
        const b = this.drops(o.uuid, { centres: d.centres, speeds: d.speeds, radii: d.radii, kinds: k, version: d.version }, [-shutter, shutter]); used.add(b.key); placed.push({ blas: b, matrix: o.matrixWorld.clone(), mat: id, flags: 1, tint: new THREE.Color(1, 1, 1), glow: 0, of: o }); return;
      }
      if (h.strands) {
        const d = h.strands(); const mm = (o.userData.hair ?? (o as THREE.Mesh).material) as THREE.Material; if (!d || d.thick.length === 0 || !mm) return; const id = material(mm, {}); if (id < 0) return; const b = this.hairs(o.uuid, d); used.add(b.key); placed.push({ blas: b, matrix: o.matrixWorld.clone(), mat: id, flags: 1, tint: new THREE.Color(1, 1, 1), glow: 0, of: o }); return;
      }
      const l = o as THREE.Light; if (l.isLight) {
        const c = l.color.clone().multiplyScalar(l.intensity); if (lum(c) <= 0) return; place.setFromMatrixPosition(o.matrixWorld);
        if ((l as THREE.DirectionalLight).isDirectionalLight) { aim.setFromMatrixPosition((l as THREE.DirectionalLight).target.matrixWorld); const dist = place.distanceTo(aim); const d = place.clone().sub(aim).normalize(); const r = h.radius ?? (o.userData.kinemaSoftRadius ? (o.userData.kinemaSoftRadius as number) / dist : 0.00465); suns.push([0, groupOf(o), 0, 0, c.r, c.g, c.b, Math.cos(Math.max(0.002, r)), d.x, d.y, d.z, 0, 0, 0, 0, 0]); }
        else if ((l as THREE.SpotLight).isSpotLight) { const s = l as THREE.SpotLight; aim.setFromMatrixPosition(s.target.matrixWorld); const d = aim.clone().sub(place).normalize(); lights.push(2, groupOf(o), 0, 0, c.r, c.g, c.b, h.radius ?? (o.userData.kinemaSoftRadius as number | undefined) ?? 0.02, place.x, place.y, place.z, Math.cos(s.angle * (1 - s.penumbra)), d.x, d.y, d.z, Math.cos(s.angle)); }
        else if ((l as THREE.PointLight).isPointLight) lights.push(1, groupOf(o), 0, 0, c.r, c.g, c.b, h.radius ?? (o.userData.kinemaSoftRadius as number | undefined) ?? 0.02, place.x, place.y, place.z, 0, 0, 0, 0, 0);
        else if ((l as THREE.HemisphereLight).isHemisphereLight) { amb.sky.add(c); amb.ground.add((l as THREE.HemisphereLight).groundColor.clone().multiplyScalar(l.intensity)); } else if ((l as THREE.AmbientLight).isAmbientLight) { amb.sky.add(c); amb.ground.add(c); }
        else if ((l as THREE.RectAreaLight).isRectAreaLight) { const r = l as THREE.RectAreaLight; const g = ((r.userData.filmPlane as THREE.PlaneGeometry | undefined) ?? (r.userData.filmPlane = new THREE.PlaneGeometry(r.width, r.height).rotateY(Math.PI))) as THREE.PlaneGeometry; const b = this.faces(new THREE.Mesh(g), {}, 0)!; used.add(b.key); placed.push({ blas: b, matrix: o.matrixWorld.clone(), mat: row({ base: black, rough: 1, glow: c }), flags: 2, tint: new THREE.Color(1, 1, 1), glow: lum(c) }); }
        return;
      }
      const m = o as THREE.Mesh; if (!m.isMesh) { if ((o as THREE.Points).isPoints || (o as THREE.Line).isLine || (o as THREE.Sprite).isSprite) say(`${o.type} is not drawn by the film renderer`); return; }
      const mm = Array.isArray(m.material) ? m.material[0]! : m.material; if (Array.isArray(m.material) && m.material.length > 1) say(`${o.name || 'a mesh'} has several materials; the first is used`); const light = sunny as { to: THREE.Vector3; colour: THREE.Color } | null; const pool = h.pool?.(this.eye, light?.to ?? null) ?? null; const id = material(mm, pool ? { ...h, scatter: pool.inside ? pool.haze ?? h.scatter : h.scatter } : h); if (id < 0) return; if (pool?.inside) this.start = id + 1; if (pool?.light && light && !this.collect) { this.lit = { id, light: pool.light, sun: light }; if (this.lightOf !== pool.light.version) { this.lightOf = pool.light.version; this.volume('caus', pool.light.n, 'r8unorm', pool.light.data); } } const b = this.faces(m, h, shutter); if (!b) return; used.add(b.key); const k = id * 32; const glass = mats[k + 6]! > 0.5; const thin = mats[k + 28] === 1; const glow = 0.2126 * mats[k + 8]! + 0.7152 * mats[k + 9]! + 0.0722 * mats[k + 10]!; const flags = (glass || mats[k + 31]! >= 0 ? 0 : 1) | (h.hidden ? 2 : 0) | (h.direct ? 16 : 0) | (b.motion ? 4 : 0) | (h.catcher ? 32 : 0); if (h.catcher) this.catches = true;
      const put = (matrix: THREE.Matrix4, tint: THREE.Color, copy?: number) => { placed.push({ blas: b, matrix, mat: id, flags, tint, glow, of: o, copy }); if (glass && !thin) bends.union(b.box.clone().applyMatrix4(matrix)); }; const im = o as THREE.InstancedMesh; if (im.isInstancedMesh) { const t = new THREE.Matrix4(); const c = new THREE.Color(); for (let i = 0; i < im.count; i++) { im.getMatrixAt(i, t); if (im.instanceColor) im.getColorAt(i, c); else c.setRGB(1, 1, 1); if (Math.abs(t.determinant()) < 1e-18) continue; put(o.matrixWorld.clone().multiply(t), c.clone(), i); } } else if (Math.abs(o.matrixWorld.determinant()) > 1e-18) put(o.matrixWorld.clone(), new THREE.Color(1, 1, 1));
    }; each(scene);
    if (this.collect) return;
    for (const s of suns) lights.unshift(...s); for (const k of [...this.trees.keys()]) if (!used.has(k)) this.trees.delete(k);

    // One list of nodes: the tree over objects first, then each object's own.
    const list = [...new Set(placed.map((p) => p.blas))]; const room = placed.length * 2 + 1; const laid = `${room}|${list.map((b) => b.key).join('|')}`;
    if (laid !== this.laid) {
      let [n, t, a] = [room, 0, 0]; for (const b of list) { b.at = { node: n, tri: t, attr: a, motion: a + b.attrs.length, color: a + b.attrs.length + (b.motion?.length ?? 0) }; n += b.nodes.length / 8; t += b.tris.length / 4; a += b.attrs.length + (b.motion?.length ?? 0) + (b.colors?.length ?? 0); } this.buffer('nodes', n * 32, 0x8c); this.buffer('tris', t * 16, 0x8c); this.buffer('attrs', a * 4, 0x8c); this.sizes = { nodes: n * 32, tris: t * 16, attrs: a * 4 };
      for (const b of list) { const q = b.nodes.slice(); for (let i = 0; i < q.length; i += 8) if (q[i + 7] === 0) q[i + 3] = q[i + 3]! + b.at.node; this.put('nodes', q, b.at.node * 32); this.put('tris', b.tris, b.at.tri * 16); if (b.attrs.length) this.put('attrs', b.attrs, b.at.attr * 4); if (b.motion) this.put('attrs', b.motion, b.at.motion * 4); if (b.colors) this.put('attrs', b.colors, b.at.color! * 4); } this.laid = laid;
    }
    const n = placed.length; const boxes = new Float32Array(Math.max(1, n) * 6); placed.forEach((p, i) => { const b = p.blas.box.clone().applyMatrix4(p.matrix); boxes.set([b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z], i * 6); }); const top = n ? this.tree('boxes', boxes, undefined, undefined, 0, 1) : { nodes: new Uint32Array(8), order: new Uint32Array(0) }; this.put('nodes', top.nodes);
    const inst = new ArrayBuffer(Math.max(1, n) * 144); const F = new Float32Array(inst); const I = new Uint32Array(inst); const inv = new THREE.Matrix4(); const emit: Array<{ p: Placed; at: number }> = [];
    top.order.forEach((j, i) => { const p = placed[j]!; const o = i * 36; inv.copy(p.matrix).invert(); const [a, b] = [inv.elements, p.matrix.elements]; for (let r = 0; r < 3; r++) for (let c = 0; c < 4; c++) { F[o + r * 4 + c] = a[c * 4 + r]!; F[o + 12 + r * 4 + c] = b[c * 4 + r]!; } I.set([p.blas.at.node, p.blas.kind, p.mat, p.flags, p.blas.at.tri, p.blas.at.attr, p.blas.at.motion, 0], o + 24); F.set([p.tint.r, p.tint.g, p.tint.b], o + 32); I[o + 35] = p.blas.colors ? p.blas.at.color! + 1 : 0; if (p.glow > 0 && p.blas.kind === 0) { if (p.blas.count <= 20000) emit.push({ p, at: o + 31 }); else say('a glowing object with over 20,000 faces lights the scene only where light happens to reach it'); } }); this.put('insts', new Uint8Array(inst));
    const em: number[] = []; let sum = 0; const [v0, v1, v2] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()]; for (const { p, at } of emit) { I[at] = em.length / 16 + 1; const t = p.blas.tris; const g = p.mat * 32 + 8; for (let i = 0; i < p.blas.count; i++) { const k = i * 12; v0.set(t[k]!, t[k + 1]!, t[k + 2]!).applyMatrix4(p.matrix); v1.set(t[k]! + t[k + 4]!, t[k + 1]! + t[k + 5]!, t[k + 2]! + t[k + 6]!).applyMatrix4(p.matrix).sub(v0); v2.set(t[k]! + t[k + 8]!, t[k + 1]! + t[k + 9]!, t[k + 2]! + t[k + 10]!).applyMatrix4(p.matrix).sub(v0); const area = v1.clone().cross(v2).length() / 2; const w = Math.max(area * p.glow, 1e-12); em.push(v0.x, v0.y, v0.z, sum, v1.x, v1.y, v1.z, w, v2.x, v2.y, v2.z, mats[p.mat * 32 + 28] === 2 ? 1 : 0, mats[g]!, mats[g + 1]!, mats[g + 2]!, Math.max(area, 1e-12)); sum += w; } } for (let i = 0; i < em.length; i += 16) { em[i + 3] = em[i + 3]! / sum; em[i + 7] = em[i + 7]! / sum; } if (emit.length) this.put('insts', new Uint8Array(inst));

    const fires = this.gas(gases); const pictures = this.pages.rows(); const all = new Float32Array(mats.length + lights.length + em.length + this.envCdf.length + fires.length + 256 + 16 + (this.wants.motion || this.wants.names ? (placed.length + 2) * 16 : 0) + (damp ? damp.data.length + 8 : 0) + pictures.length); const at = { mats: 0, lights: mats.length, emit: mats.length + lights.length, env: mats.length + lights.length + em.length, fire: mats.length + lights.length + em.length + this.envCdf.length }; all.set(mats, 0); all.set(lights, at.lights); all.set(em, at.emit); all.set(this.envCdf, at.env); all.set(fires, at.fire); const keptAt = at.fire + fires.length; all.set(KEPT, keptAt); const wetAt = damp ? keptAt + 256 : 0; if (damp) { all.set([damp.low[0], damp.low[1], 1 / damp.cell, 1 / damp.cell, damp.cells[0], damp.cells[1], damp.at, damp.cell * 1.5], wetAt); for (let i = 0; i < damp.data.length; i++) all[wetAt + 8 + i] = damp.data[i]! / 255; } const tableAt = keptAt + 256 + (damp ? damp.data.length + 8 : 0); if (this.wants.motion || this.wants.names) { if (!again) this.ways = placed.map((p) => { const next = this.next; const to = next && p.of ? next.models.get(p.of) : undefined; if (!to) return new THREE.Matrix4(); const m = to.clone(); if (p.copy !== undefined) { const c = next!.copies.get(p.of!); if (!c || c.length < (p.copy + 1) * 16) return new THREE.Matrix4(); m.multiply(new THREE.Matrix4().fromArray(c, p.copy * 16)); } return m.multiply(p.matrix.clone().invert()); }); top.order.forEach((j, i) => { const k = tableAt + i * 16; const p = placed[j]!; all[k] = this.wants.names && p.of ? this.wants.names(p.of) : 0; const e = (this.ways[j] ?? new THREE.Matrix4()).elements; for (let r = 0; r < 3; r++) for (let c = 0; c < 4; c++) all[k + 4 + r * 4 + c] = e[c * 4 + r]!; }); smokes.forEach((o, i) => { const k = tableAt + (n + i) * 16; all[k] = this.wants.names ? this.wants.names(o) : 0; all[k + 4] = all[k + 9] = all[k + 14] = 1; }); } const picturesAt = all.length - pictures.length; all.set(pictures, picturesAt); this.put('data', all); this.sizes.data = all.length * 4; this.sizes.insts = inst.byteLength; this.groupNames = groups;
    const U = new Uint32Array(this.uniform); const G = new Float32Array(this.uniform); U.set([n, mats.length / 32, lights.length / 16, em.length / 16, at.mats, at.lights, at.emit, at.env], 24); G.set([this.envSize[0], this.envSize[1], 1, 0], 32); const ball = bends.isEmpty() ? new THREE.Sphere(new THREE.Vector3(), 0) : bends.getBoundingSphere(new THREE.Sphere()); G.set([ball.center.x, ball.center.y, ball.center.z, ball.radius], 40); U[44] = gases.length; U[45] = fires.length / 8; U[46] = at.fire; G[94] = keptAt; G[95] = wetAt; U[124] = tableAt; G[146] = picturesAt; this.ambient = amb; this.canBend = ball.radius > 0 && lights.length > 0;
  }
  /** Whether something in the scene only catches shadows. */
  catches = false; wants: FilmWants = {}; next: FilmNext | null = null; private ways: THREE.Matrix4[] = []; private groupNames: string[] = ['ambient', 'glow'];
  private start = 0; private lit: { id: number; light: SunUnder; sun: { to: THREE.Vector3; colour: THREE.Color } } | null = null; private lightOf = 0;
  /** Light the scene's hemisphere and ambient lights stand for; FilmCanvas adds it to the surroundings. */
  ambient = { sky: new THREE.Color(), ground: new THREE.Color() }; private canBend = false;

  private gas(list: GasData[]): Float32Array {
    const G = new Float32Array(this.uniform); const key = list.map((g) => g.version).join(); const fresh = key !== this.gasKey; this.gasKey = key; const rows: number[] = [];
    list.forEach((g, i) => {
      const c = 8; const n = g.n; const m = n.map((v) => Math.ceil(v / c)) as [number, number, number]; G.set([g.low.x, g.low.y, g.low.z, g.thick], 48 + i * 4); G.set([g.size.x, g.size.y, g.size.z, g.smokeTop], 56 + i * 4); G.set([g.albedo.r, g.albedo.g, g.albedo.b, g.flameTop], 64 + i * 4); G.set([g.glow, g.hotter, g.fire ? 1 : g.rim ? 2 : 0, g.forward ?? 0], 72 + i * 4); if (g.rim) { G.set([g.rim.times[0], g.rim.times[1]], 72 + i * 4); G[67 + i * 4] = g.rim.times[2]; G[59 + i * 4] = g.rim.deep; } 
      // Coarse cells are whole numbers of fine ones, so the last may reach past the box: stretch by that.
      G.set([n[0] / c, n[1] / c, n[2] / c, c], 80 + i * 4); if (!fresh) return;
      const most = new Float32Array(m[0] * m[1] * m[2]); const power = new Float64Array(most.length); const [sx, sy] = [n[0], n[0] * n[1]]; const s2 = (g.smokeTop / 255) ** 2; const f2 = (g.flameTop / 255) ** 2; const rim = g.rim ? Float64Array.from({ length: 256 }, (_, a) => { const t = Math.min(1, Math.max(0, (a / 255 - 0.08 * g.rim!.deep) / 0.12)); return t * t * (3 - 2 * t); }) : null;
      const heat = new Float64Array(256).map((_, h) => shine((h / 255) * 2600 + 293 + g.hotter));
      for (let z = 0; z < n[2]; z++) for (let y = 0; y < n[1]; y++) for (let x = 0, p = z * sy + y * sx; x < n[0]; x++, p++) { const a = g.smoke[p]!; const f = g.fire ? g.fire[p * 2]! : 0; if (a === 0 && f === 0) continue; const v = rim ? rim[a]! : a * a * s2 + f * f * f2 * 0.35; const j = ((z >> 3) * m[1] + (y >> 3)) * m[0] + (x >> 3); if (v > most[j]!) most[j] = v; if (f) power[j] = power[j]! + f * f * f2 * heat[g.fire![p * 2 + 1]!]!;
        // Reading between cells reaches one cell over the edge.
        const [ex, ey, ez] = [(x & 7) === 0 && x > 0 ? -1 : (x & 7) === 7 && x + 1 < n[0] ? 1 : 0, (y & 7) === 0 && y > 0 ? -1 : (y & 7) === 7 && y + 1 < n[1] ? 1 : 0, (z & 7) === 0 && z > 0 ? -1 : (z & 7) === 7 && z + 1 < n[2] ? 1 : 0]; if (ex || ey || ez) for (let q = 1; q < 8; q++) { const [bx, by, bz] = [q & 1 ? ex : 0, q & 2 ? ey : 0, q & 4 ? ez : 0]; if ((q & 1 && !ex) || (q & 2 && !ey) || (q & 4 && !ez)) continue; const k = j + bx + by * m[0] + bz * m[0] * m[1]; if (v > most[k]!) most[k] = v; } }
      this.volume(`smoke${i}`, n, 'r8unorm', g.smoke); this.volume(`fire${i}`, g.fire ? n : g.rim ? [g.rim.n, g.rim.n, g.rim.n] : [1, 1, 1], 'rg8unorm', g.fire ?? g.rim?.data ?? new Uint8Array(2)); this.volume(`most${i}`, m, 'r32float', most);
      if (g.fire) { const w = [0, 1, 2].map((k) => (g.size.getComponent(k) / n[k]!) * c); let sum = 0; const some: number[] = []; const floor = Math.max(...power) * 1e-4; for (let j = 0; j < power.length; j++) if (power[j]! > floor && power[j]! > 0) { some.push(j); sum += power[j]!; } let a = 0; for (const j of some) { const [x, y, z] = [j % m[0], Math.floor(j / m[0]) % m[1], Math.floor(j / (m[0] * m[1]))]; rows.push(g.low.x + x * w[0]!, g.low.y + y * w[1]!, g.low.z + z * w[2]!, a / sum, w[0]!, w[1]!, w[2]!, i); a += power[j]!; } }
    });
    if (fresh) this.fireRows = Float32Array.from(rows); return this.fireRows;
  }
  private fireRows = new Float32Array(0);

  /** Where each kind of layer starts in a pixel's rows, and how many rows a pixel has. */
  plan() { const w = this.wants; let n = 3; const at = (on: unknown, k: number) => { if (!on) return 0; const a = n; n += k; return a; }; const kinds = at(w.kinds, 5); const shade = at(this.catches, 3); const names = at(w.names, 3); const motion = at(w.motion, 1); const groups = at(w.groups, this.groupNames.length); const places = Math.max(2, Math.min(16, w.deep ?? 0)); const deep = at(w.deep, places * 2); return { rows: n, kinds, shade, names, motion, groups, deep, places }; }
  /** Pieces the picture has to be made in, one below the other, so that each fits the card's memory. `most`: bytes one piece may take. */
  strips(width: number, height: number, most = 1 << 30): Array<[number, number]> { const one = width * this.plan().rows * 16; const n = Math.max(8, Math.floor(Math.min(most, this.room) / one / 8) * 8); const out: Array<[number, number]> = []; for (let y = 0; y < height; y += n) out.push([y, Math.min(height, y + n)]); return out; }
  private room = 1 << 27; private from = 0; private to = 0;
  /** A clean sheet for a new picture, or for lines `from` to `to` of it. */
  begin(width: number, height: number, from = 0, to = height) { this.width = width; this.height = height; this.from = from; this.to = to; this.samples = 0; const b = this.buffer('film', width * (to - from) * this.plan().rows * 16, 0x84 | 0x8); const e = this.device.createCommandEncoder(); e.clearBuffer(b); this.device.queue.submit([e.finish()]); }

  /** Pieces one sample is drawn in; `FilmCanvas` raises it when samples take long. */
  bands = 8;
  private solid: Record<string, { n: [number, number, number]; format: string; data: Uint8Array | Float32Array }> = {}; private around: { width: number; height: number; data: Float32Array } = { width: 1, height: 1, data: new Float32Array(4) }; private sizes: Record<string, number> = {};
  /** One more sample for every pixel. `time`: seconds from the middle of the shutter. */
  pass(camera: THREE.PerspectiveCamera, o: { time: number; lens?: FilmLens; bounces: number; photons: number; spread: number; back: THREE.Color | null; clamp: number; seed: number; /** Mark the pages of pictures that are needed; the height the finished picture has. */ look?: boolean; high?: number }) {
    if (this.lost) throw new Error(`the graphics card stopped: ${this.lost}`); const G = new Float32Array(this.uniform); const U = new Uint32Array(this.uniform); const m = camera.matrixWorld.elements; const p = camera.projectionMatrix.elements; const [tx, ty] = [1 / p[0]!, 1 / p[5]!]; const at = (i: number, s: number) => [m[i]! * s, m[i + 1]! * s, m[i + 2]! * s, 0]; G.set([m[12]!, m[13]!, m[14]!, 0], 0); G.set(at(0, tx), 4); G.set(at(4, ty), 8); const mid = [p[8]! * tx, p[9]! * ty]; G.set([-m[8]! + m[0]! * mid[0]! + m[4]! * mid[1]!, -m[9]! + m[1]! * mid[0]! + m[5]! * mid[1]!, -m[10]! + m[2]! * mid[0]! + m[6]! * mid[1]!, 0], 12);
    G.set([o.lens?.aperture ?? 0, o.lens?.focus ?? 1, o.lens?.catEye ?? 0, o.lens?.squeeze ?? 1], 16); U.set([this.width, this.height, this.samples, o.bounces], 20); const photons = this.canBend ? o.photons : 0; const r = Math.max(1e-5, o.spread * (this.samples + 1) ** -0.17); G[36] = o.time; U[37] = photons; G[38] = r; G[39] = r * 2; G[47] = o.clamp; G.set([o.back?.r ?? 0, o.back?.g ?? 0, o.back?.b ?? 0, o.back ? 1 : 0], 88); G[92] = o.lens?.blades ?? 0; U[93] = o.seed; G.set(this.air, 96);
    this.buffer('photons', photons * 32, 0x80); U[100] = this.from; U[101] = this.start; const plan = this.plan(); U.set([plan.rows, this.from, plan.kinds, plan.shade, plan.deep, plan.names, plan.motion, plan.groups], 116); U.set([this.groupNames.length, (this.wants.open ? 1 : 0) + (o.look ? 2 : 0), plan.places], 125); this.pages.send(this.buffers.heads!, 1048576 * 4); if (this.next) G.set(this.next.view.elements, 128); G.set([o.lens?.bend ?? 0, this.next?.seconds ?? 0], 144); G[147] = (2 * ty) / (o.high ?? this.height); U[102] = this.lit ? this.lit.id + 1 : 0; if (this.lit) { const c = this.lit.light; const f = this.lit.sun; const d = bentSun(f.to); const k = 1 - fresnelTop(f.to.y); G.set([c.low[0], c.level, c.low[1], c.side, d.x, d.y, d.z, c.deep, f.colour.r * k, f.colour.g * k, f.colour.b * k, 1], 104); } if (this.packet) { this.packet.uniforms.push(new Uint8Array(this.uniform.slice(0))); this.packet.slice.push(this.packet.slices.length - 1); this.packet.photons = Math.max(this.packet.photons, photons); this.samples++; return; } this.device.queue.writeBuffer(this.buffers.u!, 0, this.uniform); const b = this.buffers; const t = this.textures;
    if (this.pagesAt !== this.pages.version) { this.pagesAt = this.pages.version; this.bind = null; }
    if (!this.bind) { const box = this.device.createSampler({ magFilter: 'linear', minFilter: 'linear' }); this.bind = this.device.createBindGroup({ layout: this.layout, entries: [b.u!, b.nodes!, b.tris!, b.attrs!, b.insts!, b.data!, b.film!, b.photons!, b.heads!].map((buffer, binding) => ({ binding, resource: { buffer } } as GPUBindGroupEntry)).concat([{ binding: 9, resource: t.env!.createView() }, { binding: 10, resource: this.pages.texture.createView({ dimension: '2d-array' }) }, { binding: 12, resource: box }, ...['smoke0', 'fire0', 'most0', 'smoke1', 'fire1', 'most1'].map((n, i) => ({ binding: 13 + i, resource: t[n]!.createView() })), { binding: 20, resource: t.caus!.createView() }]) }); }
    const e = this.device.createCommandEncoder(); const c = e.beginComputePass(); c.setBindGroup(0, this.bind); if (photons > 0) { c.setPipeline(this.pipes.wipe); c.dispatchWorkgroups(4096); c.setPipeline(this.pipes.shoot); c.dispatchWorkgroups(Math.ceil(photons / 256)); } const rows = Math.ceil((this.to - this.from) / 8); const each = Math.ceil(rows / this.bands); c.setPipeline(this.pipes.eye); c.dispatchWorkgroups(Math.ceil(this.width / 8), Math.min(each, rows)); c.end(); this.device.queue.submit([e.finish()]);
    // A heavy picture is drawn in bands: no single piece of work then holds the card long enough to be thrown off it.
    for (let y = each; y < rows; y += each) { this.device.queue.writeBuffer(this.buffers.u!, 400, new Uint32Array([this.from + y * 8]).buffer as ArrayBuffer); const e2 = this.device.createCommandEncoder(); const c2 = e2.beginComputePass(); c2.setBindGroup(0, this.bind); c2.setPipeline(this.pipes.eye); c2.dispatchWorkgroups(Math.ceil(this.width / 8), Math.min(each, rows - y)); c2.end(); this.device.queue.submit([e2.finish()]); } this.samples++;
  }
  /** Wait until the card has done what it was given. */
  async settle() { await this.device.queue.onSubmittedWorkDone(); if (this.lost) throw new Error(`the graphics card stopped: ${this.lost}`); }

  private packet: { uniforms: Uint8Array[]; slice: number[]; slices: Array<Record<string, { blob: string; size: number }>>; photons: number; seen: Record<string, { turn: number; blob: string; size: number }> } | null = null;
  /** From here on samples are noted down instead of drawn. */
  pack() { this.packet = { uniforms: [], slice: [], slices: [], photons: 0, seen: {} }; }
  private async bytes(name: string, size: number): Promise<Uint8Array> { const n = Math.max(16, Math.ceil(size / 16) * 16); const s = this.device.createBuffer({ size: n, usage: 9 }); const e = this.device.createCommandEncoder(); e.copyBufferToBuffer(this.buffers[name]!, 0, s, 0, n); this.device.queue.submit([e.finish()]); await s.mapAsync(1); const o = new Uint8Array(s.getMappedRange().slice(0)); s.unmap(); s.destroy(); return o; }
  /** The scene as it stands now, for the samples that follow. */
  async slice(to: Keep) { const p = this.packet!; const now: Record<string, { blob: string; size: number }> = {}; for (const k of ['nodes', 'tris', 'attrs', 'insts', 'data']) { const turn = this.turns[k] ?? 0; let had = p.seen[k]; if (!had || had.turn !== turn) { const b = await this.bytes(k, this.sizes[k] ?? 16); had = { turn, blob: await to.blob(b), size: b.byteLength }; p.seen[k] = had; } now[k] = { blob: had.blob, size: had.size }; } p.slices.push(now); }
  /** Write it all down; the last file is the list of the others. */
  async packed(to: Keep, name: string, more: Record<string, unknown>) {
    const p = this.packet!; this.packet = null; const plan = this.plan(); const all = new Uint8Array(p.uniforms.length * 608); p.uniforms.forEach((u, i) => all.set(u, i * 608)); const solids: Record<string, unknown> = {}; for (const [k, v] of Object.entries(this.solid)) solids[k] = { n: v.n, format: v.format, blob: await to.blob(v.data) }; const pictures: string[] = []; for (let i = 0; i < this.pages.count; i++) pictures.push(await to.blob(await this.pages.layer(i)));
    const text = new TextEncoder().encode(FILM_WGSL); await to.put(`${name}.json`, JSON.stringify({ schema: 'kinema.trace/1', width: this.width, height: this.height, samples: p.uniforms.length, plan, groups: this.groupNames, open: this.wants.open === true, catches: this.catches, photons: p.photons, shader: await to.blob(text), uniforms: await to.blob(all), slice: p.slice, slices: p.slices, env: { width: this.around.width, height: this.around.height, blob: await to.blob(this.around.data) }, solids, pictures, table: await to.blob(this.pages.entries()), hash: 1048576, tableRoom: TABLE, askedRoom: ASKED, ...more }));
  }

  /** The lines drawn so far, joined to `into` when the picture is made in pieces. */
  async read(into?: FilmPicture): Promise<FilmPicture> {
    const { width: W, height: H, from, to } = this; const plan = this.plan(); const R = plan.rows * 4; const n = W * (to - from); const s = this.device.createBuffer({ size: n * R * 4, usage: 9 }); const e = this.device.createCommandEncoder(); e.copyBufferToBuffer(this.buffers.film!, 0, s, 0, n * R * 4); this.device.queue.submit([e.finish()]); await s.mapAsync(1); const out = this.taken(new Float32Array(s.getMappedRange()), plan, into); s.unmap(); s.destroy(); if (this.lost) throw new Error(`the graphics card stopped: ${this.lost}`); return out;
  }
  /** A picture out of the numbers the shader left, here or in `kin film trace`. */
  taken(f: Float32Array, plan: ReturnType<FilmTracer['plan']>, into?: FilmPicture): FilmPicture {
    const { width: W, height: H, from, to } = this; const R = plan.rows * 4; const n = W * (to - from); const all = W * H;
    const out: FilmPicture = into ?? { width: W, height: H, light: new Float32Array(all * 4), albedo: new Float32Array(all * 4), normal: new Float32Array(all * 4), samples: this.samples, layers: {} }; const L = out.layers; const at0 = from * W; const mean = (o: Float32Array, row: number, k: number) => { for (let i = 0; i < n; i++) { const j = i * R; const w = 1 / Math.max(1, f[j + 3]!); for (let c = 0; c < k; c++) o[(at0 + i) * k + c] = f[j + row * 4 + c]! * w; } };
    mean(out.light, 0, 4); mean(out.albedo, 1, 4); mean(out.normal, 2, 4); for (let i = 0; i < n; i++) out.light[(at0 + i) * 4 + 3] = 1; if (this.wants.open) for (let i = at0; i < at0 + n; i++) out.light[i * 4 + 3] = 1 - out.albedo[i * 4 + 3]!;
    if (plan.kinds) { L.noise ??= new Float32Array(all); for (let i = 0; i < n; i++) { const j = i * R; const N = Math.max(1, f[j + 3]!); const m = (0.2126 * f[j]! + 0.7152 * f[j + 1]! + 0.0722 * f[j + 2]!) / N; L.noise[at0 + i] = Math.sqrt(Math.max(0, f[j + plan.kinds * 4 + 3]! / N - m * m) / N); } L.kinds ??= Object.fromEntries(['diffuse', 'specular', 'through', 'volume', 'emission'].map((k) => [k, new Float32Array(all * 3)])) as FilmLayers['kinds']; Object.values(L.kinds!).forEach((o, i) => mean(o, plan.kinds + i, 3)); }
    if (plan.groups) { L.groups ??= Object.fromEntries(this.groupNames.map((k) => [k, new Float32Array(all * 3)])); Object.values(L.groups).forEach((o, i) => mean(o, plan.groups + i, 3)); }
    if (plan.shade) { mean((L.cast ??= new Float32Array(all * 4)), plan.shade + 2, 4); const o = (L.shade ??= new Float32Array(all * 4)); for (let i = 0; i < n; i++) { const j = i * R; const k = j + plan.shade * 4; const q = (at0 + i) * 4; for (let c = 0; c < 3; c++) o[q + c] = f[k + 4 + c]! > 1e-9 ? Math.min(1, f[k + c]! / f[k + 4 + c]!) : 1; o[q + 3] = f[k + 3]! / Math.max(1, f[j + 3]!); } }
    if (plan.motion) { const o = (L.motion ??= new Float32Array(all * 3)); for (let i = 0; i < n; i++) { const k = i * R + plan.motion * 4; const q = (at0 + i) * 3; o[q] = f[k]!; o[q + 1] = -f[k + 1]!; o[q + 2] = f[k + 2]!; } }
    if (plan.names) { const o = (L.names ??= { ids: new Float32Array(all * 6), counts: new Float32Array(all * 6) }); for (let i = 0; i < n; i++) { const j = i * R; const w = 1 / Math.max(1, f[j + 3]!); const r = [0, 1, 2, 3, 4, 5].sort((a, b) => f[j + (plan.names * 2 + b) * 2 + 1]! - f[j + (plan.names * 2 + a) * 2 + 1]!); for (let c = 0; c < 6; c++) { const k = j + (plan.names * 2 + r[c]!) * 2; const v = f[k + 1]!; o.ids[(at0 + i) * 6 + c] = v > 0 ? f[k]! : 0; o.counts[(at0 + i) * 6 + c] = v * w; } } }
    if (plan.deep) {
      // Cover from the front: what a place hides is counted against the light that got as far as it.
      const P = plan.places; const counts = (L.deep?.counts ?? new Uint8Array(all)); const more: number[] = []; const was = L.deep?.samples ?? new Float32Array(0);
      for (let i = 0; i < n; i++) { const j = i * R; const N = Math.max(1, f[j + 3]!); const list: number[] = []; for (let p = 0; p < P; p++) if (f[j + (plan.deep + p * 2 + 1) * 4 + 2]! > 0) list.push(j + (plan.deep + p * 2) * 4); list.sort((a, b) => f[a + 4]! - f[b + 4]!); let left = 1; for (const k of list) { const q = 1 / Math.max(left, 1e-6) / N; const c = Math.min(1, f[k + 3]! * q); more.push(f[k + 4]!, f[k + 5]!, c, f[k]! * q, f[k + 1]! * q, f[k + 2]! * q); left *= 1 - c; } counts[at0 + i] = list.length; }
      const samples = new Float32Array(was.length + more.length); samples.set(was); samples.set(more, was.length); L.deep = { counts, samples };
    }
    return out;
  }
  /** Take a picture `kin film trace` made: its list of layers and its numbers. */
  traced(o: { width: number; height: number; plan: ReturnType<FilmTracer['plan']>; groups: string[]; open: boolean; catches: boolean }, f: Float32Array): FilmPicture { this.width = o.width; this.height = o.height; this.from = 0; this.to = o.height; this.groupNames = o.groups; this.catches = o.catches; this.wants = { ...this.wants, open: o.open }; return this.taken(f, o.plan); }
  private cleaner: Promise<Denoiser> | null = null;
  /** The light of a picture without its grain; `keep` leaves a share of it in. */
  async clean(p: Omit<FilmPicture, 'layers'>, keep = 0): Promise<Float32Array> { this.cleaner ??= (async () => { const z = Uint8Array.from(atob(DENOISE_WEIGHTS), (c) => c.charCodeAt(0)); return Denoiser.create(this.device, new Uint8Array(await new Response(new Response(z).body!.pipeThrough(new DecompressionStream('deflate'))).arrayBuffer())); })(); const r = await (await this.cleaner).clean(p, keep); if (this.lost) throw new Error(`the graphics card stopped: ${this.lost}`); return r; }
  /** Megabytes pictures may take on the card. */
  set pictures(mb: number) { this.pages.most = mb; }
  /** Megabytes of pictures on the card now. */
  get held() { return this.pages.size; }
  /** Look at the scene quickly and bring the pages of pictures it needs; again until nothing is missing. How many came. */
  async look(camera: THREE.PerspectiveCamera, width: number, height: number, o: Omit<Parameters<FilmTracer['pass']>[1], 'look' | 'high'>): Promise<number> {
    if (!this.pages.rows().length) return 0; const want = this.wants; this.wants = {}; const k = Math.max(1, Math.round(Math.sqrt((width * height) / 90_000))); let all = 0; for (let turn = 0; turn < 4; turn++) { const e = this.device.createCommandEncoder(); e.clearBuffer(this.buffers.heads!, (1048576 + TABLE) * 4, ASKED * 4); this.device.queue.submit([e.finish()]); this.begin(Math.ceil(width / k), Math.ceil(height / k)); const bands = this.bands; this.bands = 1; for (let i = 0; i < 4; i++) this.pass(camera, { ...o, photons: 0, seed: o.seed + turn * 31 + 1, look: true, high: height }); this.bands = bands; const n = await this.bring(); all += n; if (!n) break; } this.wants = want; return all;
  }
  private async bring(): Promise<number> { const s = this.device.createBuffer({ size: ASKED * 4, usage: 9 }); const e = this.device.createCommandEncoder(); e.copyBufferToBuffer(this.buffers.heads!, (1048576 + TABLE) * 4, s, 0, ASKED * 4); this.device.queue.submit([e.finish()]); await s.mapAsync(1); const n = this.pages.bring(new Uint32Array(s.getMappedRange())); s.unmap(); s.destroy(); for (const x of this.pages.notes) this.notes.add(x); return n; }
  dispose() { this.pages.dispose(); void this.growers?.then((g) => g?.dispose()); for (const b of Object.values(this.buffers)) b?.destroy(); for (const t of Object.values(this.textures)) t.destroy(); this.device.destroy(); }
}
