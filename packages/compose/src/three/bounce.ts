/**
 * Bounce light and traced reflections for the raster canvas, on any graphics card.
 *
 *   const gi = bounceLight(renderer, scene, { environment: env });   // at the end of setup
 *   gi.update();                                                     // in update, each sample
 *
 * A grid of probes fills the scene. Each probe sends rays through a bounding volume tree of the real
 * triangles and records the light arriving from every direction, and how far away things are, so light
 * does not leak through walls (after Majercik et al. 2019, "Dynamic Diffuse Global Illumination").
 * Running it several times lets light bounce several times. Materials then read their indirect light
 * from the probes: a red wall tints the floor, corners darken, a lamp lights the room behind it.
 *
 * Glossy materials trace their own rays, so they reflect what is really there, also outside the frame.
 *
 * Rays always go the same ways, so a still scene is still: no flicker, no noise to clean up.
 */
import * as THREE from 'three';
import { BVHShaderGLSL, MeshBVH, MeshBVHUniformStruct, SAH } from 'three-mesh-bvh';

export interface BounceOptions {
  /** Light from outside: `skyEnvironment(...)`, or any cube texture. Default: the ambient and hemisphere lights. */
  environment?: { cube: THREE.CubeTexture } | THREE.CubeTexture;
  /** Part of the scene the probes fill. Default: everything except very large ground planes. */
  bounds?: THREE.Box3;
  /** Probes to aim for. More for many small rooms. Default 3000. */
  probes?: number;
  /** Rays per probe and pass. Default 192. */
  rays?: number;
  /** Times light bounces after the first hit. Default 4. */
  bounces?: number;
  /** Extra passes that only smooth: each looks between the rays of the last. Default 12. */
  smooth?: number;
  /** Strength of the bounce; 1 is real. */
  strength?: number;
  /** Trace reflections on materials smoother than this. 0 turns it off. Default 0.4. */
  reflections?: number;
  /**
   * Also trace the shadows of every lamp that casts them. They start exactly where things touch: no gap under a
   * cup, no light under a door. Works together with shadow maps, which still cover what is not in the ray tree.
   */
  shadows?: boolean;
  /** Most triangles in the ray tree. Objects that would go over are left out of the bounce. Default 800,000. */
  maxTriangles?: number;
}

export interface BounceLight {
  /** Bring the light up to date. Cheap when nothing changed. `moved` re-reads objects that moved or bent. */
  update(o?: { moved?: THREE.Object3D[]; force?: boolean; sample?: number }): void;
  /** Take in objects or materials added after creation. */
  refresh(): void;
  readonly stats: { probes: number; grid: [number, number, number]; spacing: number; triangles: number; leftOut: string[]; ms: number };
  /** 0 hides the bounce, 1 shows it: for comparing. */
  strength: number;
  dispose(): void;
}

const COLS = 64; const IR = 8; const DI = 16; const MAXL = 12;

/** Reading the probes. Needs uGi* uniforms. Result: light arriving on a surface, as three.js counts it. */
const READ = /* glsl */ `
uniform sampler2D uGiLight, uGiFar, uGiMove; uniform vec3 uGiLow, uGiStep; uniform ivec3 uGiGrid; uniform vec4 uGiSize; uniform float uGiOn;
vec2 giOct(vec3 n) { n /= abs(n.x) + abs(n.y) + abs(n.z); return n.z >= 0.0 ? n.xy : (1.0 - abs(n.yx)) * vec2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0); }
vec2 giTile(int p, vec3 d, float side, vec2 size) { return (vec2(p % ${COLS}, p / ${COLS}) * side + 1.0 + (giOct(d) * 0.5 + 0.5) * (side - 2.0)) / size; }
/** How much this place is inside the grid: fades to 0 at its edge. */
float giInside(vec3 p) { vec3 a = (p - uGiLow) / uGiStep, b = vec3(uGiGrid - 1) - a; vec3 m = min(a, b); return clamp(min(m.x, min(m.y, m.z)) + 1.0, 0.0, 1.0); }
vec3 giRead(vec3 p, vec3 n, vec3 v) {
  float least = min(uGiStep.x, min(uGiStep.y, uGiStep.z)); vec3 at = p + (n * 0.25 + v * 0.75) * least * 0.22; vec3 g = clamp((at - uGiLow) / uGiStep, vec3(0.0), vec3(uGiGrid - 1) - 1e-3); ivec3 c = ivec3(g); vec3 f = g - vec3(c); vec4 sum = vec4(0.0);
  for (int i = 0; i < 8; i++) {
    ivec3 o = ivec3(i & 1, (i >> 1) & 1, (i >> 2) & 1), q = min(c + o, uGiGrid - 1); int id = q.x + uGiGrid.x * (q.y + uGiGrid.y * q.z); vec4 mv = texelFetch(uGiMove, ivec2(id % ${COLS}, id / ${COLS}), 0); if (mv.w < 0.5) continue; vec3 pos = uGiLow + vec3(q) * uGiStep + mv.xyz;
    vec3 tri = mix(1.0 - f, f, vec3(o)); vec3 to = normalize(pos - p + 1e-5); float w = (dot(to, n) + 1.0) * 0.5; w = w * w + 0.2;
    // Is there a wall between this place and the probe? Compare with how far the probe can see this way.
    vec3 back = at - pos; float r = length(back); vec2 far_ = textureLod(uGiFar, giTile(id, back / max(r, 1e-5), ${DI}.0, uGiSize.zw), 0.0).rg; if (r > far_.x) { float var = abs(far_.x * far_.x - far_.y) + 1e-5, d = r - far_.x, ch = var / (var + d * d); w *= max(ch * ch * ch, 0.0); }
    w = max(1e-6, w); if (w < 0.2) w *= w * w / 0.04; w *= max(tri.x, 1e-3) * max(tri.y, 1e-3) * max(tri.z, 1e-3); vec3 e = textureLod(uGiLight, giTile(id, n, ${IR}.0, uGiSize.xy), 0.0).rgb; sum += vec4(sqrt(e) * w, w); // blended as the eye would, so one bright probe does not take over
  }
  vec3 e = sum.w > 0.0 ? sum.rgb / sum.w : vec3(0.0); return e * e;
}`;

