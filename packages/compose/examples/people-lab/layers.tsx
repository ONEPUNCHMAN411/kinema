/** Things put into a photograph: only their shadow falls on it. And every layer a traced picture has. */
import type * as React from 'react';
import * as THREE from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { Composition, useLoaded } from '../../src/index.ts';
import { assetUrl } from '../../src/three/studio.ts';
import { FilmCanvas } from '../../src/three/index.ts';
const AbsoluteFill = ({ children }: { children: React.ReactNode }) => <div style={{ position: 'absolute', inset: 0 }}>{children}</div>;
const eye = (c: THREE.PerspectiveCamera, frame: number) => { c.fov = 34; c.position.set(0.6 + frame * 0.05, 1.35, 5.2); c.lookAt(0, 0.62, 0); };
/** A puff that needs no simulation: a ball with a ragged edge. */
function puff() { const n = 48; const smoke = new Uint8Array(n ** 3); const h = (x: number, y: number, z: number) => { let v = 0; for (let o = 0, f = 5, a = 0.5; o < 4; o++, f *= 2, a /= 2) v += a * Math.sin(x * f + 1.7 * Math.sin(y * f + o)) * Math.sin(z * f + 2.3 * Math.sin(x * f * 0.7 + o)); return v; }; for (let z = 0; z < n; z++) for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) { const [a, b, c] = [x, y, z].map((v) => (v + 0.5) / n * 2 - 1) as [number, number, number]; const d = 0.75 - Math.hypot(a, b, c) + 0.35 * h(a, b, c); smoke[(z * n + y) * n + x] = 255 * Math.sqrt(Math.min(1, Math.max(0, d * 3))); } return { version: 1, n: [n, n, n] as [number, number, number], smoke, fire: null, low: new THREE.Vector3(-2, 0.05, -0.8), size: new THREE.Vector3(1.3, 1.3, 1.3), thick: 9, albedo: new THREE.Color(0.95, 0.95, 0.95), glow: 0, hotter: 0, smokeTop: 1, flameTop: 1 }; }
function Shot({ samples = 48, only = false, bend = 0, sky = 'symmetrical_garden_02', clean = 0 }: { samples?: number; only?: boolean; bend?: number; sky?: string; clean?: number | false }) {
  const env = useLoaded(sky, async () => { const t = await new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl(`assets/polyhaven/${sky}/${sky}.hdr`)); t.mapping = THREE.EquirectangularReflectionMapping; return t; }); if (!env) return null; const lens = () => ({ aperture: 0, focus: 5, bend });
  return <AbsoluteFill>
    {only ? null : <AbsoluteFill><FilmCanvas samples={4} clean={false} surroundings={env} lens={lens} setup={() => {}} update={({ camera, baseFrame }) => eye(camera, baseFrame)} /></AbsoluteFill>}
    <AbsoluteFill><FilmCanvas samples={samples} clean={clean} background="none" surroundings={env} lens={lens} setup={(scene) => {
      const floor = new THREE.Mesh(new THREE.PlaneGeometry(14, 14).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x77736a, roughness: 1 })); floor.name = 'floor'; floor.userData.film = { catcher: true }; scene.add(floor);
      const put = (name: string, g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.name = name; o.position.set(x, y, z); scene.add(o); return o; };
      put('gold', new THREE.SphereGeometry(0.5, 96, 64), new THREE.MeshStandardMaterial({ color: 0xffc36b, metalness: 1, roughness: 0.12 }), 0.1, 0.5, 0); put('glass', new THREE.SphereGeometry(0.42, 96, 64), new THREE.MeshPhysicalMaterial({ transmission: 1, ior: 1.5, roughness: 0, thickness: 1, attenuationColor: new THREE.Color(0.7, 0.95, 0.85), attenuationDistance: 1 }), 1.25, 0.42, 0.5);
      put('box', new THREE.BoxGeometry(0.8, 0.8, 0.8), new THREE.MeshPhysicalMaterial({ color: 0xa3231c, roughness: 0.45, clearcoat: 1, clearcoatRoughness: 0.05 }), -0.9, 0.4, 0.75).rotation.y = 0.5; const lamp = put('lamp', new THREE.SphereGeometry(0.09, 32, 24), new THREE.MeshStandardMaterial({ color: 0, emissive: 0xffa050, emissiveIntensity: 40 }), 0.5, 0.09, 1.2); lamp.visible = true;
      const g = puff(); const smoke = new THREE.Object3D(); smoke.name = 'smoke'; smoke.userData.film = { gas: () => g }; scene.add(smoke);
    }} update={({ camera, baseFrame, scene, frame }) => { eye(camera, baseFrame); scene.getObjectByName('box')!.position.x = -0.9 + 0.1 * (frame - baseFrame + baseFrame); }} /></AbsoluteFill>
  </AbsoluteFill>;
}
export default function Root() { return <Composition id="layers" component={Shot} width={960} height={540} fps={24} durationInFrames={8} defaultProps={{}} />; }
