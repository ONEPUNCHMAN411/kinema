/** The space kit, one shot per piece. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { asteroidField, asteroidGeometry, blackHole, CineCanvas, gasGiant, GIANT_PALETTES, nebula, ringSystem, starSky } from '../../src/three/index.ts';

type Shot = 'jupiter' | 'saturn' | 'rings' | 'asteroids' | 'nebula' | 'hole' | 'stars' | 'close' | 'rock' | 'shadow';
const V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);

function Lab({ shot = 'saturn' as Shot }: { shot?: Shot }) {
  const tick: Array<(t: number, sample: number) => void> = [];
  return <CineCanvas samples={shot === 'shadow' ? 1 : 12} background="#000" setup={(scene, _r, camera) => {
    camera.far = 5000; camera.near = 0.05;
    const sun = shot === 'rings' ? V(0.2, 0.35, -1) : V(1, 0.35, 0.6);
    if (shot !== 'hole' && shot !== 'shadow') scene.add(starSky({ milkyWay: shot === 'stars' ? 1.6 : 0.5, brightness: shot === 'stars' ? 1.4 : 0.7 }).mesh);
    if (['jupiter', 'saturn', 'rings', 'close'].includes(shot)) {
      const saturn = shot === 'saturn' || shot === 'rings';
      const g = gasGiant({ radius: 10, sun, seed: 3, ...(saturn ? { palette: [...GIANT_PALETTES.saturn], bands: 11, turbulence: 0.35 } : { storms: [{ lat: -20, lon: 70, size: 0.2 }, { lat: 32, lon: 120, size: 0.07, color: 0xf4ece0 }, { lat: -36, lon: 100, size: 0.06, color: 0xf4ece0 }] }) });
      scene.add(g.mesh);
      if (saturn) { const r = ringSystem({ inner: 12.5, outer: 23, sun }); r.mesh.rotation.set(0.32, 0, 0.2); g.mesh.rotation.copy(r.mesh.rotation); scene.add(r.mesh); g.castOn(r); tick.push((t) => r.update(t)); }
      tick.push((t) => g.update(t));
    }
    if (shot === 'asteroids') {
      const f = asteroidField({ count: 900, box: [70, 26, 90], size: [0.25, 9], seed: 4, clear: { points: [V(0, 0, 60), V(0, 0, -90)], radius: 4 } }); scene.add(f.group); tick.push((t) => f.update(t));
      const l = new THREE.DirectionalLight(0xfff2e0, 4.2); l.position.copy(sun).multiplyScalar(100); l.castShadow = true; Object.assign(l.shadow.camera, { left: -60, right: 60, top: 60, bottom: -60, far: 300 }); l.shadow.mapSize.set(4096, 4096); l.shadow.bias = -0.0005; scene.add(l, new THREE.HemisphereLight(0x33406a, 0x120c08, 0.25));
    }
    if (shot === 'rock') {
      const m = new THREE.Mesh(asteroidGeometry(9, 6), asteroidField({ count: 1 }).material); scene.add(m);
      const l = new THREE.DirectionalLight(0xfff2e0, 4.2); l.position.copy(sun).multiplyScalar(8); l.castShadow = true; Object.assign(l.shadow.camera, { left: -2, right: 2, top: 2, bottom: -2, far: 20 }); l.shadow.mapSize.set(2048, 2048); l.shadow.bias = -0.002; m.castShadow = m.receiveShadow = true; scene.add(l, new THREE.HemisphereLight(0x33406a, 0x120c08, 0.15));
    }
    if (shot === 'nebula') { const n = nebula({ size: 20, brightness: 1.5 }); scene.add(n.mesh); tick.push((t, s) => n.update(t, s)); }
    if (shot === 'hole') { const h = blackHole({ radius: 1, disc: { kelvin: 5200 } }); h.mesh.rotation.set(0.0, 0, 0.12); scene.add(h.mesh); tick.push((t) => h.update(t)); }
    // A bright, full sky with no disc: the dark circle left over is the shadow, for measuring.
    if (shot === 'shadow') { const h = blackHole({ radius: 1, disc: false, stars: { density: 1, size: 0.05, brightness: 400, milkyWay: 0 } }); scene.add(h.mesh); tick.push((t) => h.update(t)); }
    scene.userData.tick = tick;
  }} update={({ scene, camera, frame, sample }) => {
    const t = frame / 24;
    const at: Record<Shot, [THREE.Vector3, THREE.Vector3, number]> = { jupiter: [V(6, 4, 27), V(0, 0, 0), 50], saturn: [V(12, 13, 46), V(0, 0, 0), 48], rings: [V(-14, -2.4, 26), V(6, 1.5, 0), 55], asteroids: [V(0, 0, 58 - t * 4), V(0, 0, 0), 55], nebula: [V(0, 0, 44), V(0, 0, 0), 48], hole: [V(0, 2.6, 24), V(0, 0, 0), 50], shadow: [V(0, 0, 24), V(0, 0, 0), 50], stars: [V(0, 0, 0), V(-0.4, 0.05, 1), 75], rock: [V(1.5, 0.8, 4.4), V(0, 0, 0), 40], close: [V(3.2, -1.2, 13), V(1.2, -3.6, 0), 45] };
    const [p, l, fov] = at[shot]; camera.position.copy(p); camera.fov = fov; camera.lookAt(l); camera.updateProjectionMatrix();
    (scene.userData.tick as typeof tick).forEach((f) => f(t, sample));
  }} post={() => ({ toneCurve: 'aces2', exposure: shot === 'nebula' || shot === 'hole' ? 1.4 : 2.0, bloomStrength: shot === 'shadow' ? 0 : 0.12, bloomThreshold: 1.2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="space-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={96} defaultProps={{}} />; }
