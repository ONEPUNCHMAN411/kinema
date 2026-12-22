/** Fire and smoke as film shots: a campfire in a forest at night, a fuel explosion on an old airfield.
 *  Bakes: gas-lab/sims (linked as cache). Assets: kin assets pull polyhaven:<id>, see ASSETS. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, gas, simCache, type GasObject, type SimSource } from '../../src/three/index.ts';

export const ASSETS = ['dikhololo_night', 'derelict_airfield_02', 'forest_ground_04', 'bark_brown_02', 'rock_boulder_dry', 'asphalt_02'];
type Shot = 'campfire' | 'blast';
type Scan = Record<'diffuse' | 'normal' | 'roughness' | 'height', THREE.Texture>;
interface Kit { src: SimSource; sky: THREE.Texture; a: Scan; b: Scan; c: Scan }
const pic = async (id: string, kind: string, k: [number, number]) => { const t = await new THREE.TextureLoader().loadAsync(assetUrl(`assets/polyhaven/${id}/${id}_${kind}.jpg`)); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.repeat.set(...k); if (kind === 'diffuse') t.colorSpace = THREE.SRGBColorSpace; return t; };
const scan = async (id: string, k: [number, number]): Promise<Scan> => { const [diffuse, normal, roughness, height] = await Promise.all((['diffuse', 'normal', 'roughness', 'height'] as const).map((x) => pic(id, x, k))); return { diffuse: diffuse!, normal: normal!, roughness: roughness!, height: height! }; };
const stuff = (s: Scan, more: THREE.MeshStandardMaterialParameters = {}) => new THREE.MeshStandardMaterial({ map: s.diffuse, normalMap: s.normal, roughnessMap: s.roughness, roughness: 1, ...more });
/** Real bumps from a height picture. `amount` in metres. */
function raise(g: THREE.BufferGeometry, t: THREE.Texture, amount: number) { const im = t.image as HTMLImageElement; const n = 1024; const c = new OffscreenCanvas(n, n); const x = c.getContext('2d')!; x.drawImage(im, 0, 0, n, n); const px = x.getImageData(0, 0, n, n).data; const [p, q, uv] = [g.attributes.position!, g.attributes.normal!, g.attributes.uv!]; const at = (i: number, j: number) => px[((((n - 1 - j) % n) + n) % n * n + ((i % n) + n) % n) * 4]! / 255; for (let i = 0; i < p.count; i++) { const [a, b] = [uv.getX(i) * t.repeat.x * n - 0.5, uv.getY(i) * t.repeat.y * n - 0.5]; const [s, r] = [Math.floor(a), Math.floor(b)]; const [f, e] = [a - s, b - r]; const h = ((at(s, r) * (1 - f) + at(s + 1, r) * f) * (1 - e) + (at(s, r + 1) * (1 - f) + at(s + 1, r + 1) * f) * e - 0.5) * amount; p.setXYZ(i, p.getX(i) + q.getX(i) * h, p.getY(i) + q.getY(i) * h, p.getZ(i) + q.getZ(i) * h); } g.computeVertexNormals(); return g; }

