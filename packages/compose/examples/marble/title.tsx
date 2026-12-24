/** The name, in satin metal on the same bench. The marble comes down and is the dot. `python -I ../../tools/typeface.py <Montserrat> own/name.json --wght 500 --chars "kınema"` writes the letters. */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { extrudedText, FilmCanvas } from '../../src/three/index.ts';
import { block, clamp, dice, ease, hdr, lerp, marble, skin, surface, V, type Skin } from './kit.ts';
import { R } from './drop.ts';
/** When it touches down, seconds. */
export const LANDS = 1.5; const WIDE = 0.86; const G = 9.81;
/** Height above its place: it falls, and hops three times, each hop lower. */
const hop = (t: number): number => { const d = t - LANDS; if (d < 0) return 0.5 * G * d * d; let [s, v] = [0, 1.15]; for (let i = 0; i < 4; i++) { const long = (2 * v) / G; if (d < s + long) { const q = d - s; return v * q - 0.5 * G * q * q; } s += long; v *= 0.42; } return 0; };
let ball: THREE.Group; let glow: THREE.PointLight[] = []; let dot = V(); let lamps: THREE.Light[] = [];
export function Title({ samples = 64, from = 0 }: { samples?: number; from?: number }) {
  const kit = useLoaded('name', async () => { const [sky, wood, font] = await Promise.all([hdr('workshop'), skin('wood_table_worn', 1, 'wood_table_worn_8k') as Promise<Skin>, fetch(assetUrl('own/name.json')).then((r) => r.json())]); return { sky, wood, font }; }, []); if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={10} surroundings={kit.sky} strength={0.03} background="#050403" photons={0} clamp={12} setup={(scene, _r, camera) => {
    const bench = new THREE.Mesh(block(3.4, 0.045, 3.2, 0.62, 0.004), surface(kit.wood, { clearcoat: 0.35, clearcoatRoughness: 0.22, color: 0xb9a595 })); bench.position.set(0, -0.0225, 0.9); scene.add(bench);
    const metal = new THREE.MeshPhysicalMaterial({ color: 0xd9d4cc, metalness: 1, roughness: 0.27 }); const word = extrudedText(kit.font as never, 'kınema', metal, { size: 0.2, depth: 0.2, bevelThickness: 0.012, bevelSize: 0.01, bevelSegments: 6, curveSegments: 32 } as never); word.updateMatrixWorld(true); const all = new THREE.Box3().setFromObject(word, true); const k = WIDE / (all.max.x - all.min.x); word.scale.setScalar(k); word.position.set((-(all.max.x + all.min.x) / 2) * k, -all.min.y * k + 0.0004, (-(all.max.z + all.min.z) / 2) * k); word.updateMatrixWorld(true); scene.add(word);
    const stem = new THREE.Box3().setFromObject(word.userData.glyphs[1]!, true); dot = V((stem.min.x + stem.max.x) / 2, stem.max.y, (stem.min.z + stem.max.z) / 2); const size = Math.max(R, ((stem.max.x - stem.min.x) / 2) * 1.32); console.info(`film: stem ${((stem.max.x - stem.min.x) * 1000).toFixed(1)} mm wide, ${(stem.max.y * 1000).toFixed(0)} high; marble ${(size * 1000).toFixed(1)}`);
    ball = marble(size, { deep: 5, glow: 0.9 }); ball.userData.size = size; scene.add(ball); glow = Array.from({ length: 6 }, () => { const l = new THREE.PointLight(0xff5a1e, 0.0052, 0, 2); l.userData.film = { radius: size * 0.35 }; scene.add(l); return l; });
    // The last of the sun, from behind on the left, drawn along the edges; a little of the room in front.
    const rim = new THREE.RectAreaLight(0xffb878, 34, 0.6, 1.4); rim.position.set(-1.5, 0.75, -1.15); rim.lookAt(0, 0.05, 0); const room = new THREE.RectAreaLight(0xc4cfe0, 4.5, 2.6, 1.1); room.position.set(0.9, 1.5, 1.9); room.lookAt(0, 0.05, 0); /* A low warm strip far in front: what satin metal shows on its face. */ const face = new THREE.RectAreaLight(0xffd9b0, 3.2, 3.2, 0.5); face.position.set(-0.5, 0.35, 2.6); face.lookAt(0, 0.05, 0); scene.add(rim, room, face); lamps = [rim, room, face]; for (const l of lamps) l.userData.full = l.intensity;
    // Dust in the light, and a few shavings somebody forgot.
    const curl = new THREE.MeshPhysicalMaterial({ map: kit.wood.diffuse, color: 0xffe2b8, roughness: 0.7 }); const chips = new THREE.InstancedMesh(new THREE.BoxGeometry(0.0016, 0.0004, 0.0009), curl, 420); const m = new THREE.Matrix4(); for (let i = 0; i < 420; i++) { const s = 0.4 + 1.8 * dice(i, 3) ** 3; m.compose(V((dice(i, 1) - 0.5) * 1.5, 0.0003, -0.35 + 0.7 * dice(i, 2)), new THREE.Quaternion().setFromEuler(new THREE.Euler(0, dice(i, 4) * 6.28, 0)), V(s, s, s)); chips.setMatrixAt(i, m); } scene.add(chips); camera.near = 0.02; camera.far = 40;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; const size = ball.userData.size as number; ball.position.copy(dot).add(V(0, size + hop(t), 0)); ball.quaternion.setFromEuler(new THREE.Euler(0.5 + 0.5 * Math.min(0, t - LANDS), 0.2, 1.1)); glow.forEach((l, i) => { const a = (i / 6) * Math.PI * 2; l.position.copy(ball.position).add(V(Math.cos(a) * size * 1.5, Math.sin(a) * size * 1.5, size * 0.4)); });
    // Dark until it lands, then the name comes up out of the dark.
    const up = 0.12 + 0.88 * ease(clamp((t - LANDS + 0.05) / 1.1)); for (const l of lamps) l.intensity = (l.userData.full as number) * up;
    const u = ease(t / 6); camera.fov = 26; camera.position.set(lerp(-0.1, -0.03, u), lerp(0.13, 0.12, u), lerp(1.52, 1.4, u)); camera.lookAt(0, 0.066, 0); camera.updateMatrixWorld();
  }} lens={(f) => ({ aperture: 0.006, focus: lerp(1.52, 1.4, ease((from + f / 24) / 6)) - 0.01, glass: { blades: 9, round: 0.8, catEye: 0.4 } })} post={() => ({ toneCurve: 'aces2', exposure: 1.1, bloomStrength: 0.07, bloomThreshold: 1.6, grain: 0.012, vignette: 0.18, chromaticAberration: 0 })} />;
}
