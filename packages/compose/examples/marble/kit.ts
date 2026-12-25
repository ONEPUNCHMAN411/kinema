/** What every scene of the trailer shares: the marble, scanned things, surfaces. Metres throughout. */
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { assetUrl } from '../../src/three/studio.ts';

export const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z);
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const clamp = (x: number, a = 0, b = 1) => Math.min(b, Math.max(a, x));
/** Starts and ends at rest, in speed and in push. */
export const ease = (t: number) => { const x = clamp(t); return x * x * x * (x * (x * 6 - 15) + 10); };
/** A camera that is already moving when the scene begins and still moving when it ends. */
export const glide = (t: number) => 0.6 * t + 0.4 * ease(t);
export const part = (t: number, a: number, b: number) => ease((t - a) / (b - a));
export const dice = (i: number, k = 0) => { const v = Math.sin(i * 127.1 + k * 311.7 + 74.7) * 43758.5453; return v - Math.floor(v); };

export async function hdr(id: string): Promise<THREE.Texture> { const t = await new HDRLoader().setDataType(THREE.FloatType).loadAsync(assetUrl(`assets/polyhaven/${id}/${id}.hdr`)); t.mapping = THREE.EquirectangularReflectionMapping; return t; }
export interface Skin { diffuse: THREE.Texture; normal: THREE.Texture; roughness: THREE.Texture }
export async function skin(id: string, over = 1, folder = id): Promise<Skin> { const one = async (kind: string) => { const t = await new THREE.TextureLoader().loadAsync(assetUrl(`assets/polyhaven/${folder}/${id}_${kind}.jpg`)); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.repeat.set(over, over); if (kind === 'diffuse') t.colorSpace = THREE.SRGBColorSpace; return t; }; const [diffuse, normal, roughness] = await Promise.all([one('diffuse'), one('normal'), one('roughness')]); return { diffuse: diffuse!, normal: normal!, roughness: roughness! }; }
export const surface = (s: Skin, o: THREE.MeshPhysicalMaterialParameters = {}) => new THREE.MeshPhysicalMaterial({ map: s.diffuse, normalMap: s.normal, roughnessMap: s.roughness, roughness: 1, ...o });
export async function thing(id: string): Promise<THREE.Object3D> { return (await new GLTFLoader().loadAsync(assetUrl(`assets/polyhaven/${id}/${id}.gltf`))).scene; }
/** Stand a thing somewhere, on its feet: its lowest point at `y`. */
export function stand(o: THREE.Object3D, x: number, y: number, z: number, turn = 0, tip = 0, scale = 1): THREE.Object3D { const it = new THREE.Group(); const c = o.clone(true); c.rotation.set(tip, turn, 0, 'YXZ'); c.scale.multiplyScalar(scale); it.add(c); it.updateMatrixWorld(true); const b = new THREE.Box3().setFromObject(it, true); it.position.set(x, y - b.min.y, z); return it; }
/** Box with rounded edges whose picture lies flat on every side, `over` metres a tile. */
export function block(w: number, h: number, d: number, over = 1, round = 0.002): THREE.BufferGeometry {
  const s = new THREE.Shape(); const [a, b] = [w / 2 - round, d / 2 - round]; s.moveTo(-a, -b); s.lineTo(a, -b); s.lineTo(a, b); s.lineTo(-a, b); s.closePath();
  const g = new THREE.ExtrudeGeometry(s, { depth: h - 2 * round, bevelEnabled: true, bevelThickness: round, bevelSize: round, bevelSegments: 5 }).rotateX(-Math.PI / 2).translate(0, round - h / 2, 0); const p = g.getAttribute('position'); const n = g.getAttribute('normal'); const uv = g.getAttribute('uv');
  for (let i = 0; i < p.count; i++) { const [x, y, z] = [p.getX(i), p.getY(i), p.getZ(i)]; const [nx, ny, nz] = [Math.abs(n.getX(i)), Math.abs(n.getY(i)), Math.abs(n.getZ(i))]; if (ny >= nx && ny >= nz) uv.setXY(i, x / over, z / over); else if (nx >= nz) uv.setXY(i, z / over, y / over + 0.37); else uv.setXY(i, x / over, y / over + 0.37); } return g;
}

