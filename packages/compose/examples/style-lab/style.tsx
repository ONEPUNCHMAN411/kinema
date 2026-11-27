/**
 * Stylised render modes (step 13, P20): one still life in four looks.
 *   --props '{"mode":"plain"|"toon"|"ink"|"halftone"}'
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, addOutlines, applyToon, softShadow } from '../../src/three/index.ts';

type Mode = 'plain' | 'toon' | 'ink' | 'halftone' | 'soft' | 'agx';

function Still({ mode }: { mode: Mode }) {
  return (
    <CineCanvas
      samples={mode === 'soft' ? 40 : 8}
      background="#20232a"
      setup={(scene, _r, camera) => {
        const g = new THREE.Group();
        const floor = new THREE.Mesh(new THREE.PlaneGeometry(12, 12), new THREE.MeshStandardMaterial({ color: 0xd9d2c3, roughness: 0.9 }));
        floor.rotation.x = -Math.PI / 2;
        floor.receiveShadow = true;
        const knot = new THREE.Mesh(new THREE.TorusKnotGeometry(0.55, 0.18, 220, 28), new THREE.MeshStandardMaterial({ color: 0xd2452e, roughness: 0.45 }));
        knot.position.set(-0.9, 0.95, 0);
        const ball = new THREE.Mesh(new THREE.SphereGeometry(0.55, 64, 32), new THREE.MeshStandardMaterial({ color: 0x2f7bd6, roughness: 0.3 }));
        ball.position.set(0.8, 0.55, 0.3);
        const box = new THREE.Mesh(new THREE.BoxGeometry(0.7, 0.7, 0.7), new THREE.MeshStandardMaterial({ color: 0xe8b33a, roughness: 0.6 }));
        box.position.set(0.3, 0.35, -1.0);
        box.rotation.y = 0.6;
        for (const m of [knot, ball, box]) m.castShadow = m.receiveShadow = true;
        g.add(knot, ball, box);
        if (mode === 'toon') {
          applyToon(g, { bands: 3 });
          addOutlines(g, { width: 0.018 });
          applyToon(floor, { bands: 2, floor: 0.6 });
        }
        scene.add(floor, g);
        const key = new THREE.DirectionalLight(0xfff2e0, 2.6);
        key.position.set(3, 5, 3);
        key.castShadow = true;
        key.shadow.mapSize.set(2048, 2048);
        if (mode === 'soft') softShadow(key, 0.6);
        scene.add(key, new THREE.HemisphereLight(0xb8c8e8, 0x3a3226, 0.6));
        camera.position.set(0.2, 2.1, 4.2);
        camera.lookAt(0, 0.6, 0);
      }}
      update={() => {}}
      post={() => ({ bloomStrength: 0.02, vignette: 0.15, ...(mode === 'ink' ? { ink: 1, inkLevels: 4 } : {}), ...(mode === 'halftone' ? { halftone: 1, halftoneSize: 7 } : {}), ...(mode === 'agx' ? { toneCurve: 'agx' as const } : {}) })}
    />
  );
}

export default function Root() {
  return <Composition id="style" width={960} height={600} fps={30} durationInFrames={1} component={Still} defaultProps={{ mode: 'plain' as Mode }} />;
}
