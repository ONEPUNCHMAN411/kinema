/** The breaking dam as a film shot: a glass tank on a worn concrete floor in a machine shop.
 *  Bake first: kin sim run sims/dam.json --out cache/dam. Assets: kin assets pull polyhaven:<id>, see ASSETS. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { useEffect, useMemo, useState } from 'react';
import { asFailure, Composition, continueRender, delayRender, failRender } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, liquid, simCache, type LiquidObject, type SimSource } from '../../src/three/index.ts';

export const ASSETS = ['machine_shop_02', 'concrete_floor_worn_001'];
interface Kit { src: SimSource; sky: THREE.Texture; floor: Record<'diffuse' | 'normal' | 'roughness', THREE.Texture> }
const pic = async (id: string, kind: string, srgb = false) => { const t = await new THREE.TextureLoader().loadAsync(assetUrl(`assets/polyhaven/${id}/${id}_${kind}.jpg`)); t.wrapS = t.wrapT = THREE.RepeatWrapping; if (srgb) t.colorSpace = THREE.SRGBColorSpace; return t; };

function Lab({ samples = 96, shot = 'wide' as 'wide' | 'close', shutter = 180, off = '' }: { samples?: number; shot?: 'wide' | 'close'; shutter?: number; off?: string }) {
  const [kit, setKit] = useState<Kit | null>(null); const held = useMemo(() => delayRender('scene files', { timeoutInMilliseconds: 600000 }), []);
  useEffect(() => { (async () => { const [src, sky, a, b, c] = await Promise.all([simCache('cache/dam'), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/machine_shop_02/machine_shop_02.hdr')), pic('concrete_floor_worn_001', 'diffuse', true), pic('concrete_floor_worn_001', 'normal'), pic('concrete_floor_worn_001', 'roughness')]); sky.mapping = THREE.EquirectangularReflectionMapping; setKit({ src, sky, floor: { diffuse: a, normal: b, roughness: c } }); })().catch((e: unknown) => failRender(held, asFailure(e))); }, [held]);
  if (!kit) return null; let water: LiquidObject;
  return <FilmCanvas samples={samples} shutter={shutter} photons={off.includes('photons') ? 0 : undefined} bounces={8} surroundings={kit.sky} strength={1} prepare={async (f) => { await water.prepare(f / 24); continueRender(held); }} setup={(scene, _r, camera) => {
    water = liquid(kit.src, { color: 0xb8dfe2, clear: 3.2, grain: 0.0052 }); scene.add(water.object); if (off.includes('drops')) water.flecks.userData.film = false; if (off.includes('skin')) water.skin.userData.film = false;
    const add = (g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); scene.add(o); return o; };
    for (const t of Object.values(kit.floor)) { t.repeat.set(6, 6); t.needsUpdate = true; } add(new THREE.PlaneGeometry(14, 14).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ map: kit.floor.diffuse, normalMap: kit.floor.normal, roughnessMap: kit.floor.roughness, roughness: 1 }), 0, -0.09, 0);
    // The tank: 15 mm panes standing on a steel tray, edges framed.
    const glassless = off.includes('glass'); const pane = new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 0.015, roughness: 0, ior: 1.52, attenuationColor: new THREE.Color(0.72, 0.93, 0.86), attenuationDistance: 0.35 }); const steel = new THREE.MeshStandardMaterial({ color: 0x3a3d40, metalness: 1, roughness: 0.38 }); const w = 0.015; const h = 1.35;
    if (!glassless) for (const z of [-1, 1]) add(new THREE.BoxGeometry(3.2 + 2 * w, h, w), pane, 0, h / 2, z * (0.5 + w / 2)); if (!glassless) for (const x of [-1, 1]) add(new THREE.BoxGeometry(w, h, 1), pane, x * (1.6 + w / 2), h / 2, 0);
    add(new THREE.BoxGeometry(3.3, 0.06, 1.1), steel, 0, -0.03, 0); for (const z of [-1, 1]) add(new THREE.BoxGeometry(3.3, 0.03, 0.045), steel, 0, h + 0.005, z * 0.512); for (const x of [-1, 1]) add(new THREE.BoxGeometry(0.045, 0.03, 1.0), steel, x * 1.612, h + 0.005, 0); for (const x of [-1.4, 0, 1.4]) add(new THREE.BoxGeometry(0.12, 0.03, 1.0), steel, x, -0.075, 0);
    add(new THREE.BoxGeometry(0.2, 1, 0.28), new THREE.MeshPhysicalMaterial({ color: 0xc8541f, roughness: 0.42, clearcoat: 0.6, clearcoatRoughness: 0.12 }), 0.45, 0.5, 0);
    const sun = new THREE.DirectionalLight(0xffe9cf, 9); sun.position.set(-2.6, 4.2, 2.4); sun.userData.film = { radius: 0.03 }; scene.add(sun); camera.fov = shot === 'close' ? 24 : 30; camera.near = 0.05; camera.far = 200;
  }} update={({ camera, frame }) => { if (shot === 'close') { camera.position.set(1.5, 0.8, 3.2); camera.lookAt(0.65, 0.45, 0); } else { camera.position.set(1.7, 1.15, 5.1); camera.lookAt(0.05, 0.56, 0); } camera.updateMatrixWorld(); water.set(frame / 24); }}
    lens={() => ({ aperture: 0.012, focus: shot === 'close' ? 3.2 : 5.1, glass: { blades: 9, round: 0.7 } })} post={() => ({ toneCurve: 'aces2', exposure: 1.1, bloomStrength: 0.05, bloomThreshold: 2, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="water-film" component={Lab} width={1920} height={1080} fps={24} durationInFrames={72} defaultProps={{}} />; }
