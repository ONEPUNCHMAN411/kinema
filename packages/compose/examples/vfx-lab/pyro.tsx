/**
 * E4 look test, 3 seconds: a 36^3 pyro sim (fuel burst with a fast-start time scale) drawn as a
 * self-shadowed blackbody volume, with a light that follows its heat. A lab, not a film.
 */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, PyroSim, pyroVolume, tagVfx, type CineContext } from '../../src/three/index.ts';

const FPS = 30;
const S: { up?: (t: number, cam: THREE.Camera) => void } = {};

function Lab() {
  return (
    <CineCanvas
      samples={2}
      shutter={180}
      background="#030306"
      setup={(scene, _r, camera) => {
        camera.fov = 35;
        camera.updateProjectionMatrix();
        const sim = new PyroSim({
          n: 36,
          sources: [{ at: [0.5, 0.18, 0.5], radius: 0.14, fuel: 9, temperature: 3, density: 0.5, velocity: [0, 0.5, 0], stop: 0.8 }],
          buoyancy: 0.5,
          vorticity: 3,
          timeScale: (t) => (t < 0.25 ? 2.2 : 1),
        });
        const vol = pyroVolume(sim, { light: new THREE.Vector3(-0.5, 1, 0.4), density: 30, emission: 10, tempMax: 2.2 });
        vol.mesh.scale.setScalar(4);
        vol.mesh.position.set(0, 1.6, 0);
        scene.add(vol.mesh);
        const ground = new THREE.Mesh(new THREE.PlaneGeometry(30, 30), new THREE.MeshStandardMaterial({ color: 0x3a3630, roughness: 0.95 }));
        ground.rotation.x = -Math.PI / 2;
        ground.position.y = -0.4;
        scene.add(ground, new THREE.AmbientLight(0x18202c, 0.4));
        const glow = tagVfx(new THREE.PointLight(0xff8a3a, 0, 12, 2), 'light');
        glow.position.set(0, 0.6, 0);
        scene.add(glow);
        S.up = (t, cam) => {
          vol.update(t, cam);
          const heat = sim.total(sim.temperature) / sim.n ** 3;
          glow.intensity = 60 * heat;
        };
      }}
      update={(c: CineContext) => {
        const t = c.frame / c.fps;
        c.camera.position.set(Math.sin(t * 0.2) * 7.5, 1.8, Math.cos(t * 0.2) * 7.5);
        c.camera.lookAt(0, 1.4, 0);
        S.up?.(t, c.camera);
      }}
      lens={() => ({ aperture: 0.0, focus: 7 })}
      post={() => ({ exposure: 1.0, bloomStrength: 0.5, bloomThreshold: 0.9, vignette: 0.25, grain: 0.02 })}
    />
  );
}

export default function Root() {
  return <Composition id="pyro-lab" width={1280} height={720} fps={FPS} durationInFrames={FPS * 3} component={Lab} defaultProps={{}} />;
}