/** Streaks along a ribbon: colour drawn out in the glass while it was soft, paler threads, darker seams, a bright rim. */
function streaks(k: number): THREE.CanvasTexture {
  const c = document.createElement('canvas'); c.width = 2048; c.height = 512; const g = c.getContext('2d')!; const sets = [['#c4120a', '#ff3a1c', '#7c0703', '#ff8a5a'], ['#f2651a', '#ffa04a', '#b83c08', '#ffd9a0'], ['#ffb347', '#ffe2a8', '#d9771c', '#fff3d6']]; const s = sets[k]!; g.fillStyle = s[0]!; g.fillRect(0, 0, 2048, 512);
  for (let i = 0; i < 420; i++) { const y = dice(i, k + 20) * 512; const w = 1 + 26 * dice(i, k + 21) ** 4; g.strokeStyle = s[1 + Math.floor(dice(i, k + 22) * 3)]!; g.globalAlpha = 0.12 + 0.5 * dice(i, k + 23) ** 2; g.lineWidth = w; g.beginPath(); const f = 0.002 + 0.004 * dice(i, k + 24); const p = dice(i, k + 25) * 7; for (let x = -10; x <= 2060; x += 24) { const q = y + 16 * Math.sin(x * f + p) + 7 * Math.sin(x * f * 3.1 + p * 2); if (x < 0) g.moveTo(x, q); else g.lineTo(x, q); } g.stroke(); }
  g.globalAlpha = 1; const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; return t;
}
/**
 * The marble: clear glass, a little red, with three twisted ribbons of coloured glass inside. `size` is its radius in metres.
 * `ribbons` turn with it, so its rolling can be seen.
 */
export function marble(size: number, o: { deep?: number; bubbles?: number; /** How strongly the ribbons shine by themselves. */ glow?: number } = {}): THREE.Group {
  const it = new THREE.Group(); it.name = 'marble'; it.scale.setScalar(size); const glass = new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 1, roughness: 0, ior: 1.52, attenuationColor: new THREE.Color(1, 0.16, 0.09), attenuationDistance: size * (o.deep ?? 2.6) }); const body = new THREE.Mesh(new THREE.SphereGeometry(1, 256, 160), glass); /* Where it lies in water, the glass fills the place, not the water. */ body.userData.film = { rank: 50 }; it.add(body);
    for (let k = 0; k < 3; k++) {
    const [U, W] = [160, 24]; const pos: number[] = []; const uv: number[] = []; const idx: number[] = []; const thick = 0.022;
    // Each ribbon: a vane from pole to pole, wide in the middle, wound round the axis, with a frayed outer edge.
    for (const side of [1, -1]) for (let i = 0; i <= U; i++) for (let j = 0; j <= W; j++) { const u = i / U; const y = (u * 2 - 1) * 0.78; const wide = 0.42 * Math.sin(Math.PI * u) ** 0.75 * (0.9 + 0.08 * Math.sin(u * 23 + k * 2) + 0.05 * Math.sin(u * 51 + k)); const r = wide * (0.1 + 0.9 * (j / W)); const a = (k / 3) * Math.PI * 2 + u * 4.2 + 0.55 * (j / W) + 0.1 * Math.sin(u * 9 + k); const t = side * thick * (1 - (j / W) ** 3) * Math.sin(Math.PI * u) ** 0.5; pos.push(Math.cos(a) * r - Math.sin(a) * t, y, Math.sin(a) * r + Math.cos(a) * t); uv.push(u, j / W); }
    const R = (U + 1) * (W + 1); for (let s = 0; s < 2; s++) for (let i = 0; i < U; i++) for (let j = 0; j < W; j++) { const a = s * R + i * (W + 1) + j; const [b, c, d] = [a + 1, a + W + 1, a + W + 2]; if (s === 0) idx.push(a, c, b, b, c, d); else idx.push(a, b, c, b, d, c); }
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2)); g.setIndex(idx); g.computeVertexNormals(); const map = streaks(k); it.add(new THREE.Mesh(g, new THREE.MeshPhysicalMaterial({ map, roughness: 0.35, side: THREE.DoubleSide, emissive: 0xffffff, emissiveMap: map, emissiveIntensity: (o.glow ?? 0) * [1, 1, 0.7][k]! })));
  }
  for (let i = 0; i < (o.bubbles ?? 7); i++) { const r = 0.012 + 0.03 * dice(i, 3) ** 2; const a = dice(i, 1) * 6.283; const h = dice(i, 2) * 1.2 - 0.6; const q = 0.72 * Math.sqrt(1 - h * h); const b = new THREE.Mesh(new THREE.SphereGeometry(r, 24, 16), new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 0.1, roughness: 0, ior: 1.0003 })); b.position.set(Math.cos(a) * q, h, Math.sin(a) * q); b.userData.film = { rank: 60 }; it.add(b); }
  return it;
}
/** Set how strongly the ribbons of a marble shine: it wakes, it flares. */
export function shine(ball: THREE.Object3D, glow: number): void { let k = 0; ball.traverse((o) => { const m = (o as THREE.Mesh).material as THREE.MeshPhysicalMaterial | undefined; if (m?.emissiveMap) m.emissiveIntensity = glow * [1, 1, 0.7][k++ % 3]!; }); }
/** Roll something without slipping: `way` metres gone in direction (x, z), radius `r`, from a turn it had. */
export function roll(o: THREE.Object3D, dir: THREE.Vector3, way: number, r: number, from = new THREE.Quaternion()): void { o.quaternion.setFromAxisAngle(V(dir.z, 0, -dir.x).normalize(), way / r).multiply(from); }
