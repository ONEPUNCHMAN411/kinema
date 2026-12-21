/** Ocean test scenes: a breeze, sunset glitter, a storm, and calm tropical water, with a buoy or a boat. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas, dust, ocean, skyLight, type Ocean, type SeaState, type SkyState } from '../../src/three/index.ts';

type Shot = 'breeze' | 'sunset' | 'storm' | 'lagoon' | 'high';
const SHOTS: Record<Shot, { sea: SeaState; sky: SkyState; water?: number; eye: number; look: number; fov: number; ex: number }> = {
  breeze: { sea: { wind: 9, fetch: 120, seed: 3 }, sky: { sun: { elevation: 38, azimuth: 120 }, ground: 0x0a1c28, clouds: { coverage: 0.4 } }, eye: 3.2, look: 1.5, fov: 48, ex: 2 },
  sunset: { sea: { wind: 7, fetch: 200, seed: 5, swell: { height: 1.2, period: 9 } }, sky: { sun: { elevation: 5, azimuth: 2 }, haze: 1.4, ground: 0x0a1420, clouds: { coverage: 0.4, base: 1800, top: 3600 } }, eye: 2.6, look: 3.2, fov: 45, ex: 1.8 },
  storm: { sea: { wind: 21, fetch: 500, seed: 9, chop: 1.15 }, sky: { sun: { elevation: 24, azimuth: 60 }, haze: 4, ground: 0x0c161c, clouds: { coverage: 0.86, type: 0.5, base: 900, top: 3200 } }, water: 0x3a8086, eye: 12, look: 6, fov: 45, ex: 3.4 },
  lagoon: { sea: { wind: 4, fetch: 20, seed: 2 }, sky: { sun: { elevation: 58, azimuth: 150 }, ground: 0x0e4a50, clouds: { coverage: 0.3 } }, water: 0x1f8f92, eye: 1.6, look: 0.9, fov: 50, ex: 2 },
  high: { sea: { wind: 13, fetch: 400, seed: 4 }, sky: { sun: { elevation: 30, azimuth: 40 }, haze: 1.5, ground: 0x0a1c28, clouds: { coverage: 0.35 } }, eye: 120, look: 60, fov: 45, ex: 2 },
};

function Lab({ shot = 'breeze' as Shot }: { shot?: Shot }) {
  const s = SHOTS[shot];
  return <CineCanvas samples={12} background="#000" sky={() => s.sky} setup={(scene, renderer, camera) => {
    camera.near = 0.1; camera.far = 60000; camera.fov = s.fov; camera.updateProjectionMatrix(); const o = ocean(renderer, { ...s.sea, sky: s.sky, water: s.water }); scene.add(o.object); scene.environment = o.environment.texture; const l = skyLight(s.sky); const sun = new THREE.DirectionalLight(l.sun, l.sunIntensity); sun.position.copy(l.direction).multiplyScalar(50); scene.add(sun); console.info(shot, JSON.stringify(o.sea.stats));
    const boat = new THREE.Group(); const paint = new THREE.MeshStandardMaterial({ color: 0xc23a1e, roughness: 0.35 }); const body = new THREE.Mesh(new THREE.CapsuleGeometry(1.1, 3.4, 8, 24).rotateX(Math.PI / 2).scale(1, 0.6, 1), paint); body.position.y = 0.2; const mast = new THREE.Mesh(new THREE.CylinderGeometry(0.06, 0.09, 4.5, 12).translate(0, 2.6, 0), new THREE.MeshStandardMaterial({ color: 0xe8e4da, roughness: 0.4 })); const lamp = new THREE.Mesh(new THREE.SphereGeometry(0.22, 24, 16).translate(0, 4.95, 0), new THREE.MeshStandardMaterial({ color: 0x9aa2a8, metalness: 1, roughness: 0.12 })); boat.add(body, mast, lamp); boat.name = 'boat'; boat.position.set(shot === 'storm' ? 8 : 4, 0, shot === 'storm' ? -34 : -14); scene.add(boat); scene.userData = { o, boat };
    if (shot === 'storm') { const e = o.spray({ frames: 96, fps: 24, area: { x: 0, z: -50, radius: 60 } }); const d = dust(e, { color: 0xe6ecee, amount: 9, size: 0.75, life: 1, stretch: 5, grow: 1.6, fall: 3, opacity: 0.6, sun: l.direction, sunColor: l.sun.clone().multiplyScalar(l.sunIntensity), sky: l.sky.clone().multiplyScalar(l.skyIntensity * 2), max: 14000 }); scene.add(d.object); scene.userData.d = d; }
  }} update={({ scene, camera, frame }) => { const { o, boat, d } = scene.userData as { o: Ocean; boat: THREE.Group; d?: { update(f: number): void } }; const t = 20 + frame / 24; const z = shot === 'high' ? 0 : 0; camera.position.set(0, 0, z); o.sea.set(Math.round(t * 96) / 96); camera.position.y = s.eye + (shot === 'high' ? 0 : o.sea.heightAt(0, z, 6)); camera.lookAt(0, s.look, -30 - (shot === 'high' ? 200 : 0)); camera.updateMatrixWorld(); o.update(t, camera); o.float(boat, { length: 5.6, width: 2.2, heading: 0.9, draught: 0.45 }); d?.update(frame); }}
    post={() => ({ toneCurve: 'aces2', exposure: skyLight(s.sky).exposure * s.ex, bloomStrength: 0.08, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="ocean-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={96} defaultProps={{}} />; }
