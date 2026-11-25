/**
 * A procedural neon megacity: seeded, deterministic, cheap enough for the live preview.
 *
 * Built for the owner's v8 references (docs/ref-v8: a blue-violet night megacity with emissive
 * window grids, data rain, holographic globes on rooftops, glowing street traces that read as a
 * circuit from above, converging on a central node). Engine-side lessons from the v3 city (a
 * daytime photo backdrop under flat raster light): the city lights itself (windows, streets,
 * signage are emitters), the sky is a gradient that matches the haze, and the haze carries the
 * city's colour.
 *
 * - Towers: two InstancedMeshes (boxes and tapered cylinders). Windows are drawn in the shader from
 *   world position and a per-instance seed: no window geometry. 20-30% of windows lit, with random
 *   brightness, a sodium/LED colour-temperature mix and rare neon accents (city-lighting rules).
 * - Streets: one ground plane whose shader draws the grid and ring roads as glowing traces, moving
 *   traffic light, and a pulse that runs toward the central plaza node.
 * - Data rain: instanced vertical streaks, additive.
 * - Holographic globes: wire icospheres with a Fresnel shell on the tallest towers.
 * - Haze: FogExp2 in the city's own blue, and a gradient sky dome.
 *
 * `update(t)` advances everything from composition time (seconds); nothing reads a clock.
 */

import * as THREE from 'three';
import { createRandom } from '../math/random.ts';

export interface CityPalette {
  /** Facade glass, dark. */
  glass: string;
  /** Warm (sodium/tungsten) and cool (LED) window light. */
  warm: string;
  cool: string;
  /** Rare saturated accents: rooflines, signage, traces. */
  neonA: string;
  neonB: string;
  /** Street traces and the plaza node. */
  trace: string;
  /** Haze and the sky's horizon / zenith. */
  haze: string;
  horizon: string;
  zenith: string;
}

export const NEON_NIGHT: CityPalette = {
  glass: '#0b0f1c',
  warm: '#ffb36b',
  cool: '#b4cdff',
  neonA: '#3de0ff',
  neonB: '#ff3fb4',
  trace: '#36d6ff',
  haze: '#121a44',
  horizon: '#3a2c8a',
  zenith: '#04050f',
};

export interface CityOptions {
  /**
   * Set dressing (C5): street lamps, aircraft warning lights on towers over 90 m (red, 30 flashes a
   * minute), rooftop units and water tanks, vertical neon signs and cables between roofs. Default true.
   */
  dressing?: boolean;
  seed?: number;
  /** City radius in metres. Default 700. */
  radius?: number;
  /** Block pitch and street width in metres. Defaults 56 and 14. */
  block?: number;
  street?: number;
  /** Radius of the open plaza at the centre (the node the traces converge on). Default 70. */
  plaza?: number;
  /** Ring roads at these radii (metres). Default [220, 440]. */
  rings?: number[];
  /** Fraction of windows lit, 0..1. Default 0.26. */
  lit?: number;
  /** Tallest tower near the centre and the typical edge height, metres. Defaults 320 and 40. */
  tallest?: number;
  edge?: number;
  /** Data-rain streaks and rooftop globes. Defaults 900 and 6. */
  rain?: number;
  globes?: number;
  /** Haze density (FogExp2). Default 0.0016. */
  haze?: number;
  palette?: CityPalette;
}

export interface Tower {
  x: number;
  z: number;
  /** Footprint half-extents (boxes) or radius in w (cylinders). */
  w: number;
  d: number;
  h: number;
  round: boolean;
}

export interface City {
  group: THREE.Group;
  towers: Tower[];
  /** The plaza node, at street level. */
  plaza: THREE.Vector3;
  /** The highest roof under (x, z), 0 on a street. For camera clearance. */
  heightAt(x: number, z: number): number;
  /** Clearance from a point to the nearest tower surface (metres; negative inside). */
  clearance(p: THREE.Vector3): number;
  update(t: number): void;
  /**
   * Install the city's haze and sky on a scene (sets scene.fog and adds the sky dome). With a
   * renderer it also sets scene.environment from the sky gradient, so glass and metal reflect the
   * night sky instead of rendering black.
   */
  dress(scene: THREE.Scene, camera: THREE.PerspectiveCamera, renderer?: THREE.WebGLRenderer): void;
}

const HASH = /* glsl */ `
float kHash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
`;

function color(hex: string): THREE.Color {
  return new THREE.Color(hex).convertSRGBToLinear();
}

