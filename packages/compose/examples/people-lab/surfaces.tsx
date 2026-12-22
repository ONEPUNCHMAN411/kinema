/** Balls and slabs of ready surfaces and measured materials. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { loadSurface, material } from '../../src/three/materials.ts';
const MADE = ['brick', 'planks', 'concrete', 'rust', 'linen', 'denim', 'leather', 'marble', 'terrazzo', 'asphalt', 'plaster', 'tiles', 'sand', 'brushed']; const REAL = ['gold', 'copper', 'car paint', 'glass (soda-lime)', 'milk', 'porcelain', 'skin iii'];
function Lab({ samples = 32 }: { samples?: number }) {
  const kit = useLoaded('surfaces', async () => { const [sky, ...m] = await Promise.all([new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr')), ...MADE.map(async (n) => { const wide = ((await (await fetch(assetUrl(`people/surfaces/${n}/surface.json`))).json()) as { wide: number }).wide; const s = Math.min(1.6, wide * 1.2); return loadSurface(assetUrl(`people/surfaces/${n}`), { over: [s * 2, s] }); })]); (sky as THREE.Texture).mapping = THREE.EquirectangularReflectionMapping; return { sky: sky as THREE.Texture, m: m as THREE.MeshPhysicalMaterial[] }; }, []);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={7} surroundings={kit.sky} strength={0.7} setup={(scene, _r, camera) => { const all = [...kit.m, ...REAL.map((n) => material(n, n === 'car paint' ? { colour: 0x8c0f14 } : n === 'gold' ? { rough: 0.18 } : {}))]; all.forEach((m, i) => { const b = new THREE.Mesh(new THREE.SphereGeometry(0.44, 96, 64), m); b.position.set((i % 7 - 3) * 1.05, 1.05 * (1 - Math.floor(i / 7)) + 1.6, 0); b.rotation.y = -1.2; scene.add(b); }); const wall = new THREE.Mesh(new THREE.PlaneGeometry(30, 12), new THREE.MeshStandardMaterial({ color: 0x55585a, roughness: 0.95 })); wall.position.set(0, 2, -1.1); scene.add(wall); const key = new THREE.RectAreaLight(0xfff0dc, 9, 2, 2); key.position.set(3.5, 5, 4.5); key.lookAt(0, 1.6, 0); scene.add(key); camera.fov = 17; camera.position.set(0, 1.7, 11.6); camera.lookAt(0, 1.6, 0); camera.near = 0.1; camera.far = 60; camera.updateProjectionMatrix(); }} update={() => {}} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="surfaces" component={Lab} width={1680} height={740} fps={24} durationInFrames={2} defaultProps={{}} />; }