/** Following a ray through the scene and working out the light that comes back along it. */
const TRACE = /* glsl */ `
precision highp isampler2D; precision highp usampler2D; precision highp samplerCube;
${BVHShaderGLSL.common_functions} ${BVHShaderGLSL.bvh_struct_definitions} ${BVHShaderGLSL.bvh_ray_functions}
uniform BVH uGiTree; uniform sampler2D uGiSkin; uniform samplerCube uGiSky; uniform vec4 uGiSkyUse; uniform vec3 uGiUp, uGiDown; uniform int uGiLamps; uniform vec4 uGiLamp[${MAXL * 4}]; uniform float uGiDeep, uGiEps;
vec3 giOutside(vec3 d, float lod) { vec3 flat_ = mix(uGiDown, uGiUp, d.y * 0.5 + 0.5); return uGiSkyUse.x > 0.5 ? textureLod(uGiSky, d, lod).rgb + flat_ : flat_; }
bool giBlocked(vec3 o, vec3 d, float far_) { uvec4 f; vec3 n, b; float s, t; return bvhIntersectFirstHit(uGiTree, o, d, f, n, b, s, t) && t < far_; }
vec4 giSkin(uint v, int k) { int i = int(v) * 3 + k, w = textureSize(uGiSkin, 0).x; return texelFetch(uGiSkin, ivec2(i % w, i / w), 0); }
/** Light leaving a surface point, from lamps, glow and what the probes know. */
vec3 giShade(vec3 p, vec3 n, vec3 color, vec3 glow) {
  vec3 e = vec3(0.0); vec3 o = p + n * uGiEps;
  for (int i = 0; i < uGiLamps; i++) {
    vec4 a = uGiLamp[i * 4], c = uGiLamp[i * 4 + 1], d = uGiLamp[i * 4 + 2], s = uGiLamp[i * 4 + 3]; vec3 l; float far_ = 1e9, fall = 1.0;
    if (a.w < 0.5) l = a.xyz; else { vec3 to = a.xyz - p; float r = length(to); l = to / max(r, 1e-4); far_ = r - uGiEps * 2.0; fall = 1.0 / max(pow(r, c.w), 0.01); if (s.x > 0.0) { float q = clamp(1.0 - pow(r / s.x, 4.0), 0.0, 1.0); fall *= q * q; } if (a.w > 1.5) fall *= smoothstep(s.y, s.z, dot(-l, d.xyz)); }
    float nl = dot(n, l); if (nl <= 0.0 || fall <= 0.0) continue; if (s.w > 0.5 && giBlocked(o, l, far_)) continue; e += c.rgb * nl * fall;
  }
  if (uGiDeep > 0.0) e += giRead(p, n, n) * uGiDeep * giInside(p); return glow + color * 0.31830989 * e;
}
/** dist < 0 means a back face: the ray started inside something. */
vec3 giNext, giTint; float giShine; // where a polished hit sends the ray, what it takes from the light, and how polished it is
vec3 giTrace(vec3 o, vec3 d, float lod, out float dist) { giShine = 0.0;
  uvec4 f; vec3 fn, b; float side, t; if (!bvhIntersectFirstHit(uGiTree, o, d, f, fn, b, side, t)) { dist = 1e9; return giOutside(d, lod); }
  vec4 s0 = giSkin(f.x, 0), s1 = giSkin(f.y, 0), s2 = giSkin(f.z, 0); vec3 n = normalize(s0.xyz * b.x + s1.xyz * b.y + s2.xyz * b.z); if (side < 0.0) { if (s0.w > 0.5) n = -n; else { dist = -t; return vec3(0.0); } }
  dist = t; vec4 c4 = giSkin(f.x, 1) * b.x + giSkin(f.y, 1) * b.y + giSkin(f.z, 1) * b.z; vec3 c = c4.rgb; if (c4.a > 0.0) { giShine = c4.a; giTint = c; giNext = reflect(d, n); } vec4 glow = giSkin(f.x, 2);
#ifdef RAYS
  glow.rgb *= 1.0 - glow.a; // probes: the lamp behind this face already gives this light
#endif
  return giShade(o + d * t, n, c, glow.rgb);
}`;