/** The facade material: dark glass with shader-drawn windows, roof neon and vertical light bars. */
function towerMaterial(pal: CityPalette, lit: number, time: { value: number }): THREE.MeshStandardMaterial {
  const m = new THREE.MeshStandardMaterial({ color: color(pal.glass), metalness: 0.65, roughness: 0.3 });
  m.onBeforeCompile = (shader) => {
    shader.uniforms.uLit = { value: lit };
    shader.uniforms.uWarm = { value: color(pal.warm) };
    shader.uniforms.uCool = { value: color(pal.cool) };
    shader.uniforms.uNeonA = { value: color(pal.neonA) };
    shader.uniforms.uNeonB = { value: color(pal.neonB) };
    shader.uniforms.uTime = time;
    shader.vertexShader = shader.vertexShader
      .replace(
        '#include <common>',
        `#include <common>
attribute float aSeed;
attribute float aTop;
varying vec3 vCityPos;
varying vec3 vCityNormal;
varying float vSeed;
varying float vTop;`,
      )
      .replace(
        '#include <worldpos_vertex>',
        `#include <worldpos_vertex>
#ifdef USE_INSTANCING
  vec4 cityWorld = modelMatrix * instanceMatrix * vec4(transformed, 1.0);
  vCityNormal = normalize((modelMatrix * instanceMatrix * vec4(objectNormal, 0.0)).xyz);
#else
  vec4 cityWorld = modelMatrix * vec4(transformed, 1.0);
  vCityNormal = normalize((modelMatrix * vec4(objectNormal, 0.0)).xyz);
#endif
vCityPos = cityWorld.xyz;
vSeed = aSeed;
vTop = aTop;`,
      );
    shader.fragmentShader = shader.fragmentShader
      .replace(
        '#include <common>',
        `#include <common>
uniform float uLit;
uniform vec3 uWarm, uCool, uNeonA, uNeonB;
uniform float uTime;
varying vec3 vCityPos;
varying vec3 vCityNormal;
varying float vSeed;
varying float vTop;
${HASH}`,
      )
      .replace(
        '#include <emissivemap_fragment>',
        `#include <emissivemap_fragment>
{
  vec3 n = normalize(vCityNormal);
  float y = vCityPos.y;
  if (abs(n.y) < 0.5) {
    // Facade: a window grid in world units, 3.6 m floors, 2.4 m bays.
    vec2 t2 = normalize(vec2(-n.z, n.x));
    float u = dot(vCityPos.xz, t2);
    vec2 cell = vec2(u / 2.4, y / 3.6);
    vec2 id = floor(cell);
    vec2 f = fract(cell);
    // Soft-edged panes, and a fade to the average where a pane is smaller than about a pixel:
    // procedural windows alias into sparkle at grazing angles and distance otherwise.
    vec2 fw = fwidth(cell);
    float detail = 1.0 - smoothstep(0.25, 0.8, max(fw.x, fw.y));
    vec2 e = clamp(fw * 1.5, 0.01, 0.2);
    float pane = smoothstep(0.14 - e.x, 0.14 + e.x, f.x) * smoothstep(0.86 + e.x, 0.86 - e.x, f.x)
               * smoothstep(0.22 - e.y, 0.22 + e.y, f.y) * smoothstep(0.78 + e.y, 0.78 - e.y, f.y);
    float r = kHash(id + vSeed * 91.7);
    float floors = step(4.0, y) * step(y, vTop - 3.0);
    float on = step(1.0 - uLit, r) * floors;
    float r2 = kHash(id.yx + vSeed * 13.1);
    // About 70% cool LED, 30% warm sodium: the blue-violet references (docs/ref-v8) are cool-led.
    vec3 c = mix(uWarm, uCool, step(0.3, r2));
    c = mix(c, mix(uNeonA, uNeonB, step(0.5, r)), step(0.985, r2));
    float b = 0.35 + 1.4 * kHash(id * 1.7 + 3.0);
    // Interior mapping (van Dongen, CGI 2008): a room behind each lit window, ray-cast in the
    // shader. Room space: x across the 2.4 m bay, y up the 3.6 m floor, z 6 m into the building
    // (depth varies per room, as SimCity did). The ray from the eye picks the back wall, a side
    // wall, the ceiling (lit) or the floor (dark).
    vec3 V = normalize(vCityPos - cameraPosition);
    vec3 tdir = vec3(t2.x, 0.0, t2.y);
    float depth = 4.0 + 5.0 * kHash(id + 17.0);
    vec3 rd = vec3(dot(V, tdir) / 2.4, V.y / 3.6, max(dot(V, -n), 1e-4) / depth);
    vec3 ro = vec3(f.x, f.y, 0.0);
    float tx = rd.x > 0.0 ? (1.0 - ro.x) / rd.x : ro.x / max(-rd.x, 1e-5);
    float ty = rd.y > 0.0 ? (1.0 - ro.y) / rd.y : ro.y / max(-rd.y, 1e-5);
    float tz = 1.0 / rd.z;
    vec3 room;
    if (tz <= tx && tz <= ty) {
      vec3 hp = ro + rd * tz;
      room = c * (0.5 + 0.5 * hp.y);
      // A silhouette against the back wall in some rooms: a person, a shelf, a plant.
      float sx = 0.2 + 0.6 * kHash(id + 7.0);
      float sw = 0.06 + 0.12 * kHash(id + 2.0);
      float sh = 0.3 + 0.4 * kHash(id + 5.0);
      float sil = step(abs(hp.x - sx), sw) * step(hp.y, sh) * step(0.55, kHash(id + 11.0));
      room *= 1.0 - 0.85 * sil;
    } else if (ty < tx) {
      room = rd.y > 0.0 ? c * 1.35 : c * 0.3;
    } else {
      vec3 hp = ro + rd * tx;
      room = c * (0.55 + 0.2 * hp.y) * mix(1.0, 0.6, hp.z);
    }
    // Blinds lowered part-way in about half the rooms: lit slats read as a soft band.
    float drop = step(0.5, kHash(id + 31.0)) * (0.2 + 0.7 * kHash(id + 33.0));
    float wy = clamp((f.y - 0.22) / 0.56, 0.0, 1.0);
    // Slats fade to their average where they would be finer than a pixel (no hatching).
    float slatF = f.y * 22.0;
    float slat = 0.875 + 0.125 * mix(sign(fract(slatF) - 0.5), 0.0, smoothstep(0.3, 0.7, fwidth(slatF)));
    room = mix(room, c * 0.85 * slat, step(1.0 - drop, wy));
    vec3 near = pane * on * room * b;
    vec3 far = 0.43 * uLit * mix(uWarm, uCool, 0.7) * 1.05 * floors;
    totalEmissiveRadiance += mix(far, near, detail) * 2.2;
    // Dark mullions read as glass even where unlit.
    diffuseColor.rgb *= mix(0.78, mix(0.55, 1.0, pane), detail);
    // A few towers carry thin vertical light bars every 18 m and a neon crown.
    float seg = 0.5 - abs(fract(u / 18.0) - 0.5);
    float barW = max(0.012, fwidth(u / 18.0));
    float bars = step(0.85, vSeed) * smoothstep(barW, 0.0, seg);
    vec3 accent = mix(uNeonA, uNeonB, step(0.93, vSeed));
    totalEmissiveRadiance += bars * accent * 1.6;
    float crown = step(0.75, vSeed) * smoothstep(1.4, 0.0, abs(y - (vTop - 1.2)));
    totalEmissiveRadiance += crown * accent * 2.4;
  } else if (n.y > 0.5) {
    // Roofs: dark, with a few service lights.
    vec2 id = floor(vCityPos.xz / 6.0);
    totalEmissiveRadiance += step(0.97, kHash(id + vSeed)) * uWarm * 1.5;
  }
}`,
      );
  };
  m.customProgramCacheKey = () => 'kinema-city-tower';
  return m;
}

