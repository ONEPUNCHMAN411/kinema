/**
 * Flagship v3, beat 6 three.js scene: one real city district, "Full Gameready City Buildings
 * [retextured]" by mortalityrexotable (CC-BY-4.0, Sketchfab uid 5fad2351e34f4c069a2eec45cce0824c),
 * loaded as a single glTF object by beat6.tsx through studio.ts. The model is not merged or
 * instanced: its own node tree is the scene. Its files are fetched by assets/fetch_sketchfab.py into
 * assets/city/nyc_avenue/ (see assets/CREDITS.json).
 *
 * The model is in metres with its ground at y = 0. Its long axis runs along z (about 151 m), with
 * towers on both sides of the avenue. The camera flies along that axis on the beat 6 rig
 * (beat6-rig.ts).
 *
 * Materials: the source file has a few surfaces with no metalness given (the glTF default is 1, so
 * they reflect the HDRI like water) and near-zero roughness. setupScene makes flat ground (the road
 * and the plazas) matte asphalt, and clamps every other surface to a dielectric with a roughness
 * floor and no clear coat or transmission. The textures are kept.
 *
 * Light and haze: the Shanghai riverside HDRI lights the scene (image based light) and is also the
 * visible sky behind it. One warm key light from the upper left casts soft shadows (PCF soft, 2048
 * map, the shadow box sized for the avenue). Fog runs from 40 to 220 m into the HDRI's own horizon
 * colour, and the far ground is unlit in that colour, so the city meets the sky with no band.
 *
 * Motion: the camera is the rig (rigAt). The key light drifts slowly in azimuth over the whole beat,
 * so the frame keeps moving through the final hold.
 *
 * Determinism: every value is a pure function of the frame and of the loaded file.
 */

import * as THREE from 'three';
import type { ThreeFrameContext } from '../../src/three/index.ts';
import { rigAt, studioLighting } from '../../src/three/index.ts';
import { COLOR } from '../flagship-v2/tokens.ts';
import { BEAT6_RIG } from './beat6-rig.ts';

/** The film's paper colour: the composition background (the HDRI covers it everywhere the scene draws). */
export const HAZE = COLOR.paper;
/**
 * The HDRI's horizon colour in linear light: the mean of the equirect rows 43 to 49 percent down
 * (rows 440 to 502 of 1024 in shanghai_riverside_2k.hdr). Measured from the file, not picked by eye.
 * The fog and the far ground use it, so the city dissolves into the sky's own horizon.
 */
const HORIZON_LINEAR: readonly [number, number, number] = [0.684, 0.7442, 0.7385];
/** Fog: no haze up to 40 m, the horizon colour at 220 m (the city edge is about 80 m from the avenue). */
const FOG_NEAR = 40;
const FOG_FAR = 220;
/** A road or plaza: a flat mesh under 2.5 m high and at least 8 m across in x and z. */
const FLAT_MAX_HEIGHT = 2.5;
const FLAT_MIN_SPAN = 8;
/** Matte asphalt for the flat ground. */
const ASPHALT_ROUGHNESS = 0.9;
/** Other surfaces: a roughness floor and a metalness ceiling. */
const SURFACE_ROUGHNESS_FLOOR = 0.5;
const SURFACE_METALNESS_CEILING = 0.1;

const KEY_NAME = 'b6-key';
const GROUND_NAME = 'b6-ground';

/** The loaded model and the HDRI. */
export interface CityAssets {
  city: THREE.Object3D;
  hdr: THREE.Texture;
}

/** Counts from sanitiseMaterials, for checks and the report. */
export interface MaterialFix {
  /** Materials set to matte asphalt (flat ground meshes). */
  asphalt: number;
  /** Materials clamped to a dielectric surface. */
  clamped: number;
}

/**
 * Fix the surfaces of a loaded city in place: flat ground becomes matte asphalt (roughness 0.9,
 * metalness 0); every other surface is clamped to metalness at most 0.1 and roughness at least 0.5.
 * Transmission and clear coat are switched off everywhere. Textures are not touched. Idempotent.
 */
export function sanitiseMaterials(root: THREE.Object3D): MaterialFix {
  root.updateMatrixWorld(true);
  const fix: MaterialFix = { asphalt: 0, clamped: 0 };
  root.traverse((node) => {
    if (!(node instanceof THREE.Mesh)) return;
    const size = new THREE.Box3().setFromObject(node).getSize(new THREE.Vector3());
    const flat = size.y < FLAT_MAX_HEIGHT && size.x >= FLAT_MIN_SPAN && size.z >= FLAT_MIN_SPAN;
    const materials = Array.isArray(node.material) ? node.material : [node.material];
    for (const material of materials) {
      const m = material as THREE.MeshStandardMaterial & { transmission?: number; clearcoat?: number };
      if (!('metalness' in m)) continue;
      if (flat) {
        m.roughness = ASPHALT_ROUGHNESS;
        m.metalness = 0;
        fix.asphalt += 1;
      } else {
        m.metalness = Math.min(m.metalness, SURFACE_METALNESS_CEILING);
        m.roughness = Math.max(m.roughness, SURFACE_ROUGHNESS_FLOOR);
        fix.clamped += 1;
      }
      if ('transmission' in m) m.transmission = 0;
      if ('clearcoat' in m) m.clearcoat = 0;
    }
  });
  return fix;
}

/** Key light position: a slow drift around its rest direction (about 35 degrees up). One cycle over 420 frames. */
function keyPosition(frame: number): [number, number, number] {
  const phase = (2 * Math.PI * frame) / 420;
  return [-30 + 2.5 * Math.sin(phase), 42, 18 + 1.5 * Math.cos(phase)];
}

/** Built once per mount: HDRI light with soft shadows, fog, the ground, and the city. */
export function setupScene(scene: THREE.Scene, renderer: THREE.WebGLRenderer, assets: CityAssets): void {
  const horizon = new THREE.Color().setRGB(...HORIZON_LINEAR);
  scene.fog = new THREE.Fog(horizon, FOG_NEAR, FOG_FAR);
  // The HDRI is the visible backdrop: the real sky behind the towers.
  scene.background = assets.hdr;
  const lighting = studioLighting(scene, renderer, assets.hdr, {
    envIntensity: 0.9,
    exposure: 1,
    keyIntensity: 2.4,
    keyColor: 0xffe6c4,
    keyPosition: keyPosition(0),
    shadowMapSize: 2048,
    shadowExtent: 80,
    shadowBias: -0.0005,
    shadowNormalBias: 0.05,
  });
  // The key sits about 55 m from the origin; reach the far side of the avenue with the shadow box.
  lighting.key.shadow.camera.far = 200;
  lighting.key.shadow.camera.updateProjectionMatrix();
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  lighting.key.name = KEY_NAME;

  // Unlit and in the horizon colour, with fog on: the far plane is fully fogged and meets the HDRI
  // horizon with no band. It sits just under the model's lowest point (about -0.7 m, the plazas).
  const ground = new THREE.Mesh(
    new THREE.PlaneGeometry(1200, 1200),
    new THREE.MeshBasicMaterial({ color: horizon, fog: true }),
  );
  ground.name = GROUND_NAME;
  ground.rotation.x = -Math.PI / 2;
  ground.position.set(0, -0.8, 0);
  scene.add(ground);

  sanitiseMaterials(assets.city);
  assets.city.traverse((node) => {
    if (node instanceof THREE.Mesh) {
      node.castShadow = true;
      node.receiveShadow = true;
    }
  });
  scene.add(assets.city);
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
