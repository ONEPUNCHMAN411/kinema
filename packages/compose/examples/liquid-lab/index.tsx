/** Liquid test scenes: a dam break in a tank, a ball into a pool, a poured glass and honey. Bake them first with
 *  `kin sim run sims/<name>.json --out cache/<name>`. The `live` shot is worked out in the page. */
import * as THREE from 'three';
import { useEffect, useMemo, useState } from 'react';
import { asFailure, Composition, continueRender, delayRender, failRender } from '../../src/index.ts';
import { CineCanvas, liquid, simCache, simLive, softShadow, thinGlass, type LiquidLook, type LiquidObject, type SimSource } from '../../src/three/index.ts';

type Shot = 'dam' | 'crown' | 'pour' | 'honey' | 'live';
const SHOTS: Record<Shot, { look: LiquidLook; eye: [number, number, number]; at: [number, number, number]; fov: number; lift: number; scale: number }> = {
  dam: { look: { color: 0x2f9fb8, clear: 0.9, grain: 0.007 }, eye: [1.9, 1.35, 3.6], at: [0, 0.42, 0], fov: 34, lift: 1, scale: 1 },
  crown: { look: { color: 0x2f9fb8, clear: 0.8, grain: 0.006 }, eye: [0.5, 0.95, 1.75], at: [0, 0.62, 0], fov: 32, lift: 1, scale: 1 },
  pour: { look: { color: 0xbfe6ea, clear: 0.6, grain: 0.0006 }, eye: [0.14, 0.17, 0.36], at: [0, 0.085, 0], fov: 32, lift: 1, scale: 0.08 },
  honey: { look: { color: 0xf0920a, clear: 0.012, ior: 1.49, roughness: 0.03 }, eye: [0.2, 0.19, 0.3], at: [0, 0.05, 0], fov: 28, lift: 1, scale: 0.08 },
  live: { look: { color: 0x2f9fb8, clear: 0.9, grain: 0.012 }, eye: [1.2, 1.1, 2.4], at: [0, 0.3, 0], fov: 34, lift: 1, scale: 1 },
};

function room(scene: THREE.Scene, renderer: THREE.WebGLRenderer, k: number) {
  // A studio: dark walls, one big soft window to the side, a strip behind.
  const s = new THREE.Scene(); const box = new THREE.Mesh(new THREE.BoxGeometry(20, 12, 20), new THREE.MeshBasicMaterial({ color: 0x2b3038, side: THREE.BackSide })); s.add(box); const card = (w: number, h: number, x: number, y: number, z: number, v: number, c = 0xffffff) => { const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ color: new THREE.Color(c).multiplyScalar(v), side: THREE.DoubleSide })); m.position.set(x, y, z); m.lookAt(0, 0, 0); s.add(m); };
  card(7, 6, -9, 4, 2, 9, 0xfff4e6); card(10, 1.2, 4, 5, -9, 14); card(5, 5, 9, 2, 4, 1.2, 0xbcd4ff); card(8, 8, 0, 5.9, 0, 1.6);
  const pm = new THREE.PMREMGenerator(renderer); scene.environment = pm.fromScene(s, 0.01).texture; scene.environmentIntensity = 0.8;
  const key = softShadow(new THREE.DirectionalLight(0xfff1e0, 3.2), 0.35 * k); key.position.set(-3 * k, 4.2 * k, 2 * k); key.castShadow = true; key.shadow.mapSize.set(2048, 2048); const c = key.shadow.camera; c.left = c.bottom = -2.4 * k; c.right = c.top = 2.4 * k; c.near = 0.1 * k; c.far = 12 * k; key.shadow.bias = -0.0004; key.shadow.normalBias = 0.01 * k; scene.add(key);
  const tex = document.createElement('canvas'); tex.width = tex.height = 512; const g = tex.getContext('2d')!; g.fillStyle = '#4b463f'; g.fillRect(0, 0, 512, 512); for (let y = 0; y < 2; y++) for (let x = 0; x < 2; x++) { g.fillStyle = ['#c3bcaf', '#b9b2a6', '#beb6a8', '#c6c0b5'][y * 2 + x]!; g.fillRect(x * 256 + 3, y * 256 + 3, 250, 250); } const map = new THREE.CanvasTexture(tex); map.colorSpace = THREE.SRGBColorSpace; map.wrapS = map.wrapT = THREE.RepeatWrapping; map.repeat.set(24, 24); map.anisotropy = 16;
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(24 * k, 24 * k), new THREE.MeshStandardMaterial({ map, roughness: 0.55 })); floor.rotation.x = -Math.PI / 2; floor.position.y = -0.012 * k; floor.receiveShadow = true; scene.add(floor);
  const wall = new THREE.Mesh(new THREE.SphereGeometry(14 * k, 48, 24), new THREE.ShaderMaterial({ side: THREE.BackSide, depthWrite: false, vertexShader: 'varying vec3 p; void main() { p = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }', fragmentShader: 'varying vec3 p; void main() { float h = normalize(p).y; gl_FragColor = vec4(mix(vec3(0.20, 0.21, 0.22), vec3(0.035, 0.045, 0.06), smoothstep(-0.02, 0.45, h)), 1.0); }' })); scene.add(wall); scene.fog = new THREE.Fog(0x7c7d7e, 4 * k, 15 * k);
}