/** The ground: streets as glowing traces (grid + rings), moving traffic, a pulse toward the plaza. */
function groundMaterial(pal: CityPalette, o: Required<Pick<CityOptions, 'block' | 'street' | 'plaza' | 'radius'>> & { rings: number[] }, time: { value: number }): THREE.MeshStandardMaterial {
  const m = new THREE.MeshStandardMaterial({ color: color('#05060b'), metalness: 0.2, roughness: 0.12 });
  m.onBeforeCompile = (shader) => {
    shader.uniforms.uTrace = { value: color(pal.trace) };
    shader.uniforms.uWarm = { value: color(pal.warm) };
    shader.uniforms.uNeonB = { value: color(pal.neonB) };
    shader.uniforms.uTime = time;
    shader.uniforms.uBlock = { value: o.block };
    shader.uniforms.uStreet = { value: o.street };
    shader.uniforms.uPlaza = { value: o.plaza };
    shader.uniforms.uRadius = { value: o.radius };
    shader.uniforms.uRings = { value: new THREE.Vector4(...[...o.rings, 0, 0, 0, 0].slice(0, 4)) };
    shader.uniforms.uLampPitch = { value: 30 };
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vGround;')
      .replace('#include <worldpos_vertex>', '#include <worldpos_vertex>\nvGround = (modelMatrix * vec4(transformed, 1.0)).xyz;');
    shader.fragmentShader = shader.fragmentShader
      .replace(
        '#include <common>',
        `#include <common>
uniform vec3 uTrace, uWarm, uNeonB;
uniform float uTime, uBlock, uStreet, uPlaza, uRadius;
uniform vec4 uRings;
uniform float uLampPitch;
varying vec3 vGround;
${HASH}
float lineAt(float d, float w) { return smoothstep(w, 0.0, abs(d)); }
float gNoise(vec2 x) { vec2 i = floor(x); vec2 f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(kHash(i), kHash(i + vec2(1.0, 0.0)), f.x), mix(kHash(i + vec2(0.0, 1.0)), kHash(i + vec2(1.0, 1.0)), f.x), f.y); }
float puddleAt(vec2 p) { return smoothstep(0.58, 0.66, 0.6 * gNoise(p * 0.07) + 0.4 * gNoise(p * 0.23 + 9.0)); }`,
      )
      .replace(
        '#include <normal_fragment_maps>',
        `#include <normal_fragment_maps>
{
  // Rain ripples in puddles: each 1.5 m cell has a drop whose ring grows and fades every ~1.3 s.
  vec2 q = vGround.xz / 1.5;
  vec2 cellId = floor(q);
  vec2 centre = cellId + 0.2 + 0.6 * vec2(kHash(cellId), kHash(cellId + 4.1));
  float tt = fract(uTime * 0.75 + kHash(cellId + 2.7));
  vec2 dv = q - centre;
  float dd = length(dv);
  float ring = exp(-pow((dd - tt * 0.6) * 18.0, 2.0)) * (1.0 - tt);
  float wet = puddleAt(vGround.xz);
  vec2 slope = dd > 1e-4 ? dv / dd * ring * 0.6 * wet : vec2(0.0);
  normal = normalize(normal + (viewMatrix * vec4(slope.x, 0.0, slope.y, 0.0)).xyz);
}`,
      )
      .replace(
        '#include <emissivemap_fragment>',
        `#include <emissivemap_fragment>
{
  vec2 p = vGround.xz;
  float r = length(p);
  float inside = smoothstep(uRadius + 40.0, uRadius - 20.0, r);
  // Street centre lines on the grid: the distance to the nearest street axis.
  vec2 g = mod(p + 0.5 * uBlock, uBlock) - 0.5 * uBlock;
  float onStreet = max(step(abs(g.x), 0.5 * uStreet), step(abs(g.y), 0.5 * uStreet));
  float trace = max(lineAt(g.x, 0.35), lineAt(g.y, 0.35));
  // Ring roads.
  for (int i = 0; i < 4; i++) {
    float rr = uRings[i];
    if (rr > 0.0) { trace = max(trace, lineAt(r - rr, 0.5)); onStreet = max(onStreet, step(abs(r - rr), 0.5 * uStreet)); }
  }
  // A pulse that runs inward along every trace toward the plaza node, every 4 s.
  float pulse = pow(0.5 + 0.5 * sin((r * 0.045) + uTime * 3.0), 12.0);
  vec3 e = uTrace * trace * (0.9 + 2.2 * pulse);
  // Traffic: warm headlight and red tail dashes moving along the street lanes.
  vec2 lane = vec2(g.x - 3.0, g.y + 3.0);
  float alongX = p.x + uTime * 22.0 * (kHash(floor(p.yy / uBlock)) > 0.5 ? 1.0 : -1.0);
  float alongZ = p.y - uTime * 22.0 * (kHash(floor(p.xx / uBlock)) > 0.5 ? 1.0 : -1.0);
  float carsX = lineAt(lane.y, 0.6) * step(0.86, kHash(vec2(floor(alongX / 7.0), floor(p.y / uBlock))));
  float carsZ = lineAt(lane.x, 0.6) * step(0.86, kHash(vec2(floor(alongZ / 7.0), floor(p.x / uBlock))));
  e += uWarm * (carsX + carsZ) * 2.5 * onStreet;
  // The plaza node: a bright ring and a soft disc.
  e += uTrace * (lineAt(r - uPlaza, 1.2) * 3.0 + smoothstep(uPlaza, 0.0, r) * 0.35);
  e += uNeonB * lineAt(r - uPlaza * 0.55, 0.6) * 1.5;
  totalEmissiveRadiance += e * inside;
  // Street lamps every uLampPitch metres on alternating sides: warm pools of light on the asphalt.
  float side = 0.5 * uStreet - 1.2;
  vec2 lx = vec2(abs(g.x) - side, mod(p.y + 0.5 * uLampPitch, uLampPitch) - 0.5 * uLampPitch);
  vec2 lz = vec2(abs(g.y) - side, mod(p.x + 0.5 * uLampPitch, uLampPitch) - 0.5 * uLampPitch);
  float pools = exp(-dot(lx, lx) / 10.0) + exp(-dot(lz, lz) / 10.0);
  totalEmissiveRadiance += uWarm * pools * 0.3 * inside * step(uPlaza, r);
  // Wet asphalt on streets, matte blocks between them; puddles are mirror-smooth and darker.
  float puddle = puddleAt(p) * mix(0.35, 1.0, onStreet);
  roughnessFactor = mix(mix(0.55, roughnessFactor, onStreet), 0.025, puddle);
  diffuseColor.rgb *= 1.0 - 0.45 * puddle;
}`,
      );
  };
  m.customProgramCacheKey = () => 'kinema-city-ground';
  return m;
}

