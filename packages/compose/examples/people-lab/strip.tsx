/** One person at several moments of a movement, side by side: to judge motion in one picture. */
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
import { readHuman } from '../../src/three/human.ts';
import { legOf, readBvh, type Motion } from '../../src/three/motion.ts';
import { follow, readMotions, route } from '../../src/three/library.ts';
import { soften } from '../../src/three/soft.ts';
import { fall, weigh } from '../../src/three/ragdoll.ts';

interface Props { who?: string; samples?: number; kind?: string; times?: number[]; gap?: number; turn?: number; spot?: boolean; style?: string; file?: string; push?: number[]; high?: number; soft?: boolean; wind?: number[] }
function Lab({ who = 'man', samples = 16, kind = 'fall', times = [0, 0.25, 0.5, 0.75, 1, 2], gap = 1.05, turn = 0.9, spot = true, style = 'Neutral', file = 'walks', push = [0, 0, -70], high = 1, soft = false, wind = [0, 0, 0] }: Props) {
  const kit = useLoaded('people', async () => { const [g, sky, bytes, text] = await Promise.all([new GLTFLoader().loadAsync(assetUrl(`people/${who}.glb`)), new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl('assets/polyhaven/photo_studio_loft_hall/photo_studio_loft_hall.hdr')), kind === 'walk' ? fetch(assetUrl(`people/${file}.motion`)).then((r) => r.arrayBuffer()) : null, kind === 'bvh' ? fetch(assetUrl(`people/${file}.bvh`)).then((r) => r.text()) : null]); sky.mapping = THREE.EquirectangularReflectionMapping; return { g, sky, bytes, text }; }, [who, kind, file]);
  if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={4} surroundings={kit.sky} strength={0.9} setup={(scene, _r, camera) => {
    const first = readHuman(kit.g as never); const V = (a: number[]) => new THREE.Vector3(a[0], a[1], a[2]); let m: Motion; if (kind === 'walk') m = weigh(follow(readMotions(kit.bytes!), route([[0, 0], [0, 3], [2.5, 5], [6, 5]], /Run|Rushed/.test(style) ? 2.6 : 1.3), { leg: legOf(first), style }), first, { loose: 0.4 }); else if (kind === 'bvh') m = readBvh(kit.text!, file, { fps: 60 }); else m = fall(first, { seconds: 3, hit: { bone: 'upperChest', push: V(push) } });
    times.forEach((t, i) => { const h = i ? readHuman(kit.g as never) : first; const root = new THREE.Group(); root.add(h.root); scene.add(root); m.pose(h, t); h.settle(); if (soft) { const s = soften(h, m, { from: Math.max(0, t - 1.2), to: t, wind: V(wind) }); m.pose(h, t); h.settle(); s.pose(t); console.info(`legs soft ${JSON.stringify(s.about)}`); } const p = h.bone.get('hips')!.position; h.root.rotation.y = 0; root.rotation.y = turn; const c = new THREE.Vector3(spot ? -p.x : 0, 0, spot ? -p.z : 0); h.root.position.copy(c); root.position.x = (i - (times.length - 1) / 2) * gap; });
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(40, 30).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x8b867e, roughness: 0.85 })); scene.add(floor); const wall = new THREE.Mesh(new THREE.PlaneGeometry(40, 12), new THREE.MeshStandardMaterial({ color: 0x9b9a95, roughness: 0.95 })); wall.position.set(0, 6, -4); scene.add(wall); const key = new THREE.DirectionalLight(0xfff0dc, 2.2); key.position.set(3, 5, 4); key.userData.film = { radius: 0.08 }; scene.add(key);
    const wide = times.length * gap; camera.fov = 14; const far = (wide / 2 + 0.1) / Math.tan((7 * Math.PI) / 180) / 3; camera.position.set(0, 1.5 * high, far); camera.lookAt(0, 0.92 * high, 0); camera.near = 0.1; camera.far = 90; camera.updateProjectionMatrix();
  }} update={() => {}} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="strip" component={Lab} width={1680} height={560} fps={24} durationInFrames={2} defaultProps={{}} />; }
