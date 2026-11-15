/**
 * Flagship v3, beat 6 three.js scene: a street of matte slabs under fog, flown through once on the
 * beat 6 rig (beat6-rig.ts). Built from the conventions of flagship-v2/beat4-scene.ts, not edited.
 *
 * Layout: two rows of slabs run back from the camera along z, with a street of about 3.5 units
 * between the rows. Slab heights come in blocks (a skyline, not noise) with a little jitter; widths
 * and depths vary per slab. The slab bases sit on a ground plane at GROUND_Y, the camera's eye is
 * about 1.1 to 1.25 units above the street, so the walls rise past the frame edges on both sides.
 *
 * Light and depth: a warm key light from the upper left front casts soft shadows (PCF soft map)
 * onto the slabs and the ground; a cool hemisphere fill gives the warm/cool split; fog runs from
 * the ink background at 9 units to fully ink at 62, so the far rows dissolve into the background.
 * Slabs take four matte tones (paper, sand, cool grey, slate), so they do not read as one flat grey.
 *
 * Motion: the camera is the rig (rigAt). The key light drifts a little in azimuth over the whole
 * beat (the secondary drift), so the frame keeps moving through the 0.5 s hold. Slab matrices are
 * fixed, set once in setupScene.
 *
 * Determinism: the layout comes from a fixed hash, and every transform is a pure function of the
 * frame. The same frame always produces the same matrices.
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import type { ThreeFrameContext } from '../../src/three/index.ts';
import { rigAt } from '../../src/three/index.ts';
import { COLOR } from '../flagship-v2/tokens.ts';
import { BEAT6_RIG } from './beat6-rig.ts';

/** World y of the street floor, and the base of every slab. */
const GROUND_Y = -1.6;
const ROWS = 26;
const ROW_STEP = 2.2;
/** Column centres from the street edge outward, on each side (world x). */
const SIDE_COLS: readonly number[] = [2.6, 4.9, 7.2, 9.5];

const TONES: readonly THREE.Color[] = [
  new THREE.Color(COLOR.paper),
  new THREE.Color('#D8C9B0'),
  new THREE.Color('#AEB6C6'),
  new THREE.Color('#4E5566'),
];

const SLAB_NAME = 'b6-slabs';
const GROUND_NAME = 'b6-ground';
const KEY_NAME = 'b6-key';

/** Deterministic hash in [0, 1). A fixed sine hash: same input, same output, every run. */
function unit(n: number): number {
  const x = Math.sin(n * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

export interface Slab {
  x: number;
  z: number;
  /** Height in world units; the base sits on GROUND_Y. */
  h: number;
  /** Footprint across x and z. */
  sx: number;
  sz: number;
  tone: 0 | 1 | 2 | 3;
}

/** The slabs, fixed for the beat. Each row is one depth step; each side has the same columns. */
export const SLABS: readonly Slab[] = (() => {
  const out: Slab[] = [];
  let cell = 0;
  for (let row = 0; row < ROWS; row += 1) {
    const z0 = -2.5 - row * ROW_STEP - unit(row * 13 + 5) * 0.5;
    for (const side of [-1, 1]) {
      for (let k = 0; k < SIDE_COLS.length; k += 1) {
        cell += 1;
        if (unit(cell * 3 + 1) < 0.18) continue; // a gap now and then, so the walls are not a wall
        // One cluster height per block of four rows and one column pair; each slab jitters around it.
        const block = Math.floor(row / 4) * 9 + k * 2 + (side > 0 ? 1 : 0);
        const base = 2.2 + 3.8 * unit(block * 37 + 1);
        const h = Math.max(1.6, base + (unit(cell * 11) - 0.5) * 1.6);
        const x = side * (SIDE_COLS[k]! + (unit(cell * 5) - 0.5) * 0.3);
        const sx = 0.9 + 0.5 * unit(cell * 23);
        const sz = 0.9 + 0.7 * unit(cell * 29);
        const u = unit(cell * 19);
        const tone = u < 0.35 ? 0 : u < 0.55 ? 1 : u < 0.8 ? 2 : 3;
        out.push({ x, z: z0, h, sx, sz, tone });
      }
    }
  }
  return out;
})();

/** Key light azimuth drift, around its rest position. Slow: one cycle over 420 frames. */
function keyPosition(frame: number): [number, number, number] {
  const phase = (2 * Math.PI * frame) / 420;
  return [-7 + 1.0 * Math.sin(phase), 11, 5 + 0.6 * Math.cos(phase)];
}

/** Built once per mount: fog, lights with soft shadows, the ground and the slab matrices and colours. */
export function setupScene(scene: THREE.Scene, renderer: THREE.WebGLRenderer): void {
  scene.fog = new THREE.Fog(new THREE.Color(COLOR.ink), 9, 62);

  renderer.shadowMap.enabled = true;
  // Plain PCF, not PCFSoft: the bake renders on SwiftShader (CPU), and a seek must finish in 120 s.
  renderer.shadowMap.type = THREE.PCFShadowMap;

  // Cool sky over a dark street for the fill; one warm key from the upper left front.
  scene.add(new THREE.HemisphereLight(0xbfd0ee, 0x2a2e37, 0.7));
  const key = new THREE.DirectionalLight(0xffe6c4, 2.6);
  key.name = KEY_NAME;
  key.position.set(...keyPosition(0));
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  const cam = key.shadow.camera;
  cam.left = -16;
  cam.right = 16;
  cam.top = 16;
  cam.bottom = -16;
  cam.near = 1;
  cam.far = 60;
  key.shadow.bias = -0.0005;
  key.shadow.normalBias = 0.02;
  scene.add(key);

  // The street floor: a mid slate, lighter than the ink fog, so the slab shadows read on it.
  const ground = new THREE.Mesh(
    new THREE.PlaneGeometry(240, 240),
    new THREE.MeshStandardMaterial({ color: new THREE.Color('#262A33'), roughness: 1, metalness: 0 }),
  );
  ground.name = GROUND_NAME;
  ground.rotation.x = -Math.PI / 2;
  ground.position.set(0, GROUND_Y, -60);
  ground.receiveShadow = true;
  scene.add(ground);

  const geometry = new RoundedBoxGeometry(1, 1, 1, 2, 0.08);
  const material = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.9, metalness: 0 });
  const mesh = new THREE.InstancedMesh(geometry, material, SLABS.length);
  mesh.name = SLAB_NAME;
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  const dummy = new THREE.Object3D();
  SLABS.forEach((slab, i) => {
    dummy.position.set(slab.x, GROUND_Y + slab.h / 2, slab.z);
    dummy.scale.set(slab.sx, slab.h, slab.sz);
    dummy.updateMatrix();
    mesh.setMatrixAt(i, dummy.matrix);
    mesh.setColorAt(i, TONES[slab.tone]!);
  });
  mesh.instanceMatrix.needsUpdate = true;
  if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
  scene.add(mesh);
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
