/**
 * Float render passes for compositing (`kc render --exr`), scene-linear ACEScg.
 *
 * Light passes are drawn with the beauty frame's own samples (motion blur, lens, anti-aliasing), so
 * they add up: beauty = diffuse + specular + emission, and beauty = every light group + emission.
 *   - diffuse, specular, emission: what each surface sends to the camera, split by kind. Unlit and
 *     custom-shader materials, the background and fog count as emission.
 *   - groups: one pass per `light.userData.kinemaGroup` name; untagged lights are `rest`, and ambient,
 *     hemisphere and environment light are `ambient`. Rebalance the lighting without rendering again.
 *   - crypto: Cryptomatte object mattes with true coverage, so edges, blur and defocus matte cleanly.
 * Data passes are drawn once at the shutter centre: averaging a distance or a normal is meaningless.
 *   - depth (Z, world units from the camera plane), normal (world), position (world), albedo, and
 *     motion (pixels to the next frame, x right, y up; camera and rigid movement).
 */
import * as THREE from 'three';

export const LIGHT_PASSES = ['diffuse', 'specular', 'emission'] as const;
export const DATA_PASSES = ['depth', 'normal', 'position', 'albedo', 'motion'] as const;
export const EXR_PASSES = ['beauty', ...LIGHT_PASSES, 'groups', 'crypto', ...DATA_PASSES, 'deep', 'noise'] as const;
export type ExrPassName = (typeof EXR_PASSES)[number];
export type DataPass = (typeof DATA_PASSES)[number];

/** One layer as it leaves the page: base64 of interleaved samples, top row first. */
export interface FloatLayer {
  channels: string[];
  type: 'half' | 'float';
  data: string;
}

export interface FloatFrame {
  width: number;
  height: number;
  layers: FloatLayer[];
  strings: Record<string, string>;
  /** Light by distance, from <FilmCanvas>: places per pixel, then six floats each: nearest, farthest, cover, red, green, blue. */
  deep?: { counts: string; samples: string };
}

const SPLIT = 'KINEMA_PASS';
const PASS_CODE = { diffuse: 1, specular: 2, emission: 3, lit: 4 } as const;

/* Every built-in material ends in this chunk, with its light totals still in scope. */
if (!THREE.ShaderChunk.opaque_fragment.includes(SPLIT)) {
  THREE.ShaderChunk.opaque_fragment = /* glsl */ `
#ifdef ${SPLIT}
{
  #if defined( STANDARD )
    vec3 kThrough = vec3( 1.0 );
    #ifdef USE_CLEARCOAT
      kThrough -= material.clearcoat * Fcc;
    #endif
    vec3 kDiffuse = totalDiffuse * kThrough;
    vec3 kEmit = totalEmissiveRadiance * kThrough;
  #elif defined( PHONG )
    vec3 kDiffuse = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse;
    vec3 kEmit = totalEmissiveRadiance;
  #elif defined( LAMBERT ) || defined( TOON )
    vec3 kEmit = totalEmissiveRadiance;
    vec3 kDiffuse = outgoingLight - kEmit;
  #else
    vec3 kDiffuse = vec3( 0.0 );
    vec3 kEmit = outgoingLight;
  #endif
  #if ${SPLIT} == 1
    outgoingLight = kDiffuse;
  #elif ${SPLIT} == 2
    outgoingLight -= kDiffuse + kEmit;
  #elif ${SPLIT} == 3
    outgoingLight = kEmit;
  #else
    outgoingLight -= kEmit;
  #endif
}
#endif
${THREE.ShaderChunk.opaque_fragment}`;
}

/** A light pass: a kind of light, or one light group. */
export type LightPass = { kind: (typeof LIGHT_PASSES)[number] } | { group: string };

const materialsOf = (o: THREE.Object3D): THREE.Material[] => {
  const m = (o as THREE.Mesh).material;
  return m === undefined ? [] : Array.isArray(m) ? m : [m];
};

function groupOf(light: THREE.Light): string {
  const g = light.userData?.kinemaGroup;
  if (typeof g === 'string' && g !== '') return g;
  const l = light as unknown as { isAmbientLight?: boolean; isHemisphereLight?: boolean; isLightProbe?: boolean };
  return l.isAmbientLight || l.isHemisphereLight || l.isLightProbe ? 'ambient' : 'rest';
}

