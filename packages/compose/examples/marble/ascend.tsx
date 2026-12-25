/** Up the beam: out of the dark inside a cloud into the first light above it, and on, until there is no air left and the sky is black. Metres. */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas, skyLight, type SkyState } from '../../src/three/index.ts';
import { cloud } from '../../src/three/cloud.ts';
import { flown, host, type Host } from './fleet.tsx';
import { ease, lerp, marble, part, shine, V } from './kit.ts';
import { hold } from './rig.ts';
import { look, PLACE, spin } from './path.ts';
const BIG = 190; /** Metres to one of the fleet's units: the mothership is twenty-six kilometres across. */ const SCALE = 130; /** The way up. */ const UP = V(-0.12, 0.34, -0.93).normalize(); /** When space takes over. */ const HANDS = PLACE.ascend.first + PLACE.smash.at - PLACE.ascend.at + PLACE.smash.melt / 2;
export const TOPS = 5.6; /** Where it is in the cloud when the scene begins. */ const FROM = V(-60, 700, 900);
const base: SkyState = { sun: { elevation: 2.2, azimuth: 322 }, haze: 1.5, observer: 1500, clouds: { coverage: 0.52, base: 700, top: 1500 } } as SkyState;
/** The higher the eye, the blacker the sky. */
const air = (t: number): SkyState => ({ ...base, altitude: 46000 * ease((t - 2.9) / 2.9) ** 1.6 } as SkyState);
/** Metres up the beam. */
const gone = (t: number) => 520 * t + 640 * t ** 2.05;
let ball: THREE.Group; let glow: THREE.PointLight[] = []; let fleet: Host; const hangs = V(); let mouth = V(); let beam: THREE.Group;
export function Ascend({ samples = 32, from = 0, bright = 0.95 }: { samples?: number; from?: number; bright?: number }) {
  const c = useLoaded('marble-cloud', async () => cloud({ seed: 5, cells: 256, thick: 0.1 }), []); if (!c) return null;
  return <FilmCanvas samples={samples} moments={6} bounces={6} photons={0} sky={(f) => air(from + f / 24)} setup={(scene, _r, camera) => {
    scene.add(c); c.position.set(-260, 420, 260); ball = marble(BIG, { deep: 5, glow: 0.42 }); scene.add(ball); glow = Array.from({ length: 10 }, () => { const l = new THREE.PointLight(0xff5a1e, 1.7e5, 0, 2); l.userData.film = { radius: 55 }; scene.add(l); return l; });
    fleet = host({ light: 0.4, scale: SCALE, burning: false }); { /* The ship hangs where it will hang in space: seen from the camera, the same picture, at the moment the one world goes over into the other. */ const [there, here] = [new THREE.PerspectiveCamera(), new THREE.PerspectiveCamera()]; flown(there, PLACE.smash.first + PLACE.smash.melt / 2); hold(here, FROM.clone().addScaledVector(UP, gone(HANDS)), BIG, look('ascend', HANDS)); const q = here.quaternion.clone().multiply(there.quaternion.clone().invert()); fleet.object.quaternion.copy(q); fleet.object.position.copy(here.position).sub(there.position.clone().multiplyScalar(SCALE).applyQuaternion(q)); hangs.copy(fleet.object.position); } scene.add(fleet.object); fleet.set(0); fleet.object.updateMatrixWorld(true); mouth = fleet.object.localToWorld(fleet.mouth.clone());
    beam = new THREE.Group(); for (const [r, e, k] of [[62, 0xff3c1c, 1.5], [24, 0xffb89a, 5]] as const) beam.add(new THREE.Mesh(new THREE.CylinderGeometry(r, r, 1, 48, 1, true).translate(0, 0.5, 0), new THREE.MeshStandardMaterial({ color: 0, emissive: e, emissiveIntensity: k }))); scene.add(beam); camera.near = 5; camera.far = 400000;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; fleet.set(t); /* The marble grows on the light it is drawn up by: held at one size on the screen, it is the ship that shrinks, about the mouth the light comes from. */ const k = 1 + 2.4 * (1 - ease((t - 1.6) / (HANDS - 1.8))); mouth.copy(fleet.mouth).multiplyScalar(SCALE).applyQuaternion(fleet.object.quaternion).add(hangs); fleet.object.scale.setScalar(SCALE * k); fleet.object.position.copy(mouth).sub(fleet.mouth.clone().multiplyScalar(SCALE * k).applyQuaternion(fleet.object.quaternion)); fleet.object.updateMatrixWorld(true); const p = FROM.clone().addScaledVector(UP, gone(t)); ball.position.copy(p); ball.quaternion.copy(spin('ascend', t));
    const lit = (1 - 0.6 * part(t, 1, 3)) * (1 - 0.6 * part(t, 3, HANDS)) * 0.55; shine(ball, 1.5 * lit); glow.forEach((l, i) => { const y = 1 - ((i + 0.5) / 10) * 2; const a = i * 2.39996; const q = Math.sqrt(1 - y * y); l.position.copy(p).addScaledVector(V(Math.cos(a) * q, y, Math.sin(a) * q), BIG * 1.5); l.intensity = 3.2e5 * lit; });
    const d = V().subVectors(mouth, p); beam.position.copy(p); beam.scale.set(1, d.length(), 1); beam.quaternion.setFromUnitVectors(V(0, 1, 0), d.normalize()); const on = 1 - part(t, HANDS - 1.9, HANDS - 0.7); beam.visible = on > 0; beam.children.forEach((o, i) => { ((o as THREE.Mesh).material as THREE.MeshStandardMaterial).emissiveIntensity = [1.5, 5][i]! * on; }); hold(camera, p, BIG, look('ascend', t));
  }} post={(f) => ({ toneCurve: 'aces2', exposure: skyLight(base).exposure * bright * lerp(0.75, 1, part(from + f / 24, 0, 1.4)), bloomStrength: 0.08, bloomThreshold: 2, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
