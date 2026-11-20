/**
 * The v6 world: the Moon close enough to fly over, and the light that comes from it.
 *
 * v5's Moon is a 520 m sphere with the LRO colour map, seen from 30-40 m up: right for a horizon,
 * far too soft to skim at a few metres. Act II flies low over it, so the stretch of ground under the
 * route is a terrain patch that is the same Moon:
 *
 *   - its heights follow the sphere exactly, plus relief (fbm, craters, the canyon) that fades to
 *     nothing at the patch's edges, so the patch meets the sphere without a step;
 *   - it samples the colour map with the sphere's own UV mapping (direction from the Moon's centre,
 *     undone by the Moon's rotation), so the albedo matches across the seam;
 *   - flat pads sit under the sets (the plinth, the letters, the amphitheatre), so nothing floats or
 *     sinks;
 *   - close-range regolith is a world-space height field added to the bump in the shader, so it
 *     holds at 3 m without a 100 MB texture.
 *
 * The chrome and the metal type need something to reflect. `worldEnvironment` renders the world's own
 * light into a cube once (the star map, the lit Moon, a sun disc in the sun's direction) and
 * prefilters it: metal reflects the place it is in, not a studio.
 */

import * as THREE from 'three';

export const MOON_R = 520;
/** v5's Moon raised 10 m, so Act II's ground sits 10-20 m below the corridor instead of 20-30. */
export const MOON_C = new THREE.Vector3(6, -MOON_R - 10, -150);
export const MOON_ROT = new THREE.Euler(0.2, -0.9, 0.1);
export const SUN_DIR = new THREE.Vector3(-0.86, 0.36, 0.36).normalize();

// ---------------------------------------------------------------------------------------------
// Deterministic noise.

