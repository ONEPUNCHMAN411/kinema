/**
 * Look test for the kinema.twist sample extension: a tall bevelled column twisting over 2 seconds,
 * lit by a key and a rim light. `kin ext test` renders one frame of this twice and compares hashes.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { getExtension, registerExtension } from '../../src/ext/index.ts';
import { CineCanvas, type CineContext } from '../../src/three/index.ts';
import twist from './index.ts';

registerExtension(twist);
const W: { mesh?: THREE.Mesh; rest?: Float32Array } = {};

function Look() {
  const ext = getExtension('kinema.twist', 'deformer');
  return (
    <CineCanvas
      samples={8}
      shutter={0.5}
      background="#101318"
      setup={(scene, _renderer, camera) => {
        const geo = new THREE.BoxGeometry(0.6, 3, 0.6, 8, 96, 8);
        geo.translate(0, 1.5, 0);
        W.rest = Float32Array.from(geo.attributes.position!.array as Float32Array);
        W.mesh = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ color: 0xd9a441, metalness: 0.9, roughness: 0.28 }));
        scene.add(W.mesh);
        scene.add(new THREE.HemisphereLight(0x8899bb, 0x221a10, 0.6));
        const key = new THREE.DirectionalLight(0xfff0dd, 2.4);
        key.position.set(3, 5, 4);
        scene.add(key);
        const rim = new THREE.DirectionalLight(0x88aaff, 1.6);
        rim.position.set(-4, 3, -5);
        scene.add(rim);
        camera.position.set(3.2, 2.2, 4.2);
        camera.lookAt(0, 1.5, 0);
      }}
      update={(c: CineContext) => {
        const t = c.frame / c.fps;
        const pos = W.mesh!.geometry.attributes.position as THREE.BufferAttribute;
        const arr = pos.array as Float32Array;
        arr.set(W.rest!);
        ext.run(arr, ext.resolve({ degreesPerUnit: 0, spinPerSecond: 60 }), { t, frame: c.frame, fps: c.fps, seed: 1 });
        pos.needsUpdate = true;
        W.mesh!.geometry.computeVertexNormals();
      }}
      post={() => ({ exposure: 1, bloomStrength: 0.15, bloomThreshold: 1.2, vignette: 0.2, grain: 0.01 })}
    />
  );
}

export default function Root() {
  return <Composition id="look" width={960} height={540} fps={30} durationInFrames={60} component={Look} defaultProps={{}} />;
}
