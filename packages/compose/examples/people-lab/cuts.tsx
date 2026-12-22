/** Six heads in a row, to compare haircuts: frame 0 the first six, frame 1 the others. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { readHuman, type Human } from '../../src/three/human.ts';

const all = ['crop', 'sidepart', 'quiff', 'messy', 'buzz', 'afro', 'bob', 'long', 'wavy', 'curly', 'ponytail', 'bun'];
function Lab({ samples = 32, turn = 0.6, set = 0, names }: { samples?: number; turn?: number; set?: number; names?: string[] }) {
  const list = names ?? all.slice(set * 6, set * 6 + 6).map((c) => `cut-${c}`);
  const kit = useLoaded('people', async () => { const [sky, ...g] = await Promise.all([new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr')), ...list.map((c) => new GLTFLoader().loadAsync(assetUrl(`people/${c}.glb`)))]); (sky as THREE.Texture).mapping = THREE.EquirectangularReflectionMapping; return { g, sky: sky as THREE.Texture }; }, [list.join()]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={5} surroundings={kit.sky} strength={0.7} setup={(scene, _r, camera) => {
    kit.g.forEach((g, i) => { const h: Human = readHuman(g as never); const e = h.about.eyes; h.root.position.set((i - (list.length - 1) / 2) * 0.42, 1.6 - e.left[1]!, -e.left[2]!); h.root.rotation.y = turn; h.settle(); scene.add(h.root); });
    const key = new THREE.RectAreaLight(0xfff1e0, 7, 2, 1.5); key.position.set(2.2, 3, 2.6); key.lookAt(0, 1.5, 0); scene.add(key); const rim = new THREE.RectAreaLight(0xcfe0ff, 9, 3, 0.6); rim.position.set(-1, 3, -2); rim.lookAt(0, 1.55, 0); scene.add(rim);
    const wall = new THREE.Mesh(new THREE.PlaneGeometry(12, 6), new THREE.MeshStandardMaterial({ color: 0x77756f, roughness: 0.95 })); wall.position.set(0, 2, -2.4); scene.add(wall); camera.fov = 9.6; camera.position.set(0, 1.62, 5); camera.lookAt(0, 1.555, 0); camera.near = 0.1; camera.far = 40; camera.updateProjectionMatrix();
  }} update={() => {}} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="cuts" component={Lab} width={1380} height={460} fps={24} durationInFrames={2} defaultProps={{}} />; }