function hash2(ix: number, iz: number): number {
  let h = (ix * 374761393 + iz * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

/** Gradient noise in [-1, 1] (Perlin-style, quintic fade). */
export function noise2(x: number, z: number): number {
  const ix = Math.floor(x);
  const iz = Math.floor(z);
  const fx = x - ix;
  const fz = z - iz;
  const g = (cx: number, cz: number, dx: number, dz: number) => {
    const a = hash2(cx, cz) * Math.PI * 2;
    return Math.cos(a) * dx + Math.sin(a) * dz;
  };
  const u = fx * fx * fx * (fx * (fx * 6 - 15) + 10);
  const v = fz * fz * fz * (fz * (fz * 6 - 15) + 10);
  const n00 = g(ix, iz, fx, fz);
  const n10 = g(ix + 1, iz, fx - 1, fz);
  const n01 = g(ix, iz + 1, fx, fz - 1);
  const n11 = g(ix + 1, iz + 1, fx - 1, fz - 1);
  return (n00 + (n10 - n00) * u + (n01 - n00) * v + (n00 - n10 - n01 + n11) * u * v) * 1.41;
}

export function fbm(x: number, z: number, octaves = 5): number {
  let s = 0;
  let a = 0.5;
  let f = 1;
  for (let i = 0; i < octaves; i++) {
    s += a * noise2(x * f + i * 17.3, z * f - i * 9.1);
    f *= 2.03;
    a *= 0.5;
  }
  return s;
}

const smooth = (e0: number, e1: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
};

// ---------------------------------------------------------------------------------------------
// The ground.

/** Height of the Moon's sphere under (x, z). */
export function sphereY(x: number, z: number): number {
  const dx = x - MOON_C.x;
  const dz = z - MOON_C.z;
  return MOON_C.y + Math.sqrt(Math.max(0, MOON_R * MOON_R - dx * dx - dz * dz));
}

export interface Pad {
  x: number;
  z: number;
  /** Flat inside r, blended back to relief by r + blend. */
  r: number;
  blend?: number;
}

export interface Canyon {
  /** Centre line x as a function of z, over [z1, z0] (z0 > z1: the route runs toward -z). */
  centre: (z: number) => number;
  z0: number;
  z1: number;
  depth: number;
  floorHalf: number;
  rimHalf: number;
  /** How far the entry wall (at z0) is a cliff and the exit (z1) a ramp, in metres. */
  entry: number;
  exit: number;
}

export interface Crater {
  x: number;
  z: number;
  r: number;
  depth: number;
}

export interface GroundSpec {
  /** Patch extent. */
  x0: number;
  x1: number;
  z0: number;
  z1: number;
  /** Grid step, metres. */
  step: number;
  /** Relief fades to zero over this many metres inside the patch's edge. */
  edge: number;
  pads: Pad[];
  canyon?: Canyon;
  craters: Crater[];
}

/** The canyon's cut at (x, z): 0 outside, down to -depth on its floor. */
export function canyonCut(c: Canyon, x: number, z: number): number {
  if (z > c.z0 + 2 || z < c.z1 - c.exit) return 0;
  const along = smooth(c.z0 + 2, c.z0 - c.entry, z) * (1 - smooth(c.z1, c.z1 - c.exit, z));
  const d = Math.abs(x - c.centre(z));
  // Walls with strata: a little terracing so the raking sun draws lines on them.
  const across = 1 - smooth(c.floorHalf, c.rimHalf, d + 0.6 * noise2(x * 0.35, z * 0.35));
  const terrace = 0.35 * Math.sin((d - c.floorHalf) * 2.1 + noise2(z * 0.2, 3.1) * 2.0) * across * (1 - across) * 4;
  return -c.depth * along * across + terrace * along;
}

function craterAt(cr: Crater, x: number, z: number): number {
  const d = Math.hypot(x - cr.x, z - cr.z) / cr.r;
  if (d > 1.6) return 0;
  // A bowl and a raised rim, the ejecta fading out to 1.6 r.
  const bowl = d < 1 ? -cr.depth * (1 - d * d) : 0;
  const rim = cr.depth * 0.45 * Math.exp(-((d - 1) ** 2) / 0.02) + (d > 1 ? cr.depth * 0.12 * (1.6 - d) : 0);
  return bowl + rim;
}

/** The ground's height at (x, z): sphere plus relief, flattened on pads, canyon cut in. */
export function groundY(spec: GroundSpec, x: number, z: number): number {
  const base = sphereY(x, z);
  const edgeW =
    smooth(spec.x0, spec.x0 + spec.edge, x) *
    smooth(spec.x1, spec.x1 - spec.edge, x) *
    smooth(spec.z0, spec.z0 - spec.edge, z) *
    smooth(spec.z1, spec.z1 + spec.edge, z);
  let relief = 0.9 * fbm(x * 0.045, z * 0.045, 5) + 0.18 * fbm(x * 0.4, z * 0.4, 3);
  for (const cr of spec.craters) relief += craterAt(cr, x, z);
  let flat = 0;
  for (const p of spec.pads) flat = Math.max(flat, smooth(p.r + (p.blend ?? 5), p.r, Math.hypot(x - p.x, z - p.z)));
  relief *= 1 - flat;
  const cut = spec.canyon !== undefined ? canyonCut(spec.canyon, x, z) : 0;
  // A constant 0.25 m lift keeps the patch above the sphere everywhere (no z-fighting at its edge).
  return base + (relief + cut) * edgeW + 0.25;
}

const moonQ = new THREE.Quaternion().setFromEuler(MOON_ROT);
const moonQi = moonQ.clone().invert();

/** The sphere's UV for a world point (three's SphereGeometry mapping, undone by the Moon's rotation). */
export function moonUv(x: number, y: number, z: number, out: [number, number]): void {
  const d = new THREE.Vector3(x - MOON_C.x, y - MOON_C.y, z - MOON_C.z).normalize().applyQuaternion(moonQi);
  const theta = Math.acos(Math.min(1, Math.max(-1, d.y)));
  let phi = Math.atan2(d.z, -d.x);
  if (phi < 0) phi += Math.PI * 2;
  out[0] = phi / (Math.PI * 2);
  out[1] = 1 - theta / Math.PI;
}

/** GLSL: regolith detail as a world-space height field, added to the bump's screen derivatives. */
const DETAIL_GLSL = /* glsl */ `
varying vec3 vWorldK;
float kHash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float kNoise(vec2 p) {
  vec2 i = floor(p); vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(kHash(i), kHash(i + vec2(1, 0)), u.x), mix(kHash(i + vec2(0, 1)), kHash(i + vec2(1, 1)), u.x), u.y);
}
float kHeight(vec3 w) {
  vec2 p = w.xz;
  float h = 0.0;
  h += 0.060 * kNoise(p * 1.7);
  h += 0.030 * kNoise(p * 4.1 + 7.0);
  h += 0.012 * kNoise(p * 11.0 - 3.0);
  // Small pocks: the regolith is cratered at every scale.
  float c = kNoise(p * 0.9 + 19.0);
  h -= 0.05 * smoothstep(0.82, 0.95, c);
  return h;
}
vec2 kDetail() {
  float h = kHeight(vWorldK);
  return vec2(dFdx(h), dFdy(h)) * uDetailGain;
}
`;

export interface Ground {
  mesh: THREE.Mesh;
  spec: GroundSpec;
  y: (x: number, z: number) => number;
}

/** Build the terrain patch: same map and bump as the Moon sphere, same UVs, plus the detail. */
export function buildGround(spec: GroundSpec, moonMap: THREE.Texture): Ground {
  const nx = Math.round((spec.x1 - spec.x0) / spec.step) + 1;
  const nz = Math.round((spec.z0 - spec.z1) / spec.step) + 1;
  const pos = new Float32Array(nx * nz * 3);
  const uv = new Float32Array(nx * nz * 2);
  const col = new Float32Array(nx * nz * 3);
  const tmp: [number, number] = [0, 0];
  for (let j = 0; j < nz; j++) {
    const z = spec.z0 - j * spec.step;
    for (let i = 0; i < nx; i++) {
      const x = spec.x0 + i * spec.step;
      const y = groundY(spec, x, z);
      const k = j * nx + i;
      pos[k * 3] = x;
      pos[k * 3 + 1] = y;
      pos[k * 3 + 2] = z;
      moonUv(x, y, z, tmp);
      uv[k * 2] = tmp[0];
      uv[k * 2 + 1] = tmp[1];
      // Albedo variation at the scale the map cannot hold: fresh bright ejecta, darker fines.
      const a = 1 + 0.1 * fbm(x * 0.11 + 40, z * 0.11, 3) + 0.05 * noise2(x * 0.9, z * 0.9);
      col[k * 3] = a;
      col[k * 3 + 1] = a;
      col[k * 3 + 2] = a;
    }
  }
  // The u seam: keep each triangle's u contiguous (the patch is far from the seam, but be safe).
  const idx: number[] = [];
  for (let j = 0; j < nz - 1; j++) {
    for (let i = 0; i < nx - 1; i++) {
      const a = j * nx + i;
      const b = a + 1;
      const c = a + nx;
      const d = c + 1;
      // Counter-clockwise seen from above, so the faces (and the normals) point up.
      idx.push(a, b, c, b, d, c);
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  geo.setAttribute('color', new THREE.BufferAttribute(col, 3));
  geo.setIndex(idx);
  geo.computeVertexNormals();
  geo.computeBoundingBox();
  geo.computeBoundingSphere();
  const mat = moonMaterial(moonMap, true);
  const mesh = new THREE.Mesh(geo, mat);
  mesh.receiveShadow = true;
  mesh.castShadow = true;
  return { mesh, spec, y: (x, z) => groundY(spec, x, z) };
}

/**
 * The Moon's surface material; `detail` adds the regolith height field (the sphere far away does not
 * need it). `hole` (the patch's rectangle) stops the sphere drawing where the patch is, so a canyon
 * or a crater can go below the sphere's surface without the sphere covering it.
 */
export function moonMaterial(moonMap: THREE.Texture, detail: boolean, hole?: { x0: number; x1: number; z0: number; z1: number }): THREE.MeshStandardMaterial {
  const mat = new THREE.MeshStandardMaterial({
    color: 0x6b6b6b,
    map: moonMap,
    bumpMap: moonMap,
    bumpScale: 3,
    roughness: 0.97,
    metalness: 0,
    envMapIntensity: 0,
    vertexColors: detail,
  });
  if (detail) {
    mat.onBeforeCompile = (shader) => {
      shader.uniforms.uDetailGain = { value: 1.0 };
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nvarying vec3 vWorldK;')
        .replace('#include <begin_vertex>', '#include <begin_vertex>\nvWorldK = (modelMatrix * vec4(transformed, 1.0)).xyz;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', `#include <common>\nuniform float uDetailGain;\n${DETAIL_GLSL}`)
        .replace('#include <normal_fragment_maps>', THREE.ShaderChunk.normal_fragment_maps.replace('dHdxy_fwd()', '(dHdxy_fwd() + kDetail())'));
    };
    mat.customProgramCacheKey = () => 'kinema-moon-detail';
  }
  if (hole !== undefined) {
    mat.onBeforeCompile = (shader) => {
      shader.uniforms.uHole = { value: new THREE.Vector4(hole.x0, hole.x1, hole.z1, hole.z0) };
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nvarying vec3 vWorldH;')
        .replace('#include <begin_vertex>', '#include <begin_vertex>\nvWorldH = (modelMatrix * vec4(transformed, 1.0)).xyz;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', '#include <common>\nuniform vec4 uHole;\nvarying vec3 vWorldH;')
        .replace(
          '#include <clipping_planes_fragment>',
          '#include <clipping_planes_fragment>\nif (vWorldH.x > uHole.x && vWorldH.x < uHole.y && vWorldH.z > uHole.z && vWorldH.z < uHole.w) discard;',
        );
    };
    mat.customProgramCacheKey = () => 'kinema-moon-hole';
  }
  return mat;
}

// ---------------------------------------------------------------------------------------------
// The world's own light, as an environment for metal.

/**
 * Render the star map, the sunlit Moon and the sun's disc into a cube from `at`, and prefilter it.
 * `sky` is a material that draws the star map by view direction (the film's sky shader); it is
 * cloned with its lens fix set to identity.
 */
export function worldEnvironment(
  renderer: THREE.WebGLRenderer,
  sky: THREE.ShaderMaterial,
  moonMap: THREE.Texture,
  at: THREE.Vector3,
  sunColor: THREE.ColorRepresentation,
  sunIntensity: number,
): THREE.Texture {
  const scene = new THREE.Scene();
  const skyMat = sky.clone();
  skyMat.uniforms.lensFix = { value: new THREE.Matrix3() };
  const skyMesh = new THREE.Mesh(new THREE.SphereGeometry(900, 64, 32), skyMat);
  skyMesh.position.copy(at);
  skyMesh.frustumCulled = false;
  scene.add(skyMesh);
  const moon = new THREE.Mesh(new THREE.SphereGeometry(MOON_R, 192, 96), moonMaterial(moonMap, false));
  moon.position.copy(MOON_C);
  moon.rotation.copy(MOON_ROT);
  scene.add(moon);
  const sun = new THREE.DirectionalLight(sunColor, sunIntensity);
  sun.position.copy(SUN_DIR).multiplyScalar(100);
  scene.add(sun);
  scene.add(new THREE.HemisphereLight(0x0b1222, 0x7d766c, 0.55));
  // The sun's disc: about 1.2 degrees across, bright enough to make a highlight once prefiltered.
  const disc = new THREE.Mesh(new THREE.SphereGeometry(9, 24, 12), new THREE.MeshBasicMaterial({ color: new THREE.Color(sunColor).multiplyScalar(60) }));
  disc.position.copy(at).addScaledVector(SUN_DIR, 850);
  scene.add(disc);

  const rt = new THREE.WebGLCubeRenderTarget(512, { type: THREE.HalfFloatType });
  const cam = new THREE.CubeCamera(1, 2000, rt);
  cam.position.copy(at);
  const prevTarget = renderer.getRenderTarget();
  cam.update(renderer, scene);
  renderer.setRenderTarget(prevTarget);
  const pm = new THREE.PMREMGenerator(renderer);
  const env = pm.fromCubemap(rt.texture).texture;
  pm.dispose();
  return env;
}
