/** Under the sea: the marble, now as big as a boulder, comes down through the light, and a shoal opens round it. */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, skyLight, type SkyState } from '../../src/three/index.ts';
import { flock, type Flock } from '../../src/three/herd.ts';
import { loadLand, type Land } from '../../src/three/land.ts';
import { OVER, world } from './clock.ts';
import { R as SMALL, track } from './drop.ts';
import { dice, ease, lerp, marble, part, roll, shine, skin, surface, V, type Skin } from './kit.ts';
import { hold, JOINS, views } from './rig.ts';

const BIG = 1.5; const FISH = 900; const BENDS = 8;
/** A small silver fish, looking along +z, bent as in one moment of its stroke. */
function fish(bend: number): THREE.BufferGeometry {
  const pos: number[] = []; const col: number[] = []; const idx: number[] = []; const [L, S] = [26, 14]; const sway = (z: number) => 0.09 * Math.max(0, 0.35 - z) ** 1.4 * Math.sin(bend + z * 3.2);
  for (let i = 0; i <= L; i++) { const u = i / L; const z = 0.5 - u * 0.86; const r = 0.115 * Math.sin(Math.PI * Math.min(1, u * 1.02 + 0.015)) ** 0.62 * (1 - 0.35 * u) + 0.008; const w = r * 0.42; for (let j = 0; j < S; j++) { const a = (j / S) * Math.PI * 2; const y = Math.sin(a) * r; pos.push(Math.cos(a) * w + sway(z), y, z); const back = Math.max(0, Math.sin(a)); const stripe = 0.85 + 0.15 * Math.sin(u * 60); col.push(lerp(0.78, 0.1, back ** 0.7) * stripe, lerp(0.84, 0.2, back ** 0.7) * stripe, lerp(0.86, 0.3, back ** 0.7) * stripe); } }
  for (let i = 0; i < L; i++) for (let j = 0; j < S; j++) { const a = i * S + j; const b = i * S + ((j + 1) % S); idx.push(a, a + S, b, b, a + S, b + S); }
  const fin = (p: Array<[number, number]>, c: number) => { const n = pos.length / 3; for (const [y, z] of p) { pos.push(sway(z), y, z); col.push(c * 0.7, c * 0.8, c * 0.8); } for (let i = 1; i < p.length - 1; i++) idx.push(n, n + i, n + i + 1); };
  fin([[0, -0.33], [0.13, -0.52], [0.05, -0.47], [0, -0.45]], 0.5); fin([[0, -0.33], [-0.13, -0.52], [-0.05, -0.47], [0, -0.45]], 0.5); fin([[0.09, 0.12], [0.17, 0.0], [0.1, -0.12]], 0.3); fin([[-0.09, 0.02], [-0.15, -0.08], [-0.08, -0.14]], 0.5);
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3)); g.setIndex(idx); g.computeVertexNormals(); return g;
}
interface Kit { land: Land; rock: Skin; sand: Skin }
const state: SkyState = { sun: { elevation: 58, azimuth: 205 }, haze: 1.2, clouds: { coverage: 0.15 } };
interface State { water: { update(t: number): void }; ball: THREE.Group; shoal: Flock; fish: THREE.InstancedMesh[]; spot: THREE.Vector3; way: (t: number) => THREE.Vector3; bubbles: THREE.InstancedMesh }
let s: State;
/** Near the bottom it gathers itself and goes back up, faster and faster. */
const TURNS = 4.15; const leap = (t: number) => 5.7 * Math.max(0, t - TURNS) ** 2.3;
/** Height over the bottom: it comes in fast and the water holds it back; then the leap. */
const high = (t: number) => 3.1 + 7.6 * Math.exp(-0.62 * t) + leap(t);
/** The surface is reached here, and the next scene begins. */
export const BREAKS = 5.4;
/** Out of the glass the walls fall away and it is a sea; from below we see what goes over; then up. */
const LOOK = views([{ t: 0, ...JOINS.glass, az: 0.35, el: 0, fov: 40 }, { t: 0.5, x: 0, y: 0, size: 0.44, az: 0.35, el: -0.02 }, { t: 1.7, x: 0.08, y: 0.08, size: 0.28, az: 0.2, el: -0.16, fov: 52 }, { t: 3.2, x: 0.05, y: -0.04, size: 0.29, az: 0.04, el: -0.27, fov: 58 }, { t: 4.3, x: 0, y: -0.06, size: 0.33, az: -0.06, el: -0.3 }, { t: BREAKS, ...JOINS.surface, az: -0.1, el: -0.62, fov: 56 }]);
let reds: THREE.PointLight[] = []; const AIR = 5200;
export function Under({ samples = 32, from = 0 }: { samples?: number; from?: number }) {
  const kit = useLoaded<Kit>('sea', async () => { const [land, rock, sand] = await Promise.all([loadLand(assetUrl('people/land/coast')), skin('rock_boulder_dry', 2), skin('coast_sand_01', 1)]); return { land, rock, sand }; }, []); if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={7} photons={0} sky={() => state} setup={(scene, _r, camera) => {
    const { land } = kit; scene.add(land.ground({})); const water = land.water({ clear: 11, haze: 0.03, motes: 26, wind: 5 } as never) as unknown as State['water'] & { object: THREE.Object3D }; scene.add(water.object);
    // Out from the beach until the bottom lies thirteen metres down.
    const d = V(0.28, 0, 0.96).normalize(); let q = V(289, 0, 664); for (let i = 0; i < 900 && land.heightAt(q.x, q.z) > -13; i++) q = q.add(d); const spot = V(q.x, land.heightAt(q.x, q.z), q.z); console.info(`bottom ${spot.y.toFixed(1)} m at ${spot.x.toFixed(0)}, ${spot.z.toFixed(0)}`);
    const stone = surface(kit.rock); for (let i = 0; i < 46; i++) { const g = new THREE.IcosahedronGeometry(1, 24); const p = g.getAttribute('position'); const v = V(); for (let k = 0; k < p.count; k++) { v.fromBufferAttribute(p, k); const n = 1 + 0.22 * Math.sin(v.x * 2.3 + i) * Math.cos(v.y * 1.9 + i * 2) + 0.12 * Math.sin(v.z * 5.1 + i * 3) * Math.sin(v.x * 4.7) + 0.04 * Math.sin(v.y * 13 + i) * Math.sin(v.z * 11); p.setXYZ(k, v.x * n, v.y * n * 0.7, v.z * n); } g.computeVertexNormals(); const m = new THREE.Mesh(g, stone); const a = dice(i, 1) * 6.283; const r = 3.5 + 20 * dice(i, 2) ** 0.8; const size = 0.2 + 1.5 * dice(i, 3) ** 3; m.scale.setScalar(size); const [x, z] = [spot.x + Math.cos(a) * r, spot.z + Math.sin(a) * r]; m.position.set(x, land.heightAt(x, z) + size * 0.12, z); m.rotation.y = dice(i, 4) * 6; scene.add(m); }
    const ball = marble(BIG, { deep: 3.6, glow: 1.25 }); scene.add(ball); const way = (t: number) => { return V(spot.x + lerp(0.7, -0.3, ease(t / 6)), spot.y + high(t), spot.z - 0.4); }; reds = Array.from({ length: 3 }, () => { const l = new THREE.PointLight(0xff2410, 0, 0, 2); l.userData.film = { radius: 0.9 }; scene.add(l); return l; }); for (let i = 0; i < 6; i++) { const l = new THREE.PointLight(0xff6a2a, 0.01, 0, 2); l.userData.film = { radius: 0.4 }; const a = i * 1.047; l.position.set(Math.cos(a) * 1.35, 0.3 * (i % 2 ? 1 : -1), Math.sin(a) * 1.35); ball.add(l); }
    const shoal = flock({ count: FISH, seconds: 11, home: (t) => V(spot.x - 1.6 + 1.2 * Math.sin(t * 0.4), spot.y + 4.4, spot.z - 2.4), range: 5, speed: 1.4, hunters: [(t) => way(t), (t) => way(t).add(V(0.4, -0.6, 1.6)), (t) => way(t).add(V(-1, 0.6, 2.6))], kind: 'fish', seed: 7, floor: spot.y + 0.6 });
    const scales = new THREE.MeshPhysicalMaterial({ vertexColors: true, roughness: 0.3, metalness: 0.65, side: THREE.DoubleSide }); const list = Array.from({ length: BENDS }, (_, k) => { const m = new THREE.InstancedMesh(fish((k / BENDS) * Math.PI * 2), scales, FISH); m.frustumCulled = false; scene.add(m); return m; });
    const bubbles = new THREE.InstancedMesh(new THREE.SphereGeometry(1, 20, 14), /* Under water a bubble throws back nearly all the light of the sky above it: a crowd of them is white. */ new THREE.MeshPhysicalMaterial({ color: 0xffffff, metalness: 0.25, roughness: 0.2, emissive: 0x7fc4d4, emissiveIntensity: 0.05 }), AIR); bubbles.frustumCulled = false; scene.add(bubbles);
    s = { water, ball, shoal, fish: list, spot, way, bubbles }; camera.near = 0.05; camera.far = 20000;
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; s.water.update(20 + t); const p = s.way(t); s.ball.position.copy(p); // It turns on from how it lay in the glass.
    roll(s.ball, V(1, 0, 0), track(world(OVER)).way, SMALL, new THREE.Quaternion().setFromEuler(new THREE.Euler(0.5, 0.2, 1.1))); s.ball.quaternion.premultiply(new THREE.Quaternion().setFromAxisAngle(V(0.3, 1, 0.2).normalize(), 0.9 * t + 0.28 * leap(t)));
    // Asleep in the glass; the red light that goes over wakes it.
    const awake = part(t, 2.3, 4.2); shine(s.ball, 0.2 + 1.3 * part(t, 0, 1.4) + 2.4 * awake); s.ball.children.forEach((o) => { const l = o as THREE.PointLight; if (l.isPointLight) l.intensity = 1.4 * part(t, 0.3, 1.5) + 9 * awake; });
    reds.forEach((l, i) => { const g = (t - 1.5 - 0.55 * i) / 2.2; l.position.set(s.spot.x + lerp(-13, 13, g) + 2 * i, -0.9, s.spot.z - 3 + 4 * (i - 1)); l.intensity = g > 0 && g < 1 ? 210 * Math.sin(Math.PI * g) ** 1.4 : 0; });
    const m = new THREE.Matrix4(); const q = new THREE.Quaternion(); const counts = new Array<number>(BENDS).fill(0); const z = V(0, 0, 1); for (let i = 0; i < FISH; i++) { const f = s.shoal.one(i, t); const k = Math.floor(((s.shoal.stroke(i, t) % 1) + 1) * BENDS) % BENDS; const v = f.v.clone().normalize(); q.setFromRotationMatrix(new THREE.Matrix4().lookAt(v, V(), V(0, 1, 0))); const size = 0.26 * (0.8 + 0.45 * dice(i, 8)); m.compose(f.p, q, V(size, size, size)); s.fish[k]!.setMatrixAt(counts[k]!++, m); void z; } s.fish.forEach((x, k) => { x.count = counts[k]!; x.instanceMatrix.needsUpdate = true; });
    // Air it brought down with it goes back up, wobbling.
    for (let i = 0; i < AIR; i++) { const kind = dice(i, 7); /* most of it with the plunge, some all the way down, and a tail behind the leap */ const born = kind < 0.46 ? -0.55 + 1.15 * dice(i, 1) : kind < 0.72 ? 3.9 * dice(i, 1) ** 1.3 : TURNS + 0.25 + 1.1 * dice(i, 1); const age = t - born; const b = s.way(Math.max(0, born)); const a = dice(i, 2) * 6.283; const r = BIG * (0.15 + 0.95 * dice(i, 3)) * (1 + 0.12 * Math.max(0, age)); const size = age > 0 ? (0.011 + 0.085 * dice(i, 4) ** 4) * Math.min(1, age * 12) : 0.0001; const rise = 0.32 + 0.25 * dice(i, 5); m.compose(V(b.x + Math.cos(a) * r + 0.05 * Math.sin(age * 9 + i), Math.min(-0.15, b.y + (kind < 0.72 ? BIG * (0.2 + 0.9 * dice(i, 9)) : -BIG * (0.6 + 0.8 * dice(i, 9))) + rise * Math.max(0, age)), b.z + Math.sin(a) * r + 0.05 * Math.cos(age * 8 + i)), q.identity(), V(size, size * 0.72, size)); s.bubbles.setMatrixAt(i, m); } s.bubbles.instanceMatrix.needsUpdate = true;
    hold(camera, p, BIG, LOOK(t)); const floor = s.spot.y + 0.7; if (camera.position.y < floor) { camera.position.y = floor; camera.updateMatrixWorld(); }
  }} post={(f) => ({ toneCurve: 'aces2', exposure: skyLight(state).exposure * lerp(5.2, 7.6, ease((from + f / 24) / 1.8)), bloomStrength: 0.06, bloomThreshold: 2, grain: 0.012, vignette: 0.12, chromaticAberration: 0 })} />;
}
