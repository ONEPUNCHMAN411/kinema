/**
 * VFX look test (engine work E6, 2026-11-25): a blast in space beside a rock, six seconds.
 * The fireball volume, the embers, the shockwave and the blast light on the rock and a hull
 * panel: the layers the v8 research says separate real from CG. A lab, not a film.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, blastLight, embers, fireball, shockwave, type CineContext } from '../../src/three/index.ts';

const FPS = 60;
const SECONDS = 6;
const C = new THREE.Vector3(0, 0, 0);
const S: { up?: (t: number) => void } = {};

function Lab() {
  return (
    <CineCanvas
      samples={8}
      shutter={180}
      background="#000003"
      setup={(scene, _renderer, camera) => {
        camera.near = 0.5;
        camera.far = 3000;
        camera.fov = 40;
        camera.updateProjectionMatrix();
        // Stars.
        const stars = new THREE.BufferGeometry();
        const pts: number[] = [];
        for (let i = 0; i < 3000; i++) {
          const v = new THREE.Vector3(Math.sin(i * 12.9898) * 43758.5453 % 1, Math.sin(i * 78.233) * 12345.678 % 1, Math.sin(i * 39.425) * 24634.6345 % 1).normalize().multiplyScalar(2500);
          pts.push(v.x, v.y, v.z);
        }
        stars.setAttribute('position', new THREE.Float32BufferAttribute(pts, 3));
        scene.add(new THREE.Points(stars, new THREE.PointsMaterial({ color: 0x9aa6c8, size: 1.4, sizeAttenuation: false })));
        // A rock and a hull panel near the blast, so its light has something to land on.
        const rock = new THREE.Mesh(new THREE.IcosahedronGeometry(40, 3), new THREE.MeshStandardMaterial({ color: 0x5a5550, roughness: 0.95 }));
        rock.position.set(-150, -70, 60);
        scene.add(rock);
        const hull = new THREE.Mesh(new THREE.BoxGeometry(120, 6, 60), new THREE.MeshStandardMaterial({ color: 0x8a8f96, metalness: 0.8, roughness: 0.35 }));
        hull.position.set(160, -90, 120);
        hull.rotation.set(0.3, -0.4, 0.15);
        scene.add(hull);
        scene.add(new THREE.AmbientLight(0x101830, 0.5));
        const fb = fireball({ center: C, radius: 110, start: 0.6, grow: 1.1, cool: 5.0, seed: 3 });
        const em = embers({ origin: C, start: 0.6, count: 1600, speed: [40, 260], life: [1.0, 4.5], gravity: 0, drag: 0.5, size: 1.2, seed: 5 });
        const sw = shockwave({ center: C, normal: new THREE.Vector3(0.15, 1, 0.1), start: 0.62, speed: 520, life: 2.2, width: 0.08 });
        const bl = blastLight(C, 1200);
        scene.add(fb.mesh, em.mesh, sw.mesh, bl.light);
        S.up = (t: number) => {
          fb.update(t);
          em.update(t);
          sw.update(t);
          bl.update(fb.heat(t));
        };
      }}
      update={(c: CineContext) => {
        const t = c.frame / c.fps;
        S.up?.(t);
        // A slow push-in with a little drift.
        const k = t / SECONDS;
        c.camera.position.set(80 - 40 * k, 20 + 10 * k, 620 - 160 * k);
        c.camera.lookAt(0, -10, 0);
      }}
      lens={() => ({ aperture: 0.0, focus: 500 })}
      post={() => ({ exposure: 1.0, bloomStrength: 0.8, bloomThreshold: 0.9, vignette: 0.3, grain: 0.03 })}
    />
  );
}

export default function Root() {
  return <Composition id="vfx-lab" width={1920} height={1080} fps={FPS} durationInFrames={FPS * SECONDS} component={Lab} defaultProps={{}} />;
}