/** Light groups present in the scene, sorted. */
export function lightGroups(scene: THREE.Scene): string[] {
  const names = new Set<string>();
  let env = scene.environment !== null;
  scene.traverse((o) => {
    if ((o as THREE.Light).isLight) names.add(groupOf(o as THREE.Light));
    env ||= materialsOf(o).some((m) => (m as THREE.MeshStandardMaterial).envMap != null && (m as THREE.MeshStandardMaterial).isMeshStandardMaterial);
  });
  if (env || scene.userData.kinemaBounce) names.add('ambient'); // bounced light is drawn with this group
  return [...names].sort();
}

/**
 * Put the scene in the state that draws one light pass. Call after the shot's own `update`, and call
 * the returned function after drawing: it puts everything back.
 */
export function enterLightPass(scene: THREE.Scene, pass: LightPass): () => void {
  const undo: Array<() => void> = [];
  const emission = 'kind' in pass && pass.kind === 'emission';
  const code = 'kind' in pass ? PASS_CODE[pass.kind] : PASS_CODE.lit;
  const seen = new Set<THREE.Material>();
  if (!emission) {
    // Background and fog light belong to emission; elsewhere fog only takes light away.
    const bg = scene.background;
    scene.background = null;
    undo.push(() => { scene.background = bg; });
    if (scene.fog !== null) {
      const c = scene.fog.color.clone();
      const fog = scene.fog;
      fog.color.setRGB(0, 0, 0);
      undo.push(() => fog.color.copy(c));
    }
  }
  const ambient = !('group' in pass) || pass.group === 'ambient';
  // Bounced light belongs to the ambient group, so the groups still add up to the picture.
  const bounce = scene.userData.kinemaBounce as { strength: number } | undefined;
  if (!ambient && bounce) { const v = bounce.strength; bounce.strength = 0; undo.push(() => { bounce.strength = v; }); }
  if (!ambient) {
    const e = scene.environmentIntensity;
    scene.environmentIntensity = 0;
    undo.push(() => { scene.environmentIntensity = e; });
  }
  scene.traverse((o) => {
    if ('group' in pass && (o as THREE.Light).isLight && groupOf(o as THREE.Light) !== pass.group) {
      const l = o as THREE.Light;
      const v = l.intensity;
      l.intensity = 0;
      undo.push(() => { l.intensity = v; });
    }
    for (const m of materialsOf(o)) {
      if (seen.has(m)) continue;
      seen.add(m);
      const std = m as THREE.MeshStandardMaterial;
      if (!ambient && std.isMeshStandardMaterial && std.envMap != null) {
        const v = std.envMapIntensity;
        std.envMapIntensity = 0;
        undo.push(() => { std.envMapIntensity = v; });
      }
      if ((m as THREE.ShaderMaterial).isShaderMaterial) {
        if (emission) continue;
        // A custom shader is all emission: here it only hides, dims or leaves what is behind it.
        const was = { blending: m.blending, blendSrc: m.blendSrc, blendDst: m.blendDst, blendEquation: m.blendEquation };
        const dst = m.blending === THREE.AdditiveBlending ? THREE.OneFactor
          : m.transparent && m.blending !== THREE.NoBlending ? THREE.OneMinusSrcAlphaFactor : THREE.ZeroFactor;
        Object.assign(m, { blending: THREE.CustomBlending, blendSrc: THREE.ZeroFactor, blendDst: dst, blendEquation: THREE.AddEquation });
        undo.push(() => Object.assign(m, was));
        continue;
      }
      const had = m.defines;
      m.defines = { ...had, [SPLIT]: code };
      m.needsUpdate = true;
      undo.push(() => {
        if (had === undefined) delete m.defines; else m.defines = had;
        m.needsUpdate = true;
      });
    }
  });
  return () => { for (let i = undo.length - 1; i >= 0; i--) undo[i]!(); };
}

// ------------------------------------------------------------------------------------ data passes