// Made once in setup and used by every frame after it.
let fire: GasObject;
/** A twenty-foot container: pressed steel walls, frame, doors with locking bars, worn paint. */
function container(color: number, worn: Scan): THREE.Group {
  const [L, H, W] = [6.06, 2.59, 2.44]; const g = new THREE.Group(); const paint = new THREE.MeshPhysicalMaterial({ color, roughness: 0.62, roughnessMap: worn.roughness, normalMap: worn.normal, normalScale: new THREE.Vector2(0.25, 0.25), clearcoat: 0.15, clearcoatRoughness: 0.4 }); const frame = new THREE.MeshPhysicalMaterial({ color: new THREE.Color(color).multiplyScalar(0.75), roughness: 0.55 }); const steel = new THREE.MeshStandardMaterial({ color: 0x8b8d8f, metalness: 1, roughness: 0.45 });
  // Pressed walls: flat bands 7 cm wide, folded 3.6 cm in.
  const wall = (len: number, high: number) => { const n = Math.round(len / 0.28); const p: number[] = []; const uv: number[] = []; const idx: number[] = []; const xs: Array<[number, number]> = []; for (let i = 0; i < n; i++) { const a = -len / 2 + (i * len) / n; const w = len / n; xs.push([a, 0], [a + w * 0.26, 0], [a + w * 0.5, -0.036], [a + w * 0.76, -0.036]); } xs.push([len / 2, 0]); xs.forEach(([x, z], i) => { p.push(x, 0, z, x, high, z); uv.push(x / 2.4, 0, x / 2.4, high / 2.4); if (i) { const q = i * 2; idx.push(q - 2, q, q - 1, q - 1, q, q + 1); } }); const m = new THREE.BufferGeometry(); m.setAttribute('position', new THREE.Float32BufferAttribute(p, 3)); m.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2)); m.setIndex(idx); const f = m.toNonIndexed(); f.computeVertexNormals(); return f; };
  const put = (geo: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number, ry = 0) => { const o = new THREE.Mesh(geo, m); o.position.set(x, y, z); o.rotation.y = ry; g.add(o); return o; }; const bar = (x: number, y: number, z: number, a: number, b: number, c: number, m: THREE.Material = frame) => put(new THREE.BoxGeometry(a, b, c), m, x, y, z);
  put(wall(L - 0.24, H - 0.3), paint, W / 2 - 0.02, 0.17, 0, Math.PI / 2); put(wall(L - 0.24, H - 0.3), paint, -W / 2 + 0.02, 0.17, 0, -Math.PI / 2); put(wall(W - 0.24, H - 0.3), paint, 0, 0.17, -L / 2 + 0.02, Math.PI); bar(0, H - 0.06, 0, W - 0.1, 0.03, L - 0.1, paint);
  for (const x of [-1, 1]) for (const z of [-1, 1]) bar(x * (W / 2 - 0.06), H / 2, z * (L / 2 - 0.06), 0.13, H, 0.13); for (const x of [-1, 1]) for (const y of [0.08, H - 0.07]) bar(x * (W / 2 - 0.04), y, 0, 0.08, 0.15, L - 0.2); for (const z of [-1, 1]) for (const y of [0.08, H - 0.07]) bar(0, y, z * (L / 2 - 0.05), W - 0.2, 0.15, 0.1); for (const x of [-1, 1]) for (const y of [0.06, H - 0.06]) for (const z of [-1, 1]) bar(x * (W / 2 - 0.05), y, z * (L / 2 - 0.05), 0.17, 0.12, 0.17, steel);
  for (const x of [-1, 1]) { bar(x * 0.56, H / 2, L / 2 - 0.05, 1.09, H - 0.32, 0.04, paint); for (const k of [0.3, 0.82]) { const rod = put(new THREE.CylinderGeometry(0.017, 0.017, H - 0.3, 16), steel, x * k, H / 2, L / 2 + 0.01); rod.name = 'rod'; bar(x * k + x * 0.1, 1.15, L / 2 + 0.03, 0.26, 0.035, 0.02, steel); for (const y of [0.4, 1.3, 2.2]) bar(x * k, y, L / 2 + 0.005, 0.09, 0.07, 0.03, frame); } }
  return g;
}

