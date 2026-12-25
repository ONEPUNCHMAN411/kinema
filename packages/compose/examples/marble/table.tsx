/** Dawn in a workshop. A marble rolls over the bench, drops off its edge and falls towards a glass of water. */
import { useMemo } from 'react';
import * as THREE from 'three';
import { useLoaded } from '../../src/index.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { EDGE, R, track } from './drop.ts';
import { block, clamp, dice, hdr, lerp, marble, part, roll, skin, stand, surface, thing, V, type Skin } from './kit.ts';

interface Kit { sky: THREE.Texture; wood: Skin; things: Record<string, THREE.Object3D> }
const path = (t: number) => { const p = track(t); return { at: V(p.x, p.y, p.z), way: p.way }; };
let ball: THREE.Group;
const lean = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.5, 0.2, 1.1));
/** What can be moved in it: the tools, and the small stuff on the bench. */
export interface Room { tools: THREE.Object3D[]; chips: THREE.InstancedMesh; curls: THREE.Object3D[]; sun: THREE.DirectionalLight; /** The morning in the window, and the lit pane of the door. */ day: THREE.Mesh; door?: THREE.MeshStandardMaterial }
export function workshop(scene: THREE.Scene, kit: Kit, o: { door?: boolean } = {}): Room {
  const wood = surface(kit.wood, { clearcoat: 0.12, clearcoatRoughness: 0.45 }); const bench = new THREE.Mesh(block(2.4, 0.045, 0.85, 0.62, 0.004), wood); bench.position.set(EDGE - 1.2, -0.0225, -0.12); scene.add(bench);
  const dark = new THREE.MeshPhysicalMaterial({ color: 0x3a2c22, roughness: 0.8 }); const wall = new THREE.MeshPhysicalMaterial({ color: 0x6b5a4a, roughness: 0.95 });
  // The wall behind, with one tall window of twelve panes that the sun comes through.
  const [wx, wy, ww, wh, wz] = [-0.55, 1.2, 1.7, 1.75, -2.3]; const right = wx + ww / 2; const side = o.door ? [[right + 0.13, 1, 0.26, 4], [right + 0.26 + 0.55, 2.2, 1.1, 1.6], [right + 0.26 + 1.1 + 1.5, 1, 3, 4]] : [[right + 2, 1, 4, 4]];
  // A glazed door beside it, for what stands lower down: a lamp of its own, as large as the panes.
  let lit: THREE.MeshStandardMaterial | undefined; if (o.door) { const [x0, y0] = [right + 0.26, -0.92]; const pane = new THREE.Mesh(new THREE.PlaneGeometry(1.1, 2.32), (lit = new THREE.MeshStandardMaterial({ color: 0, emissive: 0xffbe7c, emissiveIntensity: 3.4 }))); pane.position.set(x0 + 0.55, y0 + 1.16, wz - 0.25); scene.add(pane); for (let i = 0; i <= 3; i++) { const m = new THREE.Mesh(new THREE.BoxGeometry(i % 3 ? 0.03 : 0.09, 2.32, 0.05), dark); m.position.set(x0 + (i / 3) * 1.1, y0 + 1.16, wz); scene.add(m); } for (let i = 0; i <= 5; i++) { const m = new THREE.Mesh(new THREE.BoxGeometry(1.1, i % 5 ? 0.03 : 0.12, 0.05), dark); m.position.set(x0 + 0.55, y0 + (i / 5) * 2.32, wz); scene.add(m); } }
  for (const [x, y, w, h] of [[wx - ww / 2 - 2, 1, 4, 4], ...side as Array<[number, number, number, number]>, [wx, wy + wh / 2 + 1, ww, 2], [wx, wy - wh / 2 - 1, ww, 2]] as Array<[number, number, number, number]>) { const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.14), wall); m.position.set(x, y, wz); scene.add(m); }
  for (let i = 0; i <= 4; i++) { const m = new THREE.Mesh(new THREE.BoxGeometry(i % 4 ? 0.022 : 0.05, wh, 0.05), dark); m.position.set(wx - ww / 2 + (i / 4) * ww, wy, wz); scene.add(m); } for (let i = 0; i <= 3; i++) { const m = new THREE.Mesh(new THREE.BoxGeometry(ww, i % 3 ? 0.022 : 0.05, 0.05), dark); m.position.set(wx, wy - wh / 2 + (i / 3) * wh, wz); scene.add(m); }
  // The morning outside, for the eye only: the sun itself is a lamp behind it.
  const c = document.createElement('canvas'); c.width = 512; c.height = 512; const g = c.getContext('2d')!; const up = g.createLinearGradient(0, 512, 0, 0); up.addColorStop(0, '#5b4634'); up.addColorStop(0.32, '#ffb46a'); up.addColorStop(0.55, '#ffd7a4'); up.addColorStop(1, '#a9c3da'); g.fillStyle = up; g.fillRect(0, 0, 512, 512); g.fillStyle = 'rgba(46,40,30,0.85)'; for (let i = 0; i < 260; i++) { const x = dice(i) * 512; const y = 330 + 120 * dice(i, 1) - 60 * Math.sin(x / 70); g.beginPath(); g.arc(x, y + 90, 14 + 26 * dice(i, 2), 0, 7); g.fill(); }
  const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; const out = new THREE.Mesh(new THREE.PlaneGeometry(5, 4), new THREE.MeshStandardMaterial({ color: 0, emissive: 0xffffff, emissiveMap: t, emissiveIntensity: 5 })); out.position.set(wx, 1.2, wz - 1.2); out.userData.film = { direct: true }; scene.add(out);
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(9, 9).rotateX(-Math.PI / 2), dark); floor.position.y = -0.92; scene.add(floor);
  // Tools that have been used, left where somebody put them down.
  const k = kit.things; const tools = [stand(k.wooden_hammer_01!, -0.2, 0, -0.33, 0.7), stand(k.hand_plane_no4!, -0.62, 0, -0.3, -0.5), stand(k.Lantern_01!, 0.14, 0, -0.43, 0.4), stand(k.vintage_hand_drill!, 0.3, 0, -0.27, 2.2), stand(k.metal_tool_chest!, -1.15, 0, -0.36, 0.25), stand(k.handsaw_wood!, -0.9, 0, 0.02, 0.35)]; scene.add(...tools); const curls: THREE.Object3D[] = [];
  // Curls of wood from the plane, and dust.
  const curl = new THREE.MeshPhysicalMaterial({ map: kit.wood.diffuse, color: 0xffe2b8, roughness: 0.7, side: THREE.DoubleSide }); for (let i = 0; i < 26; i++) { const turns = 1 + 2.2 * dice(i, 1); const r0 = 0.005 + 0.007 * dice(i, 2); const w = 0.008 + 0.012 * dice(i, 3); const pos: number[] = []; const uv: number[] = []; const idx: number[] = []; const n = 70; for (let j = 0; j <= n; j++) { const a = (j / n) * turns * 6.283; const r = r0 * (1 + 0.35 * (j / n) * turns); for (const s of [0, 1]) { pos.push(Math.cos(a) * r, Math.sin(a) * r, (s - 0.5) * w + (j / n) * 0.012 * (dice(i, 4) - 0.5)); uv.push(j / n * 0.2 + dice(i, 5), s * 0.03 + dice(i, 6)); } if (j < n) { const q = j * 2; idx.push(q, q + 1, q + 2, q + 1, q + 3, q + 2); } } const q = new THREE.BufferGeometry(); q.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); q.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2)); q.setIndex(idx); q.computeVertexNormals(); const m = new THREE.Mesh(q, curl); const x = -0.55 + 0.75 * dice(i, 7) ** 1.3; const z = -0.26 + 0.2 * dice(i, 8); m.name = 'curl'; const c = stand(m, x, 0, Math.abs(z) < 0.045 ? z - 0.09 : z, dice(i, 9) * 6.28); curls.push(c); scene.add(c); }
  const chips = new THREE.InstancedMesh(new THREE.BoxGeometry(0.0016, 0.0004, 0.0009), curl, 1400); const m4 = new THREE.Matrix4(); for (let i = 0; i < 1400; i++) { const s = 0.4 + 1.6 * dice(i, 3) ** 3; m4.compose(V(-0.7 + 1.1 * dice(i, 1), 0.0003, -0.34 + 0.42 * dice(i, 2)), new THREE.Quaternion().setFromEuler(new THREE.Euler(0.3 * (dice(i, 5) - 0.5), dice(i, 4) * 6.28, 0.3 * (dice(i, 6) - 0.5))), V(s, s, s)); chips.setMatrixAt(i, m4); } scene.add(chips);
  const sun = new THREE.DirectionalLight(0xffc386, 26); sun.position.set(-1.0, 1.95, -3.1); sun.target.position.set(0, 0, 0); sun.userData.film = { radius: 0.012 }; scene.add(sun, sun.target); return { tools, chips, curls, sun, day: out, door: lit };
}