/** three.js's loop over the lights, with a ray to each lamp that casts shadows. */
const LIT = (() => {
  let s = THREE.ShaderChunk.lights_fragment_begin; const ray = (kind: string, to: string) => { const at = s.indexOf(`${kind}LightInfo(`); const call = s.indexOf('RE_Direct( directLight,', at); if (at < 0 || call < 0) return; s = `${s.slice(0, call)}
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_${kind === 'getDirectional' ? 'DIR' : kind.slice(3).toUpperCase()}_LIGHT_SHADOWS )
		if ( directLight.visible && receiveShadow && dot( geometryNormal, directLight.direction ) > 0.0 ) directLight.color *= giRayShadow( directLight.direction, ${to} );
		#endif
		${s.slice(call)}`; };
  ray('getPoint', 'length( pointLight.position - geometryPosition )'); ray('getSpot', 'length( spotLight.position - geometryPosition )'); ray('getDirectional', '1e8'); ray('getSun', '1e8');
  return s.replace(/^/, '').replace('vec3 geometryPosition = - vViewPosition;', `vec3 geometryPosition = - vViewPosition;`);
})();
const RAY_SHADOW = /* glsl */ `
/** 0 when something stands between this place and the lamp. Both sides of thin things count. */
float giRayShadow(vec3 toLight, float far_) { mat3 back = transpose(mat3(viewMatrix)); vec3 p = cameraPosition - back * vViewPosition; vec3 fn = normalize(cross(dFdx(vViewPosition), dFdy(vViewPosition))); fn = back * (dot(fn, vViewPosition) < 0.0 ? -fn : fn); vec3 d = normalize(back * toLight); if (giInside(p) <= 0.0) return 1.0; float lift = max(uGiEps, length(vViewPosition) * 2e-5) * 2.0; return giBlocked(p + fn * lift, d, far_ - lift * 2.0) ? 0.0 : 1.0; }`;

const QUAD = 'void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }';

/** One average colour for a texture. */
function average(map: THREE.Texture | null): THREE.Color {
  const c = new THREE.Color(1, 1, 1); const img = map?.image as CanvasImageSource & { data?: ArrayLike<number>; width?: number } | undefined; if (!img || typeof document === 'undefined') return c;
  if (map!.userData.kinemaMean) return (map!.userData.kinemaMean as THREE.Color).clone();
  try { const type = img.data ? map!.type : THREE.UnsignedByteType; const read = (v: number) => (type === THREE.HalfFloatType ? THREE.DataUtils.fromHalfFloat(v) : type === THREE.FloatType ? v : v / 255); let px: ArrayLike<number>; if (img.data) px = img.data; else { const v = document.createElement('canvas'); v.width = v.height = 16; const g = v.getContext('2d')!; g.drawImage(img, 0, 0, 16, 16); px = g.getImageData(0, 0, 16, 16).data; } let [r, g2, b, n] = [0, 0, 0, 0]; const one = new THREE.Color(); const step = Math.max(4, Math.floor(px.length / 4096) * 4); for (let i = 0; i < px.length; i += step) { one.setRGB(read(px[i]!), read(px[i + 1]!), read(px[i + 2]!), map!.colorSpace === THREE.SRGBColorSpace ? THREE.SRGBColorSpace : THREE.LinearSRGBColorSpace); r += one.r; g2 += one.g; b += one.b; n++; } c.setRGB(r / n, g2 / n, b / n); } catch { /* a picture from another site: leave it white */ }
  map!.userData.kinemaMean = c.clone(); return c;
}

/** Copies parked at size zero all lie on one point, which a ray tree cannot sort: it would search them one by one. */
function hiddenCopies(m: THREE.InstancedMesh): boolean { const e = m.instanceMatrix.array; let n = 0; for (let i = 0; i < m.count; i++) if (e[i * 16] === 0 && e[i * 16 + 5] === 0 && e[i * 16 + 10] === 0) n++; return n > 200; }

interface Part { mesh: THREE.Mesh; from: number; count: number; copies: number; /** For batches: which vertex of the shared geometry, and which piece, each corner is. */ pick?: { vertex: Uint32Array; piece: Uint32Array } }

/** Every triangle corner of a batch (broken pieces, city blocks), piece by piece. Cracks that never open stay out. */
function unbatch(b: THREE.BatchedMesh): { vertex: Uint32Array; piece: Uint32Array } {
  const vertex: number[] = []; const piece: number[] = []; const g = b.geometry; const free = g.getAttribute('aFree'); const count = (b as unknown as { instanceCount: number }).instanceCount; for (let i = 0; i < count; i++) { if (!b.getVisibleAt(i)) continue; const r = b.getGeometryRangeAt(b.getGeometryIdAt(i))!; const indexed = g.index !== null && r.indexCount > 0; const n = indexed ? r.indexCount : r.vertexCount; for (let k = 0; k < n; k++) { if (free && !indexed && free.getX(r.vertexStart + k - (k % 3)) > 1e5) continue; vertex.push(indexed ? g.index!.getX(r.indexStart + k) : r.vertexStart + k); piece.push(i); } } return { vertex: new Uint32Array(vertex), piece: new Uint32Array(piece) };
}

