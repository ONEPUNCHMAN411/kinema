/**
 * Native VFX primitives: a raymarched volumetric fireball, an ember field, a shockwave ring and an
 * interactive light that lets the fire light its surroundings.
 *
 * Built from the v8 VFX research (docs/PLAN-V8.md, E6): film explosions read as real because of
 * (1) volume with temperature-driven blackbody emission and dark smoke where it cools, (2) slow
 * large-scale billowing with fast small detail, (3) 5-10 layers (core, smoke, embers, shockwave,
 * flash, debris), and (4) the fire lighting what is near it. These are the native layers; the
 * Blender bridge adds simulated hero volumes later. All shaders here are written for Kinema (no
 * Shadertoy code, whose default licence is non-commercial).
 *
 * Everything is a pure function of time: `update(t)` with composition seconds. Motion blur comes
 * from CineCanvas's sub-frame accumulation, so embers streak correctly at any shutter.
 */

import * as THREE from 'three';
import { createRandom } from '../math/random.ts';
import { tagVfx } from './vfxLayers.ts';

const NOISE = /* glsl */ `
float vHash(vec3 p) { p = fract(p * 0.3183099 + 0.1); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float vNoise(vec3 x) {
  vec3 i = floor(x); vec3 f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(vHash(i), vHash(i + vec3(1,0,0)), f.x), mix(vHash(i + vec3(0,1,0)), vHash(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(vHash(i + vec3(0,0,1)), vHash(i + vec3(1,0,1)), f.x), mix(vHash(i + vec3(0,1,1)), vHash(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float vFbm(vec3 p) { float a = 0.5, s = 0.0; for (int i = 0; i < 5; i++) { s += a * vNoise(p); p = p * 2.03 + vec3(1.7, 9.2, 3.1); a *= 0.5; } return s; }
// Blackbody-like ramp for a normalised temperature t in 0..1 (dark red, orange, yellow, white).
vec3 vBlackbody(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 c = mix(vec3(0.35, 0.03, 0.0), vec3(1.0, 0.35, 0.03), smoothstep(0.0, 0.45, t));
  c = mix(c, vec3(1.0, 0.75, 0.3), smoothstep(0.45, 0.8, t));
  return mix(c, vec3(1.0, 0.95, 0.85), smoothstep(0.8, 1.0, t));
}
`;

export interface FireballOptions {
  /** World centre and final radius (m). */
  center: THREE.Vector3;
  radius: number;
  /** Time (s) the blast starts, how long it grows to full size, and how long it takes to cool. */
  start: number;
  grow?: number;
  cool?: number;
  /** Emission strength (linear; the bloom does the rest). Default 2.6. */
  intensity?: number;
  seed?: number;
  /** Raymarch steps. Default 56 (more is smoother, slower). */
  steps?: number;
}

export interface Fireball {
  mesh: THREE.Mesh;
  update(t: number): void;
  /** 0..1 heat at time t: drives the interactive light and the flash. */
  heat(t: number): number;
}

/**
 * A volumetric fireball: a raymarch through fbm density inside a sphere. Density is shaped by the
 * radius (dense core, ragged edge), billows outward over time, and its temperature falls from the
 * core and over the blast's life, so hot regions emit (blackbody) and cooled regions absorb as smoke.
 */
