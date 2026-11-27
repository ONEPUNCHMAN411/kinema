/**
 * Energy and lightning look tests (step 13, P12):
 * - `lightning`: a branching bolt over dark ground, striking every 1.6 s with restrikes, lighting
 *   the ground and a stone pillar;
 * - `energy`: a golden energy ring (halo) behind cyan energy tracing a title's outline, both
 *   wobbling, flickering and carrying travelling pulses, lighting the floor.
 */
import * as THREE from 'three';
import { useRef } from 'react';
import { Composition } from '../../src/index.ts';
import { CineCanvas, EnergyPath, Lightning, glyphOutlines, ringPath, useTypeface } from '../../src/three/index.ts';

function size(renderer: THREE.WebGLRenderer) {
  return renderer.getSize(new THREE.Vector2());
}

function Storm() {
  const S = useRef<{ bolt?: Lightning }>({}).current;
  return (
    <CineCanvas
      samples={6}
      background="#05070c"
      setup={(scene, renderer, camera) => {
        const ground = new THREE.Mesh(new THREE.PlaneGeometry(40, 40), new THREE.MeshStandardMaterial({ color: 0x3a3d44, roughness: 0.85 }));
        ground.rotation.x = -Math.PI / 2;
        ground.receiveShadow = true;
        const pillar = new THREE.Mesh(new THREE.CylinderGeometry(0.35, 0.4, 3, 24), new THREE.MeshStandardMaterial({ color: 0x8a8478, roughness: 0.7 }));
        pillar.position.set(1.6, 1.5, -1.2);
        scene.add(ground, pillar, new THREE.HemisphereLight(0x1a2238, 0x050505, 0.15));
        S.bolt = new Lightning({ from: [-0.8, 7, -3], to: [0.2, 0, -2.6], start: 0.25, every: 1.6, strokes: 3, seed: 11, width: 0.011, glow: 6, detail: 8, displacement: 0.3, branchChance: 0.7, light: 120, lights: 3, resolution: size(renderer), name: 'storm' });
        scene.add(S.bolt);
        camera.position.set(0.6, 1.6, 6.5);
        camera.lookAt(0, 2.4, -2);
      }}
      update={({ frame, fps }) => S.bolt!.update(frame / fps)}
      post={() => ({ bloomStrength: 0.5, vignette: 0.3 })}
    />
  );
}

function Title() {
  const type = useTypeface('assets/type/inter-650.json');
  const S = useRef<{ ring?: EnergyPath; title?: EnergyPath }>({}).current;
  if (!type) return null;
  return (
    <CineCanvas
      samples={6}
      background="#07060a"
      setup={(scene, renderer, camera) => {
        const floor = new THREE.Mesh(new THREE.PlaneGeometry(20, 20), new THREE.MeshStandardMaterial({ color: 0x2a2620, roughness: 0.6 }));
        floor.rotation.x = -Math.PI / 2;
        floor.position.y = -1.3;
        scene.add(floor);
        const res = size(renderer);
        S.ring = new EnergyPath([ringPath(1.25)], { color: 0xffa630, width: 0.018, glow: 8, wobble: 0.035, wavelength: 0.3, crawl: 0.8, pulse: 0.3, pulseLength: 0.15, lights: 4, light: 4, seed: 5, resolution: res, name: 'halo' });
        S.ring.position.set(0, 0.2, -0.6);
        const loops = glyphOutlines(type, 'KINEMA', 0.00038, 0.015);
        const box = new THREE.Box3().setFromPoints(loops.flat());
        const shift = box.getCenter(new THREE.Vector3()).negate();
        S.title = new EnergyPath(loops.map((l) => l.map((p) => p.clone().add(shift))), { color: 0x45d6ff, width: 0.008, glow: 6, wobble: 0.006, wavelength: 0.08, crawl: 0.5, pulse: 0.5, pulseLength: 0.2, samples: 160, seed: 9, resolution: res, name: 'title' });
        S.title.position.set(0, 0.2, 0.2);
        scene.add(S.ring, S.title);
        camera.position.set(0, 0.25, 4.2);
        camera.lookAt(0, 0.1, 0);
      }}
      update={({ frame, fps }) => {
        S.ring!.update(frame / fps);
        S.title!.update(frame / fps);
      }}
      post={() => ({ bloomStrength: 0.55, vignette: 0.25 })}
    />
  );
}

export default function Root() {
  return (
    <>
      <Composition id="lightning" width={960} height={720} fps={30} durationInFrames={120} component={Storm} defaultProps={{}} />
      <Composition id="energy" width={960} height={720} fps={30} durationInFrames={120} component={Title} defaultProps={{}} />
    </>
  );
}
