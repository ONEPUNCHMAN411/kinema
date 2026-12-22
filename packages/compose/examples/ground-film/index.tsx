/** Ground shots for the film renderer: a sandcastle hit by a steel ball, a ball ploughing snow, a jelly on a plate.
 *  Bake first: kin sim run sims/<name>.json --out cache/<name>. Assets: kin assets pull polyhaven:<id>, see ASSETS. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, grains, simCache, softBody, type GrainObject, type SimSource, type SoftObject } from '../../src/three/index.ts';

export const ASSETS = ['secluded_beach', 'snowy_field', 'photo_studio_loft_hall', 'wood_table_worn', 'coast_sand_01'];
type Shot = 'sand' | 'snow' | 'jelly';
interface Kit { src: SimSource; sky: THREE.Texture; wood: THREE.Texture[] | null; ground: THREE.Texture[] | null }
const KEYS: Record<string, Array<[number, number, number, number]>> = { sand: [[0, 0.16, 0.62, 0.17], [0.2, 0.128, 0.36, 0.138], [0.28, 0.112, 0.2, 0.122], [0.36, 0.1, 0.115, 0.11], [0.5, 0.095, 0.085, 0.105], [2, 0.095, 0.085, 0.105]], snow: [[0, -0.85, 0.3, 0], [0.12, -0.5, 0.2, 0], [0.3, -0.1, 0.155, 0], [0.6, 0.22, 0.135, 0.01], [0.95, 0.34, 0.125, 0.015], [3, 0.35, 0.125, 0.015]] };
const along = (k: Array<[number, number, number, number]>, t: number) => { let i = 0; while (i < k.length - 2 && k[i + 1]![0] < t) i++; const [a, b] = [k[i]!, k[i + 1]!]; const f = Math.min(1, Math.max(0, (t - a[0]) / (b[0] - a[0]))); return new THREE.Vector3(a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, a[3] + (b[3] - a[3]) * f); };

let thing: GrainObject | SoftObject; let ball: THREE.Mesh | null = null; let skin: SoftObject | null = null;
function Lab({ samples = 96, shot = 'sand' as Shot }: { samples?: number; shot?: Shot }) {
  const kit = useLoaded<Kit>('scene files', async () => {
    const id = shot === 'jelly' ? 'photo_studio_loft_hall' : ASSETS[shot === 'sand' ? 0 : 1]!; const pic = (id2: string) => async (k: string) => { const t = await new THREE.TextureLoader().loadAsync(assetUrl(`assets/polyhaven/${id2}/${id2}_${k}.jpg`)); t.wrapS = t.wrapT = THREE.RepeatWrapping; if (k === 'diffuse') t.colorSpace = THREE.SRGBColorSpace; return t; };
    const [src, sky, wood, ground] = await Promise.all([simCache(`cache/${shot}`), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl(`assets/polyhaven/${id}/${id}.hdr`)), shot !== 'snow' ? Promise.all(['diffuse', 'normal', 'roughness'].map(pic('wood_table_worn'))) : null, shot === 'sand' ? Promise.all(['diffuse', 'normal', 'roughness'].map(pic('coast_sand_01'))) : null]); sky.mapping = THREE.EquirectangularReflectionMapping; return { src, sky, wood, ground };
  }, [shot]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} shutter={shot === 'jelly' ? 180 : 90} bounces={shot === 'snow' ? 12 : 8} photons={shot === 'jelly' ? undefined : 0} surroundings={kit.sky} prepare={(f) => thing.prepare(f / 24)} setup={(scene, _r, camera) => {
    const sun = new THREE.DirectionalLight(0xfff0dc, shot === 'jelly' ? 5 : 7); sun.position.set(-3, shot === 'snow' ? 1.7 : 2.6, shot === 'jelly' ? -2 : 1.2); sun.userData.film = { radius: shot === 'jelly' ? 0.025 : 0.006 }; scene.add(sun); const add = (g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); scene.add(o); return o; };
    if (shot === 'jelly') {
      thing = softBody(kit.src, 'body0', new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 0.05, roughness: 0.03, ior: 1.36, color: 0xffffff, attenuationColor: new THREE.Color(0.86, 0.07, 0.09), attenuationDistance: 0.014 })); (thing.object.userData.film as { scatter: number }).scatter = 14; (thing.object.userData.film as { milk: THREE.Color }).milk = new THREE.Color(0.995, 0.9, 0.9); const w = kit.wood!; add(new THREE.PlaneGeometry(1.3, 1.3).rotateX(-Math.PI / 2), new THREE.MeshPhysicalMaterial({ map: w[0]!, normalMap: w[1]!, roughnessMap: w[2]!, roughness: 0.9, clearcoat: 0.25, clearcoatRoughness: 0.35 }), 0, -0.0085, 0);
      const plate = [[0, -0.002], [0.05, -0.002], [0.072, -0.0005], [0.094, 0.0075], [0.0955, 0.0085], [0.0945, 0.0095], [0.071, 0.0013], [0.05, 0], [0, 0]].map(([x, y]) => new THREE.Vector2(x, y)); const china = new THREE.MeshPhysicalMaterial({ color: 0xf4f1ec, roughness: 0.2, clearcoat: 0.7, clearcoatRoughness: 0.04, side: THREE.DoubleSide }); add(new THREE.LatheGeometry(plate, 256), china, 0, 0, 0); add(new THREE.CylinderGeometry(0.045, 0.043, 0.0065, 96), china, 0, -0.0052, 0); camera.fov = 24;
    } else {
      const sand = shot === 'sand'; thing = grains(kit.src, sand ? { material: new THREE.MeshStandardMaterial({ color: 0xd2b180, roughness: 0.75 }), size: 0.0022, many: 10, tones: 0.55 } : { material: new THREE.MeshStandardMaterial({ color: 0xf8fafd, roughness: 0.85 }), size: 0.0019, many: 14, tones: 0.04 });
      if (!sand) { skin = softBody(kit.src, 'snow', new THREE.MeshStandardMaterial({ color: 0xf6f8fc, roughness: 0.9 })); scene.add(skin.object); }
      ball = add(new THREE.SphereGeometry(sand ? 0.045 : 0.11, 128, 96), sand ? new THREE.MeshStandardMaterial({ color: 0xc8ccd0, metalness: 1, roughness: 0.12 }) : new THREE.MeshPhysicalMaterial({ color: 0xb3261a, roughness: 0.35, clearcoat: 1, clearcoatRoughness: 0.08 }), 0, 0, 0);
      if (sand) {
        // A sand table: planed boards around the sand, on a beach.
        const w = kit.wood!; const board = new THREE.MeshStandardMaterial({ map: w[0]!, normalMap: w[1]!, roughnessMap: w[2]!, roughness: 1 }); for (const k of [-1, 1]) { add(new THREE.BoxGeometry(0.72, 0.082, 0.022), board, 0, 0.034, k * 0.351); add(new THREE.BoxGeometry(0.022, 0.082, 0.68), board, k * 0.351, 0.034, 0); } add(new THREE.BoxGeometry(0.7, 0.012, 0.7), board, 0, -0.007, 0);
        const beach = kit.ground!; for (const t of beach) { t.repeat.set(9, 9); t.needsUpdate = true; } add(new THREE.PlaneGeometry(14, 14).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ map: beach[0]!, normalMap: beach[1]!, roughnessMap: beach[2]!, roughness: 1 }), 0, -0.013, 0);
      } else {
        // The field goes on around what was simulated, a little uneven as fallen snow is.
        const high = (x: number, z: number) => { const edge = Math.min(1, Math.hypot(Math.max(0, Math.abs(x) - 0.6), Math.max(0, Math.abs(z) - 0.35)) / 0.35); return 0.133 + edge * (0.02 * Math.sin(x * 2.1 + z * 1.3 + 1) + 0.012 * Math.sin(z * 4.7 - x * 1.9) + 0.005 * Math.sin(x * 11.3 + z * 3.1) * Math.sin(z * 9.7 - 1)); };
        // Lines close together near the middle, wide apart far away, and exactly along the edge of the simulated piece.
        const cuts = (half: number) => { const l: number[] = []; for (let v = 0; v < 26; v += 0.012 + v * v * 0.012) l.push(half + v); return [...l.map((v) => -v).reverse(), ...Array.from({ length: Math.round(half / 0.01) * 2 - 1 }, (_, i) => -half + ((i + 1) * half) / Math.round(half / 0.01)), ...l]; }; const [xs, zs] = [cuts(0.597), cuts(0.347)]; const pos: number[] = []; const idx: number[] = []; for (const z of zs) for (const x of xs) pos.push(x, high(x, z), z); for (let j = 0; j + 1 < zs.length; j++) for (let i = 0; i + 1 < xs.length; i++) { if (Math.abs(xs[i]! + xs[i + 1]!) / 2 < 0.597 && Math.abs(zs[j]! + zs[j + 1]!) / 2 < 0.347) continue; const q = j * xs.length + i; idx.push(q, q + xs.length, q + 1, q + 1, q + xs.length, q + xs.length + 1); }
        const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setIndex(idx); g.computeVertexNormals(); add(g, new THREE.MeshStandardMaterial({ color: 0xf6f8fc, roughness: 0.9 }), 0, 0, 0);
        // The same crystals lie on the field, fewer further off.
        const rnd = (i: number) => { const v = Math.sin(i * 12.9898 + 4.1) * 43758.5453; return v - Math.floor(v); }; const c: number[] = []; const r: number[] = []; for (let i = 0; i < 2_400_000; i++) { const far = rnd(i * 3) ** 2 * 1.7; const a = rnd(i * 3 + 1) * Math.PI * 2; const x = Math.cos(a) * (0.45 + far); const z = Math.sin(a) * (0.3 + far); if (Math.abs(x) < 0.6 && Math.abs(z) < 0.35) continue; c.push(x, high(x, z) + 0.0016 * (rnd(i * 3 + 2) - 0.35), z); r.push(0.00095 * (0.6 + 0.8 * rnd(i * 3 + 7) ** 2)); } const crystals = add(new THREE.BufferGeometry(), new THREE.MeshStandardMaterial({ color: 0xf8fafd, roughness: 0.85 }), 0, 0, 0); const [centres, radii] = [Float32Array.from(c), Float32Array.from(r)]; const speeds = new Float32Array(centres.length); crystals.userData.film = { balls: () => ({ centres, radii, speeds, tones: 0.04, version: 1 }) };
      }
      camera.fov = sand ? 27 : 30;
    }
    scene.add(thing.object); camera.near = 0.01; camera.far = 300;
  }} update={({ camera, frame }) => { const t = frame / 24; if (shot === 'sand') { camera.position.set(0.42, 0.24, 1.0); camera.lookAt(0.01, 0.115, 0); } else if (shot === 'snow') { camera.position.set(0.62, 0.32, 0.72); camera.lookAt(-0.02, 0.14, -0.02); } else { camera.position.set(0.12, 0.12, 0.3); camera.lookAt(0, 0.026, 0); } camera.updateMatrixWorld(); if (ball && KEYS[shot]) ball.position.copy(along(KEYS[shot]!, t)); thing.set(t); skin?.set(t); }}
    lens={() => (shot === 'jelly' ? { aperture: 0.0026, focus: 0.33 } : { aperture: 0.0035, focus: shot === 'sand' ? 1.05 : 0.88 })} post={() => ({ toneCurve: 'aces2', exposure: shot === 'snow' ? 0.95 : 1, bloomStrength: 0.05, bloomThreshold: 2, grain: 0.012, vignette: 0.1, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="ground-film" component={Lab} width={1280} height={720} fps={24} durationInFrames={48} defaultProps={{}} />; }
