/** Destruction test scenes: a wall and a wrecking ball, a window, a concrete frame, a dropped vase. */
import * as THREE from 'three';
import { Composition } from '../../src/index.ts';
import { bounceLight, brokenMesh, chips, CineCanvas, destroy, dust, fracture, skyEnvironment, skyLight, sunLight, type BounceLight, type BrokenLook, type DestroyBake, type DestroyOptions, type SkyState } from '../../src/three/index.ts';

type Shot = 'wall' | 'glass' | 'frame' | 'vase';
const V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
const FRAMES = 72;

interface Scene { opt: DestroyOptions; look: BrokenLook[]; eye: THREE.Vector3; at: THREE.Vector3; fov: number; dusty: number; puff: number; stone: number; chip: [number, number]; reach: number }
function build(shot: Shot): Scene {
  if (shot === 'wall') {
    const hit = V(0.3, 1.9, 0); const wall = fracture(new THREE.BoxGeometry(6, 3.4, 0.28).translate(0, 1.7, 0), { pieces: 420, focus: [hit], gather: 0.55, seed: 3 });
    const swing = (t: number, p: THREE.Vector3) => { const a = 1.15 - 2.0 * Math.min(1, t / 0.95) ** 1.7; p.set(0.3, 7.4 - 5.5 * Math.cos(a), 5.5 * Math.sin(a) + 0.2); };
    return { opt: { frames: FRAMES, solids: [{ fracture: wall, material: 'brick', anchored: (c) => c.y < 0.16 || Math.abs(c.x) > 2.85 }], movers: [{ geometry: new THREE.IcosahedronGeometry(0.55, 1), pose: swing }] }, look: [{ color: 0x9c4f36, inside: 0x9a8a78, pattern: 'brick' }], eye: V(4.6, 1.7, -7.2), at: V(0, 1.45, 0), fov: 42, dusty: 0.55, puff: 0.9, stone: 0x9a6a54, chip: [0.005, 0.04], reach: 7 };
  }
  if (shot === 'glass') {
    const hit = V(0.2, 1.25, 0); const pane = fracture(new THREE.BoxGeometry(2.4, 1.8, 0.012).translate(0, 1.15, 0), { pieces: 300, pattern: 'glass', focus: [hit], rough: 0, seed: 5 });
    return { opt: { frames: FRAMES, rate: 0.3, solids: [{ fracture: pane, material: 'glass', anchored: (_c, p) => { for (let i = 0; i < p.points.length; i += 3) if (Math.abs(p.points[i]!) > 1.19 || Math.abs(p.points[i + 1]! - 1.15) > 0.89) return true; return false; } }], movers: [{ geometry: new THREE.IcosahedronGeometry(0.09, 1), pose: (t, p) => { p.set(0.2, 1.25, 2.2 - 3 * t); } }] }, look: [{ color: 0xcfe8e4, inside: 0x8fd0c4, roughness: 0.05, opacity: 0.2 }], eye: V(-1.9, 1.3, -2.9), at: V(0.1, 1.05, 0), fov: 42, dusty: 0, puff: 0, stone: 0xd8f0ec, chip: [0.0015, 0.008], reach: 3 };
  }
  if (shot === 'frame') {
    const col = (x: number, z: number, seed: number) => ({ fracture: fracture(new THREE.BoxGeometry(0.45, 3, 0.45).translate(x, 1.5, z), { pieces: 34, seed, focus: x < 0 ? [V(x, 0.8, z)] : [] }), material: 'concrete' as const, anchored: (c: THREE.Vector3) => c.y < 0.2 });
    const slab = (y: number, seed: number) => ({ fracture: fracture(new THREE.BoxGeometry(6.6, 0.3, 4.4).translate(0, y + 0.15, 0), { pieces: 110, seed }), material: { density: 2400, strength: 1.5e6, friction: 0.7, bounce: 0.05 } });
    return { opt: { frames: FRAMES, solids: [col(-2.8, -1.7, 1), col(-2.8, 1.7, 2), col(2.8, -1.7, 3), col(2.8, 1.7, 4), slab(3.002, 5)], blasts: [{ t: 0.3, at: V(-2.8, 0.9, 1.7), radius: 0.9, speed: 5 }, { t: 0.42, at: V(-2.8, 0.9, -1.7), radius: 0.9, speed: 5 }] }, look: [{ color: 0xa8a49c, inside: 0x8c867c }], eye: V(-6.6, 2.1, 8.6), at: V(-0.4, 1.6, 0), fov: 42, dusty: 1.4, puff: 1.5, stone: 0x99938a, chip: [0.006, 0.05], reach: 9 };
  }
  const half = [[0, 0], [0.12, 0], [0.13, 0.02], [0.09, 0.05], [0.16, 0.14], [0.2, 0.25], [0.17, 0.36], [0.08, 0.44], [0.07, 0.48], [0.1, 0.52], [0.085, 0.52], [0.055, 0.48], [0.065, 0.44], [0.15, 0.355], [0.18, 0.25], [0.14, 0.145], [0.06, 0.07], [0, 0.065]]; const curve = new THREE.CatmullRomCurve3(half.map(([x, y]) => new THREE.Vector3(x, y, 0)), false, 'centripetal').getPoints(70).map((p) => new THREE.Vector2(Math.max(0, p.x), p.y));
  const vase = fracture(new THREE.LatheGeometry(curve, 72), { pieces: 46, seed: 4, rough: 0.001, focus: [V(0.1, 0.05, 0)], gather: 0.35 });
  return { opt: { frames: FRAMES, rate: 0.35, solids: [{ fracture: vase, material: { density: 2000, strength: 0.03e6, friction: 0.4, bounce: 0.15 }, position: V(0, 0.75, 0), rotation: new THREE.Quaternion().setFromEuler(new THREE.Euler(0.35, 0, 0.5)), spin: V(0.5, 0, 0.8) }] }, look: [{ color: 0x2b5f8f, inside: 0xd9c9ae, roughness: 0.25, grain: 0.002 }], eye: V(0.55, 0.42, 1.35), at: V(0, 0.18, 0), fov: 36, dusty: 0.3, puff: 0.12, stone: 0xd9c9ae, chip: [0.0008, 0.005], reach: 1.2 };
}

