/**
 * v7 Act III: an alien mothership attacks Earth, and Earth breaks apart.
 *
 * Assets (free, recorded in build.sh with their licences): NASA Blue Marble Next Generation (day),
 * the Blue Marble cloud composite and the Black Marble 2016 city lights (public domain); the
 * mothership "Pancake" and the fighters "Omen" and "Bob" from Quaternius' Ultimate Spaceships pack
 * (CC0). Built here because they are simple: the atmosphere rim, the glowing cracks, the beam, the
 * flash, the shockwave and the breaking of Earth into chunks (a Voronoi split of a sphere).
 *
 * Light is the film's one sun; the night side shows only its city lights; ember is the one accent
 * (engines, beam, molten rock). Every function of time here is pure.
 */

import * as THREE from 'three';
import { TL } from './timeline.ts';
import { SUN_DIR } from './moon.ts';

export const EARTH_R = 280;
export const EARTH_C = new THREE.Vector3(40, -409, -1750);
/** Turn Earth so the lit limb shows Africa and Europe, the night side Asia's lights. */
const EARTH_ROT = new THREE.Euler(0.38, 2.15, 0.12);

const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
const prog = (t: number, a: number, d: number) => clamp01((t - a) / d);
const smooth = (x: number) => x * x * (3 - 2 * x);
const easeOut = (x: number) => 1 - (1 - x) * (1 - x) * (1 - x);
const easeIn = (x: number) => x * x * x;

function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// ---------------------------------------------------------------------------------------------
// Earth.

const CELL_GLSL = /* glsl */ `
vec3 h3(vec3 p) { p = vec3(dot(p, vec3(127.1, 311.7, 74.7)), dot(p, vec3(269.5, 183.3, 246.1)), dot(p, vec3(113.5, 271.9, 124.6))); return fract(sin(p) * 43758.5453); }
// Distance to the nearest cell edge (F2 - F1) of a 3D cellular pattern: cracks.
float cellEdge(vec3 p) {
  vec3 i = floor(p); vec3 f = fract(p);
  float f1 = 9.0, f2 = 9.0;
  for (int x = -1; x <= 1; x++) for (int y = -1; y <= 1; y++) for (int z = -1; z <= 1; z++) {
    vec3 g = vec3(float(x), float(y), float(z));
    vec3 o = h3(i + g);
    float d = length(g + o - f);
    if (d < f1) { f2 = f1; f1 = d; } else if (d < f2) { f2 = d; }
  }
  return f2 - f1;
}`;

export interface Earth {
  group: THREE.Group;
  surface: THREE.Mesh;
  clouds: THREE.Mesh;
  atmosphere: THREE.Mesh;
  uniforms: { uCrack: { value: number }; uGlow: { value: number }; uImpact: { value: THREE.Vector3 } };
  /** A world point on the surface facing `from` (where the beam lands). */
  impactPoint: THREE.Vector3;
}

