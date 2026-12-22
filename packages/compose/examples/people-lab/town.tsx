/** The town by day and by night, with people and traffic. */
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, forest, type SkyState } from '../../src/three/index.ts';
import { readHuman, type Human } from '../../src/three/human.ts';
import { legOf, type Motion } from '../../src/three/motion.ts';
import { follow, readMotions } from '../../src/three/library.ts';
import { herd } from '../../src/three/herd.ts';
import { loadSurface } from '../../src/three/materials.ts';
import { town, type Town } from '../../src/three/town.ts';
let place: Town | null = null; let all: Array<{ h: Human; m: Motion }> = [];
const skyAt = (hour: number): SkyState => ({ sun: { elevation: Math.max(-14, 52 * Math.sin(((hour - 6.3) / 12) * Math.PI)), azimuth: 90 + ((hour - 6.3) / 12) * 180 }, haze: 1.6, clouds: { coverage: 0.25 } });
function Lab({ samples = 32, hour = 15, spot = 'street', people = 14, from, to, fov, style = 'old', bright = hour > 18 || hour < 7 ? 0.35 : 0.9, at = 4 }: { samples?: number; hour?: number; spot?: string; people?: number; from?: [number, number, number]; to?: [number, number, number]; fov?: number; style?: 'old' | 'mixed' | 'new'; bright?: number; at?: number }) {
  const kit = useLoaded('town', async () => { const s = (n: string) => loadSurface(assetUrl(`people/surfaces/${n}`), { over: [1, 1] }); const [brick, plaster, concrete, asphalt, pavement, bytes, ...g] = await Promise.all([s('brick'), s('plaster'), s('concrete'), s('asphalt'), s('concrete'), fetch(assetUrl('people/walks.motion')).then((r) => r.arrayBuffer()), ...Array.from({ length: people ? 8 : 0 }, (_, i) => new GLTFLoader().loadAsync(assetUrl(`people/crowd-${i}.glb`)))]); (asphalt as THREE.MeshStandardMaterial).color.setScalar(1.9); return { surfaces: { brick, plaster, concrete, asphalt, pavement } as never, bytes: bytes as ArrayBuffer, g }; }, []);
  if (!kit) return null; const sky = skyAt(hour);
  return <FilmCanvas samples={samples} bounces={5} photons={0} meter={bright} sky={() => sky} setup={(scene, _r, camera) => {
    place = town({ seed: 3, blocks: [3, 3], style, surfaces: kit.surfaces, traffic: 0.6 }); scene.add(place.object); const v = place.places.find((p) => p.name === spot)!; const eye = new THREE.Vector3(...(from ?? v.eye)); camera.fov = fov ?? 48; camera.position.copy(eye); camera.lookAt(...(to ?? v.look)); camera.near = 0.1; camera.far = 5000; camera.updateProjectionMatrix();
    scene.add(forest(place.trees.map((position) => ({ position, scale: 1 })), { species: 'maple', height: 7.5, focus: [eye], seed: 4, variants: 3, wind: { speed: 2 } }).object);
    if (people) { const w = place.walkers(people, [eye.x + (to ?? v.look)[0] * 0.15, eye.z], 50); const c = herd({ people: w, seconds: 12 }); const lib = readMotions(kit.bytes); all = w.map((_, i) => { const h = readHuman(kit.g[i % kit.g.length] as never); const lift = new THREE.Group(); lift.position.y = 0.14; lift.add(h.root); scene.add(lift); return { h, m: follow(lib, c.paths[i]!, { leg: legOf(h), style: 'Neutral' }) }; }); }
  }} update={({ frame }) => { place?.set(at + frame / 24, hour); for (const { h, m } of all) { m.pose(h, at + frame / 24); h.settle(); } }} post={() => ({ toneCurve: 'aces2',  bloomStrength: 0.02, bloomThreshold: 2, grain: 0, vignette: 0.05, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="town" component={Lab} width={1400} height={788} fps={24} durationInFrames={120} defaultProps={{}} />; }
