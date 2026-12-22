/** Fire and smoke test scenes: a campfire at night, a fuel explosion by day, steam in wind. Bake them first with
 *  `kin sim run sims/<name>.json --out cache/<name>`. The `live` shot is worked out in the page. */
import * as THREE from 'three';
import { useEffect, useMemo, useState } from 'react';
import { asFailure, Composition, continueRender, delayRender, failRender } from '../../src/index.ts';
import { CineCanvas, gas, simCache, simLive, skyLight, softShadow, type GasLook, type GasObject, type SimSource, type SkyState } from '../../src/three/index.ts';

type Shot = 'fire-fast' | 'campfire' | 'blast' | 'chimney' | 'live';
const DAY: SkyState = { sun: { elevation: 32, azimuth: 215 }, haze: 1.6, clouds: { coverage: 0.25 } };
const SHOTS: Record<Shot, { look: GasLook; eye: [number, number, number]; at: [number, number, number]; fov: number; day: boolean; ex: number }> = {
  campfire: { look: { smoke: 0x55504c, thick: 6, glow: 1.8, light: 3, sky: 0x223048, skyIntensity: 0.2 }, eye: [0.9, 0.85, 2.7], at: [0, 0.62, 0], fov: 36, day: false, ex: 1 },
  'fire-fast': { look: { smoke: 0x55504c, thick: 6, glow: 1.8, light: 3, sky: 0x223048, skyIntensity: 0.2 }, eye: [0.9, 0.85, 2.7], at: [0, 0.62, 0], fov: 36, day: false, ex: 1 },
  blast: { look: { smoke: 0x4a423c, thick: 9, glow: 0.3, light: 1.5 }, eye: [9, 2.2, 27], at: [0, 6.4, 0], fov: 42, day: true, ex: 1 },
  chimney: { look: { smoke: 0xf2f2f2, thick: 16 }, eye: [3, 1.8, 13], at: [3.6, 3.9, 0], fov: 40, day: true, ex: 1 },
  live: { look: { smoke: 0x55504c, thick: 6, glow: 1.8, light: 3, sky: 0x223048, skyIntensity: 0.2 }, eye: [0.9, 0.85, 2.7], at: [0, 0.62, 0], fov: 36, day: false, ex: 1 },
};

