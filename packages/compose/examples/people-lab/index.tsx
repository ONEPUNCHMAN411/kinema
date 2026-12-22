/** People made by `kin human make`, in the film renderer. `who` names a file in people/. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { reach } from '../../src/three/reach.ts';
import { readHuman, type FaceShapes, type Human } from '../../src/three/human.ts';

interface Props { who?: string; samples?: number; shot?: 'face' | 'half' | 'full' | 'eye' | 'back'; face?: FaceShapes; turn?: number; light?: 'room' | 'window'; clean?: number | false; pose?: 'stand' | 'pick' | 'high' }
let hero: Human;
function Lab({ who = 'man', samples = 96, shot = 'face', face = {}, turn = 0.35, light = 'window', clean = 0, pose = 'stand' }: Props) {
  const kit = useLoaded('people', async () => { const [g, sky] = await Promise.all([new GLTFLoader().loadAsync(assetUrl(`people/${who}.glb`)), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr'))]); sky.mapping = THREE.EquirectangularReflectionMapping; return { g, sky }; }, [who]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} clean={clean} bounces={6} surroundings={kit.sky} strength={light === 'room' ? 1 : 0.22} setup={(scene, _r, camera) => {
    hero = readHuman(kit.g as never); scene.add(hero.root); const down = (n: string, z: number) => hero.bone.get(n)!.quaternion.setFromEuler(new THREE.Euler(0, 0, z)); down('leftUpperArm', -0.62); down('rightUpperArm', 0.62);
    if (pose !== 'stand') { hero.root.updateMatrixWorld(true); const at = (n: string) => new THREE.Vector3().setFromMatrixPosition(hero.bone.get(n)!.matrixWorld); const feet = ['leftFoot', 'rightFoot'].map((bone) => ({ bone, at: at(bone), turn: new THREE.Quaternion() })); const goal = pose === 'pick' ? new THREE.Vector3(0.14, 0.14, 0.42) : new THREE.Vector3(0.25, 2.12, 0.25); reach(hero, [...feet, { bone: 'leftHand', at: goal }], { balance: 1, steps: 60 }); const ball = new THREE.Mesh(new THREE.SphereGeometry(0.05, 48, 24), new THREE.MeshStandardMaterial({ color: 0xb8321f, roughness: 0.4 })); ball.position.copy(goal).add(new THREE.Vector3(0.02, pose === 'pick' ? -0.09 : 0.14, 0.04)); scene.add(ball); }
    const wall = new THREE.Mesh(new THREE.PlaneGeometry(12, 6), new THREE.MeshStandardMaterial({ color: 0x5b5a56, roughness: 0.95 })); wall.position.set(0, 2, -2.4); scene.add(wall); const floor = new THREE.Mesh(new THREE.PlaneGeometry(12, 9).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x4a4541, roughness: 0.7 })); scene.add(floor);
    if (light === 'window') { const key = new THREE.RectAreaLight(0xfff1e0, 9, 1.1, 1.5); key.position.set(1.7, 2.3, 1.7); key.lookAt(0, 1.5, 0); scene.add(key); const rim = new THREE.RectAreaLight(0xcfe0ff, 12, 0.5, 1.4); rim.position.set(-1.5, 2.1, -1.3); rim.lookAt(0, 1.55, 0); scene.add(rim); }
    camera.near = 0.01; camera.far = 60;
  }} update={({ camera }) => {
    const e = hero.about.eyes; const eye = new THREE.Vector3(0, (e.left[1]! + e.right[1]!) / 2, e.left[2]!); const mid = shot === 'full' ? hero.about.top / 2 : shot === 'half' ? eye.y - 0.17 : shot === 'eye' ? eye.y : eye.y - 0.035; const far = { face: 0.95, half: 1.9, full: 5.2, eye: 0.42, back: 1.3 }[shot]; const a = shot === 'back' ? Math.PI - 0.5 : turn; camera.fov = { face: 21, half: 24, full: 22, eye: 14, back: 24 }[shot]; const x = shot === 'eye' ? e.left[0]! : 0; camera.position.set(x + Math.sin(a) * far, mid + 0.02, eye.z * (shot === 'back' ? 0 : 1) + Math.cos(a) * far); camera.lookAt(x, mid, shot === 'full' ? 0 : eye.z - 0.05); camera.updateProjectionMatrix(); camera.updateMatrixWorld();
    hero.look(camera.position); hero.face({ ...hero.lids(), ...face }); hero.settle();
  }} lens={() => ({ aperture: shot === 'full' ? 0.004 : 0.006, focus: ({ face: 0.95, half: 1.9, full: 5.2, eye: 0.42, back: 1.2 }[shot]) - (shot === 'full' ? 0 : 0.03) })} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0.03, bloomThreshold: 2, grain: 0.01, vignette: 0.1, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="people-lab" component={Lab} width={1280} height={960} fps={24} durationInFrames={48} defaultProps={{}} />; }