export function fireball(o: FireballOptions): Fireball {
  const grow = o.grow ?? 0.9;
  const cool = o.cool ?? 4.5;
  const seed = createRandom(`fireball-${o.seed ?? 1}`)() * 100;
  const uniforms = {
    uAge: { value: 0 },
    uGrow: { value: grow },
    uCool: { value: cool },
    uIntensity: { value: o.intensity ?? 2.6 },
    uSeed: { value: seed },
  };
  const material = new THREE.ShaderMaterial({
    uniforms,
    vertexShader: /* glsl */ `
varying vec3 vObj;
varying vec3 vCamObj;
void main() {
  vObj = position;
  vCamObj = (inverse(modelMatrix) * vec4(cameraPosition, 1.0)).xyz;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`,
    fragmentShader: /* glsl */ `
uniform float uAge, uGrow, uCool, uIntensity, uSeed;
varying vec3 vObj;
varying vec3 vCamObj;
${NOISE}
// Unit sphere in object space; the mesh is scaled to the blast radius.
vec2 hitSphere(vec3 ro, vec3 rd) {
  float b = dot(ro, rd); float c = dot(ro, ro) - 1.0; float h = b * b - c;
  if (h < 0.0) return vec2(-1.0);
  h = sqrt(h); return vec2(-b - h, -b + h);
}
void main() {
  if (uAge <= 0.0) discard;
  vec3 ro = vCamObj;
  vec3 rd = normalize(vObj - vCamObj);
  vec2 hit = hitSphere(ro, rd);
  float t0 = max(hit.x, 0.0), t1 = hit.y;
  if (t1 <= t0) discard;
  float grow = 1.0 - pow(1.0 - clamp(uAge / uGrow, 0.0, 1.0), 3.0);   // fast out, slow in
  float life = clamp(uAge / uCool, 0.0, 1.0);
  const int STEPS = ${'${STEPS}'};
  float dt = (t1 - t0) / float(STEPS);
  vec3 col = vec3(0.0); float trans = 1.0;
  // Per-pixel jitter so steps never band (accumulation averages it out).
  float j = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
  for (int i = 0; i < STEPS; i++) {
    float tt = t0 + (float(i) + j) * dt;
    vec3 p = ro + rd * tt;
    float r = length(p);
    // Billow: noise advected outward and slowly churning; large scale slow, small scale fast.
    vec3 q = p * 2.2 - normalize(p + 1e-4) * uAge * 0.9 + vec3(uSeed);
    float n = vFbm(q + vec3(0.0, -uAge * 0.6, 0.0)) + 0.35 * vFbm(q * 3.1 + uAge * 1.7);
    float shell = grow * (0.62 + 0.38 * life);
    float rn = r / max(shell, 1e-3);
    // The outline is pushed in and out by the noise (cauliflower lobes, not a ball), and inside it
    // the density is the noise itself.
    float edge = rn - (n - 0.5) * 0.75;
    float d = clamp((n - 0.36 + (1.0 - rn) * 0.6) * 2.6, 0.0, 1.0) * smoothstep(0.95, 0.7, edge);
    d *= 1.0 - smoothstep(0.75, 1.0, life) * 0.6;
    if (d < 0.004) continue;
    // Temperature: hot pockets where the noise is high and near the core, cooling over the life;
    // the cool parts read as dark smoke wrapped round the fire.
    // White only in the first instants (flash); the body is yellow-orange and cools slowly.
    float flash = exp(-uAge * 5.0) * 0.35;
    float temp = (1.0 - rn) * 0.6 + (n - 0.5) * 1.5 - life * 0.6 + 0.12 + flash;
    vec3 emit = vBlackbody(temp) * smoothstep(0.15, 0.7, temp) * uIntensity;
    // Smoke is lit by the fire inside it (warm, fading with the blast), never a flat grey.
    vec3 glow = vec3(1.0, 0.42, 0.12) * 0.22 * (1.0 - life) * (1.0 - rn * 0.6);
    vec3 smoke = (vec3(0.014, 0.010, 0.008) + glow) * (0.5 + 0.8 * n);
    float sigma = d * mix(9.0, 2.5, smoothstep(0.1, 0.6, temp));
    float a = 1.0 - exp(-sigma * dt * 3.0);
    col += trans * a * (emit + smoke * (1.0 - smoothstep(0.0, 0.3, temp)));
    trans *= 1.0 - a;
    if (trans < 0.02) break;
  }
  float alpha = 1.0 - trans;
  if (alpha < 0.003) discard;
  gl_FragColor = vec4(col, alpha);
}`.replace('${STEPS}', String(o.steps ?? 56)),
    transparent: true,
    depthWrite: false,
    // Premultiplied: colour already carries its own coverage.
    blending: THREE.CustomBlending,
    blendSrc: THREE.OneFactor,
    blendDst: THREE.OneMinusSrcAlphaFactor,
    side: THREE.BackSide,
    fog: false,
  });
  const mesh = new THREE.Mesh(new THREE.SphereGeometry(1, 48, 24), material);
  tagVfx(mesh, 'fireball');
  mesh.position.copy(o.center);
  mesh.scale.setScalar(o.radius);
  mesh.frustumCulled = false;
  mesh.renderOrder = 5;
  const heat = (t: number) => {
    const age = t - o.start;
    if (age <= 0) return 0;
    const flash = Math.exp(-age * 6) * 1.0;
    const body = Math.max(0, 1 - age / cool) ** 1.6 * 0.6;
    return Math.min(1, flash + body);
  };
  return {
    mesh,
    heat,
    update(t: number) {
      uniforms.uAge.value = Math.max(0, t - o.start);
      mesh.visible = t >= o.start && t - o.start < cool * 1.4;
    },
  };
}