function rainMaterial(pal: CityPalette, time: { value: number }): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    uniforms: { uTime: time, uColor: { value: color(pal.neonA).multiplyScalar(4.0) } },
    vertexShader: /* glsl */ `
attribute vec4 aDrop; // x, z, speed, phase
attribute float aLen;
uniform float uTime;
varying float vAlong;
void main() {
  float span = 700.0;
  float y = mod(aDrop.w - uTime * aDrop.z, span) - 40.0;
  // A camera-facing streak: offset sideways in view space.
  vec4 base = viewMatrix * vec4(aDrop.x, y + position.y * aLen, aDrop.y, 1.0);
  base.x += position.x * 0.22;
  vAlong = position.y;
  gl_Position = projectionMatrix * base;
}`,
    fragmentShader: /* glsl */ `
uniform vec3 uColor;
varying float vAlong;
void main() {
  // Bright at the head (bottom), fading up the tail.
  float a = smoothstep(1.0, 0.0, vAlong) * 0.9;
  gl_FragColor = vec4(uColor * a, a);
}`,
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    fog: false,
  });
}

function globeShell(pal: CityPalette): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({
    uniforms: { uColor: { value: color(pal.neonA).multiplyScalar(1.6) } },
    vertexShader: /* glsl */ `
varying vec3 vN; varying vec3 vV;
void main() {
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  vN = normalize(normalMatrix * normal); vV = normalize(-mv.xyz);
  gl_Position = projectionMatrix * mv;
}`,
    fragmentShader: /* glsl */ `
uniform vec3 uColor; varying vec3 vN; varying vec3 vV;
void main() {
  float f = pow(1.0 - abs(dot(vN, vV)), 2.5);
  gl_FragColor = vec4(uColor * f, f);
}`,
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    side: THREE.DoubleSide,
    fog: false,
  });
}

function skyDome(pal: CityPalette): THREE.Mesh {
  const mat = new THREE.ShaderMaterial({
    uniforms: { uHorizon: { value: color(pal.horizon) }, uZenith: { value: color(pal.zenith) }, uHaze: { value: color(pal.haze) } },
    vertexShader: /* glsl */ `varying vec3 vDir; void main() { vDir = normalize(position); vec4 p = projectionMatrix * modelViewMatrix * vec4(position, 1.0); gl_Position = p.xyww; }`,
    fragmentShader: /* glsl */ `
uniform vec3 uHorizon, uZenith, uHaze; varying vec3 vDir;
void main() {
  float h = clamp(vDir.y, -0.2, 1.0);
  vec3 c = mix(uHorizon, uZenith, smoothstep(0.0, 0.45, h));
  c = mix(uHaze, c, smoothstep(-0.2, 0.05, h));
  gl_FragColor = vec4(c, 1.0);
}`,
    side: THREE.BackSide,
    depthWrite: false,
    fog: false,
  });
  const dome = new THREE.Mesh(new THREE.SphereGeometry(1, 48, 24), mat);
  dome.frustumCulled = false;
  dome.renderOrder = -1000;
  return dome;
}