export function buildEarth(scene: THREE.Scene, day: THREE.Texture, clouds: THREE.Texture, night: THREE.Texture, impactFrom: THREE.Vector3): Earth {
  const group = new THREE.Group();
  group.position.copy(EARTH_C);
  group.rotation.copy(EARTH_ROT);
  group.updateMatrixWorld(true);
  const toLocal = new THREE.Matrix4().copy(group.matrixWorld).invert();
  const impactDirWorld = impactFrom.clone().sub(EARTH_C).normalize();
  const impactLocal = impactDirWorld.clone().transformDirection(toLocal);
  const impactPoint = EARTH_C.clone().addScaledVector(impactDirWorld, EARTH_R);

  const uniforms = { uCrack: { value: 0 }, uGlow: { value: 0 }, uImpact: { value: impactLocal } };
  const mat = new THREE.MeshStandardMaterial({ map: day, roughness: 0.85, metalness: 0, emissiveMap: night, emissive: new THREE.Color(1.0, 0.78, 0.5), emissiveIntensity: 1.6 });
  mat.onBeforeCompile = (shader) => {
    shader.uniforms.uSunW = { value: SUN_DIR.clone() };
    shader.uniforms.uCrack = uniforms.uCrack;
    shader.uniforms.uGlow = uniforms.uGlow;
    shader.uniforms.uImpact = uniforms.uImpact;
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vNW;\nvarying vec3 vLocal;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvNW = normalize(mat3(modelMatrix) * objectNormal);\nvLocal = normalize(position);');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>\nuniform vec3 uSunW;\nuniform float uCrack;\nuniform float uGlow;\nuniform vec3 uImpact;\nvarying vec3 vNW;\nvarying vec3 vLocal;\n${CELL_GLSL}`)
      .replace(
        '#include <emissivemap_fragment>',
        `#include <emissivemap_fragment>
        // City lights only where the sun is down.
        float day = dot(normalize(vNW), normalize(uSunW));
        totalEmissiveRadiance *= 1.0 - smoothstep(-0.12, 0.12, day);
        // Cracks spread from the impact over the surface, glowing ember along cell edges.
        float ang = acos(clamp(dot(vLocal, normalize(uImpact)), -1.0, 1.0));
        float reach = uCrack * 3.2;
        float front = 1.0 - smoothstep(reach - 0.25, reach, ang);
        float e = cellEdge(vLocal * 7.0);
        float crack = (1.0 - smoothstep(0.0, 0.06, e)) * front;
        float e2 = cellEdge(vLocal * 19.0 + 3.1);
        crack = max(crack, (1.0 - smoothstep(0.0, 0.05, e2)) * front * 0.6 * smoothstep(0.0, 0.8, reach - ang));
        totalEmissiveRadiance += vec3(1.0, 0.5, 0.18) * crack * uGlow * 9.0;
        float hot = exp(-ang * ang * 40.0) * step(0.001, uCrack);
        totalEmissiveRadiance += vec3(1.0, 0.75, 0.45) * hot * uGlow * 12.0;`,
      );
  };
  mat.customProgramCacheKey = () => 'kinema-earth';
  const surface = new THREE.Mesh(new THREE.SphereGeometry(EARTH_R, 256, 128), mat);
  group.add(surface);

  const cloudMat = new THREE.MeshStandardMaterial({ color: 0xffffff, alphaMap: clouds, transparent: true, depthWrite: false, roughness: 1, metalness: 0, opacity: 0.85 });
  const cloudMesh = new THREE.Mesh(new THREE.SphereGeometry(EARTH_R * 1.006, 192, 96), cloudMat);
  group.add(cloudMesh);

  // The atmosphere: a thin rim on the lit limb only, so it reads as air and not as a glow.
  const atmo = new THREE.Mesh(
    new THREE.SphereGeometry(EARTH_R * 1.035, 128, 64),
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      side: THREE.BackSide,
      uniforms: { uSun: { value: SUN_DIR.clone() }, uStrength: { value: 1 } },
      vertexShader: 'varying vec3 vN; varying vec3 vV; void main() { vec4 w = modelMatrix * vec4(position, 1.0); vN = normalize(mat3(modelMatrix) * normal); vV = normalize(w.xyz - cameraPosition); gl_Position = projectionMatrix * viewMatrix * w; }',
      fragmentShader: `uniform vec3 uSun; uniform float uStrength; varying vec3 vN; varying vec3 vV;
        void main() {
          float rim = pow(1.0 - abs(dot(normalize(vN), -normalize(vV))), 3.0);
          float lit = smoothstep(-0.2, 0.4, dot(normalize(-vN), normalize(uSun)));
          gl_FragColor = vec4(vec3(0.35, 0.55, 0.95) * rim * lit * 0.9 * uStrength, 1.0);
        }`,
    }),
  );
  group.add(atmo);
  scene.add(group);
  return { group, surface, clouds: cloudMesh, atmosphere: atmo, uniforms, impactPoint };
}

// ---------------------------------------------------------------------------------------------
// The fleet.

export interface Fleet {
  mother: THREE.Group;
  motherCore: THREE.Mesh;
  fighters: { obj: THREE.Group; from: THREE.Vector3; dir: THREE.Vector3; speed: number; t0: number }[];
}

