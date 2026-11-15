/**
 * Beat 4 three.js scene: a skyline of rounded slabs over a flat ink ground, one motivated camera
 * move on the camera rig (src/three/rig.ts), and a calm hold while the headline reveals.
 *
 * Camera: one push through the field on a gentle arc. No roll, no sway, no shake. The path is
 * 48 world units long and takes 3.3 s (198 frames at 60 fps), then holds for 1.2 s. The lens is
 * 35 degrees vertical (about 50 mm on a 16:9 frame). The camera flies above the skyline (its
 * height 5.4 to 6.4 is clear of every slab top, which tops out near 4), so no slab is ever
 * intersected. Speed is capped at 32 units/s and acceleration at 36 units/s^2: the nominal
 * minimum-jerk peaks for this arc are about 27 and 26 to 29, so the caps keep ~15 percent headroom
 * and no more. Above about 35 units/s the 9-unit row spacing would pass in under a quarter second
 * and the nearest slabs would sweep the lower frame faster than the 60 degrees per second strobing
 * guideline (skill camera-language). The render uses a 180 degree shutter.
 *
 * Slabs stand fully risen from frame 0: nothing grows or pops in while it is on screen.
 *
 * Assets: a ground plane in ink2 that fades into the ink fog at the horizon; a hemisphere light
 * (sky over ground) and one key light; slabs whose heights come in clusters (a skyline, not random
 * noise); cobalt on four hero slabs, one nearest the path in each of the first four depth rows.
 * Flat colours only: no gradients, no glow.
 *
 * Determinism: the layout comes from a fixed hash, not Math.random, and every transform is a
 * pure function of the frame. The same frame always produces the same matrices.
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import type { ThreeFrameContext, RigConfig, Vec3 } from '../../src/three/index.ts';
import { rigAt } from '../../src/three/index.ts';
import { COLOR, FPS } from './tokens.ts';

/** Local frame at which the camera move ends and the headline reveal begins (3.3 s; global 13.8 s). */
export const SETTLE_FRAME = 198;

/** Control points of the camera path (world units). A gentle arc that flies over the skyline. */
const PATH: Vec3[] = [
  [0.6, 6.4, 18],
  [1.4, 6.0, 4],
  [2.2, 5.8, -6],
  [2.0, 5.6, -18],
  [0.8, 5.4, -30],
];

/** The camera rig for beat 4: one motivated push, a 35 degree lens, no roll, and speed limits. */
export const BEAT4_RIG: RigConfig = {
  path: PATH,
  fps: FPS,
  start: 0,
  moveFrames: SETTLE_FRAME,
  skew: 0.1,
  lookAhead: 14,
  // Aim 0.45 below the path point: the horizon (eye level) sits about 45 percent down the frame,
  // so every slab (all tops are below the eye) projects below it and the top 45 percent is clear ink.
  aimOffset: [0, -0.45, 0],
  lookHalfLife: 0.25,
  fov: 35,
  maxSpeed: 32,
  maxAccel: 36,
};

