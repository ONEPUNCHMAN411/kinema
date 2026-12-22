/** Things made with `kin shape make`, on a table. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
function Lab({ samples = 48, file = 'dragon', size = 0.32, high = 0.09, far = 0.75, turn = 0.5, spin = -0.5 }: { samples?: number; file?: string; size?: number; high?: number; far?: number; turn?: number; spin?: number }) {
  const kit = useLoaded('shape', async () => { const [g, sky] = await Promise.all([new GLTFLoader().loadAsync(assetUrl(`people/${file}.glb`)), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr'))]); sky.mapping = THREE.EquirectangularReflectionMapping; return { g, sky }; }, [file]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={5} surroundings={kit.sky} strength={0.55} setup={(scene, _r, camera) => { const o = kit.g.scene.clone(true); const b = new THREE.Box3().setFromObject(o); const s = b.getSize(new THREE.Vector3()); const k = size / Math.max(s.x, s.y, s.z); const c = b.getCenter(new THREE.Vector3()); const g = new THREE.Group(); o.position.set(-c.x, -b.min.y, -c.z); g.add(o); g.scale.setScalar(k); g.rotation.y = spin; scene.add(g); const table = new THREE.Mesh(new THREE.BoxGeometry(2.4, 0.03, 1.4), new THREE.MeshStandardMaterial({ color: 0x6b5a48, roughness: 0.55 })); table.position.y = -0.015; scene.add(table); const wall = new THREE.Mesh(new THREE.PlaneGeometry(8, 4), new THREE.MeshStandardMaterial({ color: 0x6d706f, roughness: 0.95 })); wall.position.set(0, 0.5, -1.2); scene.add(wall); const key = new THREE.RectAreaLight(0xfff0dc, 11, 0.7, 0.9); key.position.set(0.9, 1.1, 0.9); key.lookAt(0, 0.05, 0); scene.add(key); camera.fov = 28; camera.position.set(Math.sin(turn) * far, high * 2.6, Math.cos(turn) * far); camera.lookAt(0, high * 0.75, 0); camera.near = 0.01; camera.far = 30; camera.updateProjectionMatrix(); }} update={() => {}} lens={() => ({ aperture: 0.003, focus: far })} post={() => ({ toneCurve: 'aces2', exposure: 1.05, bloomStrength: 0.02, bloomThreshold: 2, grain: 0.005, vignette: 0.1, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="shapes" component={Lab} width={1280} height={800} fps={24} durationInFrames={2} defaultProps={{}} />; }
