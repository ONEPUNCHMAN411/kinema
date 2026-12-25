/**
 * The journey begins. Dawn in a workshop; something passes outside, the bench shakes, and a marble that lay still is off. Over the edge we go with
 * it, time runs out like honey, and it goes into a glass of water. One shot.
 */
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas, liquid, simCache, type LiquidObject, type SimSource } from '../../src/three/index.ts';
import { OVER, world } from './clock.ts';
import { EARLY, GLASS, HITS, R, track, WAKES } from './drop.ts';
import { shipCubes } from './fleet.tsx';
import { clamp, dice, ease, hdr, lerp, marble, part, roll, skin, stand, thing, V, type Skin } from './kit.ts';
import { audit, hold, JOINS, reach, views } from './rig.ts';
import { workshop, type Room } from './table.tsx';

interface Kit { sky: THREE.Texture; wood: Skin; things: Record<string, THREE.Object3D>; src: SimSource }
const baked = (t: number) => world(t) - HITS + EARLY;
/** How hard the bench shakes: it comes, is worst as the thing goes over, and does not quite stop. */
const shake = (t: number) => part(t, 0.7, 1.7) * (1 - 0.72 * part(t, 2.5, 4.2)) * (0.75 + 0.25 * Math.sin(t * 7.3) * Math.sin(t * 3.1));
const LOOK = views([
  { t: 0, x: -0.42, y: -0.56, size: 0.15, az: 0.42, el: 0.045, fov: 40, roll: 0 }, { t: 2.1, x: -0.34, y: -0.5, size: 0.175, az: 0.46, el: 0.055, fov: 39 }, { t: 4.4, x: -0.12, y: -0.24, size: 0.235, az: 0.56, el: 0.13, fov: 34 }, { t: 6.1, x: 0, y: -0.04, size: 0.25, az: 0.5, el: 0.27 },
  { t: 6.95, x: 0.02, y: 0.12, size: 0.17, az: 0.3, el: 0.24, fov: 31 }, { t: 7.7, x: 0, y: 0.16, size: 0.15, az: -0.12, el: 0.06, fov: 28 }, { t: 9.0, x: 0, y: 0.1, size: 0.2, az: -0.3, el: 0.02, fov: 24 }, { t: OVER, ...JOINS.glass, az: -0.26, el: 0, fov: 22, roll: 0 },
]);
let water: LiquidObject; let ball: THREE.Group; let room: Room; let loose: THREE.Object3D[] = []; let home: THREE.Matrix4[] = []; let rest: Float32Array; let red: THREE.PointLight; let thingGoing: THREE.Group; let away = 0.2; let open = 0.0016; const lean = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.5, 0.2, 1.1));
export function Bench({ samples = 48, from = 0, check = false }: { samples?: number; from?: number; check?: boolean }) {
  const kit = useLoaded<Kit>('bench', async () => { const names = ['wooden_hammer_01', 'hand_plane_no4', 'Lantern_01', 'vintage_hand_drill', 'metal_tool_chest', 'handsaw_wood', 'wooden_stool_01']; const [sky, wood, src, ...l] = await Promise.all([hdr('workshop'), skin('wood_table_worn', 1, 'wood_table_worn_8k'), simCache('cache/glass'), ...names.map(thing)]); return { sky, wood, src, things: Object.fromEntries(names.map((n, i) => [n, l[i]!])) } as Kit; }, []);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={12} surroundings={kit.sky} strength={0.16} spread={0.0007} photons={786432} shutter={150} prepare={(f) => water.prepare(Math.max(0, baked(from + f / 24)))} setup={(scene, _r, camera) => {
    room = workshop(scene, kit, { door: true }); loose = [...room.tools, ...room.curls]; home = loose.map((o) => { o.updateMatrix(); return o.matrix.clone(); }); rest = (room.chips.instanceMatrix.array as Float32Array).slice(); const g = new THREE.Group(); g.position.set(GLASS.x, GLASS.y, GLASS.z); scene.add(g); water = liquid(kit.src, { color: 0xeaf6f4, clear: 1.6, grain: 0.0006 }); g.add(water.object);
    const [r, w, h] = [GLASS.r, GLASS.wall, GLASS.high]; const e = w / 2; const pts = [[0, 0], [r - 0.004, 0], [r - 0.0012, 0.0008], [r, 0.004], [r, h - e]]; for (let i = 1; i <= 8; i++) { const a = (i / 8) * Math.PI; pts.push([r - e + Math.cos(a) * e, h - e + Math.sin(a) * e]); } pts.push([r - w, w + 0.004], [r - w - 0.0012, w + 0.001], [r - w - 0.004, w], [0, w]);
    const glass = new THREE.Mesh(new THREE.LatheGeometry(pts.map(([x, y]) => new THREE.Vector2(x, y)), 256), new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 0.004, roughness: 0, ior: 1.52, attenuationColor: new THREE.Color(0.9, 0.97, 0.95), attenuationDistance: 0.08 })); glass.name = 'glass'; g.add(glass); const stool = kit.things.wooden_stool_01!; const b = new THREE.Box3().setFromObject(stool); scene.add(stand(stool, GLASS.x, GLASS.y - (b.max.y - b.min.y), GLASS.z, 0.6));
    // What passes outside: something dark with red eyes, and the red light it drags over the tools.
    const cubes = shipCubes(0, 3); const k = 0.045; const box = new THREE.BoxGeometry(k / 3, k / 3, k / 3); const dark = new THREE.InstancedMesh(box, new THREE.MeshStandardMaterial({ color: 0x0b0c0e, roughness: 0.7 }), cubes.length); const hot = new THREE.InstancedMesh(box, new THREE.MeshStandardMaterial({ color: 0, emissive: 0xff2408, emissiveIntensity: 40 }), cubes.length); const m = new THREE.Matrix4(); let [i, j] = [0, 0]; for (const c of cubes) { m.makeTranslation(c.at.x * k, c.at.y * k, c.at.z * k); if (c.glow) hot.setMatrixAt(j++, m); else dark.setMatrixAt(i++, m); } dark.count = i; hot.count = j; thingGoing = new THREE.Group(); thingGoing.name = 'what passes'; thingGoing.add(dark, hot); scene.add(thingGoing);
    red = new THREE.PointLight(0xff2a10, 0, 0, 2); red.userData.film = { radius: 0.12 }; scene.add(red); ball = marble(R); scene.add(ball); camera.near = 0.004; camera.far = 60;
    if (check) audit(scene, { from: 0, to: OVER, skip: [ball, red, water.object, room.chips, thingGoing], slack: 0.0006, above: -10, pose: (t) => { const p = track(world(t)); return { at: V(p.x, p.y + 0.0004, p.z), r: R }; } });
  }} update={({ camera, frame }) => {
    const t = from + frame / 24; const w = world(t); const q = Math.max(0, baked(t)); water.set(q, Math.max(0.004, (world(t + 0.02) - world(t - 0.02)) / 0.04)); const p = track(w); const a = shake(Math.min(w, 6.2));
    // The marble trembles before it goes.
    const shy = a * 0.00035 * (1 - part(w, WAKES, WAKES + 1.2)); ball.position.set(p.x + shy * Math.sin(w * 131), p.y + Math.abs(shy * Math.sin(w * 97)) * 0.6, p.z + shy * Math.sin(w * 113)); roll(ball, V(1, 0, 0), p.way + shy * 4 * Math.sin(w * 131), R, lean);
    // Everything loose rattles, each thing at its own pitch, and the shavings hop.
    loose.forEach((o, i) => { const f = 61 + 17 * dice(i, 1); const s = a * (0.0007 + 0.0006 * dice(i, 2)); const turn = new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(s * 5 * Math.sin(w * f + i), 0, s * 6 * Math.sin(w * f * 0.83 + 2 * i))); const at = new THREE.Vector3().setFromMatrixPosition(home[i]!); o.matrixAutoUpdate = false; o.matrix.makeTranslation(at.x, at.y + s * Math.abs(Math.sin(w * f)), at.z).multiply(turn).multiply(new THREE.Matrix4().makeTranslation(-at.x, -at.y, -at.z)).multiply(home[i]!); o.matrixWorldNeedsUpdate = true; });
    { const l = room.chips.instanceMatrix.array as Float32Array; for (let i = 0; i < room.chips.count; i++) { const f = 34 + 30 * dice(i, 7); l[i * 16 + 13] = rest[i * 16 + 13]! + a * (0.0006 + 0.0022 * dice(i, 8) ** 3) * Math.abs(Math.sin(w * f + i)); } room.chips.instanceMatrix.needsUpdate = true; }
    const go = clamp((w - 0.7) / 2.7); const x = lerp(-3.1, 1.9, go); red.position.set(x, 1.75 + 0.2 * Math.sin(go * 3), -2.62); red.intensity = 150 * Math.sin(Math.PI * go) ** 1.5; thingGoing.position.set(x * 0.9 - 0.2, 0.92 + 0.1 * Math.sin(go * 5), -3.2); thingGoing.rotation.set(0.2, 0.3, 0.1 * Math.sin(w * 2)); thingGoing.visible = go > 0.01 && go < 0.99;
    // At the end the light of the morning goes over into the light of deep water.
    const deep = ease((t - OVER + 1.5) / 1.5); room.sun.intensity = 26 * (1 - 0.75 * deep); const day = room.day.material as THREE.MeshStandardMaterial; day.emissive.setRGB(1 - 0.93 * deep, 1 - 0.55 * deep, 1 - 0.42 * deep); day.emissiveIntensity = 5 * (1 - 0.55 * deep); if (room.door) { room.door.emissive.setHex(0xffbe7c).lerp(new THREE.Color(0.03, 0.34, 0.42), deep); room.door.emissiveIntensity = 3.4 * (1 - 0.55 * deep); } open = lerp(0.0016, 0.0085, deep);
    const v = LOOK(t); const jar = 0.004 * a; v.x += jar * Math.sin(w * 47); v.y += jar * Math.sin(w * 59); away = hold(camera, V(p.x, p.y, p.z), R, v);
  }} lens={() => ({ aperture: open, focus: away - R * 0.4, glass: { blades: 9, round: 0.8, catEye: 0.4 } })} post={(f) => ({ toneCurve: 'aces2', exposure: lerp(1.0, 1.5, ease((from + f / 24 - 6.2) / 1.6)), bloomStrength: 0.06, bloomThreshold: 2, grain: 0.012, vignette: 0.13, chromaticAberration: 0 })} />;
}
void reach;
