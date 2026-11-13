/**
 * A small reference scene: one lit cube. Used by the tests and as a smoke test that the
 * three.js path draws something. Pure construction, no WebGL needed to build it.
 */

import * as THREE from 'three';

export const LIT_CUBE_CAMERA = {
  position: [2.6, 2.1, 4.2] as [number, number, number],
  lookAt: [0, 0, 0] as [number, number, number],
};

/** Adds an ambient fill, a key light and a blue cube at the origin. Returns the cube. */
export function addLitCube(scene: THREE.Scene, color = 0x2f80ff): THREE.Mesh {
  scene.add(new THREE.AmbientLight(0xffffff, 0.35));
  const key = new THREE.DirectionalLight(0xffffff, 2.2);
  key.position.set(3, 4, 5);
  scene.add(key);
  const mesh = new THREE.Mesh(
    new THREE.BoxGeometry(1.4, 1.4, 1.4),
    new THREE.MeshStandardMaterial({ color, roughness: 0.45, metalness: 0.05 }),
  );
  scene.add(mesh);
  return mesh;
}
