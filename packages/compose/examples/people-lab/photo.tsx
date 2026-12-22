/** A place made from photographs, seen from where one of them was taken or from somewhere new. */
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas, type SkyState } from '../../src/three/index.ts';
interface Cams { fov: number; frames: Array<[number, number[], number[]] | null> }
const sky: SkyState = { sun: { elevation: 45, azimuth: 200 }, haze: 1.5, clouds: { coverage: 0.3 } };
function Lab({ name = 'sb-place', at = 0, samples = 32, lift = [0, 0, 0], plain = true, look }: { name?: string; at?: number; samples?: number; lift?: [number, number, number]; plain?: boolean; look?: [number, number, number] }) {
  const kit = useLoaded(name, async () => { const [g, c] = await Promise.all([new GLTFLoader().loadAsync(assetUrl(`photos/${name}/place.glb`)), fetch(assetUrl(`photos/${name}/cameras.json`)).then((r) => r.json() as Promise<Cams>)]); return { g, c }; }, []); if (!kit) return null;
  return <FilmCanvas samples={samples} bounces={plain ? 1 : 3} photons={0} {...(plain ? { background: '#8fa4b8' } : { sky: () => sky })} meter={plain ? undefined : 1} setup={(scene, _r, camera) => {
    kit.g.scene.traverse((o) => { const m = o as THREE.Mesh; if (!m.isMesh) return; const s = m.material as THREE.MeshStandardMaterial; s.side = THREE.DoubleSide; if (plain) m.material = new THREE.MeshBasicMaterial({ map: s.map, side: THREE.DoubleSide }); }); scene.add(kit.g.scene); const f = kit.c.frames[at]!; camera.fov = kit.c.fov; camera.position.fromArray(f[1] as never).add(new THREE.Vector3(...lift)); if (look) camera.lookAt(...look); else camera.quaternion.fromArray(f[2] as never); camera.near = 0.05; camera.far = 2000; camera.updateProjectionMatrix();
  }} update={() => {}} post={() => ({ toneCurve: 'agx', exposure: 1, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 }) as never} />;
}
export default function Root() { return <Composition id="photo" component={Lab} width={1200} height={900} fps={24} durationInFrames={2} defaultProps={{}} />; }
