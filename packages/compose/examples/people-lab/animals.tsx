/** A four-legged animal at several moments of each gait. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { FourLegs } from '../../src/three/fourlegs.ts';
import { route } from '../../src/three/library.ts';
interface Props { file?: string; samples?: number; speeds?: number[]; steps?: number; height?: number; turn?: number }
function Lab({ file = 'horse1', samples = 16, speeds = [1.5, 4, 7, 12], steps = 4, height = 1.55, turn = 1.35 }: Props) {
  const kit = useLoaded('animal', async () => { const [g, sky] = await Promise.all([new GLTFLoader().loadAsync(assetUrl(`people/${file}.glb`)), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr'))]); sky.mapping = THREE.EquirectangularReflectionMapping; return { g, sky }; }, [file]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={4} surroundings={kit.sky} strength={0.9} setup={(scene, _r, camera) => {
    speeds.forEach((v, r) => { for (let i = 0; i < steps; i++) { const h = new FourLegs(kit.g as never, { height }); h.along(route([[0, 0], [0, v * 4]], v)); const beat = 1 / Math.max(0.4, (v / (2.3 * height * (v * v / (9.81 * height)) ** 0.3))); h.pose(1.6 + (i / steps) * beat); const box = new THREE.Group(); box.add(h.root); h.root.position.z = 0; box.rotation.y = turn; box.position.set((i - (steps - 1) / 2) * 3.3, (speeds.length - 1 - r) * 2.75, 0); scene.add(box); if (i === 0 && r === 0) console.info(`legs ${h.legs.map((l) => `${l.front ? 'front' : 'hind'} ${l.left ? 'left' : 'right'}: ${l.chain.map((b) => b.name).join(' ')}`).join('; ')}; back ${h.back.map((b) => b.name).join(' ')}; neck ${h.neck.map((b) => b.name).join(' ')}; tail ${h.tail.map((b) => b.name).join(' ')}`); } const shelf = new THREE.Mesh(new THREE.BoxGeometry(steps * 3.3 + 2, 0.05, 2.2), new THREE.MeshStandardMaterial({ color: 0x8b867e, roughness: 0.85 })); shelf.position.y = (speeds.length - 1 - r) * 2.75 - 0.025; scene.add(shelf); });
    const wall = new THREE.Mesh(new THREE.PlaneGeometry(60, 40), new THREE.MeshStandardMaterial({ color: 0x9b9a95, roughness: 0.95 })); wall.position.set(0, 6, -4); scene.add(wall); const key = new THREE.DirectionalLight(0xfff0dc, 2.2); key.position.set(3, 5, 6); key.userData.film = { radius: 0.08 }; scene.add(key); camera.fov = 12; const tall = speeds.length * 2.75; camera.position.set(0, tall / 2 + 0.6, 62 * Math.max(tall / 11, (steps * 3.3) / 13.2)); camera.lookAt(0, tall / 2 - 0.15, 0); camera.near = 1; camera.far = 200; camera.updateProjectionMatrix();
  }} update={() => {}} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="animals" component={Lab} width={1400} height={1160} fps={24} durationInFrames={2} defaultProps={{}} />; }
