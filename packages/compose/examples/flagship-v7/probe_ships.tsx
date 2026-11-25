/**
 * Asset check (asset-direction: judge the asset in the film's own light, not its thumbnail):
 * the eleven CC0 ships from Quaternius' Ultimate Spaceships pack, in a 4 x 3 lineup under v7's sun,
 * the Moon's bounce and the star-map environment. Frame 0 only.
 *   bun bin/kc.ts still examples/flagship-v7/probe_ships.tsx --comp ships --frame 0 --out ships.png
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, useGltf, useHdr } from '../../src/three/index.ts';

const NAMES = ['Pancake', 'Omen', 'Executioner', 'Imperial', 'Insurgent', 'Bob', 'Challenger', 'Dispatcher', 'Spitfire', 'Striker', 'Zenith'];

function Ship({ name }: { name: string }) {
  return useGltf(`assets/models/glb/${name}.glb`) === undefined ? null : <></>;
}

function Lineup() {
  const hdr = useHdr('assets/hdri/studio_small_09_2k.hdr');
  const ships = NAMES.map((n) => useGltf(`assets/models/glb/${n}.glb`));
  if (hdr === undefined || ships.some((s) => s === undefined)) return null;
  return (
    <CineCanvas
      samples={8}
      shutter={0}
      background="#05070c"
      setup={(scene, renderer, camera) => {
        const pm = new THREE.PMREMGenerator(renderer);
        scene.environment = pm.fromEquirectangular(hdr).texture;
        scene.environmentIntensity = 0.25;
        const sun = new THREE.DirectionalLight(0xfff3e6, 3.2);
        sun.position.set(-0.86, 0.36, 0.36).multiplyScalar(50);
        scene.add(sun);
        scene.add(new THREE.HemisphereLight(0x0b1222, 0x7d766c, 0.55));
        ships.forEach((g, i) => {
          const obj = g!.scene.clone(true);
          const box = new THREE.Box3().setFromObject(obj);
          const size = box.getSize(new THREE.Vector3());
          const s = 10 / Math.max(size.x, size.y, size.z);
          obj.scale.setScalar(s);
          const c = box.getCenter(new THREE.Vector3()).multiplyScalar(s);
          obj.position.set((i % 4) * 13 - 19.5 - c.x, -Math.floor(i / 4) * 11 + 11 - c.y, -c.z);
          obj.rotation.set(0.5, -0.6, 0);
          scene.add(obj);
        });
        camera.position.set(0, 0, 62);
        camera.lookAt(0, 0, 0);
      }}
      update={({ camera }) => {
        camera.fov = 40;
        camera.updateProjectionMatrix();
        camera.position.set(0, 0, 62);
        camera.lookAt(0, 0, 0);
      }}
      lens={() => ({ aperture: 0, focus: 60 })}
      post={() => ({ exposure: 1.1, bloomStrength: 0.05, bloomThreshold: 0.9, saturation: 1.0, split: 0.5 })}
    />
  );
}
void Ship;

export default function Root() {
  return <Composition id="ships" width={1920} height={1080} fps={60} durationInFrames={1} component={Lineup} defaultProps={{}} />;
}