const DATA_VS = /* glsl */ `
#include <common>
#include <skinning_pars_vertex>
uniform mat4 nextModel;
uniform mat4 nextViewProjection;
varying vec4 vNow;
varying vec4 vNext;
varying vec3 vWorld;
varying vec3 vWorldNormal;
varying float vDepth;
void main() {
  #include <skinbase_vertex>
  #include <beginnormal_vertex>
  #include <skinnormal_vertex>
  #include <begin_vertex>
  #include <skinning_vertex>
  vec4 local = vec4( transformed, 1.0 );
  vec3 n = objectNormal;
  #ifdef USE_INSTANCING
    local = instanceMatrix * local;
    n = mat3( instanceMatrix ) * n;
  #endif
  vec4 world = modelMatrix * local;
  vec4 view = viewMatrix * world;
  vWorld = world.xyz;
  vWorldNormal = mat3( modelMatrix ) * n;
  vDepth = - view.z;
  vNow = projectionMatrix * view;
  vNext = nextViewProjection * nextModel * local;
  gl_Position = vNow;
}`;

const DATA_FS = /* glsl */ `
uniform int mode;
uniform vec2 size;
uniform vec3 flat3;
varying vec4 vNow;
varying vec4 vNext;
varying vec3 vWorld;
varying vec3 vWorldNormal;
varying float vDepth;
void main() {
  vec3 v = vec3( vDepth );
  if ( mode == 1 ) v = normalize( vWorldNormal ) * ( gl_FrontFacing ? 1.0 : - 1.0 );
  else if ( mode == 2 ) v = vWorld;
  else if ( mode == 4 ) v = vec3( ( vNext.xy / vNext.w - vNow.xy / vNow.w ) * 0.5 * size, 0.0 );
  else if ( mode == 5 ) v = flat3;
  gl_FragColor = vec4( v, 1.0 );
}`;
const MODE: Record<Exclude<DataPass, 'albedo'> | 'id', number> = { depth: 0, normal: 1, position: 2, motion: 4, id: 5 };

/** Where every mesh and the camera will be on the next frame. */
export interface NextPose {
  models: Map<THREE.Object3D, THREE.Matrix4>;
  viewProjection: THREE.Matrix4;
}

export function poseOf(scene: THREE.Scene, camera: THREE.Camera): NextPose {
  scene.updateMatrixWorld(true);
  camera.updateMatrixWorld(true);
  const models = new Map<THREE.Object3D, THREE.Matrix4>();
  scene.traverse((o) => { if ((o as THREE.Mesh).isMesh) models.set(o, o.matrixWorld.clone()); });
  const viewProjection = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, new THREE.Matrix4().copy(camera.matrixWorld).invert());
  return { models, viewProjection };
}

const isGhost = (m: THREE.Material | undefined): boolean => m !== undefined && (m.blending === THREE.AdditiveBlending || m.depthWrite === false);

/** Draw one data pass. Points, lines, sprites and glow (additive or no depth write) are left out. */
export function renderDataPass(
  renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, target: THREE.WebGLRenderTarget,
  pass: DataPass | 'id', options: { next?: NextPose; idOf?: (o: THREE.Object3D) => number } = {},
): void {
  const swapped: Array<[THREE.Mesh, THREE.Material | THREE.Material[]]> = [];
  const hidden: THREE.Object3D[] = [];
  const made: THREE.Material[] = [];
  scene.traverse((o) => {
    if (!o.visible) return;
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) {
      if ((o as THREE.Points).isPoints || (o as THREE.Line).isLine || (o as THREE.Sprite).isSprite) hidden.push(o);
      return;
    }
    const src = materialsOf(mesh)[0] as THREE.MeshStandardMaterial | undefined;
    if (isGhost(src)) { hidden.push(o); return; }
    let m: THREE.Material;
    if (pass === 'albedo') {
      m = new THREE.MeshBasicMaterial({ color: src?.color?.clone() ?? 0xffffff, map: src?.map ?? null, side: src?.side ?? THREE.FrontSide, vertexColors: src?.vertexColors ?? false, fog: false });
    } else {
      m = new THREE.ShaderMaterial({
        vertexShader: DATA_VS, fragmentShader: DATA_FS, side: src?.side ?? THREE.FrontSide,
        uniforms: {
          mode: { value: MODE[pass] },
          size: { value: new THREE.Vector2(target.width, target.height) },
          flat3: { value: new THREE.Vector3(pass === 'id' ? options.idOf!(mesh) : 0, 1, 0) },
          nextModel: { value: options.next?.models.get(mesh) ?? mesh.matrixWorld },
          nextViewProjection: { value: options.next?.viewProjection ?? new THREE.Matrix4() },
        },
      });
    }
    made.push(m);
    swapped.push([mesh, mesh.material]);
    mesh.material = m;
  });
  const { background, fog } = scene;
  const visible = hidden.map((o) => o.visible);
  hidden.forEach((o) => { o.visible = false; });
  scene.background = null;
  scene.fog = null;
  const clear = renderer.getClearColor(new THREE.Color());
  const alpha = renderer.getClearAlpha();
  renderer.setClearColor(0x000000, 0);
  renderer.setRenderTarget(target);
  renderer.clear(true, true, true);
  renderer.render(scene, camera);
  renderer.setRenderTarget(null);
  renderer.setClearColor(clear, alpha);
  scene.background = background;
  scene.fog = fog;
  hidden.forEach((o, i) => { o.visible = visible[i]!; });
  for (const [mesh, mat] of swapped) mesh.material = mat;
  made.forEach((m) => m.dispose());
}