/** Mothership keys: it slides over the camera from behind, then takes station facing Earth. */
const MOTHER_KEYS: [number, [number, number, number]][] = [
  [TL.mothership, [0, 95, 20]],
  [TL.mothership + 3.3, [8, 80, -245]],
  [TL.mothership + 6.3, [-30, 60, -520]],
  [TL.charge + 1.0, [-92, 22, -1000]],
  [TL.end, [-96, 20, -1020]],
];

function keyed(keys: [number, [number, number, number]][], t: number, out: THREE.Vector3): THREE.Vector3 {
  if (t <= keys[0][0]) return out.set(...keys[0][1]);
  for (let i = 0; i < keys.length - 1; i++) {
    const [ta, a] = keys[i];
    const [tb, b] = keys[i + 1];
    if (t <= tb) {
      // Catmull-Rom through the neighbours, time-parameterised, then a smoothstep on the last leg.
      const u = (t - ta) / (tb - ta);
      const p0 = keys[Math.max(0, i - 1)][1];
      const p3 = keys[Math.min(keys.length - 1, i + 2)][1];
      const cr = (k: number) => {
        const v0 = p0[k], v1 = a[k], v2 = b[k], v3 = p3[k];
        return 0.5 * (2 * v1 + (-v0 + v2) * u + (2 * v0 - 5 * v1 + 4 * v2 - v3) * u * u + (-v0 + 3 * v1 - 3 * v2 + v3) * u * u * u);
      };
      return out.set(cr(0), cr(1), cr(2));
    }
  }
  return out.set(...keys[keys.length - 1][1]);
}

export function motherAt(t: number, out = new THREE.Vector3()): THREE.Vector3 {
  return keyed(MOTHER_KEYS, t, out);
}

function normalizeModel(src: THREE.Object3D, size: number, env: THREE.Texture): THREE.Group {
  const obj = src.clone(true);
  const box = new THREE.Box3().setFromObject(obj);
  const dims = box.getSize(new THREE.Vector3());
  const s = size / Math.max(dims.x, dims.y, dims.z);
  const c = box.getCenter(new THREE.Vector3());
  obj.position.sub(c);
  obj.traverse((o) => {
    const m = o as THREE.Mesh;
    if (m.isMesh) {
      const mat = (m.material as THREE.MeshStandardMaterial).clone();
      mat.envMap = env;
      mat.envMapIntensity = 0.8;
      mat.metalness = 0.55;
      mat.roughness = 0.45;
      m.material = mat;
      m.castShadow = false;
      m.receiveShadow = false;
    }
  });
  const g = new THREE.Group();
  const inner = new THREE.Group();
  inner.scale.setScalar(s);
  inner.add(obj);
  g.add(inner);
  g.userData.inner = inner;
  return g;
}

export function buildFleet(scene: THREE.Scene, mother: THREE.Object3D, fighterModels: THREE.Object3D[], env: THREE.Texture): Fleet {
  const ember = new THREE.Color(1.0, 0.5, 0.18);
  const m = normalizeModel(mother, 180, env);
  // The saucer flies flat; a ring of ember running lights under its rim, and a core that charges.
  const lights = new THREE.Group();
  const lightMat = new THREE.MeshBasicMaterial({ color: ember.clone().multiplyScalar(6), toneMapped: false });
  for (let i = 0; i < 28; i++) {
    const a = (i / 28) * Math.PI * 2;
    const l = new THREE.Mesh(new THREE.SphereGeometry(1.1, 10, 6), lightMat);
    l.position.set(Math.cos(a) * 78, -9, Math.sin(a) * 78);
    lights.add(l);
  }
  m.add(lights);
  const core = new THREE.Mesh(new THREE.SphereGeometry(1, 32, 16), new THREE.MeshBasicMaterial({ color: ember.clone().multiplyScalar(8), toneMapped: false, transparent: true }));
  core.position.set(0, -14, 0);
  m.add(core);
  scene.add(m);

  const fighters: Fleet['fighters'] = [];
  const r = rng(77);
  const engineMat = new THREE.MeshBasicMaterial({ color: ember.clone().multiplyScalar(9), toneMapped: false });
  for (let i = 0; i < 12; i++) {
    const obj = normalizeModel(fighterModels[i % fighterModels.length], 9, env);
    const eng = new THREE.Mesh(new THREE.SphereGeometry(0.7, 10, 6), engineMat);
    eng.position.set(0, 0, 4.2);
    obj.add(eng);
    obj.visible = false;
    scene.add(obj);
    const side = i % 2 === 0 ? -1 : 1;
    fighters.push({
      obj,
      from: new THREE.Vector3(side * (8 + r() * 22), -6 + r() * 20, 30 + r() * 60),
      dir: new THREE.Vector3(-side * 0.04, -0.05 - r() * 0.05, -1).normalize(),
      speed: 115 + r() * 40,
      t0: TL.fighters + (i % 6) * 0.32 + Math.floor(i / 6) * 0.18,
    });
  }
  return { mother: m, motherCore: core, fighters };
}

