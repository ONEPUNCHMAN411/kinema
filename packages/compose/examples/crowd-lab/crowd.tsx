/**
 * Crowd (step 14, M5): 20 mannequins walking a plaza's paths (a square and a cross), steering around
 * each other, each walk clip played at the rate its ground speed needs (walkSpeedOf), seen from above
 * and afar (rule: no close-up crowd faces).
 */
import * as THREE from 'three';
import { useRef } from 'react';
import { Composition } from '../../src/index.ts';
import { CineCanvas, CrowdView, Figure, bakeCrowd, useGltf, walkSpeedOf, type CrowdGraph } from '../../src/three/index.ts';

const GRAPH: CrowdGraph = {
  nodes: [[-10, -10], [10, -10], [10, 10], [-10, 10], [0, -10], [0, 10], [-10, 0], [10, 0], [0, 0]],
  edges: [[0, 4], [4, 1], [1, 7], [7, 2], [2, 5], [5, 3], [3, 6], [6, 0], [4, 8], [8, 5], [6, 8], [8, 7]],
};
const FRAMES = 240;

function Plaza() {
  const gltf = useGltf('assets/mannequin-robot.glb');
  const S = useRef<{ view?: CrowdView }>({}).current;
  if (!gltf) return null;
  return (
    <CineCanvas
      samples={6}
      background="#c9d3dc"
      setup={(scene, _r, camera) => {
        const ground = new THREE.Mesh(new THREE.PlaneGeometry(60, 60), new THREE.MeshStandardMaterial({ color: 0x8d8a82, roughness: 0.9 }));
        ground.rotation.x = -Math.PI / 2;
        ground.receiveShadow = true;
        scene.add(ground);
        // Paths, slightly lighter than the paving.
        const pathMat = new THREE.MeshStandardMaterial({ color: 0xb3ab9c, roughness: 0.85 });
        for (const [a, b] of GRAPH.edges) {
          const [ax, az] = GRAPH.nodes[a]!, [bx, bz] = GRAPH.nodes[b]!;
          const len = Math.hypot(bx - ax, bz - az);
          const p = new THREE.Mesh(new THREE.PlaneGeometry(3.2, len + 3.2), pathMat);
          p.rotation.x = -Math.PI / 2;
          p.rotation.z = -Math.atan2(bx - ax, bz - az);
          p.position.set((ax + bx) / 2, 0.01, (az + bz) / 2);
          p.receiveShadow = true;
          scene.add(p);
        }
        const probe = new Figure(gltf);
        const clipSpeed = walkSpeedOf(probe, 'Walking');
        const bake = bakeCrowd({ graph: GRAPH, count: 20, frames: FRAMES, seed: 7 });
        S.view = new CrowdView(bake, { clip: 'Walking', clipSpeed, make: (i) => new Figure(gltf, { name: `walker-${i}`, rootMotion: 'in-place' }) });
        S.view.traverse((o) => {
          if ((o as THREE.Mesh).isMesh) o.castShadow = true;
        });
        scene.add(S.view);
        (scene.userData as { clipSpeed?: number }).clipSpeed = clipSpeed;
        const sun = new THREE.DirectionalLight(0xfff1dc, 3);
        sun.position.set(12, 20, 8);
        sun.castShadow = true;
        sun.shadow.mapSize.set(2048, 2048);
        const cam = sun.shadow.camera as THREE.OrthographicCamera;
        cam.left = cam.bottom = -16;
        cam.right = cam.top = 16;
        scene.add(sun, new THREE.HemisphereLight(0xcad8ea, 0x5a5448, 0.9));
        camera.position.set(14, 16, 18);
        camera.lookAt(0, 0, 0);
      }}
      update={({ frame }) => S.view!.update(frame)}
      post={() => ({ bloomStrength: 0.02, vignette: 0.15 })}
    />
  );
}

export default function Root() {
  return <Composition id="plaza" width={960} height={600} fps={30} durationInFrames={FRAMES} component={Plaza} defaultProps={{}} />;
}