/**
 * Set dressing (C5, S19): the layer that makes a procedural city read as lived in. Every element has
 * a rule and comes from the seed, so the same city is dressed the same way every time.
 */
function dressing(o: ResolvedCity, towers: Tower[], rnd: () => number, time: { value: number }): THREE.Group {
  const g = new THREE.Group();
  g.name = 'city-dressing';
  const m4 = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const v = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
  const place = (mesh: THREE.InstancedMesh, list: THREE.Matrix4[]) => {
    list.forEach((m, k) => mesh.setMatrixAt(k, m));
    mesh.count = list.length;
    mesh.instanceMatrix.needsUpdate = true;
    mesh.frustumCulled = false;
    g.add(mesh);
    return mesh;
  };

  // Street lamps: 8 m poles every 30 m on alternating sides of every grid street, outside the plaza.
  const pitch = 30;
  const side = 0.5 * o.street - 1.2;
  const lamps: THREE.Matrix4[] = [];
  const heads: THREE.Matrix4[] = [];
  const half = Math.ceil(o.radius / o.block);
  for (let i = -half; i <= half; i++) {
    const axis = i * o.block;
    for (let k = -Math.ceil(o.radius / pitch); k <= Math.ceil(o.radius / pitch); k++) {
      const along = (k + 0.5) * pitch;
      const s = k % 2 === 0 ? side : -side;
      for (const [x, z, ry] of [
        [axis + s, along, s > 0 ? Math.PI : 0],
        [along, axis + s, s > 0 ? Math.PI / 2 : -Math.PI / 2],
      ] as const) {
        const r = Math.hypot(x, z);
        if (r > o.radius || r < o.plaza + 6) continue;
        q.setFromAxisAngle(v(0, 1, 0), ry);
        lamps.push(new THREE.Matrix4().compose(v(x, 0, z), q, v(1, 1, 1)));
        // The head hangs 1.2 m out over the road from the top of the pole.
        const out = v(-1.2, 0, 0).applyQuaternion(q);
        heads.push(new THREE.Matrix4().compose(v(x + out.x, 7.8, z + out.z), q, v(1, 1, 1)));
      }
    }
  }
  const pole = new THREE.CylinderGeometry(0.09, 0.14, 8, 6).translate(0, 4, 0);
  place(new THREE.InstancedMesh(pole, new THREE.MeshStandardMaterial({ color: 0x15171c, roughness: 0.6, metalness: 0.5 }), lamps.length), lamps);
  const head = new THREE.BoxGeometry(1.0, 0.18, 0.4);
  place(new THREE.InstancedMesh(head, new THREE.MeshBasicMaterial({ color: color(o.palette.warm).multiplyScalar(6) }), heads.length), heads);

  // Aircraft warning lights on towers over 90 m: red, 30 flashes a minute (FAA L-864 class), at the
  // roof corners, each tower on its own phase.
  const beacons: THREE.Matrix4[] = [];
  const phases: number[] = [];
  for (const t of towers) {
    if (t.h < 90) continue;
    const ph = rnd();
    const corners = t.round ? [[0, 0]] : [[t.w, t.d], [-t.w, t.d], [t.w, -t.d], [-t.w, -t.d]];
    for (const [dx, dz] of corners) {
      beacons.push(new THREE.Matrix4().compose(v(t.x + dx! * 0.92, t.h + 0.6, t.z + dz! * 0.92), new THREE.Quaternion(), v(1, 1, 1)));
      phases.push(ph);
    }
  }
  if (beacons.length > 0) {
    const bm = new THREE.MeshBasicMaterial({ color: new THREE.Color(1, 0.04, 0.02).multiplyScalar(18), fog: false });
    bm.onBeforeCompile = (shader) => {
      shader.uniforms.uTime = time;
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nattribute float aPhase;\nvarying float vPhase;')
        .replace('#include <begin_vertex>', '#include <begin_vertex>\nvPhase = aPhase;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', '#include <common>\nuniform float uTime;\nvarying float vPhase;')
        .replace('#include <color_fragment>', '#include <color_fragment>\n  float ph = fract(uTime * 0.5 + vPhase);\n  diffuseColor.rgb *= 0.03 + smoothstep(0.0, 0.04, ph) * smoothstep(0.32, 0.2, ph);');
    };
    bm.customProgramCacheKey = () => 'kinema-city-beacon';
    const geo = new THREE.SphereGeometry(0.55, 10, 6);
    geo.setAttribute('aPhase', new THREE.InstancedBufferAttribute(new Float32Array(phases), 1));
    place(new THREE.InstancedMesh(geo, bm, beacons.length), beacons);
  }

  // Rooftop units and water tanks.
  const units: THREE.Matrix4[] = [];
  const tanks: THREE.Matrix4[] = [];
  for (const t of towers) {
    if (t.round) continue;
    const n = 1 + Math.floor(rnd() * 4);
    for (let k = 0; k < n; k++) {
      const sx = 1.5 + rnd() * 4;
      const sz = 1.5 + rnd() * 4;
      const sy = 1 + rnd() * 2.5;
      const px = t.x + (rnd() - 0.5) * Math.max(0, t.w * 2 - sx - 1);
      const pz = t.z + (rnd() - 0.5) * Math.max(0, t.d * 2 - sz - 1);
      units.push(new THREE.Matrix4().compose(v(px, t.h + sy / 2, pz), new THREE.Quaternion(), v(sx, sy, sz)));
    }
    if (rnd() < 0.22 && t.w > 4 && t.d > 4) tanks.push(new THREE.Matrix4().compose(v(t.x + t.w * 0.4, t.h + 2.2, t.z - t.d * 0.4), new THREE.Quaternion(), v(1, 1, 1)));
  }
  const roofMat = new THREE.MeshStandardMaterial({ color: 0x23262d, roughness: 0.8, metalness: 0.3 });
  place(new THREE.InstancedMesh(new THREE.BoxGeometry(1, 1, 1), roofMat, units.length), units);
  if (tanks.length > 0) place(new THREE.InstancedMesh(new THREE.CylinderGeometry(1.6, 1.6, 3, 14).translate(0, 0.6, 0), roofMat, tanks.length), tanks);

  // Vertical neon signs on about a third of the towers, facing a street, 1 m off the facade. The
  // shader draws glyph blocks from an invented pattern (never real brand text) that flicker rarely.
  const signs: THREE.Matrix4[] = [];
  const signSeeds: number[] = [];
  for (const t of towers) {
    if (t.round || t.h < 30 || rnd() > 0.34) continue;
    const face = Math.floor(rnd() * 4);
    const hgt = 8 + rnd() * 14;
    const y = 8 + rnd() * Math.max(1, Math.min(t.h - hgt - 6, 40));
    const off = 1.0;
    const pos = [v(t.x + t.w + off, y, t.z + (rnd() - 0.5) * t.d), v(t.x - t.w - off, y, t.z + (rnd() - 0.5) * t.d), v(t.x + (rnd() - 0.5) * t.w, y, t.z + t.d + off), v(t.x + (rnd() - 0.5) * t.w, y, t.z - t.d - off)][face]!;
    const ry = [Math.PI / 2, -Math.PI / 2, 0, Math.PI][face]!;
    signs.push(new THREE.Matrix4().compose(pos, new THREE.Quaternion().setFromAxisAngle(v(0, 1, 0), ry), v(2.6, hgt, 1)));
    signSeeds.push(rnd());
  }
  if (signs.length > 0) {
    const sm = new THREE.MeshBasicMaterial({ color: 0xffffff, side: THREE.DoubleSide });
    sm.onBeforeCompile = (shader) => {
      shader.uniforms.uTime = time;
      shader.uniforms.uA = { value: color(o.palette.neonA) };
      shader.uniforms.uB = { value: color(o.palette.neonB) };
      shader.uniforms.uWarm = { value: color(o.palette.warm) };
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nattribute float aSign;\nvarying float vSign;\nvarying vec2 vSignUv;')
        .replace('#include <begin_vertex>', '#include <begin_vertex>\nvSign = aSign;\nvSignUv = uv;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', `#include <common>\nuniform float uTime;\nuniform vec3 uA, uB, uWarm;\nvarying float vSign;\nvarying vec2 vSignUv;\n${HASH}`)
        .replace(
          '#include <color_fragment>',
          `#include <color_fragment>
  vec3 col = vSign < 0.4 ? uA : vSign < 0.75 ? uB : uWarm;
  vec2 uv = vSignUv;
  // Glyph cells: 1 column, 6-9 rows; each glyph is a few strokes on a 3 x 5 grid.
  float rows = 6.0 + floor(vSign * 4.0);
  vec2 cell = vec2(uv.x, uv.y * rows);
  vec2 gid = floor(cell);
  vec2 gf = fract(cell);
  vec2 sub = floor(gf * vec2(3.0, 5.0));
  float stroke = step(0.45, kHash(gid * 7.3 + sub + vSign * 31.0));
  float inset = step(0.12, gf.x) * step(gf.x, 0.88) * step(0.1, gf.y) * step(gf.y, 0.9);
  float frame = 1.0 - step(0.04, uv.x) * step(uv.x, 0.96) * step(0.015, uv.y) * step(uv.y, 0.985);
  // A rare flicker: some signs drop out for a few frames now and then; one letter is dead.
  float flick = step(0.04, fract(sin(floor(uTime * 12.0) * 12.9898 + vSign * 78.2) * 43758.5));
  float dead = step(0.08, abs(gid.y - floor(vSign * rows)));
  float lit = max(stroke * inset * dead, frame);
  diffuseColor.rgb = mix(vec3(0.015), col * 7.0 * flick, lit);`,
        );
    };
    sm.customProgramCacheKey = () => 'kinema-city-sign';
    const geo = new THREE.PlaneGeometry(1, 1);
    geo.setAttribute('aSign', new THREE.InstancedBufferAttribute(new Float32Array(signSeeds), 1));
    place(new THREE.InstancedMesh(geo, sm, signs.length), signs);
  }

  // Cables between nearby rooftops of similar height: catenaries with a 6-10% sag.
  const pts: number[] = [];
  const byPos = towers.filter((t) => !t.round);
  for (let a = 0; a < byPos.length; a++) {
    const A = byPos[a]!;
    for (let b = a + 1; b < byPos.length; b++) {
      const B = byPos[b]!;
      const d = Math.hypot(A.x - B.x, A.z - B.z);
      if (d > 34 || d < 10 || Math.abs(A.h - B.h) > 0.3 * Math.max(A.h, B.h) || rnd() > 0.35) continue;
      const y0 = A.h - 2;
      const y1 = B.h - 2;
      const sag = d * (0.06 + 0.04 * rnd());
      const segs = 12;
      for (let k = 0; k < segs; k++) {
        for (const u of [k / segs, (k + 1) / segs]) {
          pts.push(A.x + (B.x - A.x) * u, y0 + (y1 - y0) * u - sag * 4 * u * (1 - u), A.z + (B.z - A.z) * u);
        }
      }
    }
  }
  if (pts.length > 0) {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pts, 3));
    const lines = new THREE.LineSegments(geo, new THREE.LineBasicMaterial({ color: 0x0b0c10 }));
    lines.frustumCulled = false;
    g.add(lines);
  }
  return g;
}

