/** Dusk above the clouds: the marble, a hill of glass now, comes up out of one, and there is something coming the other way. Metres. */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas, skyLight, type SkyState } from '../../src/three/index.ts';
import { cloud } from '../../src/three/cloud.ts';
import { host, type Host } from './fleet.tsx';
import { ease, glide, lerp, marble, V } from './kit.ts';
const BIG = 190; /** Metres to one of the fleet's units: the mothership is twenty-five kilometres across. */ const SCALE = 140;
const state: SkyState = { sun: { elevation: 2.2, azimuth: 322 }, haze: 1.5, observer: 1500, clouds: { coverage: 0.52, base: 700, top: 1500 } } as SkyState;
let ball: THREE.Group; let glow: THREE.PointLight[] = []; let fleet: Host;
export function Ascend({ samples = 32, from = 0, bright = 0.95 }: { samples?: number; from?: number; bright?: number }) {
  const c = useLoaded('marble-cloud', async () => cloud({ seed: 5, cells: 256, thick: 0.1 }), []); if (!c) return null;
  return <FilmCanvas samples={samples} bounces={6} photons={0} sky={() => state} setup={(scene, _r, camera) => {
    scene.add(c); c.position.set(-300, 250, 0); ball = marble(BIG, { deep: 5, glow: 0.42 }); scene.add(ball); glow = Array.from({ length: 10 }, () => { const l = new THREE.PointLight(0xff5a1e, 1.7e5, 0, 2); l.userData.film = { radius: 55 }; scene.add(l); return l; });
    fleet = host({ light: 0.4, scale: SCALE, burning: false }); scene.add(fleet.object); camera.near = 5; camera.far = 200000;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; const u = t / 8; ball.position.set(-60, lerp(520, 1950, ease(u * 0.9 + 0.05)), 120); ball.quaternion.setFromEuler(new THREE.Euler(0.4 + t * 0.12, 0.2 + t * 0.08, 1.1)); glow.forEach((l, i) => { const y = 1 - ((i + 0.5) / 10) * 2; const a = i * 2.39996; const q = Math.sqrt(1 - y * y); l.position.copy(ball.position).addScaledVector(V(Math.cos(a) * q, y, Math.sin(a) * q), BIG * 1.5); });
    fleet.set(t); fleet.object.position.set(-2300, 3000 - 90 * t, -19000);
    camera.fov = 48; const w = glide(u); camera.position.set(lerp(700, 540, w), lerp(735, 1560, w), lerp(2520, 2230, w)); camera.lookAt(-160, lerp(1000, 2010, w), -600); camera.updateMatrixWorld();
  }} post={() => ({ toneCurve: 'aces2', exposure: skyLight(state).exposure * bright, bloomStrength: 0.08, bloomThreshold: 2, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
