/** The everyday cars side by side. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { FilmCanvas, skyLight, type SkyState } from '../../src/three/index.ts';
import { car, type CarKind } from '../../src/three/cars.ts';
import { material } from '../../src/three/materials.ts';
const state: SkyState = { sun: { elevation: 32, azimuth: 150 }, haze: 1.4, clouds: { coverage: 0.12 } };
function Lab({ samples = 48 }: { samples?: number }) {
  return <FilmCanvas samples={samples} bounces={5} photons={0} sky={() => state} setup={(scene, _r, camera) => {
    (['saloon', 'hatch', 'suv', 'van'] as CarKind[]).forEach((k, i) => { const c = car(k); const g = new THREE.Group(); const put = (q: THREE.BufferGeometry, m: THREE.Material, film?: object) => { const x = new THREE.Mesh(q, m); if (film) x.userData.film = film; g.add(x); return x; }; put(c.paint, new THREE.MeshPhysicalMaterial({ color: [0x8c1a16, 0xe8e6e0, 0x1c2f4a, 0x9aa0a4][i], roughness: 0.42, metalness: 0.25, clearcoat: 1, clearcoatRoughness: 0.03 })); put(c.glass, new THREE.MeshPhysicalMaterial({ transmission: 1, roughness: 0.02, color: 0x9fb0ac }), { thin: true }); put(c.dark, new THREE.MeshStandardMaterial({ color: 0xffffff, vertexColors: true, roughness: 0.6 })); put(c.lamp, new THREE.MeshPhysicalMaterial({ color: 0xe8ecee, roughness: 0.08, metalness: 0.6, clearcoat: 1 })); put(c.tail, new THREE.MeshPhysicalMaterial({ color: 0x8a0806, roughness: 0.15, clearcoat: 1 })); for (const w of c.wheels) { put(c.tyre, new THREE.MeshStandardMaterial({ color: 0x17171a, roughness: 0.9 })).position.copy(w); put(c.rim, material('aluminum', { rough: 0.3 })).position.copy(w); } g.position.set(-5.2 + i * 3.4, 0, i % 2 ? -0.4 : 0.4); g.rotation.y = i === 1 ? Math.PI + 0.5 : 0.55; scene.add(g); });
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(400, 400).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x6b6a68, roughness: 0.9 })); scene.add(floor); camera.fov = 30; camera.position.set(1.5, 2.1, 15); camera.lookAt(0, 0.6, 0); camera.near = 0.1; camera.far = 3000; camera.updateProjectionMatrix();
  }} update={() => {}} post={() => ({ toneCurve: 'aces2', exposure: skyLight(state).exposure * 2.8, bloomStrength: 0, bloomThreshold: 2, grain: 0, vignette: 0.05, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="cars" component={Lab} width={1400} height={600} fps={24} durationInFrames={2} defaultProps={{}} />; }
