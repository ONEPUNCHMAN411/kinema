/**
 * City look test, path traced (render tier 2): the same seed, plan and camera as city.tsx, drawn by
 * PathCanvas with buildCityPathTraced, so the raster and path-traced looks can be compared frame
 * for frame. SAMPLES is per output frame.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { PathCanvas, buildCityPathTraced, type PathContext } from '../../src/three/index.ts';

const FPS = 60;
const SECONDS = 8;
const SAMPLES = Number((globalThis as { __KINEMA_SPP__?: number }).__KINEMA_SPP__ ?? 192);
const KEYS: Array<[number, [number, number, number], [number, number, number]]> = [
  [0.0, [0, 620, 140], [0, 0, 0]],
  [2.6, [0, 150, 260], [0, 40, 60]],
  [4.6, [0, 26, 170], [0, 24, 40]],
  [6.4, [0, 34, -20], [0, 60, -220]],
  [8.0, [40, 230, -180], [0, 120, -520]],
];
const eyeCurve = new THREE.CatmullRomCurve3(KEYS.map((k) => new THREE.Vector3(...k[1])), false, 'centripetal');
const aimCurve = new THREE.CatmullRomCurve3(KEYS.map((k) => new THREE.Vector3(...k[2])), false, 'centripetal');
const smoother = (x: number) => x * x * x * (x * (x * 6 - 15) + 10);

function Lab() {
  return (
    <PathCanvas
      samples={SAMPLES}
      subframes={2}
      bounces={5}
      setup={(scene, camera) => {
        camera.fov = 38;
        camera.near = 0.5;
        camera.far = 5000;
        camera.updateProjectionMatrix();
        const city = buildCityPathTraced({ seed: 11 });
        scene.add(city.group);
        city.dress(scene);
      }}
      update={(c: PathContext) => {
        const u = smoother(Math.min(1, Math.max(0, c.t / SECONDS)));
        c.camera.position.copy(eyeCurve.getPointAt(u));
        c.camera.lookAt(aimCurve.getPointAt(u));
      }}
      post={() => ({ exposure: 1.0, bloomIntensity: 1.1, bloomThreshold: 0.8, vignette: 0.3, grain: 0.03 })}
    />
  );
}

export default function Root() {
  return <Composition id="city-path" width={1920} height={1080} fps={FPS} durationInFrames={FPS * SECONDS} component={Lab} defaultProps={{}} />;
}
