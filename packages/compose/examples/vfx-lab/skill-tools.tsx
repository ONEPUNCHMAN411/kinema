/**
 * Look test for the video-skill tools: a frame (the Earth map) shattering from an impact point, a
 * blinds gobo projected by a spot light onto a floor, and a warm light leak across the cut.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, applyGobo, goboTexture, lightLeak, shatter, useTexture, type CineContext } from '../../src/three/index.ts';

const S: { up?: (t: number, cam: THREE.PerspectiveCamera) => void } = {};

function Lab() {
  const day = useTexture('assets/earth/day_5400.jpg');
  if (!day) return null;
  return (
    <CineCanvas
      samples={2}
      background="#05060a"
      setup={(scene, _r, camera) => {
        camera.fov = 40;
        camera.updateProjectionMatrix();
        const glass = shatter({ map: day, width: 4, height: 2, shards: 60, start: 0.3, origin: [1.2, 1.1], seed: 3 });
        glass.group.position.set(0, 0.8, 0);
        scene.add(glass.group);
        const floor = new THREE.Mesh(new THREE.PlaneGeometry(14, 14), new THREE.MeshStandardMaterial({ color: 0x8a847c, roughness: 0.9 }));
        floor.rotation.x = -Math.PI / 2;
        floor.position.y = -1.2;
        floor.receiveShadow = true;
        scene.add(floor);
        const spot = applyGobo(new THREE.SpotLight(0xffe2b8, 400, 30, Math.PI / 5, 0.1, 2), goboTexture('blinds'));
        spot.position.set(-3, 5, 3);
        spot.target.position.set(1.5, -1.2, -1);
        scene.add(spot, spot.target, new THREE.AmbientLight(0x30384a, 0.6), new THREE.DirectionalLight(0xffffff, 1.2));
        const leak = lightLeak({ amount: (t) => Math.max(0, 1 - Math.abs(t - 0.6) / 0.3) * 0.8, seed: 2 });
        scene.add(leak.mesh);
        S.up = (t, cam) => {
          glass.update(t);
          leak.update(t, cam);
        };
      }}
      update={(c: CineContext) => {
        c.camera.position.set(0, 0.6, 6.5);
        c.camera.lookAt(0, 0, 0);
        S.up?.(c.frame / c.fps, c.camera as THREE.PerspectiveCamera);
      }}
      post={() => ({ exposure: 1.0, bloomStrength: 0.3, bloomThreshold: 0.95 })}
    />
  );
}

export default function Root() {
  return <Composition id="skill-tools" width={1280} height={720} fps={30} durationInFrames={30} component={Lab} defaultProps={{}} />;
}
