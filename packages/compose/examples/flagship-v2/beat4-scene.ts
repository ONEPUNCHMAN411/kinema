/**
 * Beat 4 three.js scene: about 40 flat-shaded rounded slabs in three depth bands, like a city of
 * cards. One key light, a soft ambient, a weak rim, and a flat fog in the ink colour so the far
 * band fades into the background. The camera dollies forward on an S-curve with a 3.5 degree
 * roll, and settles at local frame SETTLE_FRAME. Slabs rise from below in a stagger wave that
 * travels from the far band to the near one. Cobalt slabs are sparse accents.
 *
 * Determinism: the layout comes from a fixed hash, not Math.random, and every transform is a
 * pure function of the frame. The same frame always produces the same matrices.
 */

import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import type { ThreeFrameContext } from '../../src/three/index.ts';
import { COLOR, EASE } from './tokens.ts';

/** Local frame at which the camera has settled (3.3 s; global 13.8 s). */
export const SETTLE_FRAME = 198;
/** Frames a slab takes to rise into place. */
const RISE_FRAMES = 40;

/** Deterministic hash in [0, 1). A fixed sine hash: same input, same output, every run. */
function unit(n: number): number {
  const x = Math.sin(n * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

interface Slab {
  x: number;
  z: number;
  /** Height in world units; the footprint is fixed. */
  h: number;
  /** Frame at which the slab starts to rise. */
  rise: number;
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

/** The city: rows go back in depth (row 0 nearest), columns across. About 40 of 110 cells are filled. */
export const SLABS: readonly Slab[] = (() => {
  const out: Slab[] = [];
  let cell = 0;
  for (let row = 0; row < ROWS; row += 1) {
    for (const col of COLS) {
      cell += 1;
      if (unit(cell * 3 + 1) > 0.5) continue;
      const z = -9 - row * 9 - unit(cell * 7) * 2.2;
      const x = col * 3.4 + (unit(cell * 5) - 0.5) * 0.8;
      const h = 1.2 + 5.2 * unit(cell * 11);
      // The far rows (high row index) rise first; the wave reaches the near rows last.
      const rise = 14 + (ROWS - 1 - row) * 8 + 10 * unit(cell * 13);
      const accent = cell % 7 === 3 && row > 0;
      const u = unit(cell * 19);
      const tone = u < 0.5 ? 0 : u < 0.8 ? 1 : 2;
      const sx = 0.7 + 0.8 * unit(cell * 23);
      const sz = 0.7 + 0.8 * unit(cell * 29);
      out.push({ x, z, h, rise, accent, tone, sx, sz, phase: Math.floor(unit(cell * 17) * 240) });
    }
  }
  return out;
})();

/** Camera at a frame: dolly from z 16 to z -24 on an S-curve, with a 3.5 degree roll that peaks mid-move. */
export function cameraAt(frame: number): { position: [number, number, number]; target: [number, number, number]; roll: number } {
  const t = Math.min(Math.max(frame / SETTLE_FRAME, 0), 1);
  const s = t * t * (3 - 2 * t);
  // After the settle the camera keeps creeping forward and sideways at constant speed, so the
  // headline reveal never sits on a frozen scene (the last 1.2 s of this beat is not a hold).
  const after = Math.max(0, frame - SETTLE_FRAME);
  const z = 16 - 40 * s - after * 0.045;
  const x = 2.6 * Math.sin(2 * Math.PI * t) + after * 0.012;
  const y = 4.2 - 1.2 * s;
  const roll = (3.5 * Math.PI / 180) * Math.sin(Math.PI * t);
  // The aim rises as the camera settles, so the slab field sits lower in the frame and the
  // headline has clear ink above it.
  return { position: [x, y, z], target: [x * 0.4, 0.8 + 2.4 * s, z - 22], roll };
}

const SLAB_NAME = 'b4-slabs';

/** Built once per mount: lights, fog, and the instanced slab mesh with its fixed accent colours. */
export function setupScene(scene: THREE.Scene): void {
  scene.fog = new THREE.Fog(new THREE.Color(COLOR.ink), 16, 95);

  scene.add(new THREE.AmbientLight(0xffffff, 0.45));
  const key = new THREE.DirectionalLight(0xffffff, 2.1);
  key.position.set(-8, 12, 10);
  scene.add(key);
  const rim = new THREE.DirectionalLight(0xffffff, 0.8);
  rim.position.set(6, 6, -30);
  scene.add(rim);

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
  const cam = cameraAt(frame);
  camera.position.set(...cam.position);
  camera.up.set(Math.sin(cam.roll), Math.cos(cam.roll), 0);
  camera.lookAt(...cam.target);
  camera.updateProjectionMatrix();

  const mesh = scene.getObjectByName(SLAB_NAME) as THREE.InstancedMesh | undefined;
  if (mesh === undefined) return;
  const dummy = new THREE.Object3D();
  SLABS.forEach((slab, i) => {
    const q = Math.min(Math.max((frame - slab.rise) / RISE_FRAMES, 0), 1);
    const e = EASE.out(q);
    const rest = slab.h / 2 - 2;
    const bob = 0.12 * Math.sin((2 * Math.PI * (frame + slab.phase)) / 240);
    dummy.position.set(slab.x, rest - 12 * (1 - e) + bob, slab.z);
    dummy.scale.set(slab.sx, slab.h, slab.sz);
    dummy.updateMatrix();
    mesh.setMatrixAt(i, dummy.matrix);
  });
  mesh.instanceMatrix.needsUpdate = true;
}
