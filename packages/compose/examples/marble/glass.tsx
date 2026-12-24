/** The marble falls into a glass of water: about a sixth of a second, played over seven. */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas, liquid, simCache, type LiquidObject, type SimSource } from '../../src/three/index.ts';
import { EARLY, GLASS, HITS, R, track } from './drop.ts';
import { ease, hdr, lerp, marble, roll, skin, stand, thing, V, type Skin } from './kit.ts';
import { workshop } from './table.tsx';

interface Kit { sky: THREE.Texture; wood: Skin; things: Record<string, THREE.Object3D>; src: SimSource }
/** Real seconds since the bake began, for a moment of the shot: a crawl while the marble goes in, then faster as the water closes and leaps. */
export const real = (t: number) => { const u = Math.max(0, t - 3.6); return 0.005 + 0.0062 * t + 0.0075 * u * u; };
let water: LiquidObject; let ball: THREE.Group; const lean = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.5, 0.2, 1.1));
export function Glass({ samples = 48, from = 0 }: { samples?: number; from?: number }) {
  const kit = useLoaded<Kit>('glass', async () => { const names = ['wooden_hammer_01', 'hand_plane_no4', 'Lantern_01', 'vintage_hand_drill', 'metal_tool_chest', 'handsaw_wood', 'wooden_stool_01']; const [sky, wood, src, ...l] = await Promise.all([hdr('workshop'), skin('wood_table_worn', 1, 'wood_table_worn_8k'), simCache('cache/glass'), ...names.map(thing)]); return { sky, wood, src, things: Object.fromEntries(names.map((n, i) => [n, l[i]!])) } as Kit; }, []);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={12} surroundings={kit.sky} strength={0.35} spread={0.0007} photons={786432} shutter={120} prepare={(f) => water.prepare(real(from + f / 24))} setup={(scene, _r, camera) => {
    workshop(scene, kit, { door: true }); const home = new THREE.Group(); home.position.set(GLASS.x, GLASS.y, GLASS.z); scene.add(home); water = liquid(kit.src, { color: 0xeaf6f4, clear: 1.6, grain: 0.0006 }); home.add(water.object);
    const [r, w, h] = [GLASS.r, GLASS.wall, GLASS.high]; const e = w / 2; const pts = [[0, 0], [r - 0.004, 0], [r - 0.0012, 0.0008], [r, 0.004], [r, h - e]]; for (let i = 1; i <= 8; i++) { const a = (i / 8) * Math.PI; pts.push([r - e + Math.cos(a) * e, h - e + Math.sin(a) * e]); } pts.push([r - w, w + 0.004], [r - w - 0.0012, w + 0.001], [r - w - 0.004, w], [0, w]);
    home.add(new THREE.Mesh(new THREE.LatheGeometry(pts.map(([x, y]) => new THREE.Vector2(x, y)), 256), new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 0.004, roughness: 0, ior: 1.52, attenuationColor: new THREE.Color(0.9, 0.97, 0.95), attenuationDistance: 0.08 })));
    const stool = kit.things.wooden_stool_01!; const b = new THREE.Box3().setFromObject(stool); scene.add(stand(stool, GLASS.x, GLASS.y - (b.max.y - b.min.y), GLASS.z, 0.6)); console.info(`stool ${(b.max.y - b.min.y).toFixed(3)} m high`);
    ball = marble(R); scene.add(ball); camera.near = 0.01; camera.far = 60;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; const q = real(t); water.set(q, (real(t + 0.02) - real(t - 0.02)) / 0.04); const p = track(HITS - EARLY + q); ball.position.set(p.x, p.y, p.z); roll(ball, V(1, 0, 0), p.way, R, lean);
    // Beside the glass at the height of the water, then sinking with the marble and closing in.
    const u = ease((t - 0.6) / 4); camera.fov = lerp(27, 22, u); const a = lerp(-0.34, -0.2, ease(t / 7.5)); const d = lerp(0.34, 0.25, u); camera.position.set(GLASS.x + Math.sin(a) * d, GLASS.y + lerp(0.118, 0.07, u), GLASS.z + Math.cos(a) * d); camera.lookAt(GLASS.x, GLASS.y + lerp(0.112, 0.066, u), GLASS.z); camera.updateMatrixWorld();
  }} lens={(f) => ({ aperture: 0.0016, focus: lerp(0.33, 0.24, ease((from + f / 24 - 0.6) / 4)), glass: { blades: 9, round: 0.8, catEye: 0.4 } })} post={() => ({ toneCurve: 'aces2', exposure: 1.15, bloomStrength: 0.06, bloomThreshold: 2, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
