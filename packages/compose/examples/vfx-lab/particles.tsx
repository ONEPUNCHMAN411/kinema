/**
 * Particle look test (P9, P2), 4 seconds: a self-shadowed dust cloud lit from the upper left
 * (bright rim, dark core), turbulent sparks rising through it, and a stream that follows a curve.
 * A lab, not a film.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, ParticleSystem, particlePoints, type CineContext } from '../../src/three/index.ts';

const FPS = 30;
const SECONDS = 4;
const S: { up?: (t: number) => void } = {};

function Lab() {
  return (
    <CineCanvas
      samples={4}
      shutter={180}
      background="#05060a"
      setup={(scene, _renderer, camera) => {
        camera.fov = 35;
        camera.near = 0.1;
        camera.far = 200;
        camera.updateProjectionMatrix();
        const dust = particlePoints(
          new ParticleSystem({ seed: 'dust', emitter: { kind: 'sphere', at: [0, 0, 0], radius: 2.2 }, burst: 80000, speed: 0.02, life: 60, lifeJitter: 0, turbulence: { strength: 0.08, scale: 1.4 }, max: 80000 }),
          { size: 0.09, alpha: 0.22, color: [0xd9c6a8, 0xd9c6a8], fadeIn: 0.001, fadeOut: 0.001, light: { lightDir: [1, -0.7, -0.4], opacity: 4, ambient: 0.04 } },
        );
        const sparks = particlePoints(
          new ParticleSystem({ seed: 'sparks', emitter: { kind: 'box', min: [-1.5, -2.6, -1], max: [1.5, -2.4, 1] }, rate: 900, speed: 2.2, spread: 12, life: 1.6, gravity: [0, -0.6, 0], drag: 0.6, turbulence: { strength: 4, scale: 0.7, speed: 0.8 }, max: 4000 }),
          { size: 0.07, color: [0xffd27a, 0xff4a10], additive: true, fadeIn: 0.05, fadeOut: 0.5 },
        );
        const stream = particlePoints(
          new ParticleSystem({ seed: 'stream', emitter: { kind: 'point', at: [-4, -1, 0] }, rate: 600, speed: 0.5, spread: 40, life: 4, follow: { path: (u) => [-4 + 8 * u, -1 + 2.2 * Math.sin(u * Math.PI * 1.5), Math.cos(u * Math.PI) * 1.5], strength: 3, flow: 2.5 }, max: 3000 }),
          { size: 0.06, alpha: 0.7, color: [0x7fd6ff, 0x3a5cff], additive: true, fadeIn: 0.05, fadeOut: 0.3 },
        );
        scene.add(dust.points, sparks.points, stream.points);
        S.up = (t: number) => {
          dust.update(t);
          sparks.update(t);
          stream.update(t);
        };
      }}
      update={(c: CineContext) => {
        const t = c.frame / c.fps;
        S.up?.(t);
        c.camera.position.set(Math.sin(t * 0.15) * 9, 1.2, Math.cos(t * 0.15) * 9);
        c.camera.lookAt(0, -0.3, 0);
      }}
      lens={() => ({ aperture: 0.0, focus: 9 })}
      post={() => ({ exposure: 1.0, bloomStrength: 0.6, bloomThreshold: 0.85, vignette: 0.25, grain: 0.02 })}
    />
  );
}

export default function Root() {
  return <Composition id="particles-lab" width={1280} height={720} fps={FPS} durationInFrames={FPS * SECONDS} component={Lab} defaultProps={{}} />;
}
