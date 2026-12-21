/** Known scene colours through a tone curve, for comparing the shader with `kin color`: 24 x 12 patches. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { CineCanvas } from '../../src/three/index.ts';

/** Patch colour in linear sRGB: 24 hues by 12 brightnesses, half strongly saturated. */
export function patch(x: number, y: number): [number, number, number] {
  const c = new THREE.Color().setHSL(x / 24, y % 2 ? 1 : 0.55, 0.5, THREE.LinearSRGBColorSpace); const k = 0.02 * 2 ** (y * 0.8);
  return [c.r * k, c.g * k, c.b * k];
}
function Lab({ curve = 'aces2' as 'aces' | 'filmic' | 'agx' | 'aces2', exposure = 1, gain = 1 }) {
  return <CineCanvas samples={1} background="#000" setup={(scene) => {
    const g = new THREE.PlaneGeometry(1, 1);
    for (let y = 0; y < 12; y++) for (let x = 0; x < 24; x++) { const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: new THREE.Color(...patch(x, y)).multiplyScalar(gain) })); m.position.set(x - 11.5, 5.5 - y, 0); scene.add(m); }
  }} update={({ camera }) => { camera.fov = 2 * Math.atan(6 / 20) * 180 / Math.PI; camera.position.set(0, 0, 20); camera.lookAt(0, 0, 0); camera.updateProjectionMatrix(); }}
    post={() => ({ toneCurve: curve, exposure, bloomStrength: 0, grain: 0, vignette: 0, saturation: 1, split: 0, halation: 0, lift: 0, aberration: 0, contrast: 1 })} />;
}
export default function Root() { return <Composition id="view-lab" component={Lab} width={960} height={480} fps={24} durationInFrames={1} defaultProps={{}} />; }
