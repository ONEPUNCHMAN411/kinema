/** A square with people crossing it, each with a walk of their own, and birds overhead. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { readHuman, type Human } from '../../src/three/human.ts';
import { legOf, type Motion } from '../../src/three/motion.ts';
import { follow, readMotions } from '../../src/three/library.ts';
import { herd } from '../../src/three/herd.ts';
const N = 28; const WHO = 8; let all: Array<{ h: Human; m: Motion }> = [];
function Lab({ samples = 24, scare = false, at = 4 }: { samples?: number; scare?: boolean; at?: number }) {
  const kit = useLoaded('plaza', async () => { const [sky, bytes, ...g] = await Promise.all([new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr')), fetch(assetUrl('people/walks.motion')).then((r) => r.arrayBuffer()), ...Array.from({ length: WHO }, (_, i) => new GLTFLoader().loadAsync(assetUrl(`people/crowd-${i}.glb`)))]); (sky as THREE.Texture).mapping = THREE.EquirectangularReflectionMapping; return { sky: sky as THREE.Texture, bytes: bytes as ArrayBuffer, g }; }, []);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={3} surroundings={kit.sky} strength={0.8} setup={(scene, _r, camera) => {
    const lib = readMotions(kit.bytes); const rnd = (i: number) => { const v = Math.sin(i * 91.7 + 3.1) * 43758.5; return v - Math.floor(v); }; const people = Array.from({ length: N }, (_, i) => { const a = rnd(i) * 6.283; const b = a + Math.PI + (rnd(i + 50) - 0.5) * 1.2; const r = 6 + 2.5 * rnd(i + 99); return { at: [Math.sin(a) * r, Math.cos(a) * r * 0.8] as [number, number], to: [Math.sin(b) * 9, Math.cos(b) * 7.5] as [number, number] }; }); const c = herd({ people, seconds: 12, scares: scare ? [{ at: [0, 0], when: 2.5, reach: 14 }] : [] });
    all = people.map((_, i) => { const h = readHuman(kit.g[i % WHO] as never); scene.add(h.root); return { h, m: follow(lib, c.paths[i]!, { leg: legOf(h), style: scare ? /Neutral|Rushed/ : i % 7 === 3 ? 'Proud' : i % 7 === 5 ? 'Old' : 'Neutral' }) }; });
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(80, 80).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x9a948a, roughness: 0.85 })); scene.add(floor); const sun = new THREE.DirectionalLight(0xffe6c4, 4); sun.position.set(6, 6, -5); sun.userData.film = { radius: 0.01 }; scene.add(sun); camera.fov = 30; camera.position.set(0, 4.2, 13); camera.lookAt(0, 0.6, 0); camera.near = 0.1; camera.far = 120; camera.updateProjectionMatrix();
  }} update={({ frame }) => { for (const { h, m } of all) { m.pose(h, at + frame / 24); h.settle(); } }} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0.05, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="plaza" component={Lab} width={1600} height={900} fps={24} durationInFrames={120} defaultProps={{}} />; }