// ---------------------------------------------------------------------------------------------
// The beam.

export interface Beam {
  core: THREE.Mesh;
  glow: THREE.Mesh;
}

export function buildBeam(scene: THREE.Scene): Beam {
  const geo = new THREE.CylinderGeometry(1, 1, 1, 24, 1, true);
  geo.translate(0, 0.5, 0);
  const core = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.85, 0.7).multiplyScalar(10), toneMapped: false }));
  const glow = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.5, 0.18).multiplyScalar(2.5), toneMapped: false, transparent: true, opacity: 0.35, blending: THREE.AdditiveBlending, depthWrite: false }));
  core.visible = glow.visible = false;
  scene.add(core, glow);
  return { core, glow };
}

const _up = new THREE.Vector3(0, 1, 0);
export function aimBeam(beam: Beam, from: THREE.Vector3, to: THREE.Vector3, grow: number, width: number): void {
  const dir = to.clone().sub(from);
  const len = dir.length() * grow;
  dir.normalize();
  for (const [m, w] of [[beam.core, width], [beam.glow, width * 3.2]] as const) {
    m.position.copy(from);
    m.quaternion.setFromUnitVectors(_up, dir);
    m.scale.set(w, Math.max(0.001, len), w);
    m.visible = grow > 0.001 && width > 0.001;
  }
}

// ---------------------------------------------------------------------------------------------
// The explosion: Earth split into Voronoi chunks, fragments, a flash and a shockwave.

export interface Explosion {
  chunks: { mesh: THREE.Mesh; dir: THREE.Vector3; speed: number; spin: THREE.Vector3; spinRate: number }[];
  /** The chunk steered into the lens for the cut. */
  hero: number;
  rocks: THREE.InstancedMesh;
  embers: THREE.InstancedMesh;
  particles: { dir: THREE.Vector3; speed: number; size: number; hot: boolean; spin: number }[];
  flash: THREE.Mesh;
  shock: THREE.Mesh;
  fireLight: THREE.PointLight;
  lava: THREE.MeshBasicMaterial;
  sideMat: THREE.MeshStandardMaterial;
}

