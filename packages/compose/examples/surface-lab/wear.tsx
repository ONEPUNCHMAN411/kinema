/** Wear look test (C2): a hard-edged panel block and a torus knot, --props '{"wear":true}' to apply wear. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, applyWear } from '../../src/three/index.ts';

function Lab({ wear }: { wear: boolean }) {
  return (
    <CineCanvas
      samples={12}
      background="#15171b"
      setup={(scene, _r, camera) => {
        const g = new THREE.Group();
        const paint = new THREE.MeshStandardMaterial({ color: 0x3d5a7a, roughness: 0.45, metalness: 0.1 });
        const block = new THREE.Mesh(new THREE.BoxGeometry(1.6, 1, 1.2).toNonIndexed(), paint);
        block.geometry.computeVertexNormals();
        block.position.set(-1.1, 0, 0);
        const fin = new THREE.Mesh(new THREE.BoxGeometry(0.2, 0.8, 1.0), paint);
        fin.position.set(-1.1, 0.85, 0);
        const knot = new THREE.Mesh(new THREE.TorusKnotGeometry(0.55, 0.2, 200, 24), new THREE.MeshStandardMaterial({ color: 0xb08a3c, roughness: 0.4, metalness: 0.6 }));
        knot.position.set(1.1, 0.1, 0);
        g.add(block, fin, knot);
        if (wear) applyWear(g, { edgeWear: 1, grime: 0.8, roughnessBreakup: 0.5, panelTone: 0.15, panelSize: 0.3, noiseScale: 0.05, wearWidth: 0.05 });
        scene.add(g);
        const key = new THREE.DirectionalLight(0xfff0dd, 2.6);
        key.position.set(3, 5, 4);
        scene.add(key, new THREE.HemisphereLight(0x8899bb, 0x221a10, 0.7));
        camera.position.set(0.3, 1.6, 4.3);
        camera.lookAt(0, 0.1, 0);
      }}
      update={() => {}}
      post={() => ({ bloomStrength: 0.03, vignette: 0.15 })}
    />
  );
}

export default function Root() {
  return <Composition id="wear" width={1280} height={720} fps={30} durationInFrames={1} component={Lab} defaultProps={{ wear: true }} />;
}
