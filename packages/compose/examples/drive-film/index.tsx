/** A buggy jumps a rise and slides through a dirt lot, raising dust.
 *  First: bun examples/drive-film/spec.ts, then kin sim run sims/dust.json --out cache/dust. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { attachCar, FilmCanvas, gas, simCache, type GasObject, type SimSource } from '../../src/three/index.ts';
import { buggy } from './buggy.ts';
import { ground, run } from './run.ts';

export const ASSETS = ['derelict_airfield_02', 'dirt_floor'];
interface Kit { src: SimSource; sky: THREE.Texture; soil: THREE.Texture[] }
let dust: GasObject; let car: ReturnType<typeof attachCar>;
function Lab({ samples = 96, shot = 'slide' as 'slide' | 'side' }: { samples?: number; shot?: 'slide' | 'side' }) {
  const kit = useLoaded<Kit>('scene files', async () => { const [src, sky, ...soil] = await Promise.all([simCache('cache/dust'), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/derelict_airfield_02/derelict_airfield_02.hdr')), ...['diffuse', 'normal', 'roughness'].map(async (k) => { const t = await new THREE.TextureLoader().loadAsync(assetUrl(`assets/polyhaven/dirt_floor/dirt_floor_${k}.jpg`)); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.repeat.set(34, 34); if (k === 'diffuse') t.colorSpace = THREE.SRGBColorSpace; return t; })]); sky.mapping = THREE.EquirectangularReflectionMapping; return { src, sky, soil: soil as THREE.Texture[] }; }, []);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={6} photons={0} surroundings={kit.sky} prepare={(f) => dust.prepare(f / 24)} setup={(scene, _r, camera) => {
    const g = new THREE.PlaneGeometry(110, 110, 900, 900).rotateX(-Math.PI / 2).translate(6, 0, 18); const p = g.attributes.position!; for (let i = 0; i < p.count; i++) p.setY(i, ground(p.getX(i), p.getZ(i))); g.computeVertexNormals(); scene.add(new THREE.Mesh(g, new THREE.MeshStandardMaterial({ map: kit.soil[0]!, normalMap: kit.soil[1]!, roughness: 0.95 })));
    const b = buggy(run.car.base, run.car.track, run.car.wheel); scene.add(b.body, ...b.wheels); car = attachCar(run, b); dust = gas(kit.src, { smoke: 0xd6bd9b, thick: 14 }); scene.add(dust.object); const sun = new THREE.DirectionalLight(0xffeccf, 6); sun.position.set(-9, 8, 6); scene.add(sun); camera.fov = 34; camera.near = 0.05; camera.far = 500;
  }} update={({ camera, frame }) => { const t = frame / 24; const c = car.set(t); dust.set(t); if (shot === 'slide') { camera.position.set(10.5, 1.0, 21); const a = run.pose(Math.max(0, t - 0.06)).position; camera.lookAt(a.x, a.y + 0.15, a.z); camera.fov = 34; } else { camera.position.set(c.position.x - 3.1, 1.15, c.position.z + 3.4); camera.lookAt(c.position.x, c.position.y + 0.1, c.position.z); camera.fov = 40; } camera.updateMatrixWorld(); }}
    lens={() => ({ aperture: 0.012, focus: shot === 'slide' ? 9 : 4.6 })} post={() => ({ toneCurve: 'aces2', exposure: 1.05, bloomStrength: 0.05, bloomThreshold: 2, grain: 0.012, vignette: 0.1, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="drive-film" component={Lab} width={1280} height={720} fps={24} durationInFrames={96} defaultProps={{}} />; }
