/**
 * Figures (step 14): the CC0 RobotExpressive dancing, crossfading into a wave, then idling; in place
 * on a turntable. --props '{"look":"plain"|"bronze"}' (bronze = the living-statue treatment, L3.5).
 */
import * as THREE from 'three';
import { useRef } from 'react';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { Composition } from '../../src/index.ts';
import { CineCanvas, Figure, applySculpture, rakingLight, useGltf } from '../../src/three/index.ts';

function Dancer({ look }: { look: 'plain' | 'bronze' }) {
  const gltf = useGltf('assets/RobotExpressive.glb');
  const S = useRef<{ fig?: Figure }>({}).current;
  if (!gltf) return null;
  return (
    <CineCanvas
      samples={8}
      background="#0d0c0b"
      setup={(scene, renderer, camera) => {
        const pm = new THREE.PMREMGenerator(renderer);
        scene.environment = pm.fromScene(new RoomEnvironment(), 0.04).texture;
        scene.environmentIntensity = look === 'bronze' ? 0.35 : 0.8;
        pm.dispose();
        S.fig = new Figure(gltf, { name: 'robot', rootMotion: 'in-place' }).setStrips([
          { clip: 'Dance', start: 0, end: 3.4, loop: true, fadeOut: 0.5 },
          { clip: 'Wave', start: 2.9, end: 5.4, fadeIn: 0.5, fadeOut: 0.5 },
          { clip: 'Idle', start: 4.9, loop: true, fadeIn: 0.5 },
        ]);
        S.fig.root.traverse((o) => {
          if ((o as THREE.Mesh).isMesh) o.castShadow = o.receiveShadow = true;
        });
        if (look === 'bronze') applySculpture(S.fig.root, { look: 'bronze' });
        scene.add(S.fig.root);
        const floor = new THREE.Mesh(new THREE.CircleGeometry(4, 64), new THREE.MeshStandardMaterial({ color: 0x2b2722, roughness: 0.8 }));
        floor.rotation.x = -Math.PI / 2;
        floor.receiveShadow = true;
        scene.add(floor);
        if (look === 'bronze') rakingLight(scene, new THREE.Vector3(0, 2.2, 0), { size: 4, elevation: 24, azimuth: 60 });
        else {
          const key = new THREE.DirectionalLight(0xfff0e0, 2.5);
          key.position.set(3, 6, 4);
          key.castShadow = true;
          scene.add(key, new THREE.HemisphereLight(0xb0c0e0, 0x302820, 0.6));
        }
        camera.position.set(0, 3.2, 9.5);
        camera.lookAt(0, 2.2, 0);
      }}
      update={({ frame, fps }) => S.fig!.pose(frame / fps)}
      post={() => ({ bloomStrength: 0.03, vignette: 0.2 })}
    />
  );
}

export default function Root() {
  return <Composition id="dance" width={720} height={720} fps={30} durationInFrames={180} component={Dancer} defaultProps={{ look: 'plain' as const }} />;
}