export function buildExplosion(scene: THREE.Scene, earth: Earth, day: THREE.Texture, cameraAtExplode: THREE.Vector3): Explosion {
  const r = rng(2026);
  const N = 180;
  // Seeds on the sphere (Earth-local), one of them pointed at the camera for the hero chunk.
  const toLocal = new THREE.Matrix4().copy(earth.group.matrixWorld).invert();
  const camLocal = cameraAtExplode.clone().applyMatrix4(toLocal).normalize();
  const seeds: THREE.Vector3[] = [camLocal.clone()];
  while (seeds.length < N) {
    const z = r() * 2 - 1;
    const a = r() * Math.PI * 2;
    const s = Math.sqrt(1 - z * z);
    seeds.push(new THREE.Vector3(s * Math.cos(a), z, s * Math.sin(a)));
  }
  const ico = new THREE.IcosahedronGeometry(1, 40).toNonIndexed();
  const pos = ico.getAttribute('position');
  const faces: number[][] = Array.from({ length: N }, () => []);
  const v = new THREE.Vector3();
  for (let f = 0; f < pos.count / 3; f++) {
    v.set(0, 0, 0);
    for (let k = 0; k < 3; k++) v.add(new THREE.Vector3().fromBufferAttribute(pos, f * 3 + k));
    v.normalize();
    let best = 0;
    let bd = -2;
    for (let s = 0; s < N; s++) {
      const d = v.dot(seeds[s]);
      if (d > bd) {
        bd = d;
        best = s;
      }
    }
    faces[best].push(f);
  }
  const uvOf = (p: THREE.Vector3): [number, number] => {
    // three's SphereGeometry mapping: u from atan2(z, -x), v from the polar angle.
    const theta = Math.acos(Math.min(1, Math.max(-1, p.y)));
    let phi = Math.atan2(p.z, -p.x);
    if (phi < 0) phi += Math.PI * 2;
    return [phi / (Math.PI * 2), 1 - theta / Math.PI];
  };
  const outerMat = new THREE.MeshStandardMaterial({ map: day, roughness: 0.9, metalness: 0 });
  const lava = new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.45, 0.15).multiplyScalar(4), toneMapped: false });
  // The broken faces: dark rock, glowing ember while hot and cooling (updateExplosion).
  const sideMat = new THREE.MeshStandardMaterial({ color: 0x15110e, roughness: 1, emissive: new THREE.Color(1.0, 0.38, 0.1), emissiveIntensity: 1.2 });
  // Heat per vertex: molten at the chunk's deep apex, dark rock at its rim (aHeat, 0..1).
  sideMat.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', '#include <common>\nattribute float aHeat;\nvarying float vHeat;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvHeat = aHeat;');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', '#include <common>\nvarying float vHeat;')
      .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance *= vHeat * vHeat;');
  };
  sideMat.customProgramCacheKey = () => 'kinema-chunk-heat';
  const chunks: Explosion['chunks'] = [];
  for (let s = 0; s < N; s++) {
    const list = faces[s];
    if (list.length === 0) continue;
    const P: number[] = [];
    const U: number[] = [];
    const edges = new Map<string, [THREE.Vector3, THREE.Vector3, number]>();
    const key = (a: THREE.Vector3) => `${a.x.toFixed(5)},${a.y.toFixed(5)},${a.z.toFixed(5)}`;
    for (const f of list) {
      const tri = [0, 1, 2].map((k) => new THREE.Vector3().fromBufferAttribute(pos, f * 3 + k));
      const uvs = tri.map(uvOf);
      // Keep a triangle's u contiguous across the seam.
      const us = uvs.map((q) => q[0]);
      if (Math.max(...us) - Math.min(...us) > 0.5) for (const q of uvs) if (q[0] < 0.5) q[0] += 1;
      tri.forEach((p, k) => {
        P.push(p.x * EARTH_R, p.y * EARTH_R, p.z * EARTH_R);
        U.push(uvs[k][0], uvs[k][1]);
      });
      for (let k = 0; k < 3; k++) {
        const a = tri[k];
        const b = tri[(k + 1) % 3];
        const ka = key(a);
        const kb = key(b);
        const id = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
        if (edges.has(id)) edges.delete(id);
        else edges.set(id, [a, b, 0]);
      }
    }
    const outerCount = P.length / 3;
    const apex = seeds[s].clone().multiplyScalar(EARTH_R * 0.42);
    for (const [a, b] of edges.values()) {
      // The wall from each boundary edge down to the apex (winding faces outward from the cell).
      P.push(b.x * EARTH_R, b.y * EARTH_R, b.z * EARTH_R, a.x * EARTH_R, a.y * EARTH_R, a.z * EARTH_R, apex.x, apex.y, apex.z);
      U.push(0, 0, 0, 0, 0, 0);
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(P, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(U, 2));
    // Outer faces 0; each wall triangle: rim vertices 0.12, the apex 1.
    const heat = new Float32Array(P.length / 3);
    for (let v2 = outerCount; v2 < heat.length; v2++) heat[v2] = (v2 - outerCount) % 3 === 2 ? 1 : 0.12;
    geo.setAttribute('aHeat', new THREE.BufferAttribute(heat, 1));
    geo.addGroup(0, outerCount, 0);
    geo.addGroup(outerCount, P.length / 3 - outerCount, 1);
    geo.computeVertexNormals();
    // Each chunk's origin at its seed point on the surface, so it can fly and spin about itself.
    const c = seeds[s].clone().multiplyScalar(EARTH_R * 0.8);
    geo.translate(-c.x, -c.y, -c.z);
    const mesh = new THREE.Mesh(geo, [outerMat, sideMat]);
    mesh.position.copy(c);
    mesh.visible = false;
    earth.group.add(mesh);
    chunks.push({
      mesh,
      dir: seeds[s].clone(),
      speed: 70 + r() * 110,
      spin: new THREE.Vector3(r() - 0.5, r() - 0.5, r() - 0.5).normalize(),
      spinRate: 0.15 + r() * 0.6,
    });
  }

  // Fragments: dark rock and hot embers, instanced.
  const P = 2600;
  const particles: Explosion['particles'] = [];
  for (let i = 0; i < P; i++) {
    const z = r() * 2 - 1;
    const a = r() * Math.PI * 2;
    const s = Math.sqrt(1 - z * z);
    const d = new THREE.Vector3(s * Math.cos(a), z, s * Math.sin(a));
    // Bias a share of them toward the camera: the debris that comes at us.
    if (r() < 0.35) d.lerp(camLocal, 0.55 + r() * 0.4).normalize();
    particles.push({ dir: d, speed: 140 + r() * 280, size: 0.6 + r() * r() * 7, hot: r() < 0.38, spin: r() * 6 });
  }
  const rockGeo = new THREE.IcosahedronGeometry(1, 0);
  const rocks = new THREE.InstancedMesh(rockGeo, new THREE.MeshStandardMaterial({ color: 0x3b3530, roughness: 1 }), P);
  const embers = new THREE.InstancedMesh(rockGeo, new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.5, 0.16).multiplyScalar(5), toneMapped: false }), P);
  rocks.frustumCulled = false;
  embers.frustumCulled = false;
  rocks.visible = embers.visible = false;
  earth.group.add(rocks, embers);

  const flash = new THREE.Mesh(
    new THREE.SphereGeometry(EARTH_R, 64, 32),
    new THREE.MeshBasicMaterial({ color: new THREE.Color(1, 0.8, 0.6), toneMapped: false, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false }),
  );
  flash.visible = false;
  earth.group.add(flash);
  const shock = new THREE.Mesh(
    new THREE.RingGeometry(0.93, 1.0, 256, 1),
    new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.62, 0.32).multiplyScalar(3), toneMapped: false, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false, side: THREE.DoubleSide }),
  );
  shock.visible = false;
  shock.position.copy(EARTH_C);
  scene.add(shock);
  // Physical falloff: about the sun's strength at 900 m, decaying as it cools.
  const fireLight = new THREE.PointLight(new THREE.Color(1.0, 0.55, 0.25), 0, 0, 2);
  fireLight.position.copy(EARTH_C);
  scene.add(fireLight);
  // The hero chunk (seed 0, aimed at the camera) barely turns, so it meets the lens face on.
  if (chunks.length > 0) chunks[0].spinRate = 0.04;
  return { chunks, hero: 0, rocks, embers, particles, flash, shock, fireLight, lava, sideMat };
}