export interface EmberOptions {
  origin: THREE.Vector3;
  count?: number;
  start: number;
  /** Launch speed range (m/s) and lifetime range (s). */
  speed?: [number, number];
  life?: [number, number];
  /** Gravity (m/s^2, negative pulls down); space scenes use 0. */
  gravity?: number;
  /** Drag per second (0..1 of velocity lost). */
  drag?: number;
  /** Ember size in metres at birth. */
  size?: number;
  /** Bias the launch toward this direction (unit vector) with this weight 0..1. */
  bias?: THREE.Vector3;
  biasWeight?: number;
  seed?: number;
}

export interface Embers {
  mesh: THREE.Mesh;
  update(t: number): void;
}

/**
 * Embers: camera-facing quads moved analytically (launch, drag, gravity, a little turbulence),
 * cooling from white through orange to dark red and shrinking as they die. Stateless, so any
 * frame and any sub-frame sample can be drawn independently.
 */
export function embers(o: EmberOptions): Embers {
  const n = o.count ?? 1200;
  const rnd = createRandom(`embers-${o.seed ?? 1}`);
  const [s0, s1] = o.speed ?? [20, 120];
  const [l0, l1] = o.life ?? [1.2, 4.0];
  const bias = (o.bias ?? new THREE.Vector3(0, 0, 0)).clone().normalize();
  const bw = o.biasWeight ?? 0;
  const vel = new Float32Array(n * 3);
  const meta = new Float32Array(n * 2); // life, size jitter
  for (let k = 0; k < n; k++) {
    const z = rnd() * 2 - 1;
    const a = rnd() * Math.PI * 2;
    const r = Math.sqrt(1 - z * z);
    const dir = new THREE.Vector3(r * Math.cos(a), z, r * Math.sin(a)).lerp(bias, bw * rnd()).normalize();
    const sp = s0 + (s1 - s0) * Math.pow(rnd(), 1.6);
    vel.set([dir.x * sp, dir.y * sp, dir.z * sp], k * 3);
    meta.set([l0 + (l1 - l0) * rnd(), 0.5 + rnd()], k * 2);
  }
  const g = new THREE.InstancedBufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, -1, 0, 1, 1, 0, -1, 1, 0], 3));
  g.setAttribute('aVel', new THREE.InstancedBufferAttribute(vel, 3));
  g.setAttribute('aMeta', new THREE.InstancedBufferAttribute(meta, 2));
  g.instanceCount = n;
  const uniforms = {
    uAge: { value: 0 },
    uOrigin: { value: o.origin.clone() },
    uGravity: { value: o.gravity ?? -9.8 },
    uDrag: { value: o.drag ?? 0.6 },
    uSize: { value: o.size ?? 0.35 },
  };
  const material = new THREE.ShaderMaterial({
    uniforms,
    vertexShader: /* glsl */ `
attribute vec3 aVel;
attribute vec2 aMeta;
uniform float uAge, uGravity, uDrag, uSize;
uniform vec3 uOrigin;
varying vec2 vUv;
varying float vHeat;
${NOISE}
void main() {
  float life = aMeta.x;
  float a = uAge / life;
  vUv = position.xy;
  if (uAge <= 0.0 || a >= 1.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); vHeat = 0.0; return; }
  // Exponential drag: x = v (1 - e^{-k t}) / k, plus gravity, plus a slow turbulent drift.
  float k = max(uDrag, 1e-3);
  vec3 p = uOrigin + aVel * (1.0 - exp(-k * uAge)) / k + vec3(0.0, 0.5 * uGravity * uAge * uAge, 0.0);
  p += (vec3(vNoise(aVel * 0.1 + uAge), vNoise(aVel * 0.13 - uAge), vNoise(aVel * 0.07 + 3.0 + uAge)) - 0.5) * 6.0 * a;
  vHeat = 1.0 - a;
  float size = uSize * aMeta.y * (0.3 + 0.7 * (1.0 - a));
  vec4 mv = viewMatrix * vec4(p, 1.0);
  mv.xy += position.xy * size;
  gl_Position = projectionMatrix * mv;
}`,
    fragmentShader: /* glsl */ `
varying vec2 vUv;
varying float vHeat;
${NOISE}
void main() {
  float r = length(vUv);
  float a = smoothstep(1.0, 0.0, r);
  vec3 c = vBlackbody(0.25 + 0.85 * vHeat) * (0.6 + 4.0 * vHeat * vHeat);
  gl_FragColor = vec4(c * a, a);
}`,
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    fog: false,
  });
  const mesh = new THREE.Mesh(g, material);
  tagVfx(mesh, 'embers');
  mesh.frustumCulled = false;
  mesh.renderOrder = 6;
  return {
    mesh,
    update(t: number) {
      uniforms.uAge.value = t - o.start;
      mesh.visible = t >= o.start && t - o.start < l1;
    },
  };
}

