/**
 * Figures (step 14): the CC0 RobotExpressive dancing, crossfading into a wave, then idling; in place
 * on a turntable. --props '{"look":"plain"|"bronze"}' (bronze = the living-statue treatment, L3.5).
 */
import * as THREE from 'three';
import { useRef } from 'react';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { Composition } from '../../src/index.ts';
import { CineCanvas, Figure, applySculpture, rakingLight, useGltf } from '../../src/three/index.ts';

// One composition per figure.
function Robot({ look }: { look: 'plain' | 'bronze' }) {
  return <Dancer look={look} who="robot" gltf={useGltf('assets/RobotExpressive.glb')} />;
}

function Mannequin({ look }: { look: 'plain' | 'bronze' }) {
  return <Dancer look={look} who="mannequin" gltf={useGltf('assets/mannequin-robot.glb')} />;
}

function Dancer({ look, who, gltf }: { look: 'plain' | 'bronze'; who: 'robot' | 'mannequin'; gltf: ReturnType<typeof useGltf> }) {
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
        // The mannequin is 1.75 m; the robot model is about 4.5 units tall.
        if (who === 'mannequin') gltf.scene.scale.setScalar(2.5);
        S.fig = new Figure(gltf, { name: who, rootMotion: 'in-place' }).setStrips([
          { clip: 'Dance', start: 0, end: 3.4, loop: true, fadeOut: 0.5 },
          { clip: 'Wave', start: 2.9, end: 5.4, fadeIn: 0.5, fadeOut: 0.5 },
          // The mannequin was retargeted with Dance, Walking and Wave only (no Idle): it dances again.
          { clip: who === 'robot' ? 'Idle' : 'Dance', start: 4.9, loop: true, fadeIn: 0.5 },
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
  return (
    <>
      <Composition id="dance" width={720} height={720} fps={30} durationInFrames={180} component={Robot} defaultProps={{ look: 'plain' as const }} />
      <Composition id="mannequin" width={720} height={720} fps={30} durationInFrames={180} component={Mannequin} defaultProps={{ look: 'plain' as const }} />
    </>
  );
}