function Lab({ shot = 'dam' as Shot, only }: { shot?: Shot; only?: 'skin' | 'flecks' }) {
  const s = SHOTS[shot]; const [src, setSrc] = useState<SimSource | null>(null); const held = useMemo(() => delayRender('simulation'), []);
  useEffect(() => {
    const spec = { kind: 'liquid', fps: 24, seconds: 2, low: [-0.8, 0, -0.3], size: [1.6, 0.9, 0.6], cell: 0.05, fill: [{ shape: { form: { box: { half: [0.25, 0.3, 0.3] } }, at: [-0.55, 0.3, 0] } }], solids: [{ form: { sphere: { r: 0.12 } }, at: [0.3, 0.12, 0] }] };
    (shot === 'live' ? simLive(spec) : simCache(`cache/${shot}`)).then(setSrc).catch((e: unknown) => failRender(held, asFailure(e)));
  }, [shot, held]);
  if (!src) return null;
  let water: LiquidObject;
  return <CineCanvas samples={16} background="#15181c" prepare={async (f) => { await water.prepare(f / 24); continueRender(held); }} setup={(scene, renderer, camera) => {
    water = liquid(src, { ...s.look, sample: 1 / 48 / 16 }); scene.add(water.object); scene.userData.water = water; water.skin.visible = only !== 'flecks'; if (only === 'skin') water.object.remove(water.flecks); if (only === 'flecks') water.object.remove(water.skin); room(scene, renderer, s.scale); camera.fov = s.fov; camera.near = 0.02 * s.scale; camera.far = 60 * s.scale; camera.updateProjectionMatrix();
    const add = (g: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); o.castShadow = o.receiveShadow = true; scene.add(o); return o; };
    if (shot === 'dam') { add(new THREE.BoxGeometry(0.2, 1, 0.28), new THREE.MeshStandardMaterial({ color: 0xc4502a, roughness: 0.5 }), 0.45, 0.5, 0); const edge = new THREE.MeshStandardMaterial({ color: 0x1c1f22, roughness: 0.35, metalness: 0.6 }); for (const z of [-0.61, 0.61]) { add(new THREE.BoxGeometry(3.24, 0.025, 0.025), edge, 0, 0.0, z); } for (const x of [-1.61, 1.61]) add(new THREE.BoxGeometry(0.025, 0.025, 1.24), edge, x, 0, 0); const tank = add(new THREE.BoxGeometry(3.23, 1.62, 1.23), thinGlass(), 0, 0.81, 0); tank.castShadow = false; }
    if (shot === 'crown' || shot === 'live') { const b = add(new THREE.SphereGeometry(shot === 'live' ? 0.12 : 0.16, 64, 48), new THREE.MeshStandardMaterial({ color: 0xd8432b, roughness: 0.25 }), 0.3, 0.12, 0); scene.userData.ball = shot === 'crown' ? b : null; }
    if (shot === 'crown') { const stone = new THREE.MeshStandardMaterial({ color: 0x6d6a64, roughness: 0.6 }); for (const k of [-1, 1]) { add(new THREE.BoxGeometry(2.3, 0.56, 0.15), stone, 0, 0.27, 1.075 * k); add(new THREE.BoxGeometry(0.15, 0.56, 2.0), stone, 1.075 * k, 0.27, 0); } }
    if (shot === 'pour') { const [r, w, h] = [0.04, 0.0045, 0.13]; const pts = [[0, 0], [r, 0], [r, h], [r - w, h], [r - w, w], [0, w]].map(([x, y]) => new THREE.Vector2(x, y)); const o = add(new THREE.LatheGeometry(pts, 96), thinGlass(), 0, 0, 0); o.castShadow = false; }
    if (shot === 'honey') { const cake = new THREE.MeshStandardMaterial({ color: 0xd9a05a, roughness: 0.85 }); for (const [r, x, y, z] of [[0.052, 0, 0.0075, 0], [0.05, 0.004, 0.0225, 0.002], [0.051, -0.003, 0.0375, -0.002]] as const) add(new THREE.CylinderGeometry(r - 0.001, r - 0.001, 0.0148, 96), cake, x, y, z); add(new THREE.CylinderGeometry(0.095, 0.085, 0.004, 96), new THREE.MeshStandardMaterial({ color: 0xf2efe9, roughness: 0.2 }), 0, -0.002, 0); }
  }} update={({ scene, camera, frame }) => {
    camera.position.set(...s.eye); camera.lookAt(...s.at); camera.updateMatrixWorld(); (scene.userData.water as LiquidObject).set(frame / 24);
    const ball = scene.userData.ball as THREE.Mesh | null; if (ball) { const k = [[0, 1.9], [0.25, 0.75], [0.34, 0.42], [0.5, 0.24], [0.8, 0.17], [3, 0.17]]; const t = frame / 24; let i = 0; while (i < k.length - 2 && k[i + 1]![0]! < t) i++; const [a, b] = [k[i]!, k[i + 1]!]; ball.position.set(0, a[1]! + (b[1]! - a[1]!) * Math.min(1, Math.max(0, (t - a[0]!) / (b[0]! - a[0]!))), 0); }
  }} post={() => ({ toneCurve: 'aces2', exposure: 0.95, bloomStrength: 0.05, bloomThreshold: 2, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="liquid-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={120} defaultProps={{}} />; }