function Lab({ samples = 96, shot = 'campfire' as Shot }: { samples?: number; shot?: Shot }) {
  const night = shot === 'campfire'; const kit = useLoaded<Kit>('scene files', async () => { const [src, sky, a, b, c] = await Promise.all([simCache(`cache/${shot}2`), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl(`assets/polyhaven/${night ? 'dikhololo_night/dikhololo_night' : 'derelict_airfield_02/derelict_airfield_02'}.hdr`)), night ? scan('forest_ground_04', [5, 5]) : scan('asphalt_02', [26, 26]), scan('bark_brown_02', [2, 1]), scan('rock_boulder_dry', [1, 1])]); sky.mapping = THREE.EquirectangularReflectionMapping; return { src, sky, a, b, c }; }, [shot]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={6} photons={0} clamp={20} surroundings={kit.sky} strength={night ? 0.22 : 1} prepare={(f) => fire.prepare(f / 24)} setup={(scene, _r, camera) => {
    fire = gas(kit.src, night ? { smoke: 0x6a6460, thick: 5, glow: 2.2 } : { smoke: 0x5f554d, thick: 9, glow: 4.5 }); scene.add(fire.object); const add = (g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); scene.add(o); return o; };
    if (night) {
      add(raise(new THREE.PlaneGeometry(9, 9, 700, 700).rotateX(-Math.PI / 2), kit.a.height, 0.11), stuff(kit.a), 0, -0.02, 0); const bark = stuff(kit.b); const char = stuff(kit.b, { color: 0x3a302a });
      const log = (r: number, l: number, m: THREE.Material) => { const g = raise(new THREE.CylinderGeometry(r * 0.94, r, l, 160, 160), kit.b.height, r * 0.35); return new THREE.Mesh(g, m); }; for (const [x, y, z, q] of [[0.05, 0.12, 0.02, [0.62, 0, 0.18, 0.76]], [-0.05, 0.12, -0.02, [0.2, 0, 0.66, 0.72]], [-0.02, 0.09, 0.1, [0.05, 0.45, 0.7, 0.55]]] as const) { const o = log(0.038, 0.62, char); o.position.set(x, y, z); o.quaternion.set(q[0], q[1], q[2], q[3]).normalize(); scene.add(o); }
      const seat = log(0.17, 1.7, bark); seat.position.set(-1.15, 0.15, -0.35); seat.rotation.set(Math.PI / 2, 0, 0.45); scene.add(seat); const rock = stuff(kit.c); for (let i = 0; i < 12; i++) { const a = (i / 12) * Math.PI * 2 + 0.2; const s = 0.085 + 0.028 * Math.sin(i * 7.3); const g = new THREE.SphereGeometry(s, 128, 96); const p = g.attributes.position!; for (let k = 0; k < p.count; k++) { const v = new THREE.Vector3().fromBufferAttribute(p, k).divideScalar(s); const w = 1 + 0.16 * Math.sin(v.x * 3.1 + i) * Math.cos(v.y * 2.7 - i * 2) + 0.09 * Math.sin(v.z * 5.3 + i * 3) + 0.05 * Math.sin(v.x * 9 + v.y * 7 + i); p.setXYZ(k, p.getX(k) * w, p.getY(k) * w, p.getZ(k) * w); } g.computeVertexNormals(); const o = add(raise(g, kit.c.height, 0.02), rock, Math.cos(a) * 0.42, 0.045, Math.sin(a) * 0.42); o.scale.set(1.2, 0.75, 1); o.rotation.set(i, i * 2.1, i * 0.7); }
      // Trees at the edge of the light.
      for (const [x, z, r] of [[-1.9, -1.7, 0.15], [1.9, -2.1, 0.19], [0.4, -3.2, 0.14], [3.1, -3.4, 0.2], [-3.4, -3.1, 0.18]] as const) { const o = log(r, 6, stuff({ ...kit.b })); o.position.set(x, 2.8, z); scene.add(o); }
      // Embers under the logs glow on their own.
      const ember = new THREE.MeshStandardMaterial({ color: 0x1a1210, roughness: 1, emissive: new THREE.Color(1, 0.17, 0.02), emissiveIntensity: 5 }); const ash = new THREE.MeshStandardMaterial({ color: 0x46403c, roughness: 1 }); for (let i = 0; i < 90; i++) { const a = i * 2.39996; const r = 0.2 * Math.sqrt(i / 90); const s = 0.012 + 0.012 * Math.abs(Math.sin(i * 3.7)); const o = add(new THREE.IcosahedronGeometry(s, 1), i % 3 === 0 ? ember : ash, Math.cos(a) * r, 0.03 + 0.012 * Math.sin(i), Math.sin(a) * r); o.rotation.set(i, i * 1.3, 0); }
      camera.fov = 34;
    } else {
      add(raise(new THREE.PlaneGeometry(80, 80, 600, 600).rotateX(-Math.PI / 2), kit.a.height, 0.02), stuff(kit.a), 0, 0, 0); for (const [x, z, t, c] of [[-7.4, 2.4, 0.2, 0x7a2f1c], [8.2, -1.5, -0.25, 0x1f4a5e], [-9, -6, 0.1, 0x6d6a5c]] as const) { const o = container(c, kit.c); o.position.set(x, 0.02, z); o.rotation.y = t; scene.add(o); }
      for (let i = 0; i < 260; i++) { const v = (k: number) => { const q = Math.sin(i * 91.7 + k * 37.3) * 43758.5; return q - Math.floor(q); }; const s = 0.02 + 0.07 * v(0) ** 4; const o = add(new THREE.DodecahedronGeometry(s, 0), stuff(kit.a), (v(1) - 0.5) * 24, s * 0.5, (v(2) - 0.35) * 26); o.rotation.set(v(3) * 6, v(4) * 6, 0); }
      const sun = new THREE.DirectionalLight(0xfff0d8, 6); sun.position.set(-14, 16, 12); scene.add(sun); camera.fov = 40;
    }
    camera.near = 0.05; camera.far = 500;
  }} update={({ camera, frame }) => { if (night) { camera.position.set(0.8 - frame * 0.004, 0.62, 2.05); camera.lookAt(-0.02, 0.44, 0); } else { camera.position.set(8, 1.7, 24); camera.lookAt(0, 5.2, 0); } camera.updateMatrixWorld(); fire.set(frame / 24); }}
    lens={() => (night ? { aperture: 0.012, focus: 2.15 } : { aperture: 0.01, focus: 24 })} post={() => ({ toneCurve: 'aces2', exposure: night ? 3 : 1, bloomStrength: night ? 0.1 : 0.05, bloomThreshold: 2, grain: 0.012, vignette: 0.1, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="fire-film" component={Lab} width={1280} height={720} fps={24} durationInFrames={42} defaultProps={{}} />; }
