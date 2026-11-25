/**
 * Finish look test (Workstream B): the neon city canyon and skyline, finished three ways.
 *   --props '{"variant":"before"}'  the city-lab post as it was (bloom, vignette, grain)
 *   --props '{"variant":"after"}'   night-neon preset: deep glow, halation, white balance, split tone,
 *                                   god rays and lens flares from a beacon, filmic curve, gate weave
 *   --props '{"variant":"film16"}'  the same with the 16 mm film preset on top
 * Frame 0 is the street canyon, frame 1 the skyline, frame 2 street level.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, FINISH_PRESETS, buildCity, lightOnScreen, type City, type CineContext, type CinePost } from '../../src/three/index.ts';

const W: { city?: City; camera?: THREE.PerspectiveCamera } = {};
const SHOTS: Array<{ eye: [number, number, number]; aim: [number, number, number]; t: number }> = [
  { eye: [0, 26, 170], aim: [0, 24, 40], t: 4.6 },
  { eye: [40, 230, -180], aim: [0, 120, -520], t: 8.0 },
  // Street level, for the set dressing (lamps, signs, puddles, windows with rooms).
  { eye: [5, 3.2, 150], aim: [0, 9, 60], t: 2.0 },
];
// A rooftop beacon the god rays and flares come from (world units, on the skyline).
const BEACON: [number, number, number] = [-30, 160, -420];

function Lab({ variant }: { variant: string }) {
  return (
    <CineCanvas
      samples={12}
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
        // The beacon itself: a small, very bright emitter.
        const beacon = new THREE.Mesh(new THREE.SphereGeometry(2.2, 16, 12), new THREE.MeshBasicMaterial({ color: new THREE.Color(1.0, 0.55, 0.85).multiplyScalar(40) }));
        beacon.position.set(...BEACON);
        scene.add(beacon);
        W.city = city;
        W.camera = camera;
      }}
      update={(c: CineContext) => {
        const shot = SHOTS[Math.min(SHOTS.length - 1, c.baseFrame)]!;
        W.city?.update(shot.t);
        c.camera.position.set(...shot.eye);
        c.camera.lookAt(...shot.aim);
      }}
      post={(): Partial<CinePost> => {
        const before: Partial<CinePost> = { exposure: 1.0, bloomStrength: 0.9, bloomThreshold: 0.7, vignette: 0.25, grain: 0.02, saturation: 1.08 };
        if (variant === 'before') return before;
        const cam = W.camera;
        const lights = [];
        if (cam) {
          cam.updateMatrixWorld();
          const on = lightOnScreen(cam, BEACON);
          lights.push({ uv: on.uv, color: [1, 0.55, 0.85] as [number, number, number], intensity: 1, visibility: on.onScreen ? 1 : 0 });
        }
        const after: Partial<CinePost> = {
          ...before,
          ...FINISH_PRESETS['night-neon'],
          bloomStrength: 0.4,
          bloomThreshold: 0.8,
          toneCurve: 'filmic',
          exposure: 1.0,
          gateWeave: 0.4,
          lights,
          godRays: 0.12,
          flares: 0.35,
          flareStreak: 0.25,
        };
        return variant === 'film16' ? { ...after, ...FINISH_PRESETS['film-16'], bloomStrength: 0.4, godRays: 0.12, flares: 0.35, lights } : after;
      }}
    />
  );
}

export default function Root() {
  return <Composition id="finish-lab" width={1920} height={1080} fps={30} durationInFrames={3} component={Lab} defaultProps={{ variant: 'after' }} />;
}