export type ResolvedCity = Required<Omit<CityOptions, 'palette'>> & { palette: CityPalette };

/**
 * The city's plan, shared by the raster city (buildCity) and the path-traced one
 * (buildCityPathTraced): the same seed gives the same towers in both.
 */
export function cityLayout(options: CityOptions = {}): { o: ResolvedCity; towers: Tower[]; rnd: () => number } {
  const o: ResolvedCity = {
    seed: options.seed ?? 7,
    radius: options.radius ?? 700,
    block: options.block ?? 56,
    street: options.street ?? 14,
    plaza: options.plaza ?? 70,
    rings: options.rings ?? [220, 440],
    lit: options.lit ?? 0.26,
    tallest: options.tallest ?? 320,
    edge: options.edge ?? 40,
    rain: options.rain ?? 900,
    globes: options.globes ?? 6,
    haze: options.haze ?? 0.0016,
    palette: options.palette ?? NEON_NIGHT,
    dressing: options.dressing ?? true,
  };
  const rnd = createRandom(`city-${o.seed}`);
  // ---- layout: lots inside each block, skipping streets, rings and the plaza
  const towers: Tower[] = [];
  const half = Math.ceil(o.radius / o.block);
  const lotPitch = (o.block - o.street) / 2;
  const onRing = (x: number, z: number, pad: number) => o.rings.some((rr) => Math.abs(Math.hypot(x, z) - rr) < o.street / 2 + pad);
  for (let i = -half; i <= half; i++) {
    for (let j = -half; j <= half; j++) {
      // Street axes run at multiples of the block pitch; blocks sit between them.
      const cx = (i + 0.5) * o.block;
      const cz = (j + 0.5) * o.block;
      for (const [dx, dz] of [
        [-0.5, -0.5],
        [0.5, -0.5],
        [-0.5, 0.5],
        [0.5, 0.5],
      ] as const) {
        const x = cx + dx * lotPitch;
        const z = cz + dz * lotPitch;
        const r = Math.hypot(x, z);
        if (r > o.radius || r < o.plaza + lotPitch) continue;
        const w = lotPitch * (0.32 + 0.14 * rnd());
        const d = lotPitch * (0.32 + 0.14 * rnd());
        if (onRing(x, z, Math.max(w, d))) continue;
        // Taller toward the centre, with a heavy tail of spires.
        const k = 1 - Math.min(1, r / o.radius);
        const base = o.edge + (o.tallest - o.edge) * Math.pow(k, 1.6);
        const h = Math.max(12, base * (0.35 + 0.9 * Math.pow(rnd(), 2.2)));
        const round = rnd() < 0.12 && h > 90;
        towers.push({ x, z, w: round ? Math.min(w, d) : w, d, h, round });
      }
    }
  }

  return { o, towers, rnd };
}

