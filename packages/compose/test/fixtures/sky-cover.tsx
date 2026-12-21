import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas } from '../../src/three/index.ts';

function Cards() {
  return <CineCanvas samples={1} background="#000" sky={() => ({ sun: { elevation: 40, azimuth: 180 } })} skyQuality={{ air: 12 }} setup={(scene) => {
    const card = (x: number, m: THREE.MeshBasicMaterialParameters) => { const c = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), new THREE.MeshBasicMaterial({ transparent: true, depthWrite: false, ...m })); c.position.set(x, 4, -8); scene.add(c); };
    card(-1.5, { color: 0x000000, opacity: 1 }); card(0, { color: 0x000000, opacity: 0.5 }); card(1.5, { color: 0x666666, blending: THREE.AdditiveBlending });
  }} update={({ camera }) => { camera.fov = 2 * Math.atan(1.6875 / 8) * 180 / Math.PI; camera.position.set(0, 4, 0); camera.lookAt(0, 4, -8); camera.updateProjectionMatrix(); }}
    post={() => ({ exposure: 1, bloomStrength: 0, grain: 0, vignette: 0 })} />;
}
export default function Root() { return <Composition id="sky-cover" component={Cards} width={320} height={180} fps={24} durationInFrames={1} defaultProps={{}} />; }