export function floatTarget(width: number, height: number): THREE.WebGLRenderTarget {
  return new THREE.WebGLRenderTarget(width, height, {
    type: THREE.FloatType, format: THREE.RGBAFormat, depthBuffer: true, generateMipmaps: false, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter,
  });
}

/** Rows flipped to image order, keeping only the first `keep` of the 4 channels. */
export function readTopDown<T extends Uint16Array | Float32Array>(renderer: THREE.WebGLRenderer, target: THREE.WebGLRenderTarget, keep: number, make: (n: number) => T): T {
  const { width, height } = target;
  const px = make(width * height * 4);
  renderer.readRenderTargetPixels(target, 0, 0, width, height, px);
  const out = make(width * height * keep);
  for (let y = 0, at = 0; y < height; y++) {
    let from = (height - 1 - y) * width * 4;
    for (let x = 0; x < width; x++, from += 4) for (let c = 0; c < keep; c++) out[at++] = px[from + c]!;
  }
  return out;
}

export function toBase64(a: Uint16Array | Float32Array): string {
  const bytes = new Uint8Array(a.buffer, a.byteOffset, a.byteLength);
  const native = (bytes as unknown as { toBase64?: () => string }).toBase64;
  if (typeof native === 'function') return native.call(bytes);
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x6000) s += btoa(String.fromCharCode(...bytes.subarray(i, i + 0x6000)));
  return s;
}

// ------------------------------------------------------------------------------------ Cryptomatte

/** MurmurHash3 x86 32-bit, seed 0, of a UTF-8 string: the hash Cryptomatte names objects with. */
export function murmur3(name: string): number {
  const b = new TextEncoder().encode(name);
  let h = 0;
  const mix = (k: number) => Math.imul((Math.imul(k, 0xcc9e2d51) << 15) | (Math.imul(k, 0xcc9e2d51) >>> 17), 0x1b873593);
  const blocks = b.length >> 2;
  for (let i = 0; i < blocks; i++) {
    h ^= mix(b[4 * i]! | (b[4 * i + 1]! << 8) | (b[4 * i + 2]! << 16) | (b[4 * i + 3]! << 24));
    h = (h << 13) | (h >>> 19);
    h = (Math.imul(h, 5) + 0xe6546b64) | 0;
  }
  let k = 0;
  for (let i = b.length & 3; i > 0; i--) k = (k << 8) | b[4 * blocks + i - 1]!;
  if (b.length & 3) h ^= mix(k);
  h ^= b.length;
  h ^= h >>> 16; h = Math.imul(h, 0x85ebca6b);
  h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35);
  h ^= h >>> 16;
  return h >>> 0;
}

/** The hash as a float32 that is never a NaN, infinity or denormal, as the specification asks. */
export function cryptoId(name: string): { hex: string; value: number } {
  let h = murmur3(name);
  const exponent = (h >>> 23) & 255;
  if (exponent === 0 || exponent === 255) h = (h ^ (1 << 23)) >>> 0;
  return { hex: h.toString(16).padStart(8, '0'), value: new Float32Array(new Uint32Array([h]).buffer)[0]! };
}

