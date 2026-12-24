/** The town at night: the marble rolls down the wet street, between the cars, past people who turn round. */
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, type SkyState } from '../../src/three/index.ts';
import { readHuman, type Human } from '../../src/three/human.ts';
import { legOf, type Motion } from '../../src/three/motion.ts';
import { follow, readMotions } from '../../src/three/library.ts';
import { herd } from '../../src/three/herd.ts';
import { loadSurface } from '../../src/three/materials.ts';
import { town, type Town } from '../../src/three/town.ts';
import { glide, lerp, marble, roll, V } from './kit.ts';

const BIG = 1.35; let place: Town | null = null; let all: Array<{ h: Human; m: Motion }> = []; let ball: THREE.Group; let glow: THREE.PointLight[] = []; let line: { eye: THREE.Vector3; way: THREE.Vector3; side: THREE.Vector3 };
const sky: SkyState = { sun: { elevation: -11, azimuth: 285 }, haze: 1.6, clouds: { coverage: 0.35 } } as SkyState;
export function Street({ samples = 32, from = 0, people = 16, spot = 'street', bright = 0.42 }: { samples?: number; from?: number; people?: number; spot?: string; bright?: number }) {
  const kit = useLoaded('street', async () => { const s = (n: string) => loadSurface(assetUrl(`people/surfaces/${n}`), { over: [1, 1] }); const [brick, plaster, concrete, asphalt, pavement, bytes, ...g] = await Promise.all([s('brick'), s('plaster'), s('concrete'), s('asphalt'), s('concrete'), fetch(assetUrl('people/walks.motion')).then((r) => r.arrayBuffer()), ...Array.from({ length: 8 }, (_, i) => new GLTFLoader().loadAsync(assetUrl(`folks/crowd-${i}.glb`)))]); const wet = (m: unknown, r: number) => { const a = m as THREE.MeshPhysicalMaterial; a.clearcoat = 0.9; a.clearcoatRoughness = r; return a; }; wet(asphalt, 0.1).color.setScalar(1.2); wet(pavement, 0.22).color.setScalar(0.7); return { surfaces: { brick, plaster, concrete, asphalt, pavement } as never, bytes: bytes as ArrayBuffer, g }; }, []);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={5} photons={0} meter={bright} clamp={8} sky={() => sky} setup={(scene, _r, camera) => {
    place = town({ seed: 3, blocks: [3, 3], style: 'old', surfaces: kit.surfaces, traffic: 0.35 }); scene.add(place.object); const v = place.places.find((p) => p.name === spot)!; const eye = V(...v.eye); const way = V(...v.look).sub(eye).setY(0).normalize(); line = { eye, way, side: V(-way.z, 0, way.x) }; console.info('places', JSON.stringify(place.places));
    const w = place.walkers(people, [eye.x + way.x * 16, eye.z + way.z * 16], 40); const c = herd({ people: w, seconds: 14 }); const lib = readMotions(kit.bytes); all = w.map((_, i) => { const h = readHuman(kit.g[i % kit.g.length] as never); const lift = new THREE.Group(); lift.position.y = 0.14; lift.add(h.root); scene.add(lift); return { h, m: follow(lib, c.paths[i]!, { leg: legOf(h), style: 'Neutral' }) }; });
    ball = marble(BIG, { deep: 6, glow: 1.9 }); scene.add(ball); glow = Array.from({ length: 10 }, () => { const l = new THREE.PointLight(0xff5a1e, 8, 0, 2); l.userData.film = { radius: 0.4 }; scene.add(l); return l; }); camera.near = 0.1; camera.far = 5000;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; place?.set(4 + t, 21.5); for (const { h, m } of all) { m.pose(h, 4 + t); h.settle(); }
    const s = 34 - 5.2 * t; const at = line.eye.clone().addScaledVector(line.way, s).setY(BIG).addScaledVector(line.side, 0.2 + 0.5 * Math.sin(t * 0.5)); ball.position.copy(at); roll(ball, line.way.clone().negate(), 5.2 * t, BIG, new THREE.Quaternion().setFromEuler(new THREE.Euler(0.5, 0.2, 1.1))); glow.forEach((l, i) => { const y = 1 - ((i + 0.5) / 10) * 2; const a = i * 2.39996; const q = Math.sqrt(1 - y * y); l.position.copy(at).addScaledVector(V(Math.cos(a) * q, y, Math.sin(a) * q), BIG * 1.4); if (l.position.y < 0.42) l.position.y = 0.42; });
    // Low in the road ahead of it, giving way backwards.
    const u = glide(t / 10); const back = s - lerp(13, 8.5, u); camera.fov = 40; camera.position.copy(line.eye).addScaledVector(line.way, back).addScaledVector(line.side, lerp(-1.7, -1.1, u)); camera.position.y = lerp(0.75, 0.6, u); const look = at.clone().addScaledVector(line.way, 8); look.y = 2.6; camera.lookAt(look); camera.updateMatrixWorld();
  }} lens={() => ({ aperture: 0.03, focus: 11, glass: { blades: 9, round: 0.7 } })} post={() => ({ toneCurve: 'aces2', bloomStrength: 0.08, bloomThreshold: 1.6, grain: 0.014, vignette: 0.12, chromaticAberration: 0 })} />;
}
