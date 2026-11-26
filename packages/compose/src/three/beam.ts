/**
 * Beam stack (UPGRADE-PLAN E2): a weapon or energy beam built from the layers that make one read as
 * light rather than a coloured stick:
 *   core     a thin white-hot ribbon (temperature colour via blackbody), always facing the camera
 *   glow     a wider ribbon in the beam's colour, soft Gaussian falloff
 *   flare    sprites at the emitter and the impact, with a horizontal anamorphic streak
 *   sparks   particles thrown back from the impact (P9 system), additive
 *   light    a point light at the impact (and a weaker one at the emitter) so nearby surfaces react
 * The beam switches on over two frames, flickers slightly (seeded), and fades over `fade` seconds.
 * Every layer is tagged for VFX-NOLIGHT / VFX-LAYERS. Heat distortion (screen-space refraction) is
 * a finishing-stage job and is not drawn here.
 */

import * as THREE from 'three';
import { createRandom } from '../math/random.ts';
import { kelvinToRgb } from './finish.ts';
import { ParticleSystem, particlePoints } from './particles.ts';
import { softSprite } from './particles.ts';
import { tagVfx } from './vfxLayers.ts';

export interface BeamOptions {
  from: THREE.Vector3 | ((t: number) => THREE.Vector3);
  to: THREE.Vector3 | ((t: number) => THREE.Vector3);
  /** Beam colour (glow, light). Default a hot cyan. */
  color?: THREE.ColorRepresentation;
  /** Core temperature in kelvin (blackbody), default 9000 (blue-white). */
  coreKelvin?: number;
  /** Core and glow half-widths, world units. */
  width?: number;
  glowWidth?: number;
  start: number;
  duration: number;
  fade?: number;
  /** Peak light intensity at the impact (three.js units). Default: about 6 lux on the surface at
   * the light's stand-off distance (the light sits `lightRange * 0.06` back along the beam, so
   * it never touches the surface and blows out). */
  light?: number;
  lightRange?: number;
  sparks?: number;
  seed?: number | string;
  group?: string;
  intensity?: number;
}

export interface Beam {
  group: THREE.Group;
  update(t: number, camera: THREE.Camera): void;
  /** 0-1 brightness envelope at time t. */
  level(t: number): number;
}

const RIBBON_VERT = /* glsl */ `
uniform vec3 uFrom; uniform vec3 uTo; uniform float uWidth;
attribute float side; attribute float along;
varying float vSide; varying float vAlong;
void main() {
  vec3 p = mix(uFrom, uTo, along);
  vec3 axis = normalize(uTo - uFrom);
  vec3 toCam = normalize(cameraPosition - p);
  vec3 s = normalize(cross(axis, toCam));
  vSide = side; vAlong = along;
  gl_Position = projectionMatrix * viewMatrix * vec4(p + s * side * uWidth, 1.0);
}`;

const RIBBON_FRAG = /* glsl */ `
uniform vec3 uColor; uniform float uLevel; uniform float uSharp;
varying float vSide; varying float vAlong;
void main() {
  float across = exp(-vSide * vSide * uSharp);
  // Tapers at both ends so the beam does not stop on a hard edge.
  float ends = smoothstep(0.0, 0.015, vAlong) * smoothstep(1.0, 0.985, vAlong);
  gl_FragColor = vec4(uColor * across * ends * uLevel, 1.0);
}`;

function ribbon(width: number, color: THREE.Color, sharp: number): { mesh: THREE.Mesh; mat: THREE.ShaderMaterial } {
  const g = new THREE.BufferGeometry();
  const segs = 64;
  const side: number[] = [], along: number[] = [], pos: number[] = [], idx: number[] = [];
  for (let i = 0; i <= segs; i++) {
    for (const s of [-1, 1]) {
      side.push(s);
      along.push(i / segs);
      pos.push(0, 0, 0);
    }
    if (i < segs) idx.push(i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 1, i * 2 + 3, i * 2 + 2);
  }
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('side', new THREE.Float32BufferAttribute(side, 1));
  g.setAttribute('along', new THREE.Float32BufferAttribute(along, 1));
  g.setIndex(idx);
  const mat = new THREE.ShaderMaterial({
    vertexShader: RIBBON_VERT,
    fragmentShader: RIBBON_FRAG,
    uniforms: { uFrom: { value: new THREE.Vector3() }, uTo: { value: new THREE.Vector3() }, uWidth: { value: width }, uColor: { value: color }, uLevel: { value: 0 }, uSharp: { value: sharp } },
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    transparent: true,
    side: THREE.DoubleSide,
  });
  const mesh = new THREE.Mesh(g, mat);
  mesh.frustumCulled = false;
  return { mesh, mat };
}

