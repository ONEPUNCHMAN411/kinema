/**
 * Flagship v3, beat 6 three.js scene: a city street built from real CC0 building modules (Poly Haven
 * "modular_urban_apartments_facade" and "modular_factory_facade", and the "street_lamp_01" lamp),
 * fetched by assets/fetch.py into assets/city/ and loaded by beat6.tsx through studio.ts. The camera
 * flies down the street on the beat 6 rig (beat6-rig.ts), lit by the shanghai_riverside HDRI.
 *
 * Layout: rows of blocks run back along -z on both sides of an 8.4 m street. Each apartment block is
 * one module stacked 2 to 10 floors high, turned in 90 degree steps, with a small uniform scale change.
 * The outer column holds factory blocks (one or two floors, along the street); street lamps stand on
 * the kerb every other row. Floors, module, turn and scale come from a fixed hash of the cell, so the
 * same city appears on every run.
 *
 * Rendering: each module's meshes are merged once per material, so a whole street is a handful of
 * instanced draws (the bake renders on a software GPU, so draw calls matter).
 *
 * Light and haze: the HDRI lights the scene (image based light, studioLighting), and one warm key from
 * the upper left casts soft shadows (PCF soft, 2048 map). Fog runs from 30 to 115 units into the paper
 * colour, which is also the background, so the far street dissolves into a light haze instead of black.
 *
 * Motion: the camera is the rig (rigAt). The key light drifts slowly in azimuth over the whole beat,
 * so the frame keeps moving through the final hold. The layout is fixed once in setupScene.
 *
 * Determinism: the layout comes from a fixed hash, and every transform is a pure function of the cell
 * and the frame. The same frame always produces the same image.
 */

import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { ThreeFrameContext } from '../../src/three/index.ts';
import { rigAt, studioLighting } from '../../src/three/index.ts';
import { COLOR } from '../flagship-v2/tokens.ts';
import { BEAT6_RIG } from './beat6-rig.ts';

/** The light haze: the fog colour and the background. The film's paper colour. */
export const HAZE = COLOR.paper;
const GROUND_COLOR = '#3A3E46';
/** Depth step between rows of blocks (a block is about 3.6 m deep, so a 1 m gap). */
const ROW_STEP = 4.6;
const FIRST_ROW_Z = -6;
const ROWS = 16;
/** Apartment columns, as distance from the street axis (world x). The street lies between them. */
const APARTMENT_COLS: readonly number[] = [6.0, 10.5];
/** The factory column, outside the apartments. A factory block is about 9 m long, so it takes every other row. */
const FACTORY_X = 16.0;
/** Street lamps on the kerb, and how many rows apart. */
const LAMP_X = 3.7;
const LAMP_EVERY = 2;
const FACTORY_YAW = Math.PI / 2;

const KEY_NAME = 'b6-key';
const GROUND_NAME = 'b6-ground';