function Lab({ shot = 'wall' as Shot }: { shot?: Shot }) {
  const state: SkyState = { sun: { elevation: 34, azimuth: shot === 'wall' ? 60 : 300 }, haze: 1.5, clouds: { coverage: 0.35 } };
  return <CineCanvas samples={12} background="#000" sky={() => state} setup={(scene, renderer, camera) => {
    renderer.shadowMap.enabled = true; renderer.shadowMap.type = THREE.PCFSoftShadowMap; const s = build(shot); const bake: DestroyBake = destroy(s.opt); console.info(shot, bake.pieces.length, 'pieces', JSON.stringify(bake.stats));
    camera.near = 0.02; camera.far = 3000; camera.fov = s.fov; const l = skyLight(state); const r = s.reach; const env = skyEnvironment(renderer, state); scene.environment = env.texture; scene.add(sunLight({ direction: l.direction, color: l.sun, intensity: l.sunIntensity, distance: r * 14 }));
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(r * 80, r * 80).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0x77716a, roughness: 0.95 })); floor.receiveShadow = true; floor.name = 'floor'; scene.add(floor);
    const view = brokenMesh(bake, s.look); const bits = chips(bake, { color: s.stone, size: s.chip, perSquareMetre: shot === 'vase' ? 4000 : shot === 'glass' ? 3000 : 260 }); scene.add(view.object, bits.object); const tick = [view.update, bits.update];
    if (s.dusty) { const d = dust(bake, { amount: s.dusty, size: s.puff, color: 0xb8ab9a, sun: l.direction, sunColor: l.sun.clone().multiplyScalar(l.sunIntensity), sky: l.sky.clone().multiplyScalar(l.skyIntensity) }); scene.add(d.object); tick.push(d.update); }
    const m = s.opt.movers?.[0]; if (m) { const ball = new THREE.Mesh(new THREE.IcosahedronGeometry((m.geometry as THREE.IcosahedronGeometry).parameters.radius, 5), new THREE.MeshStandardMaterial({ color: 0x23262a, metalness: 0.7, roughness: 0.42 })); ball.castShadow = true; ball.name = 'ball'; scene.add(ball); tick.push((f) => m.pose(f / 24, ball.position, ball.quaternion)); }
    if (shot !== 'glass') { const gi = bounceLight(renderer, scene, { environment: env, bounds: new THREE.Box3(new THREE.Vector3(-r, -0.05, -r), new THREE.Vector3(r, r * 0.75, r)), probes: 2200 }); scene.userData.gi = gi; scene.userData.pieces = view.object; }
    scene.userData.s = s; scene.userData.tick = tick;
  }} update={({ scene, camera, frame, sample }) => { const s = scene.userData.s as Scene; camera.position.copy(s.eye); camera.lookAt(s.at); (scene.userData.tick as Array<(f: number) => void>).forEach((f) => f(frame)); (scene.userData.gi as BounceLight | undefined)?.update({ sample, moved: [scene.userData.pieces] }); }}
    post={() => ({ toneCurve: 'aces2', exposure: skyLight(state).exposure * 2, bloomStrength: 0.05, bloomThreshold: 1.5, grain: 0, vignette: 0, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="destruct-lab" component={Lab} width={960} height={540} fps={24} durationInFrames={FRAMES} defaultProps={{}} />; }