function flare(color: THREE.Color, size: number): THREE.Group {
  const g = new THREE.Group();
  const dot = new THREE.Sprite(new THREE.SpriteMaterial({ map: softSprite(), color, blending: THREE.AdditiveBlending, depthWrite: false, transparent: true, opacity: 0.8 }));
  dot.scale.setScalar(size);
  const streak = new THREE.Sprite(new THREE.SpriteMaterial({ map: softSprite(), color, blending: THREE.AdditiveBlending, depthWrite: false, transparent: true, opacity: 0.3 }));
  streak.scale.set(size * 5, size * 0.12, 1);
  g.add(dot, streak);
  return g;
}

export function beam(o: BeamOptions): Beam {
  const at = (v: THREE.Vector3 | ((t: number) => THREE.Vector3), t: number) => (typeof v === 'function' ? v(t) : v);
  const group = new THREE.Group();
  group.name = 'kinema-beam';
  const name = o.group ?? 'beam';
  const color = new THREE.Color(o.color ?? 0x4fd8ff);
  const coreRgb = kelvinToRgb(o.coreKelvin ?? 9000);
  const coreColor = new THREE.Color(coreRgb[0], coreRgb[1], coreRgb[2]).multiplyScalar(2.5);
  const width = o.width ?? 0.04;
  const core = ribbon(width, coreColor, 6);
  const glow = ribbon(o.glowWidth ?? width * 8, color.clone().multiplyScalar(0.8), 2.5);
  tagVfx(core.mesh, 'core', name);
  tagVfx(glow.mesh, 'glow', name);
  const flareSize = (o.glowWidth ?? width * 8) * 2.2;
  const emitFlare = tagVfx(flare(color.clone().lerp(new THREE.Color(1, 1, 1), 0.4), flareSize * 0.7), 'flare', name);
  const hitFlare = tagVfx(flare(color.clone().lerp(new THREE.Color(1, 1, 1), 0.6), flareSize), 'flare', name);
  const impact = new THREE.PointLight(color, 0, o.lightRange ?? 30, 2);
  const muzzle = new THREE.PointLight(color, 0, (o.lightRange ?? 30) * 0.5, 2);
  tagVfx(impact, 'light', name);
  tagVfx(muzzle, 'light', name);
  group.add(glow.mesh, core.mesh, emitFlare, hitFlare, impact, muzzle);
  // Sparks are emitted at the origin of their own group, which follows the impact point.
  const sparkGroup = new THREE.Group();
  const sparkSys = new ParticleSystem({ seed: `${o.seed ?? 'beam'}-sparks`, emitter: { kind: 'point', at: [0, 0, 0] }, rate: o.sparks ?? 400, speed: 6 * (o.glowWidth ?? width * 8), spread: 70, life: 0.5, lifeJitter: 0.5, gravity: [0, -9.81 * width, 0], drag: 1.5, max: 4000, emitFor: o.duration });
  const sparks = particlePoints(sparkSys, { size: width * 2.5, color: [0xfff2c0, 0xff6a1a], additive: true, fadeIn: 0.02, fadeOut: 0.6 });
  tagVfx(sparks.points, 'sparks', name);
  sparkGroup.add(sparks.points);
  group.add(sparkGroup);
  const r = createRandom(o.seed ?? 'beam');
  const flick = Array.from({ length: 512 }, () => r());
  const fade = o.fade ?? 0.25;
  const level = (t: number) => {
    const u = t - o.start;
    if (u < 0 || u > o.duration + fade) return 0;
    const on = Math.min(1, u / (1 / 15)); // about two frames at 30 fps
    const off = u > o.duration ? 1 - (u - o.duration) / fade : 1;
    const f = 0.9 + 0.1 * flick[Math.floor(u * 60) % flick.length]!;
    return Math.max(0, on * off * f) * (o.intensity ?? 1);
  };
  const dir = new THREE.Vector3();
  return {
    group,
    level,
    update(t: number) {
      const a = at(o.from, t);
      const b = at(o.to, t);
      const l = level(t);
      for (const m of [core.mat, glow.mat]) {
        m.uniforms.uFrom!.value.copy(a);
        m.uniforms.uTo!.value.copy(b);
        m.uniforms.uLevel!.value = l;
      }
      emitFlare.position.copy(a);
      hitFlare.position.copy(b);
      emitFlare.visible = hitFlare.visible = core.mesh.visible = glow.mesh.visible = l > 0.001;
      const standoff = (o.lightRange ?? 30) * 0.06;
      dir.subVectors(a, b).normalize();
      impact.position.copy(b).addScaledVector(dir, standoff);
      muzzle.position.copy(a).addScaledVector(dir, -standoff);
      const peak = o.light ?? 6 * standoff * standoff;
      impact.intensity = peak * l;
      muzzle.intensity = peak * 0.3 * l;
      impact.visible = muzzle.visible = l > 0.001;
      // Sparks fly back towards the emitter side of the surface.
      sparkGroup.position.copy(b);
      sparkGroup.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);
      sparks.update(Math.max(0, t - o.start));
      sparkGroup.visible = t >= o.start;
    },
  };
}