/** Deterministic hash in [0, 1). A fixed sine hash: same input, same output, every run. */
function unit(n: number): number {
  const x = Math.sin(n * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

export type CityKind = 'apartment' | 'factory' | 'lamp';

/** One building or lamp in the layout: its place on the ground, its turn, its scale and its floors. */
export interface Placement {
  kind: CityKind;
  x: number;
  z: number;
  /** Turn about the vertical axis, radians (a multiple of a quarter turn). */
  yaw: number;
  /** Uniform scale, close to 1. */
  scale: number;
  /** Modules stacked on top of each other. */
  floors: number;
}

/** The placements for the whole street, fixed for the beat. */
export const PLACEMENTS: readonly Placement[] = (() => {
  const out: Placement[] = [];
  let cell = 0;
  for (let row = 0; row < ROWS; row += 1) {
    const z = FIRST_ROW_Z - row * ROW_STEP;
    for (const side of [-1, 1]) {
      const mirror = side > 0 ? 1 : 0;
      if (row % LAMP_EVERY === 0) out.push({ kind: 'lamp', x: side * LAMP_X, z, yaw: 0, scale: 1, floors: 1 });
      if (row % 2 === 0) {
        const floors = 1 + Math.floor(unit(row * 31 + mirror * 7 + 3) * 2);
        out.push({ kind: 'factory', x: side * FACTORY_X, z: z - ROW_STEP / 2, yaw: FACTORY_YAW, scale: 1, floors });
      }
      APARTMENT_COLS.forEach((col, c) => {
        cell += 1;
        if (unit(cell * 3 + 1) < 0.15) return; // a gap now and then, so the street is not a wall
        // Heights come in blocks of three rows, so neighbouring towers differ and nearby ones match.
        const block = Math.floor(row / 3) * 5 + c * 2 + mirror;
        const floors = 2 + Math.floor(unit(block * 37 + 1) * 9);
        const yaw = Math.floor(unit(cell * 13) * 4) * (Math.PI / 2);
        const scale = 0.97 + 0.06 * unit(cell * 17);
        const jitter = (unit(cell * 5) - 0.5) * 0.2;
        out.push({ kind: 'apartment', x: side * col, z: z + jitter, yaw, scale, floors });
      });
    }
  }
  return out;
})();

/** A loaded module, merged per material and centred on its footprint, with its base at y = 0. */
export interface CityModule {
  parts: { geometry: THREE.BufferGeometry; material: THREE.Material }[];
  /** Height in world units (metres) before instancing scale. */
  height: number;
}

/** The three glTF models the street needs, and the HDRI. */
export interface CityAssets {
  apartment: THREE.Object3D;
  factory: THREE.Object3D;
  lamp: THREE.Object3D;
  hdr: THREE.Texture;
}

const MERGE_ATTRIBUTES = ['position', 'normal', 'uv'];

/** Make one geometry mergeable with the others: same attributes, not indexed, normals and uvs present. */
function harmonise(geometry: THREE.BufferGeometry): THREE.BufferGeometry {
  const g = geometry.index ? geometry.toNonIndexed() : geometry;
  for (const name of Object.keys(g.attributes)) {
    if (!MERGE_ATTRIBUTES.includes(name)) g.deleteAttribute(name);
  }
  if (g.getAttribute('normal') === undefined) g.computeVertexNormals();
  if (g.getAttribute('uv') === undefined) {
    g.setAttribute('uv', new THREE.Float32BufferAttribute(new Float32Array(g.getAttribute('position').count * 2), 2));
  }
  return g;
}

/**
 * Merge a loaded glTF scene into one geometry per material, in metres, with the middle of its
 * footprint at x = z = 0 and its base at y = 0. Pure: the same file always gives the same parts.
 */
export function prepareModule(root: THREE.Object3D): CityModule {
  root.updateMatrixWorld(true);
  const inverse = new THREE.Matrix4().copy(root.matrixWorld).invert();
  const byMaterial = new Map<THREE.Material, THREE.BufferGeometry[]>();
  root.traverse((node) => {
    if (!(node instanceof THREE.Mesh)) return;
    const material = node.material as THREE.Material;
    const geometry = node.geometry.clone();
    geometry.applyMatrix4(new THREE.Matrix4().multiplyMatrices(inverse, node.matrixWorld));
    const list = byMaterial.get(material) ?? [];
    list.push(geometry);
    byMaterial.set(material, list);
  });

  const parts: CityModule['parts'] = [];
  for (const [material, list] of byMaterial) {
    const merged = mergeGeometries(list.map(harmonise), false);
    if (merged === null) throw new Error('prepareModule: the meshes of one material do not merge');
    parts.push({ geometry: merged, material });
  }

  const box = new THREE.Box3();
  for (const part of parts) {
    part.geometry.computeBoundingBox();
    box.union(part.geometry.boundingBox!);
  }
  const centre = box.getCenter(new THREE.Vector3());
  const shift = new THREE.Matrix4().makeTranslation(-centre.x, -box.min.y, -centre.z);
  for (const part of parts) part.geometry.applyMatrix4(shift);
  return { parts, height: box.max.y - box.min.y };
}

/** Key light azimuth drift, around its rest position. Slow: one cycle over 420 frames. */
function keyPosition(frame: number): [number, number, number] {
  const phase = (2 * Math.PI * frame) / 420;
  return [-9 + 1.0 * Math.sin(phase), 16, 5 + 0.6 * Math.cos(phase)];
}

/** Built once per mount: HDRI light with soft shadows, fog, the ground, and every module instance. */
export function setupScene(scene: THREE.Scene, renderer: THREE.WebGLRenderer, assets: CityAssets): void {
  scene.fog = new THREE.Fog(new THREE.Color(HAZE), 30, 115);
  // The HDRI is the visible backdrop: the real horizon and sky, behind the street and the haze.
  scene.background = assets.hdr;
  const lighting = studioLighting(scene, renderer, assets.hdr, {
    envIntensity: 0.9,
    exposure: 1,
    keyIntensity: 2.4,
    keyColor: 0xffe6c4,
    keyPosition: keyPosition(0),
    shadowMapSize: 1024,
    shadowExtent: 26,
    shadowBias: -0.0005,
    shadowNormalBias: 0.02,
  });
  // Plain PCF at 1024: the bake renders on a software GPU, and a frame must finish inside its time limit.
  renderer.shadowMap.type = THREE.PCFShadowMap;
  lighting.key.name = KEY_NAME;

  const ground = new THREE.Mesh(
    new THREE.PlaneGeometry(400, 400),
    new THREE.MeshStandardMaterial({ color: new THREE.Color(GROUND_COLOR), roughness: 0.95, metalness: 0 }),
  );
  ground.name = GROUND_NAME;
  ground.rotation.x = -Math.PI / 2;
  ground.position.set(0, 0, -60);
  ground.receiveShadow = true;
  scene.add(ground);

  const modules: Record<CityKind, CityModule> = {
    apartment: prepareModule(assets.apartment),
    factory: prepareModule(assets.factory),
    lamp: prepareModule(assets.lamp),
  };
  const dummy = new THREE.Object3D();
  for (const kind of ['apartment', 'factory', 'lamp'] as const) {
    const module = modules[kind];
    const matrices: THREE.Matrix4[] = [];
    for (const p of PLACEMENTS) {
      if (p.kind !== kind) continue;
      for (let floor = 0; floor < p.floors; floor += 1) {
        dummy.position.set(p.x, floor * module.height * p.scale, p.z);
        dummy.rotation.set(0, p.yaw, 0);
        dummy.scale.setScalar(p.scale);
        dummy.updateMatrix();
        matrices.push(dummy.matrix.clone());
      }
    }
    for (const part of module.parts) {
      const mesh = new THREE.InstancedMesh(part.geometry, part.material, matrices.length);
      mesh.name = `b6-${kind}`;
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      matrices.forEach((m, i) => mesh.setMatrixAt(i, m));
      mesh.instanceMatrix.needsUpdate = true;
      scene.add(mesh);
    }
  }
}

/** Per-frame: the camera pose from the rig and the key light's drift. Pure function of the frame. */
export function updateScene({ scene, camera, frame }: ThreeFrameContext): void {
  const pose = rigAt(frame, BEAT6_RIG);
  camera.fov = pose.fov;
  camera.position.set(...pose.position);
  camera.up.set(...pose.up);
  camera.lookAt(...pose.target);
  camera.updateProjectionMatrix();

  const key = scene.getObjectByName(KEY_NAME) as THREE.DirectionalLight | undefined;
  if (key !== undefined) key.position.set(...keyPosition(frame));
}
