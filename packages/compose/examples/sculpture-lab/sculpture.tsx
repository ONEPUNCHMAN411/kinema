/**
 * Sculpture look test (tune-up A7, L2.2 and L2.3): the Poly Haven marble bust (CC0) prepared by
 * `kin asset scan-prep`, in each sculpture material, under a raking key or a flat front light.
 *   --props '{"look":"bronze","light":"raking"}'   looks: bronze, gold, sandstone, granite, scan
 */
import * as THREE from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { Composition } from '../../src/index.ts';
import { CineCanvas, applySculpture, normaliseModel, rakingLight, useGltf, useTexture, type SculptureLook } from '../../src/three/index.ts';

const BUST = 'assets/bust/marble_bust_01_2k';

function Lab({ look, light }: { look: SculptureLook | 'scan'; light: 'raking' | 'flat' }) {
  const gltf = useGltf(`${BUST}-hero.glb`);
  const cav = useTexture(`${BUST}-hero-cavity.png`, { kind: 'data' });
  const curv = useTexture(`${BUST}-hero-curvature.png`, { kind: 'data' });
  if (!gltf || !cav || !curv) return null;
  return (
    <CineCanvas
      samples={16}
      shutter={0}
      background="#0b0a09"
      setup={(scene, renderer, camera) => {
        // A dim room for the metals to reflect (a dark temple still has walls).
        const pm = new THREE.PMREMGenerator(renderer);
        scene.environment = pm.fromScene(new RoomEnvironment(), 0.04).texture;
        scene.environmentIntensity = 0.35;
        pm.dispose();
        const bust = normaliseModel(gltf, 2);
        bust.traverse((m) => {
          if ((m as THREE.Mesh).isMesh) m.castShadow = m.receiveShadow = true;
        });
        if (look !== 'scan') applySculpture(bust, { look, cavityMap: cav, curvatureMap: curv });
        scene.add(bust);
        const box = new THREE.Box3().setFromObject(bust);
        const c = box.getCenter(new THREE.Vector3());
        if (light === 'raking') {
          rakingLight(scene, c, { size: 2, elevation: 20, azimuth: 75 });
        } else {
          const front = new THREE.DirectionalLight(0xffffff, 2.4);
          front.position.set(0, c.y + 1, 6);
          scene.add(front, new THREE.HemisphereLight(0xffffff, 0x444444, 0.8));
        }
        camera.position.set(c.x + 0.25, c.y + 0.15, c.z + 3.6);
        camera.lookAt(c);
      }}
      update={() => {}}
      post={() => ({ bloomStrength: 0.02, vignette: 0.2 })}
    />
  );
}

export default function Root() {
  return <Composition id="sculpture" width={960} height={960} fps={30} durationInFrames={1} component={Lab} defaultProps={{ look: 'bronze', light: 'raking' }} />;
}