export function bounceLight(renderer: THREE.WebGLRenderer, scene: THREE.Scene, o: BounceOptions = {}): BounceLight {
  const rays = o.rays ?? 192; const bounces = Math.max(1, o.bounces ?? 4); const smooth = Math.max(0, o.smooth ?? 12); const gloss = o.reflections ?? 0.4; const crisp = o.shadows ?? false; const limit = o.maxTriangles ?? 800000; const stats: BounceLight['stats'] = { probes: 0, grid: [0, 0, 0], spacing: 0, triangles: 0, leftOut: [], ms: 0 };
  let parts: Part[] = []; let geometry = new THREE.BufferGeometry(); let bvh: MeshBVH | null = null; const tree = new MeshBVHUniformStruct(); let skin = new Float32Array(0); let skinTex: THREE.DataTexture | null = null; const patched = new Set<THREE.Material>(); let key = '';
  const cube = o.environment ? ('cube' in o.environment ? o.environment.cube : o.environment) : null; const lamps = Array.from({ length: MAXL * 4 }, () => new THREE.Vector4()); const blank = new THREE.CubeTexture(); const target = (w: number, h: number, linear: boolean, type: THREE.TextureDataType = THREE.HalfFloatType) => new THREE.WebGLRenderTarget(w, h, { type, format: THREE.RGBAFormat, depthBuffer: false, minFilter: linear ? THREE.LinearFilter : THREE.NearestFilter, magFilter: linear ? THREE.LinearFilter : THREE.NearestFilter, generateMipmaps: false });
  let light: [THREE.WebGLRenderTarget, THREE.WebGLRenderTarget] = [target(8, 8, true), target(8, 8, true)]; let far = target(16, 16, true, THREE.FloatType); let hits = target(8, 8, false, THREE.FloatType);
  const u = {
    uGiLight: { value: light[0].texture as THREE.Texture }, uGiFar: { value: far.texture as THREE.Texture }, uGiMove: { value: null as THREE.Texture | null }, uGiLow: { value: new THREE.Vector3() }, uGiStep: { value: new THREE.Vector3(1, 1, 1) }, uGiGrid: { value: new THREE.Vector3() as unknown }, uGiSize: { value: new THREE.Vector4() }, uGiOn: { value: o.strength ?? 1 },
    uGiTree: { value: tree }, uGiSkin: { value: null as THREE.Texture | null }, uGiSky: { value: (cube ?? blank) as THREE.CubeTexture }, uGiSkyUse: { value: new THREE.Vector4(cube ? 1 : 0, 0, 0, 0) }, uGiUp: { value: new THREE.Vector3() }, uGiDown: { value: new THREE.Vector3() }, uGiLamps: { value: 0 }, uGiLamp: { value: lamps }, uGiDeep: { value: 0 }, uGiEps: { value: 0.001 }, uGiSeed: { value: 0 }, uGiGloss: { value: gloss }, uGiSpin: { value: new THREE.Matrix3() },
  };
  const stage = new THREE.Scene(); const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2)); quad.frustumCulled = false; stage.add(quad); const flat = new THREE.Camera();
  const send = new THREE.ShaderMaterial({ uniforms: u, vertexShader: QUAD, depthTest: false, depthWrite: false, defines: { RAYS: rays }, fragmentShader: `precision highp float; precision highp int; ${READ} ${TRACE} ${/* glsl */ `
uniform mat3 uGiSpin; void main() { int id = int(gl_FragCoord.y), k = int(gl_FragCoord.x); vec4 mv = texelFetch(uGiMove, ivec2(id % ${COLS}, id / ${COLS}), 0); ivec3 q = ivec3(id % uGiGrid.x, (id / uGiGrid.x) % uGiGrid.y, id / (uGiGrid.x * uGiGrid.y)); if (mv.w < 0.5) { gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0); return; }
  float z = 1.0 - (2.0 * float(k) + 1.0) / float(RAYS), a = float(k) * 2.39996323, r = sqrt(max(0.0, 1.0 - z * z)), d; vec3 dir = uGiSpin * vec3(r * cos(a), z, r * sin(a)); vec3 c = giTrace(uGiLow + vec3(q) * uGiStep + mv.xyz, dir, 4.0, d); gl_FragColor = vec4(min(c, vec3(4000.0)), d); }`}` });
  const gather = (side: number, body: string) => new THREE.ShaderMaterial({ uniforms: { tHits: { value: null as THREE.Texture | null }, tLast: { value: null as THREE.Texture | null }, uKeep: { value: 0 }, uReach: { value: 1 }, uGiSpin: u.uGiSpin }, vertexShader: QUAD, depthTest: false, depthWrite: false, defines: { RAYS: rays }, fragmentShader: /* glsl */ `precision highp float; precision highp int; uniform sampler2D tHits, tLast; uniform float uReach, uKeep; uniform mat3 uGiSpin;
void main() { ivec2 px = ivec2(gl_FragCoord.xy), tile = px / ${side}; int id = tile.x + tile.y * ${COLS}; vec2 q = (vec2(px - tile * ${side}) - 0.5) / float(${side - 2});
  // The rim of each tile continues across the fold of the octahedron, so filtering has no seams.
  if (q.x < 0.0 || q.x > 1.0) { q.x = q.x < 0.0 ? -q.x : 2.0 - q.x; q.y = 1.0 - q.y; } if (q.y < 0.0 || q.y > 1.0) { q.y = q.y < 0.0 ? -q.y : 2.0 - q.y; q.x = 1.0 - q.x; } q = q * 2.0 - 1.0; vec3 n = vec3(q, 1.0 - abs(q.x) - abs(q.y)); if (n.z < 0.0) n.xy = (1.0 - abs(n.yx)) * vec2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0); n = normalize(n); vec4 s = vec4(0.0);
  for (int k = 0; k < RAYS; k++) { float z = 1.0 - (2.0 * float(k) + 1.0) / float(RAYS), a = float(k) * 2.39996323, r = sqrt(max(0.0, 1.0 - z * z)); float c = dot(n, uGiSpin * vec3(r * cos(a), z, r * sin(a))); if (c <= 0.0) continue; vec4 h = texelFetch(tHits, ivec2(k, id), 0); ${body} } vec4 now = vec4(s.rgb / max(s.w, 1e-5), 1.0); gl_FragColor = uKeep > 0.0 ? mix(now, texelFetch(tLast, px, 0), uKeep) : now; }` });
  const sum = gather(IR, 's += vec4(h.rgb * 3.14159265, 1.0) * c;'); const reach = gather(DI, 'float w = pow(c, 50.0), d = min(h.w < 0.0 ? -h.w * 0.2 : h.w, uReach); s += vec4(d, d * d, 0.0, 1.0) * w;');
  const draw = (m: THREE.ShaderMaterial, to: THREE.WebGLRenderTarget) => { quad.material = m; renderer.setRenderTarget(to); renderer.render(stage, flat); };

  // ---- the scene as one set of triangles
  const usable = (m: THREE.Mesh) => { if (!m.isMesh || !m.visible || m.userData.kinemaVfx || m.userData.noBounce) return false; const a = Array.isArray(m.material) ? m.material[0]! : m.material; return !!a && !a.transparent && 'color' in a && !!m.geometry.getAttribute('position'); };
  const write = (p: Part, pos: Float32Array) => {
    const { mesh } = p; mesh.updateWorldMatrix(true, false); const g = mesh.geometry; const P = g.getAttribute('position'); const Nn = g.getAttribute('normal'); const idx = g.index; const n = p.pick ? p.pick.vertex.length : idx ? idx.count : P.count; const v = new THREE.Vector3(); const inst = (mesh as unknown as THREE.InstancedMesh).isInstancedMesh ? (mesh as unknown as THREE.InstancedMesh) : null; const skinned = (mesh as unknown as THREE.SkinnedMesh).isSkinnedMesh ? (mesh as unknown as THREE.SkinnedMesh) : null; const batch = p.pick ? (mesh as unknown as THREE.BatchedMesh) : null; const bent = skinned !== null || mesh.morphTargetInfluences !== undefined; if (skinned) skinned.skeleton.update(); const m4 = new THREE.Matrix4(); const q = new THREE.Matrix4(); const nm = new THREE.Matrix3(); let piece = -1;
    for (let c = 0; c < p.copies; c++) {
      m4.copy(mesh.matrixWorld); if (inst) { inst.getMatrixAt(c, q); m4.multiply(q); } nm.getNormalMatrix(m4);
      for (let i = 0; i < n; i++) {
        const k = p.pick ? p.pick.vertex[i]! : idx ? idx.getX(i) : i; const at = p.from + c * n + i; if (batch && p.pick!.piece[i] !== piece) { piece = p.pick!.piece[i]!; batch.getMatrixAt(piece, q); m4.copy(mesh.matrixWorld).multiply(q); nm.getNormalMatrix(m4); }
        // Bones and morphs are applied here, as the graphics card would.
        if (bent) mesh.getVertexPosition(k, v); else v.fromBufferAttribute(P, k); v.applyMatrix4(m4); pos[at * 3] = v.x; pos[at * 3 + 1] = v.y; pos[at * 3 + 2] = v.z; if (Nn && !bent) { v.fromBufferAttribute(Nn, k).applyMatrix3(nm).normalize(); skin[at * 12] = v.x; skin[at * 12 + 1] = v.y; skin[at * 12 + 2] = v.z; }
      }
    }
    // A bent body: take each triangle's own direction, good enough for light that bounces.
    if (bent) { const [a, b, d] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()]; for (let i = p.from; i < p.from + n; i += 3) { a.fromArray(pos, i * 3); b.fromArray(pos, i * 3 + 3).sub(a); d.fromArray(pos, i * 3 + 6).sub(a); b.cross(d).normalize(); for (let k = 0; k < 3; k++) skin.set([b.x, b.y, b.z], (i + k) * 12); } }
  };
  const paint = (p: Part) => {
    const list = Array.isArray(p.mesh.material) ? p.mesh.material : [p.mesh.material]; const g = p.mesh.geometry; const idx = p.pick ? null : g.index; const n = p.pick ? p.pick.vertex.length : idx ? idx.count : g.getAttribute('position').count; const own = (g.getAttribute('aLeaf') ?? (list[0] as THREE.MeshStandardMaterial).vertexColors ? g.getAttribute('aLeaf') ?? g.getAttribute('color') : null) as THREE.BufferAttribute | null; const lit = list.map((x) => { const m = x as THREE.MeshStandardMaterial; const base = m.color.clone().multiply(average(m.map ?? null)); const glow = new THREE.Color(0, 0, 0); if ((m as unknown as THREE.MeshBasicMaterial).isMeshBasicMaterial) { glow.copy(base); base.setRGB(0, 0, 0); } else if (m.emissive) glow.copy(m.emissive).multiplyScalar(m.emissiveIntensity ?? 1).multiply(average(m.emissiveMap ?? null)); return { base, glow, shine: Math.max(0, (m.metalness ?? 0) - 0.3) / 0.7 * Math.max(0, 1 - (m.roughness ?? 1) / 0.35), both: m.side === THREE.DoubleSide ? 1 : 0 }; });
    const group = (i: number) => { if (lit.length === 1) return lit[0]!; for (const q of g.groups) if (i >= q.start && i < q.start + q.count) return lit[q.materialIndex ?? 0] ?? lit[0]!; return lit[0]!; }; const flatN = !g.getAttribute('normal');
    for (let c = 0; c < p.copies; c++) for (let i = 0; i < n; i++) { const at = (p.from + c * n + i) * 12; const l = group(i); const k = p.pick ? p.pick.vertex[i]! : idx ? idx.getX(i) : i; if (flatN) skin[at + 1] = 1; skin[at + 3] = l.both; skin[at + 4] = Math.min(0.95, l.base.r * (own ? own.getX(k) : 1)); skin[at + 5] = Math.min(0.95, l.base.g * (own ? own.getY(k) : 1)); skin[at + 6] = Math.min(0.95, l.base.b * (own ? own.getZ(k) : 1)); skin[at + 7] = l.shine; skin[at + 11] = p.mesh.userData.kinemaLampFace ? 1 : 0; skin[at + 8] = l.glow.r; skin[at + 9] = l.glow.g; skin[at + 10] = l.glow.b; }
  };
  const readLights = (): string => {
    const all: THREE.Light[] = []; const up = new THREE.Vector3(); const down = new THREE.Vector3(); const add = (v: THREE.Vector3, c: THREE.Color, k: number) => v.add(new THREE.Vector3(c.r, c.g, c.b).multiplyScalar(k / Math.PI));
    scene.traverseVisible((x) => { const l = x as THREE.Light; if (!l.isLight || l.intensity <= 0) return; if ((l as THREE.AmbientLight).isAmbientLight) { add(up, l.color, l.intensity); add(down, l.color, l.intensity); } else if ((l as THREE.HemisphereLight).isHemisphereLight) { add(up, l.color, l.intensity); add(down, (l as THREE.HemisphereLight).groundColor, l.intensity); } else if ((l as THREE.DirectionalLight).isDirectionalLight || (l as unknown as { isSunLight?: boolean }).isSunLight || (l as THREE.PointLight).isPointLight || (l as THREE.SpotLight).isSpotLight) all.push(l); });
    if (!cube && !up.lengthSq() && scene.background instanceof THREE.Color) { add(up, scene.background, Math.PI); add(down, scene.background, Math.PI); } u.uGiUp.value.copy(up); u.uGiDown.value.copy(down); all.sort((a, b) => b.intensity - a.intensity); const use = all.slice(0, MAXL); u.uGiLamps.value = use.length; const p = new THREE.Vector3(); const q = new THREE.Vector3();
    use.forEach((l, i) => { const [a, c, d, s] = [lamps[i * 4]!, lamps[i * 4 + 1]!, lamps[i * 4 + 2]!, lamps[i * 4 + 3]!]; l.updateWorldMatrix(true, false); p.setFromMatrixPosition(l.matrixWorld); const pl = l as THREE.SpotLight; const aim = pl.target; if (aim) { aim.updateWorldMatrix(true, false); q.setFromMatrixPosition(aim.matrixWorld); q.sub(p).normalize(); } const far_ = (l as unknown as { isSunLight?: boolean }).isSunLight === true; if (far_) q.copy(p).negate().normalize(); const sun = far_ || (l as unknown as THREE.DirectionalLight).isDirectionalLight; if (sun) a.set(-q.x, -q.y, -q.z, 0); else a.set(p.x, p.y, p.z, pl.isSpotLight ? 2 : 1); const share = (l.userData.kinemaMean) as number | undefined ?? 1; c.set(l.color.r * l.intensity * share, l.color.g * l.intensity * share, l.color.b * l.intensity * share, sun ? 0 : pl.decay ?? 2); d.set(q.x, q.y, q.z, 0); s.set(sun ? 0 : pl.distance ?? 0, pl.isSpotLight ? Math.cos(pl.angle) : 0, pl.isSpotLight ? Math.cos(pl.angle * (1 - pl.penumbra)) : 0, l.castShadow ? 1 : 0); });
    return [...lamps.slice(0, use.length * 4).flatMap((v) => v.toArray()), ...up.toArray(), ...down.toArray()].map((x) => x.toFixed(4)).join();
  };

  // ---- probes: where they stand
  const place = () => {
    const box = o.bounds?.clone() ?? new THREE.Box3(); if (!o.bounds) for (const p of parts) { const b = new THREE.Box3().setFromObject(p.mesh); const s = b.getSize(new THREE.Vector3()); if (Math.max(s.x, s.z) < 120) box.union(b); } if (box.isEmpty()) box.set(new THREE.Vector3(-10, 0, -10), new THREE.Vector3(10, 6, 10)); const size = box.getSize(new THREE.Vector3()).max(new THREE.Vector3(0.1, 0.1, 0.1)); const want = o.probes ?? 3000; let s = Math.cbrt((size.x * size.y * size.z) / want); const dims = (d: number): [number, number, number] => [size.x, size.y, size.z].map((x) => Math.max(3, Math.min(64, Math.ceil(x / d) + 1))) as [number, number, number]; let grid = dims(s); for (let i = 0; i < 40 && grid[0] * grid[1] * grid[2] > want * 1.15; i++) { s *= 1.04; grid = dims(s); }
    const step = new THREE.Vector3(size.x / (grid[0] - 1), size.y / (grid[1] - 1), size.z / (grid[2] - 1)); const n = grid[0] * grid[1] * grid[2]; const rows = Math.ceil(n / COLS); const least = Math.min(step.x, step.y, step.z); const move = new Float32Array(COLS * rows * 4); const c = new THREE.Vector3(); const room = least * 0.3; const ray = new THREE.Ray(); const LOOK = Array.from({ length: 20 }, (_, i) => { const z = 1 - (2 * i + 1) / 20; const r = Math.sqrt(1 - z * z); return new THREE.Vector3(r * Math.cos(i * 2.39996), z, r * Math.sin(i * 2.39996)); });
    for (let i = 0; i < n; i++) {
      c.set(box.min.x + (i % grid[0]) * step.x, box.min.y + (Math.floor(i / grid[0]) % grid[1]) * step.y, box.min.z + Math.floor(i / (grid[0] * grid[1])) * step.z); let ok = 1; const off = new THREE.Vector3();
      // Look around with a few rays. Seeing the backs of things means being inside one: step out, or switch off if deep.
      for (let pass = 0; pass < 4; pass++) {
        ray.origin.copy(c).add(off); let back = 0; let [nearBack, nearFront] = [Infinity, Infinity]; let [outward, toFront] = [LOOK[0]!, LOOK[0]!];
        for (const dir of LOOK) { ray.direction.copy(dir); const r = bvh!.raycastFirst(ray, THREE.DoubleSide); if (!r?.face) continue; if (r.face.normal.dot(dir) > 0 && skin[geometry.index!.getX(r.faceIndex! * 3) * 12 + 3]! < 0.5) { back++; if (r.distance < nearBack) { nearBack = r.distance; outward = dir; } } else if (r.distance < nearFront) { nearFront = r.distance; toFront = dir; } }
        const inside = back > LOOK.length * 0.3; if (!inside && nearFront >= room) { ok = 1; break; } ok = inside ? 0 : 1; if (pass === 3 || (inside && nearBack > least * 0.75)) break; if (inside) off.addScaledVector(outward, nearBack + room); else off.addScaledVector(toFront, nearFront - room); if (off.length() > least * 0.95) { if (inside) break; off.setLength(least * 0.95); }
      }
      move.set([off.x, off.y, off.z, ok], i * 4);
    }
    const t = new THREE.DataTexture(move, COLS, rows, THREE.RGBAFormat, THREE.FloatType); t.needsUpdate = true; u.uGiMove.value?.dispose(); u.uGiMove.value = t; u.uGiLow.value.copy(box.min); u.uGiStep.value.copy(step); u.uGiGrid.value = new THREE.Vector3(...grid); u.uGiSize.value.set(COLS * IR, rows * IR, COLS * DI, rows * DI); light.forEach((x) => x.setSize(COLS * IR, rows * IR)); far.setSize(COLS * DI, rows * DI); hits.setSize(rays, n); reach.uniforms.uReach!.value = step.length() * 1.5; u.uGiEps.value = Math.max(1e-4, least * 0.002); Object.assign(stats, { probes: n, grid, spacing: least });
  };

  const adopt = (m: THREE.Material) => {
    if (patched.has(m) || !(m instanceof THREE.MeshStandardMaterial)) return; patched.add(m); const before = m.onBeforeCompile; const name = m.customProgramCacheKey(); const shiny = gloss > 0 && (m.roughness < gloss || m.roughnessMap !== null || m.userData.kinemaWet !== undefined);
    m.onBeforeCompile = (s, r) => {
      before?.call(m, s, r); Object.assign(s.uniforms, u);
      s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\n${READ}${shiny || crisp ? `\n${TRACE}\nuniform float uGiSeed, uGiGloss; float giUsed = 0.0; float giHash(vec2 p, float k) { vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973) + k * 0.61803); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }` : ''}`)
        .replace('#include <lights_fragment_begin>', crisp ? LIT : '#include <lights_fragment_begin>')
        .replace('#include <lights_fragment_maps>', /* glsl */ `#include <lights_fragment_maps>
#if defined( RE_IndirectDiffuse )
if (uGiOn > 0.0) {
  mat3 giBack = transpose(mat3(viewMatrix)); vec3 giP = cameraPosition - giBack * vViewPosition, giN = normalize(giBack * geometryNormal), giV = normalize(giBack * geometryViewDir); float giW = giInside(giP); vec3 giE = giRead(giP, giN, giV);
  vec3 giOld = irradiance; iblIrradiance *= 1.0 - giW * uGiOn; // the probes already hold the sky
  irradiance = mix(giOld, giE, giW * uGiOn);
  #if defined( RE_IndirectSpecular )
    vec3 giR = reflect(-giV, giN); float giRough = material.roughness; vec3 giSoft = giRead(giP, giR, giV) * 0.31830989; vec3 giSpec = giSoft;
    ${shiny ? /* glsl */ `if (giRough < uGiGloss) {
      // One ray per sample, spread as the surface is rough; the samples of the frame average it.
      vec2 h = vec2(giHash(gl_FragCoord.xy, uGiSeed), giHash(gl_FragCoord.yx + 37.0, uGiSeed)); float a = giRough * giRough, ct = sqrt((1.0 - h.x) / (1.0 + (a * a - 1.0) * h.x)), st = sqrt(1.0 - ct * ct), ph = 6.2831853 * h.y; vec3 t1 = normalize(abs(giN.y) < 0.99 ? cross(giN, vec3(0.0, 1.0, 0.0)) : cross(giN, vec3(1.0, 0.0, 0.0))), t2 = cross(giN, t1); vec3 hv = normalize(t1 * st * cos(ph) + t2 * st * sin(ph) + giN * ct); vec3 d = reflect(-giV, hv); if (dot(d, giN) <= 0.0) d = giR; float far_; vec3 from = giP + giN * uGiEps * 4.0, c = vec3(0.0), take = vec3(1.0); for (int i = 0; i < 3; i++) { vec3 part = giTrace(from, d, giRough * 6.0, far_); c += take * part * (1.0 - giShine); if (giShine <= 0.0 || far_ < 0.0) break; take *= giTint * giShine; from += d * far_; d = giNext; from += d * uGiEps * 4.0; if (i == 2) c += take * part; } giUsed = dot(c, vec3(1.0)); giSpec = mix(min(c, vec3(60.0)), giSoft, smoothstep(uGiGloss * 0.7, uGiGloss, giRough)); }` : ''}
    radiance = mix(radiance, giSpec, giW * uGiOn);
  #endif
}
#endif`);
      // In passes without reflections (diffuse, emission) nothing would need the ray. Some drivers then strip half of
      // its inputs and drop the whole draw without an error, so the ray stays in use; this adds exactly zero.
      if (crisp) s.fragmentShader = s.fragmentShader.replace('void main() {', `${RAY_SHADOW}\nvoid main() {`);
      if (shiny || crisp) s.fragmentShader = s.fragmentShader.replace('#include <opaque_fragment>', '#include <opaque_fragment>\ngl_FragColor.rgb += vec3(min(giUsed, 0.0));');
    };
    m.customProgramCacheKey = () => `${name}|bounce${shiny ? '-shiny' : ''}${crisp ? '-crisp' : ''}`; m.needsUpdate = true;
  };

  const build = () => {
    parts = []; stats.leftOut = []; let n = 0; const found: Array<{ mesh: THREE.Mesh; tris: number; copies: number; pick?: Part['pick'] }> = []; scene.updateMatrixWorld(true);
    scene.traverseVisible((x) => { const m = x as THREE.Mesh; if (!usable(m)) return; if ((m as unknown as THREE.BatchedMesh).isBatchedMesh) { const pick = unbatch(m as unknown as THREE.BatchedMesh); if (pick.vertex.length) found.push({ mesh: m, tris: Math.floor(pick.vertex.length / 3), copies: 1, pick }); return; } const copies = (m as unknown as THREE.InstancedMesh).isInstancedMesh ? (m as unknown as THREE.InstancedMesh).count : 1; if (copies > 1 && hiddenCopies(m as unknown as THREE.InstancedMesh)) { stats.leftOut.push(m.name || m.type); return; } const one = m.geometry.index ? m.geometry.index.count : m.geometry.getAttribute('position').count; if (one >= 3 && copies) found.push({ mesh: m, tris: (Math.floor(one / 3) * copies), copies }); });
    found.sort((a, b) => a.tris - b.tris); for (const f of found) { if (n / 3 + f.tris > limit) { stats.leftOut.push(f.mesh.name || f.mesh.type); continue; } parts.push({ mesh: f.mesh, from: n, count: f.tris * 3, copies: f.copies, pick: f.pick }); n += f.tris * 3; }
    if (!n) { parts = []; n = 3; } const pos = new Float32Array(n * 3); const width = Math.min(4096, Math.max(3, Math.ceil(Math.sqrt(n * 3)))); const high = Math.ceil((n * 3) / width); skin = new Float32Array(width * high * 4); for (const p of parts) { write(p, pos); paint(p); } geometry.dispose(); geometry = new THREE.BufferGeometry(); geometry.setAttribute('position', new THREE.BufferAttribute(pos, 3)); bvh = new MeshBVH(geometry, { strategy: SAH, maxLeafTris: 4 } as never); tree.updateFrom(bvh); skinTex?.dispose(); skinTex = new THREE.DataTexture(skin, width, high, THREE.RGBAFormat, THREE.FloatType); skinTex.needsUpdate = true; u.uGiSkin.value = skinTex; stats.triangles = n / 3; place(); key = '';
    scene.traverse((x) => { const m = (x as THREE.Mesh).material; for (const y of Array.isArray(m) ? m : m ? [m] : []) adopt(y); });
  };
  const self: BounceLight = {
    stats, get strength() { return u.uGiOn.value; }, set strength(v) { u.uGiOn.value = v; },
    refresh: build,
    update(q = {}) {
      u.uGiSeed.value = Math.max(0, q.sample ?? 0) + 1; if (q.moved?.length && (q.sample ?? -1) < 0) {
        // Once per picture is enough: light that bounced is soft.
        const all = new Set<THREE.Object3D>(); for (const m of q.moved) m.traverse((x) => all.add(x)); const pos = geometry.getAttribute('position') as THREE.BufferAttribute; let any = false; for (const p of parts) if (all.has(p.mesh)) { write(p, pos.array as Float32Array); any = true; } if (any) { bvh!.refit(); tree.updateFrom(bvh!); skinTex!.needsUpdate = true; key = ''; } }
      const now = readLights(); if (now === key && !q.force) return; key = now; const began = performance.now(); const was = renderer.getRenderTarget(); const tone = renderer.toneMapping; const shadows = renderer.shadowMap.autoUpdate; renderer.toneMapping = THREE.NoToneMapping; renderer.shadowMap.autoUpdate = false;
      // From darkness, one bounce at a time. Each pass reads the light of the one before.
      u.uGiDeep.value = 0; const turn = new THREE.Quaternion(); const m4 = new THREE.Matrix4(); for (let b = 0; b <= bounces + smooth; b++) { const extra = b - bounces; turn.setFromEuler(new THREE.Euler(b * 1.7, b * 2.3, b * 0.9)); u.uGiSpin.value.setFromMatrix4(m4.makeRotationFromQuaternion(turn)); sum.uniforms.uKeep!.value = extra > 0 ? extra / (extra + 1) : 0; sum.uniforms.tLast!.value = light[b % 2]!.texture; const [from, to] = [light[b % 2]!, light[(b + 1) % 2]!]; u.uGiLight.value = from.texture; draw(send, hits); sum.uniforms.tHits!.value = reach.uniforms.tHits!.value = hits.texture; if (b === 0) draw(reach, far); draw(sum, to); u.uGiLight.value = to.texture; u.uGiDeep.value = 1; }
      renderer.setRenderTarget(was); renderer.toneMapping = tone; renderer.shadowMap.autoUpdate = shadows; stats.ms = performance.now() - began;
    },
    dispose() { light.forEach((x) => x.dispose()); far.dispose(); hits.dispose(); tree.dispose(); skinTex?.dispose(); geometry.dispose(); send.dispose(); sum.dispose(); reach.dispose(); delete scene.userData.kinemaBounce; },
  };
  build(); u.uGiFar.value = far.texture; scene.userData.kinemaBounce = self; return self;
}