export interface ShockwaveOptions {
  center: THREE.Vector3;
  /** Plane normal of the ring (the blast's equator). */
  normal?: THREE.Vector3;
  start: number;
  /** Expansion speed (m/s), life (s) and ring width as a fraction of its radius. */
  speed?: number;
  life?: number;
  width?: number;
  color?: string;
  intensity?: number;
}

export interface Shockwave {
  mesh: THREE.Mesh;
  update(t: number): void;
}

/** An expanding ring of compressed, glowing gas: bright leading edge, soft fading tail, ragged. */
export function shockwave(o: ShockwaveOptions): Shockwave {
  const uniforms = {
    uAge: { value: 0 },
    uLife: { value: o.life ?? 2.5 },
    uWidth: { value: o.width ?? 0.12 },
    uColor: { value: new THREE.Color(o.color ?? '#ffd2a0').convertSRGBToLinear().multiplyScalar(o.intensity ?? 3) },
  };
  const material = new THREE.ShaderMaterial({
    uniforms,
    vertexShader: /* glsl */ `varying vec2 vP; void main() { vP = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: /* glsl */ `
uniform float uAge, uLife, uWidth; uniform vec3 uColor; varying vec2 vP;
${NOISE}
void main() {
  float r = length(vP);
  float ang = atan(vP.y, vP.x);
  float rag = 0.04 * (vFbm(vec3(cos(ang) * 3.0, sin(ang) * 3.0, uAge)) - 0.5);
  float edge = 1.0 + rag;
  float band = smoothstep(edge - uWidth, edge, r) * smoothstep(edge + 0.01, edge - 0.005, r);
  float fade = pow(1.0 - clamp(uAge / uLife, 0.0, 1.0), 1.5);
  float a = band * fade;
  if (a < 0.002) discard;
  gl_FragColor = vec4(uColor * a, a);
}`,
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    side: THREE.DoubleSide,
    fog: false,
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2.2, 2.2), material);
  tagVfx(mesh, 'shockwave');
  mesh.position.copy(o.center);
  mesh.lookAt(o.center.clone().add(o.normal ?? new THREE.Vector3(0, 1, 0)));
  mesh.frustumCulled = false;
  const speed = o.speed ?? 400;
  return {
    mesh,
    update(t: number) {
      const age = t - o.start;
      uniforms.uAge.value = age;
      mesh.visible = age > 0 && age < uniforms.uLife.value;
      mesh.scale.setScalar(Math.max(0.001, speed * age));
    },
  };
}

/**
 * The fire lights its surroundings (VFX-NOLIGHT): a point light at the blast whose intensity and
 * colour follow `heat(t)` (0..1), white-hot at the flash and orange as it cools.
 */
export function blastLight(center: THREE.Vector3, range: number, peak = 2.0e6): { light: THREE.PointLight; update(heat: number): void } {
  const light = new THREE.PointLight(0xffffff, 0, range, 2);
  light.position.copy(center);
  tagVfx(light, 'light');
  const hot = new THREE.Color('#fff2dc').convertSRGBToLinear();
  const warm = new THREE.Color('#ff7a1f').convertSRGBToLinear();
  return {
    light,
    update(heat: number) {
      light.intensity = peak * heat * heat;
      light.color.copy(warm).lerp(hot, Math.min(1, heat * 1.2));
      light.visible = heat > 0.001;
    },
  };
}