export function Table({ samples = 48, from = 0 }: { samples?: number; from?: number }) {
  const kit = useLoaded<Kit>('workshop', async () => { const names = ['wooden_hammer_01', 'hand_plane_no4', 'Lantern_01', 'vintage_hand_drill', 'metal_tool_chest', 'handsaw_wood']; const [sky, wood, ...l] = await Promise.all([hdr('workshop'), skin('wood_table_worn', 1, 'wood_table_worn_8k'), ...names.map(thing)]); return { sky, wood, things: Object.fromEntries(names.map((n, i) => [n, l[i]!])) } as Kit; }, []);
  const start = useMemo(() => from, [from]); if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={10} surroundings={kit.sky} strength={0.12} spread={0.0006} photons={786432} setup={(scene, _r, camera) => {
    workshop(scene, kit); ball = marble(R); scene.add(ball); camera.near = 0.004; camera.far = 60;
  }} update={({ camera, frame }) => {
    const t = start + frame / 24; const p = path(t); ball.position.copy(p.at); roll(ball, V(1, 0, 0), p.way, R, lean);
    // Low over the wood, ahead of the marble and drifting back beside it.
    const lead = lerp(0.12, 0.075, part(t, 0, 5)); const seen = Math.min(p.at.x, EDGE + 0.01); camera.position.set(seen + lead, 0.03 + 0.012 * part(t, 1, 6), 0.155 - 0.02 * part(t, 0, 6)); camera.fov = 33; camera.lookAt(seen - 0.012, 0.016, p.at.z - 0.01); camera.updateMatrixWorld();
  }} lens={(f) => { const p = path(start + f / 24); const lead = lerp(0.12, 0.075, part(start + f / 24, 0, 5)); return { aperture: 0.0017, focus: Math.hypot(lead, 0.02, 0.145 - 0.02 * clamp(f / 144)) * 1 + 0 * p.way, glass: { blades: 9, round: 0.8, catEye: 0.4 } }; }}
    post={() => ({ toneCurve: 'aces2', exposure: 1.0, bloomStrength: 0.06, bloomThreshold: 2, grain: 0.012, vignette: 0.14, chromaticAberration: 0 })} />;
}