/** Collects object ids over the frame's samples and ranks them by coverage. */
export class Cryptomatte {
  readonly manifest: Record<string, string> = {};
  private readonly ids: Float32Array;
  private readonly counts: Uint16Array;
  private samples = 0;
  static readonly RANKS = 6;

  constructor(private readonly width: number, private readonly height: number) {
    this.ids = new Float32Array(width * height * Cryptomatte.RANKS);
    this.counts = new Uint16Array(width * height * Cryptomatte.RANKS);
  }

  idOf = (o: THREE.Object3D): number => {
    let named: THREE.Object3D | null = o;
    const own = (x: THREE.Object3D) => (typeof x.userData?.kinemaId === 'string' && x.userData.kinemaId) || x.name;
    while (named !== null && !own(named)) named = named.parent;
    const name = named === null || (named as THREE.Scene).isScene ? 'unnamed' : own(named);
    const id = cryptoId(name);
    this.manifest[name] = id.hex;
    return id.value;
  };

  /** One sample's ids: red is the id, green is 1 where something was drawn. Rows are bottom-up. */
  add(px: Float32Array): void {
    const R = Cryptomatte.RANKS;
    this.samples++;
    for (let y = 0; y < this.height; y++) {
      let from = (this.height - 1 - y) * this.width * 4;
      for (let x = 0, at = y * this.width * R; x < this.width; x++, at += R, from += 4) {
        if (px[from + 1] === 0) continue;
        const id = px[from]!;
        for (let r = 0; r < R; r++) {
          if (this.counts[at + r] === 0 || this.ids[at + r] === id) { this.ids[at + r] = id; this.counts[at + r]!++; break; }
        }
      }
    }
  }

  /** Ranks counted elsewhere, by the film renderer: six ids a pixel with their share. */
  take(ids: Float32Array, shares: Float32Array): void { this.ids.set(ids); for (let i = 0; i < shares.length; i++) this.counts[i] = Math.round(shares[i]! * 65535); this.samples = 65535; }

  layers(): { layers: FloatLayer[]; strings: Record<string, string> } {
    const R = Cryptomatte.RANKS;
    const planes = Array.from({ length: R / 2 }, () => new Float32Array(this.width * this.height * 4));
    const order = Array.from({ length: R }, (_, i) => i);
    for (let p = 0; p < this.width * this.height; p++) {
      const at = p * R;
      const rank = this.counts[at + 1] === 0 ? order : [...order].sort((a, b) => this.counts[at + b]! - this.counts[at + a]!);
      for (let r = 0; r < R; r++) {
        const k = at + rank[r]!;
        const plane = planes[r >> 1]!;
        plane[p * 4 + (r & 1) * 2] = this.counts[k]! > 0 ? this.ids[k]! : 0;
        plane[p * 4 + (r & 1) * 2 + 1] = this.counts[k]! / this.samples;
      }
    }
    const key = murmur3('CryptoObject').toString(16).padStart(8, '0').slice(0, 7);
    return {
      layers: planes.map((d, i) => ({ channels: ['R', 'G', 'B', 'A'].map((c) => `CryptoObject0${i}.${c}`), type: 'float', data: toBase64(d) })),
      strings: {
        [`cryptomatte/${key}/name`]: 'CryptoObject',
        [`cryptomatte/${key}/hash`]: 'MurmurHash3_32',
        [`cryptomatte/${key}/conversion`]: 'uint32_to_float32',
        [`cryptomatte/${key}/manifest`]: JSON.stringify(this.manifest),
      },
    };
  }
}

/** Linear sRGB (three's working space) to ACEScg, Bradford-adapted, row-major. */
export const SRGB_TO_ACESCG = [0.6130974024, 0.3395231462, 0.0473794514, 0.0701937225, 0.9163538791, 0.0134523985, 0.0206155929, 0.1095697729, 0.8698146342];

export const RESOLVE_FS = /* glsl */ `
uniform sampler2D tex;
uniform float scale;
uniform mat3 toWorking;
varying vec2 vUv;
void main() {
  vec4 c = texture2D( tex, vUv ) * scale;
  gl_FragColor = vec4( toWorking * c.rgb, c.a );
}`;
