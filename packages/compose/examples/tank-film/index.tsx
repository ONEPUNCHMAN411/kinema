/** A real experiment filmed again: MARIN's wooden tank, 0.55 m of water let go behind a door, a box in the way. The numbers are checked by
 *  crates/kinema-sim/tests/real_dam.rs; this is for the eye, beside the film at https://www.spheric-sph.org/tests/test-02.
 *  Bake first: kin sim run sims/marin.json --out cache/marin. */
import { useMemo } from 'react';
import * as THREE from 'three';
import { Composition, useLoaded } from '../../src/index.ts';
import { FilmCanvas, liquid, simCache, type LiquidObject, type SimSource } from '../../src/three/index.ts';

let water: LiquidObject;
/** A hall: lamps and pale walls above, a dark floor below. */
function hall(): THREE.DataTexture { const [w, h] = [64, 32]; const d = new Float32Array(w * h * 4); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const up = y / (h - 1); const l = up > 0.86 ? 1.6 : 0.12 + 0.5 * up; d.set([l, l * 0.93, l * 0.82, 1], (y * w + x) * 4); } const t = new THREE.DataTexture(d, w, h, THREE.RGBAFormat, THREE.FloatType); t.mapping = THREE.EquirectangularReflectionMapping; t.magFilter = t.minFilter = THREE.LinearFilter; t.needsUpdate = true; return t; }
function board(): THREE.CanvasTexture {
  const c = document.createElement('canvas'); c.width = 2048; c.height = 1024; const g = c.getContext('2d')!; g.fillStyle = '#d6a862'; g.fillRect(0, 0, 2048, 1024); let s = 7; const r = () => { s = (s * 16807) % 2147483647; return s / 2147483647; };
  for (let i = 0; i < 2600; i++) { g.strokeStyle = `rgba(${r() < 0.5 ? '120,74,30' : '240,205,150'},${0.03 + 0.07 * r()})`; g.lineWidth = 0.5 + 2 * r(); const y = r() * 1024; const x = r() * 2048; const l = 200 + 900 * r(); g.beginPath(); g.moveTo(x, y); g.bezierCurveTo(x + l / 3, y + 6 * (r() - 0.5), x + (2 * l) / 3, y + 10 * (r() - 0.5), x + l, y); g.stroke(); }
  g.strokeStyle = 'rgba(60,40,20,0.35)'; g.lineWidth = 2; const px = 2048 / 3.22; for (let x = 0; x < 3.22; x += 0.1) { g.beginPath(); g.moveTo(x * px, 0); g.lineTo(x * px, 1024); g.stroke(); } for (let y = 0; y < 1; y += 0.1) { g.beginPath(); g.moveTo(0, 1024 - y * 1024); g.lineTo(2048, 1024 - y * 1024); g.stroke(); }
  g.fillStyle = '#2a2018'; g.font = 'bold 74px Arial'; g.textAlign = 'center'; for (let y = 10; y <= 60; y += 10) { g.save(); g.translate(1.52 * px, 1024 - y * 10.24 + 26); g.scale(0.62 * 1.0, 1); g.fillText(String(y), 0, 0); g.restore(); }
  const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; return t;
}
function Lab({ samples = 48, off = '', bake = 'marin' }: { samples?: number; off?: string; bake?: string }) {
  const sky = useMemo(hall, []); const src = useLoaded<SimSource>('water', () => simCache(`cache/${bake}`), []); if (!src) return null;
  return <FilmCanvas samples={samples} shutter={180} photons={0} bounces={8} surroundings={sky} strength={1} prepare={(f) => water.prepare(f / 24)} setup={(scene, _r, camera) => {
    water = liquid(src, { color: 0xe6ecdf, clear: 4, grain: 0.0036 }); scene.add(water.object); if (off.includes('drops')) water.flecks.userData.film = false;
    const wood = new THREE.MeshStandardMaterial({ color: 0xcf9d58, roughness: 0.75 }); const box = (x: number, y: number, z: number, at: [number, number, number], m: THREE.Material = wood) => { const o = new THREE.Mesh(new THREE.BoxGeometry(x, y, z), m); o.position.set(...at); scene.add(o); return o; };
    const back = new THREE.Mesh(new THREE.PlaneGeometry(3.22, 1), new THREE.MeshStandardMaterial({ map: board(), roughness: 0.6 })); back.position.set(1.61, 0.5, -0.499); scene.add(back);
    box(3.4, 1.1, 0.03, [1.61, 0.5, -0.52]); box(3.4, 0.04, 1.06, [1.61, -0.021, 0]); box(0.04, 1.08, 1.06, [-0.021, 0.5, 0]); box(0.04, 1.08, 1.06, [3.241, 0.5, 0]); box(3.4, 0.14, 0.06, [1.61, -0.07, 0.56]); box(3.4, 0.05, 0.06, [1.61, 1.03, 0.56]); box(0.05, 1.1, 0.06, [-0.03, 0.5, 0.56]);
    box(3.3, 1.06, 0.015, [1.61, 0.52, 0.508], new THREE.MeshPhysicalMaterial({ transmission: 1, thickness: 0.015, roughness: 0, ior: 1.49 })); box(0.161, 0.161, 0.403, [0.744, 0.0805, 0], new THREE.MeshStandardMaterial({ color: 0xd9a06a, roughness: 0.7 })); box(30, 0.02, 30, [0, -0.8, 0], new THREE.MeshStandardMaterial({ color: 0x33312e, roughness: 0.9 }));
    for (const [x, p] of [[0.5, 34], [2.4, 30]] as const) { const l = new THREE.DirectionalLight(0xffe2b8, p / 6); l.position.set(x * 1.4 - 0.6, 2.4, 2.2); l.target.position.set(x, 0.2, 0); l.userData.film = { radius: 0.05 }; scene.add(l, l.target); } camera.fov = 27; camera.near = 0.05; camera.far = 100;
  }} update={({ camera, frame }) => { camera.position.set(1.02, 0.72, 3.35); camera.lookAt(1.02, 0.44, 0); camera.updateMatrixWorld(); water.set(frame / 24); }} lens={() => ({ aperture: 0.004, focus: 3.3 })} post={() => ({ toneCurve: 'aces2', exposure: 1, bloomStrength: 0.03, bloomThreshold: 2, grain: 0.01, vignette: 0.05, chromaticAberration: 0 })} />;
}
export default function Root() { return <Composition id="tank-film" component={Lab} width={960} height={768} fps={24} durationInFrames={72} defaultProps={{}} />; }