const _m = new THREE.Matrix4();
const _q = new THREE.Quaternion();
const _p = new THREE.Vector3();
const _s = new THREE.Vector3();

/** Update the explosion at time t (seconds); `camLocal` is the camera in Earth-local space. */
export function updateExplosion(x: Explosion, earth: Earth, t: number, camWorld: THREE.Vector3): void {
  const tau = t - TL.explode;
  const on = tau >= 0;
  earth.surface.visible = !on;
  earth.clouds.visible = !on || tau < 0.12;
  (earth.atmosphere.material as THREE.ShaderMaterial).uniforms.uStrength.value = on ? Math.max(0, 1 - tau * 4) : 1;
  const toLocal = _m.copy(earth.group.matrixWorld).invert();
  const camLocal = camWorld.clone().applyMatrix4(toLocal);
  for (let i = 0; i < x.chunks.length; i++) {
    const c = x.chunks[i];
    c.mesh.visible = on;
    if (!on) continue;
    // Outward on a decelerating curve; the hero chunk is steered into the lens for the cut.
    const travel = c.speed * (tau - 0.25 * (1 - Math.exp(-tau * 4)));
    const home = c.dir.clone().multiplyScalar(EARTH_R * 0.8);
    if (i === x.hero) {
      // Its outer face is 0.2 R beyond its origin: steer the origin so the face stops 3 m short of the lens.
      const k = easeIn(prog(t, TL.explode + 0.4, TL.fin - TL.explode - 0.4));
      _p.copy(home).addScaledVector(c.dir, travel * 0.6).lerp(camLocal.clone().addScaledVector(c.dir, -(EARTH_R * 0.2 + 3)), k);
      c.mesh.position.copy(_p);
    } else {
      c.mesh.position.copy(home).addScaledVector(c.dir, Math.max(0, travel));
    }
    c.mesh.quaternion.setFromAxisAngle(c.spin, c.spinRate * tau);
  }
  x.rocks.visible = x.embers.visible = on;
  if (on) {
    let nr = 0;
    let ne = 0;
    for (const p of x.particles) {
      const d = EARTH_R * 0.95 + p.speed * tau;
      _p.copy(p.dir).multiplyScalar(d);
      _q.setFromAxisAngle(p.dir, p.spin * tau);
      const cool = p.hot ? Math.exp(-tau / 2.2) : 1;
      _s.setScalar(p.size * (p.hot ? 0.5 + 0.5 * cool : 1));
      _m.compose(_p, _q, _s);
      if (p.hot) x.embers.setMatrixAt(ne++, _m);
      else x.rocks.setMatrixAt(nr++, _m);
    }
    x.rocks.count = nr;
    x.embers.count = ne;
    x.rocks.instanceMatrix.needsUpdate = true;
    x.embers.instanceMatrix.needsUpdate = true;
    (x.embers.material as THREE.MeshBasicMaterial).color.setRGB(1.0, 0.5, 0.16).multiplyScalar(5 * Math.max(0.15, Math.exp(-tau / 2.5)));
  }
  // The flash: white-hot shell swelling out and cooling to ember in 1 s.
  const f = prog(t, TL.explode - 0.03, 1.0);
  x.flash.visible = f > 0 && f < 1;
  if (x.flash.visible) {
    x.flash.scale.setScalar(1.02 + easeOut(f) * 1.1);
    const m = x.flash.material as THREE.MeshBasicMaterial;
    m.color.setRGB(1, 0.85 - 0.35 * f, 0.65 - 0.5 * f).multiplyScalar(0.45 * (1 - f) * (1 - f));
    m.opacity = 1;
  }
  // The shockwave: a ring in a plane tilted toward the camera, racing out.
  const s = prog(t, TL.explode + 0.05, 3.6);
  x.shock.visible = s > 0 && s < 1;
  if (x.shock.visible) {
    x.shock.scale.setScalar(EARTH_R * (1.1 + easeOut(s) * 7.5));
    x.shock.lookAt(camWorld);
    x.shock.rotateX(1.1);
    (x.shock.material as THREE.MeshBasicMaterial).opacity = (1 - s) * (1 - s);
  }
  x.fireLight.intensity = on ? 1.5e5 * Math.exp(-tau / 1.6) : 0;
  x.sideMat.emissiveIntensity = on ? 0.4 + 4.0 * Math.exp(-tau / 0.9) : 1.2;
  void smooth;
}
