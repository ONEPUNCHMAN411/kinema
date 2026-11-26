/**
 * E5 look test: a Blender VDB explosion (transparent film, the server's CC0 Ground Explosion) placed
 * into a Kinema shot as a depth plate at the volume's distance. A sphere in front of the blast must
 * cover it; a sphere behind it must be covered. Camera = the Blender camera, converted to Y-up.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, depthPlate, useTexture, type CineContext } from '../../src/three/index.ts';

const S: { up?: (c: CineContext) => void } = {};

function Lab() {
  const plateTex = useTexture('assets/ground/plate.png');
  if (!plateTex) return null;
  return (
    <CineCanvas
      samples={1}
      background="#04050a"
      setup={(scene, _r, camera) => {
        // Blender: 32 mm on a 36 mm sensor (horizontal fit) at 16:9.
        camera.fov = (2 * Math.atan(Math.tan(Math.atan(18 / 32)) * (9 / 16)) * 180) / Math.PI;
        camera.near = 1;
        camera.far = 4000;
        camera.updateProjectionMatrix();
        const plate = depthPlate();
        plate.set(plateTex, { distance: 760 });
        scene.add(plate.mesh);
        const front = new THREE.Mesh(new THREE.SphereGeometry(45, 48, 24), new THREE.MeshStandardMaterial({ color: 0x4a7bd1, roughness: 0.5 }));
        front.position.set(-40, -60, 200); // about 560 from the camera: in front of the blast
        const behind = new THREE.Mesh(new THREE.SphereGeometry(90, 48, 24), new THREE.MeshStandardMaterial({ color: 0x3fae6a, roughness: 0.5 }));
        behind.position.set(60, -70, -250); // about 1010 from the camera: behind it
        scene.add(front, behind, new THREE.HemisphereLight(0xbfd4ff, 0x202020, 2.5));
        S.up = (c) => plate.update(c.camera as THREE.PerspectiveCamera);
      }}
      update={(c: CineContext) => {
        c.camera.position.set(0, -60, 760);
        c.camera.lookAt(0, -70, 0);
        c.camera.updateMatrixWorld();
        S.up?.(c);
      }}
      post={() => ({ exposure: 1.0, bloomStrength: 0.3, bloomThreshold: 0.95 })}
    />
  );
}

export default function Root() {
  return <Composition id="plate-lab" width={960} height={540} fps={24} durationInFrames={2} component={Lab} defaultProps={{}} />;
}