function Lab({ shot = 'campfire' as Shot }: { shot?: Shot }) {
  const s = SHOTS[shot]; const [src, setSrc] = useState<SimSource | null>(null); const held = useMemo(() => delayRender('simulation'), []);
  useEffect(() => {
    const spec = { kind: 'gas', fps: 24, seconds: 2, warm: 0.8, low: [-0.6, 0, -0.6], size: [1.2, 2.4, 1.2], cell: 0.05, detail: 2, sources: [{ shape: { form: { cylinder: { r: 0.2, half: 0.06 } }, at: [0, 0.08, 0] }, fuel: 0.9, uneven: 0.9, patch: 0.15 }] };
    (shot === 'live' ? simLive(spec) : simCache(`cache/${shot}`)).then(setSrc).catch((e: unknown) => failRender(held, asFailure(e)));
  }, [shot, held]);
  if (!src) return null; let fire: GasObject; const l = skyLight(DAY);
  return <CineCanvas samples={16} background={s.day ? '#000' : '#05070c'} sky={s.day ? () => DAY : undefined} prepare={async (f) => { await fire.prepare(f / 24); continueRender(held); }} setup={(scene, renderer, camera) => {
    renderer.shadowMap.enabled = true; const day = s.day; const sun = l.sun.clone().multiplyScalar(l.sunIntensity);
    fire = gas(src, { ...s.look, ...(day ? { sun: { direction: l.direction.toArray() as [number, number, number], color: sun, intensity: 1 }, sky: l.sky, skyIntensity: l.skyIntensity * 1.4 } : {}) }); scene.add(fire.object); scene.userData.fire = fire; camera.fov = s.fov; camera.near = 0.05; camera.far = 4000; camera.updateProjectionMatrix();
    const big = shot === 'blast' ? 14 : shot === 'chimney' ? 12 : 1.6; if (day) { const key = softShadow(new THREE.DirectionalLight(l.sun, l.sunIntensity), 0.6); key.position.copy(l.direction).multiplyScalar(40); key.castShadow = true; key.shadow.mapSize.set(2048, 2048); const c = key.shadow.camera; c.left = c.bottom = -big; c.right = c.top = big; c.near = 1; c.far = 90; key.shadow.normalBias = 0.05; scene.add(key, new THREE.HemisphereLight(l.sky, 0x5a5348, l.skyIntensity * 2)); } else { scene.add(new THREE.HemisphereLight(0x2a3a58, 0x14100c, 1.1)); fire.lamp.castShadow = true; fire.lamp.shadow.mapSize.set(1024, 1024); fire.lamp.shadow.camera.near = 0.05; fire.lamp.shadow.radius = 6; }
    const add = (g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); o.castShadow = o.receiveShadow = true; scene.add(o); return o; };
    const soil = new THREE.PlaneGeometry(day ? 400 : 12, day ? 400 : 12, 200, 200).rotateX(-Math.PI / 2); const p = soil.attributes.position!; for (let i = 0; i < p.count; i++) { const [x, z] = [p.getX(i), p.getZ(i)]; const k = day ? 0.02 : 0.03; p.setY(i, k * (Math.sin(x * 3.1 + z * 1.7) + Math.sin(z * 4.3 - x * 2.2) * 0.6)); } soil.computeVertexNormals(); add(soil, new THREE.MeshStandardMaterial({ color: day ? 0x8a7d63 : 0x4a3f33, roughness: 0.95 }), 0, 0, 0);
    if (!day) {
      const bark = new THREE.MeshStandardMaterial({ color: 0x2a1d14, roughness: 0.9 }); for (const [x, z, q] of [[0.05, 0.02, [0.62, 0, 0.18, 0.76]], [-0.05, -0.02, [0.2, 0, 0.66, 0.72]]] as const) { const log = add(new THREE.CylinderGeometry(0.035, 0.04, 0.6, 14, 1), bark, x, 0.12, z); log.quaternion.set(q[0], q[1], q[2], q[3]).normalize(); }
      const stone = new THREE.MeshStandardMaterial({ color: 0x77716a, roughness: 0.85 }); for (let i = 0; i < 13; i++) { const a = (i / 13) * Math.PI * 2; const o = add(new THREE.IcosahedronGeometry(0.075 + 0.02 * Math.sin(i * 7.3), 1), stone, Math.cos(a) * 0.4, 0.04, Math.sin(a) * 0.4); o.scale.set(1.15, 0.8, 1); o.rotation.set(i, i * 2.1, i * 0.7); }
      for (const [x, z] of [[-1.5, -1.1], [1.7, -1.5], [-0.4, -2.2]] as const) add(new THREE.CylinderGeometry(0.09, 0.13, 5, 16), bark, x, 2.5, z);
    }
    if (shot === 'blast') { const rust = new THREE.MeshStandardMaterial({ color: 0x7d4a30, roughness: 0.7, metalness: 0.2 }); for (const [x, z] of [[-6, 3], [7, -2], [-8, -5]] as const) add(new THREE.BoxGeometry(2.4, 2.4, 5), rust, x, 1.2, z); }
    if (shot === 'chimney') { add(new THREE.CylinderGeometry(0.42, 0.5, 3, 40), new THREE.MeshStandardMaterial({ color: 0x8c4a38, roughness: 0.8 }), 0, 1.5, 0); add(new THREE.BoxGeometry(5, 1.7, 4), new THREE.MeshStandardMaterial({ color: 0xb9b2a4, roughness: 0.8 }), 0.4, 0.85, -0.6); }
  }} update={({ scene, camera, frame }) => { camera.position.set(...s.eye); camera.lookAt(...s.at); camera.updateMatrixWorld(); (scene.userData.fire as GasObject).set(frame / 24); }}
    post={() => ({ toneCurve: 'aces2', exposure: (s.day ? l.exposure : 1) * s.ex, bloomStrength: s.day ? 0.06 : 0.12, bloomThreshold: 1.5, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="gas-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={72} defaultProps={{}} />; }
