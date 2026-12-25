/** Up the beam: out of the dark inside a cloud into the first light above it, and on, until there is no air left and the sky is black. Metres. */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas, skyLight, type SkyState } from '../../src/three/index.ts';
import { cloud } from '../../src/three/cloud.ts';
import { host, type Host } from './fleet.tsx';
import { ease, lerp, marble, part, shine, V } from './kit.ts';
import { hold, JOINS, views } from './rig.ts';
const BIG = 190; /** Metres to one of the fleet's units: the mothership is twenty-eight kilometres across. */ const SCALE = 140;
export const TOPS = 5.6; /** Where it is in the cloud when the scene begins. */ const FROM = V(-60, 700, 900);
const base: SkyState = { sun: { elevation: 2.2, azimuth: 322 }, haze: 1.5, observer: 1500, clouds: { coverage: 0.52, base: 700, top: 1500 } } as SkyState;
/** The higher the eye, the blacker the sky. */
const air = (t: number): SkyState => ({ ...base, altitude: 46000 * ease((t - 2.9) / 2.9) ** 1.6 } as SkyState);
/** Metres up the beam. */
const gone = (t: number) => 520 * t + 640 * t ** 2.05;
const LOOK = views([{ t: 0, ...JOINS.cloud, az: 0.42, el: -0.16, fov: 50 }, { t: 1.2, x: -0.12, y: -0.1, size: 0.21, az: 0.46, el: -0.06 }, { t: 2.8, x: -0.34, y: -0.18, size: 0.17, az: 0.4, el: 0.1, fov: 50 }, { t: 4.3, x: -0.22, y: -0.2, size: 0.17, az: 0.26, el: 0.09 }, { t: TOPS, ...JOINS.sky, az: 0.14, el: 0.02, fov: 46 }]);
let ball: THREE.Group; let glow: THREE.PointLight[] = []; let fleet: Host; let mouth = V(); let beam: THREE.Group;
export function Ascend({ samples = 32, from = 0, bright = 0.95 }: { samples?: number; from?: number; bright?: number }) {
  const c = useLoaded('marble-cloud', async () => cloud({ seed: 5, cells: 256, thick: 0.1 }), []); if (!c) return null;
  return <FilmCanvas samples={samples} moments={6} bounces={6} photons={0} sky={(f) => air(from + f / 24)} setup={(scene, _r, camera) => {
    scene.add(c); c.position.set(-260, 420, 260); ball = marble(BIG, { deep: 5, glow: 0.42 }); scene.add(ball); glow = Array.from({ length: 10 }, () => { const l = new THREE.PointLight(0xff5a1e, 1.7e5, 0, 2); l.userData.film = { radius: 55 }; scene.add(l); return l; });
    fleet = host({ light: 0.4, scale: SCALE, burning: false }); fleet.object.position.set(-2300, 3600, -19000); scene.add(fleet.object); fleet.set(0); fleet.object.updateMatrixWorld(true); mouth = fleet.object.localToWorld(fleet.mouth.clone());
    beam = new THREE.Group(); for (const [r, e, k] of [[62, 0xff3c1c, 1.5], [24, 0xffb89a, 5]] as const) beam.add(new THREE.Mesh(new THREE.CylinderGeometry(r, r, 1, 48, 1, true).translate(0, 0.5, 0), new THREE.MeshStandardMaterial({ color: 0, emissive: e, emissiveIntensity: k }))); scene.add(beam); camera.near = 5; camera.far = 200000;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; fleet.set(t); fleet.object.updateMatrixWorld(true); mouth.copy(fleet.mouth).applyMatrix4(fleet.object.matrixWorld); const up = V().subVectors(mouth, FROM).normalize(); const p = FROM.clone().addScaledVector(up, gone(t)); ball.position.copy(p); ball.quaternion.setFromEuler(new THREE.Euler(0.4 + t * 0.5, 0.2 + t * 0.3, 1.1));
    const lit = 1 - 0.55 * part(t, 0, 2.4); shine(ball, 1.5 * lit); glow.forEach((l, i) => { const y = 1 - ((i + 0.5) / 10) * 2; const a = i * 2.39996; const q = Math.sqrt(1 - y * y); l.position.copy(p).addScaledVector(V(Math.cos(a) * q, y, Math.sin(a) * q), BIG * 1.5); l.intensity = 3.2e5 * lit; });
    const d = V().subVectors(mouth, p); beam.position.copy(p); beam.scale.set(1, d.length(), 1); beam.quaternion.setFromUnitVectors(V(0, 1, 0), d.normalize()); hold(camera, p, BIG, LOOK(t));
  }} post={(f) => ({ toneCurve: 'aces2', exposure: skyLight(base).exposure * bright * lerp(0.75, 1, part(from + f / 24, 0, 1.4)), bloomStrength: 0.08, bloomThreshold: 2, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
