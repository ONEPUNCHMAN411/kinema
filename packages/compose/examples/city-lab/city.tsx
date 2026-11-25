/**
 * City look test (engine work E7, 2026-11-25): eight seconds over the procedural neon city.
 * Top-down over the circuit-like street grid, a dive into a street canyon, then out over the
 * skyline. A lab for the city module and the camera, not a film.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, buildCity, type City, type CineContext } from '../../src/three/index.ts';

const FPS = 60;
const SECONDS = 8;
const W: { city?: City } = {};

// Camera keys: time (s), eye, aim. A Catmull-Rom path, its time warped by a smootherstep so the
// move starts and settles softly.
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
    <CineCanvas
      samples={8}
      shutter={180}
      background="#04050f"
      setup={(scene, renderer, camera) => {
        camera.near = 0.5;
        camera.far = 4000;
        camera.fov = 38;
        camera.updateProjectionMatrix();
        const city = buildCity({ seed: 11 });
        scene.add(city.group);
        city.dress(scene, camera, renderer);
        W.city = city;
      }}
      update={(c: CineContext) => {
        const t = c.frame / c.fps;
        W.city?.update(t);
        const u = smoother(Math.min(1, Math.max(0, t / SECONDS)));
        const eye = eyeCurve.getPointAt(u);
        const aim = aimCurve.getPointAt(u);
        c.camera.position.copy(eye);
        c.camera.lookAt(aim);
      }}
      lens={() => ({ aperture: 0.0, focus: 100 })}
      post={() => ({ exposure: 1.0, bloomStrength: 0.9, bloomThreshold: 0.7, vignette: 0.25, grain: 0.02, saturation: 1.08 })}
    />
  );
}

export default function Root() {
  return <Composition id="city-lab" width={1920} height={1080} fps={FPS} durationInFrames={FPS * SECONDS} component={Lab} defaultProps={{}} />;
}
