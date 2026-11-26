/**
 * E2/E3 look test, 3 seconds: an Earth-like planet (day, night lights, two cloud shells, ocean glint,
 * atmosphere rim) with the sun low on its limb, and a beam fired across the foreground into a hull
 * panel that it lights. A lab, not a film. Textures: assets/earth (copied from flagship-v7; NASA).
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, beam, planet, useTexture, type CineContext } from '../../src/three/index.ts';

const FPS = 30;
const S: { up?: (t: number, cam: THREE.Camera) => void } = {};

function Lab() {
  const day = useTexture('assets/earth/day_5400.jpg');
  const night = useTexture('assets/earth/night_lights_5760.png');
  const clouds = useTexture('assets/earth/clouds_2048.jpg', { kind: 'data' });
  if (!day || !night || !clouds) return null;
  return (
    <CineCanvas
      samples={4}
      shutter={180}
      background="#000002"
      setup={(scene, _renderer, camera) => {
        camera.fov = 30;
        camera.near = 0.05;
        camera.far = 400;
        camera.updateProjectionMatrix();
        const sunDir = new THREE.Vector3(-1, 0.15, -0.35).normalize();
        const p = planet({ radius: 40, center: new THREE.Vector3(0, -38, -90), day, night, clouds, sunDir, spin: 0.01 });
        scene.add(p.group);
        const sun = new THREE.DirectionalLight(0xffffff, 2.2);
        sun.position.copy(sunDir).multiplyScalar(100);
        scene.add(sun, new THREE.AmbientLight(0x202838, 0.3));
        const hull = new THREE.Mesh(new THREE.BoxGeometry(6, 0.3, 3), new THREE.MeshStandardMaterial({ color: 0x8a8f96, metalness: 0.7, roughness: 0.4 }));
        hull.position.set(3.2, -1.6, -6);
        hull.rotation.set(0.25, -0.5, 0.1);
        scene.add(hull);
        const b = beam({ from: new THREE.Vector3(-7, 1.4, -4), to: new THREE.Vector3(2.4, -1.45, -6.2), color: 0x48d6ff, width: 0.025, start: 0.4, duration: 2.0, lightRange: 8, seed: 3 });
        scene.add(b.group);
        S.up = (t, cam) => {
          p.update(t);
          b.update(t, cam);
        };
      }}
      update={(c: CineContext) => {
        const t = c.frame / c.fps;
        c.camera.position.set(0.3 * t, 0.2, 4);
        c.camera.lookAt(-1, -1.2, -20);
        S.up?.(t, c.camera);
      }}
      lens={() => ({ aperture: 0.0, focus: 10 })}
      post={() => ({ exposure: 1.0, bloomStrength: 0.5, bloomThreshold: 0.9, vignette: 0.25, grain: 0.02 })}
    />
  );
}

export default function Root() {
  return <Composition id="stacks-lab" width={1280} height={720} fps={FPS} durationInFrames={FPS * 3} component={Lab} defaultProps={{}} />;
}