/** Deterministic hash in [0, 1). A fixed sine hash: same input, same output, every run. */
function unit(n: number): number {
  const x = Math.sin(n * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

interface Slab {
  x: number;
  z: number;
  /** Depth row, 0 nearest. */
  row: number;
  /** Height in world units; the footprint is fixed. */
  h: number;
  accent: boolean;
  /** Tone: 0 paper, 1 mid grey-blue, 2 dark slate. Varies per slab so the field has value contrast. */
  tone: 0 | 1 | 2;
  /** Footprint scale across x and z. */
  sx: number;
  sz: number;
  /** Bob phase, in frames. */
  phase: number;
}

const ROWS = 12;
const COLS: readonly number[] = [-5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5];
/** Depth rows for the cobalt hero slabs: well beyond the camera's end point (z -30), so none sits in a lower corner at the hold. */
const HERO_ROWS: readonly number[] = [5, 6, 7, 8];
/** Hero slabs are small to medium: at most this height (world units). */
const HERO_MAX_H = 3.5;

/** The path's x at a depth z, linear between its control points (the centre of the move). */
function pathXAtZ(z: number): number {
  for (let i = 0; i + 1 < PATH.length; i += 1) {
    const a = PATH[i]!;
    const b = PATH[i + 1]!;
    if (z <= a[2] && z >= b[2]) return a[0] + ((a[2] - z) / (a[2] - b[2])) * (b[0] - a[0]);
  }
  return 0;
}

/** Height cluster: columns come in groups of three, rows in bands of three, so the skyline reads in blocks. */
function clusterHeight(row: number, col: number): number {
  const band = Math.floor((col + 5) / 3);
  return 2.0 + 3.0 * unit(band * 37 + Math.floor(row / 3) * 101 + 7);
}

/** The city: rows go back in depth (row 0 nearest), columns across. About half of 132 cells are filled. */
const RAW: Slab[] = (() => {
  const out: Slab[] = [];
  let cell = 0;
  for (let row = 0; row < ROWS; row += 1) {
    for (const col of COLS) {
      cell += 1;
      if (unit(cell * 3 + 1) > 0.5) continue;
      const z = -9 - row * 9 - unit(cell * 7) * 2.2;
      const x = col * 3.4 + (unit(cell * 5) - 0.5) * 0.8;
      // Cluster height with +-20 percent jitter; the top stays at or below 4 units (camera height 5.4).
      const h = clusterHeight(row, col) * (0.8 + 0.4 * unit(cell * 11));
      const u = unit(cell * 19);
      const tone = u < 0.5 ? 0 : u < 0.8 ? 1 : 2;
      const sx = 0.7 + 0.8 * unit(cell * 23);
      const sz = 0.7 + 0.8 * unit(cell * 29);
      out.push({ x, z, row, h, accent: false, tone, sx, sz, phase: Math.floor(unit(cell * 17) * 240) });
    }
  }
  return out;
})();

/** Hero slabs: in each of the first HERO_ROWS rows, the slab nearest the path's x at that depth. */
export const SLABS: readonly Slab[] = (() => {
  const picked = new Set<Slab>();
  for (const row of HERO_ROWS) {
    let best: Slab | undefined;
    for (const slab of RAW) {
      if (slab.row !== row || slab.h > HERO_MAX_H) continue;
      if (best === undefined || Math.abs(slab.x - pathXAtZ(slab.z)) < Math.abs(best.x - pathXAtZ(best.z))) best = slab;
    }
    if (best !== undefined) picked.add(best);
  }
  return RAW.map((slab) => (picked.has(slab) ? { ...slab, accent: true } : slab));
})();

/** The camera pose at a frame, from the rig. */
export function cameraAt(frame: number): { position: Vec3; target: Vec3; up: Vec3; fov: number } {
  return rigAt(frame, BEAT4_RIG);
}

const SLAB_NAME = 'b4-slabs';
const GROUND_NAME = 'b4-ground';

/** Built once per mount: lights, fog, the ground and the instanced slab mesh with its fixed colours. */
export function setupScene(scene: THREE.Scene): void {
  scene.fog = new THREE.Fog(new THREE.Color(COLOR.ink), 16, 95);

  // One hemisphere light (a cool sky over a dark ground) for the fill, and one key light.
  scene.add(new THREE.HemisphereLight(0xffffff, 0x3a3f4b, 0.9));
  const key = new THREE.DirectionalLight(0xffffff, 2.0);
  key.position.set(-8, 12, 10);
  scene.add(key);

  // The ground: a flat ink2 plane under the skyline. Fog fades it into the ink at the horizon.
  const groundMaterial = new THREE.MeshStandardMaterial({ color: new THREE.Color(COLOR.ink2), roughness: 1, metalness: 0 });
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(400, 400), groundMaterial);
  ground.name = GROUND_NAME;
  ground.rotation.x = -Math.PI / 2;
  ground.position.set(0, -2.02, -60);
  scene.add(ground);

  const geometry = new RoundedBoxGeometry(1.8, 1, 1.8, 3, 0.14);
  const material = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.9, metalness: 0, flatShading: true });
  const mesh = new THREE.InstancedMesh(geometry, material, SLABS.length);
  mesh.name = SLAB_NAME;
  const tones = [new THREE.Color(COLOR.paper), new THREE.Color('#B9BDC8'), new THREE.Color('#5C6270')];
  const cobalt = new THREE.Color(COLOR.cobalt);
  SLABS.forEach((slab, i) => mesh.setColorAt(i, slab.accent ? cobalt : tones[slab.tone]!));
  if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
  scene.add(mesh);
}

/** Per-frame: camera pose and every slab's matrix. Pure function of the frame. */
export function updateScene({ scene, camera, frame }: ThreeFrameContext): void {
  const pose = cameraAt(frame);
  camera.fov = pose.fov;
  camera.position.set(...pose.position);
  camera.up.set(...pose.up);
  camera.lookAt(...pose.target);
  camera.updateProjectionMatrix();

  const mesh = scene.getObjectByName(SLAB_NAME) as THREE.InstancedMesh | undefined;
  if (mesh === undefined) return;
  const dummy = new THREE.Object3D();
  SLABS.forEach((slab, i) => {
    const rest = slab.h / 2 - 2;
    const bob = 0.12 * Math.sin((2 * Math.PI * (frame + slab.phase)) / 240);
    dummy.position.set(slab.x, rest + bob, slab.z);
    dummy.scale.set(slab.sx, slab.h, slab.sz);
    dummy.updateMatrix();
    mesh.setMatrixAt(i, dummy.matrix);
  });
  mesh.instanceMatrix.needsUpdate = true;
}