export function buildCity(options: CityOptions = {}): City {
  const { o, towers, rnd } = cityLayout(options);
  const time = { value: 0 };
  const group = new THREE.Group();
  group.name = 'city';

  const facade = towerMaterial(o.palette, o.lit, time);
  const boxes = towers.filter((t) => !t.round);
  const rounds = towers.filter((t) => t.round);
  const box = new THREE.BoxGeometry(2, 1, 2).translate(0, 0.5, 0);
  const cyl = new THREE.CylinderGeometry(0.82, 1, 1, 36, 1).translate(0, 0.5, 0);
  const instanced = (geom: THREE.BufferGeometry, list: Tower[]) => {
    const mesh = new THREE.InstancedMesh(geom.clone(), facade, Math.max(1, list.length));
    const seeds = new Float32Array(list.length);
    const tops = new Float32Array(list.length);
    const m4 = new THREE.Matrix4();
    list.forEach((t, k) => {
      m4.compose(new THREE.Vector3(t.x, 0, t.z), new THREE.Quaternion(), new THREE.Vector3(t.w, t.h, t.round ? t.w : t.d));
      mesh.setMatrixAt(k, m4);
      seeds[k] = rnd();
      tops[k] = t.h;
    });
    mesh.count = list.length;
    mesh.geometry.setAttribute('aSeed', new THREE.InstancedBufferAttribute(seeds, 1));
    mesh.geometry.setAttribute('aTop', new THREE.InstancedBufferAttribute(tops, 1));
    mesh.instanceMatrix.needsUpdate = true;
    mesh.castShadow = false;
    mesh.receiveShadow = false;
    mesh.frustumCulled = false;
    return mesh;
  };
  group.add(instanced(box, boxes));
  if (rounds.length > 0) group.add(instanced(cyl, rounds));

  const ground = new THREE.Mesh(
    new THREE.PlaneGeometry(o.radius * 2.6, o.radius * 2.6, 1, 1).rotateX(-Math.PI / 2),
    groundMaterial(o.palette, { block: o.block, street: o.street, plaza: o.plaza, radius: o.radius, rings: o.rings }, time),
  );
  group.add(ground);

  // ---- data rain
  const rain = new THREE.InstancedBufferGeometry();
  rain.setAttribute('position', new THREE.Float32BufferAttribute([-1, 0, 0, 1, 0, 0, 1, 1, 0, -1, 0, 0, 1, 1, 0, -1, 1, 0], 3));
  const drops = new Float32Array(o.rain * 4);
  const lens = new Float32Array(o.rain);
  for (let k = 0; k < o.rain; k++) {
    const a = rnd() * Math.PI * 2;
    const rr = Math.sqrt(rnd()) * o.radius * 1.1;
    drops.set([Math.cos(a) * rr, Math.sin(a) * rr, 60 + 160 * rnd(), rnd() * 700], k * 4);
    lens[k] = 18 + 70 * rnd();
  }
  rain.setAttribute('aDrop', new THREE.InstancedBufferAttribute(drops, 4));
  rain.setAttribute('aLen', new THREE.InstancedBufferAttribute(lens, 1));
  rain.instanceCount = o.rain;
  const rainMesh = new THREE.Mesh(rain, rainMaterial(o.palette, time));
  rainMesh.frustumCulled = false;
  rainMesh.renderOrder = 10;
  group.add(rainMesh);

  if (o.dressing) group.add(dressing(o, towers, rnd, time));

  // ---- holographic globes on the tallest towers
  const tallest = [...towers].sort((a, b) => b.h - a.h).slice(0, o.globes);
  const globes: THREE.Group[] = [];
  const wire = new THREE.LineBasicMaterial({ color: color(o.palette.neonA).multiplyScalar(2.0), transparent: true, opacity: 0.85, blending: THREE.AdditiveBlending, depthWrite: false, fog: false });
  const shell = globeShell(o.palette);
  for (const t of tallest) {
    const r = Math.max(8, Math.min(t.w, t.d) * 0.9);
    const g = new THREE.Group();
    g.add(new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.IcosahedronGeometry(r, 2)), wire));
    const ring = new THREE.Mesh(new THREE.TorusGeometry(r * 1.35, 0.25, 6, 96), new THREE.MeshBasicMaterial({ color: color(o.palette.neonB).multiplyScalar(2.2), fog: false }));
    ring.rotation.x = Math.PI / 2.4;
    g.add(ring);
    g.add(new THREE.Mesh(new THREE.SphereGeometry(r * 1.02, 32, 16), shell));
    g.position.set(t.x, t.h + r * 1.6, t.z);
    group.add(g);
    globes.push(g);
  }

  const plaza = new THREE.Vector3(0, 0, 0);
  const heightAt = (x: number, z: number): number => {
    let h = 0;
    for (const t of towers) {
      const inside = t.round ? Math.hypot(x - t.x, z - t.z) <= t.w : Math.abs(x - t.x) <= t.w && Math.abs(z - t.z) <= t.d;
      if (inside) h = Math.max(h, t.h);
    }
    return h;
  };
  const clearance = (p: THREE.Vector3): number => {
    let best = Infinity;
    for (const t of towers) {
      let dx: number;
      let dz: number;
      if (t.round) {
        const d = Math.hypot(p.x - t.x, p.z - t.z) - t.w;
        dx = d;
        dz = -Infinity;
      } else {
        dx = Math.abs(p.x - t.x) - t.w;
        dz = Math.abs(p.z - t.z) - t.d;
      }
      const dy = p.y - t.h;
      const outside = Math.hypot(Math.max(dx, 0), Math.max(dz, 0), Math.max(dy, 0));
      const inside = Math.min(Math.max(dx, dz, dy), 0);
      best = Math.min(best, outside + inside);
    }
    return Math.min(best, p.y);
  };

  return {
    group,
    towers,
    plaza,
    heightAt,
    clearance,
    update(t: number) {
      time.value = t;
      globes.forEach((g, k) => {
        g.rotation.y = t * (0.25 + 0.05 * k);
      });
    },
    dress(scene, camera, renderer) {
      scene.fog = new THREE.FogExp2(color(o.palette.haze).getHex(), o.haze);
      if (renderer !== undefined) {
        const envScene = new THREE.Scene();
        const envDome = skyDome(o.palette);
        envDome.scale.setScalar(10);
        envScene.add(envDome);
        // A few soft city-glow patches low on the horizon, so reflections carry the city's colour.
        const glow = (hex: string, x: number, z: number) => {
          const m = new THREE.Mesh(new THREE.SphereGeometry(0.9, 16, 8), new THREE.MeshBasicMaterial({ color: color(hex).multiplyScalar(1.5) }));
          m.position.set(x, 0.6, z);
          envScene.add(m);
        };
        glow(o.palette.neonA, 6, 0);
        glow(o.palette.neonB, -5, 3);
        glow(o.palette.cool, 0, -6);
        const pmrem = new THREE.PMREMGenerator(renderer);
        scene.environment = pmrem.fromScene(envScene, 0.04).texture;
        scene.environmentIntensity = 0.6;
        pmrem.dispose();
      }
      const dome = skyDome(o.palette);
      dome.scale.setScalar(camera.far * 0.95);
      dome.onBeforeRender = (_r, _s, cam) => {
        dome.position.copy(cam.position);
      };
      scene.add(dome);
      scene.add(new THREE.HemisphereLight(color('#2a3a8a'), color('#05060c'), 0.35));
      const moon = new THREE.DirectionalLight(color('#9fb4ff'), 0.25);
      moon.position.set(-400, 600, -300);
      scene.add(moon);
    },
  };
}
