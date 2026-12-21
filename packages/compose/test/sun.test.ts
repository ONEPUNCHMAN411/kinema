import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { sunLight, sunZones } from '../src/three/sun.ts';

interface Zones { getCamera(i: number): THREE.OrthographicCamera; getMatrix(i: number): THREE.Matrix4; getViewport(i: number): THREE.Vector4; updateMatrices(l: THREE.Light, c: THREE.Camera): void; _cascadeData: THREE.Vector4[]; mapSize: THREE.Vector2 }
const setup = (at = new THREE.Vector3(3, 2, 9), look = new THREE.Vector3(-4, 1, -30)) => { const sun = sunLight({ direction: new THREE.Vector3(0.6, 0.7, 0.2), distance: 240 }); sun.updateMatrixWorld(); const camera = new THREE.PerspectiveCamera(45, 16 / 9, 0.05, 4000); camera.position.copy(at); camera.lookAt(look); camera.updateMatrixWorld(); const s = sun.shadow as unknown as Zones; s.updateMatrices(sun, camera); return { sun, camera, s }; };
/** A point the camera sees: across, up (each -1..1) and metres deep. */
const seen = (c: THREE.PerspectiveCamera, x: number, y: number, depth: number) => new THREE.Vector3(x, y, -1).applyMatrix4(c.projectionMatrixInverse).multiplyScalar(1).normalize().multiplyScalar(1).divideScalar(1).applyMatrix4(new THREE.Matrix4()).multiplyScalar(depth / Math.abs(new THREE.Vector3(x, y, -1).applyMatrix4(c.projectionMatrixInverse).normalize().z)).applyMatrix4(c.matrixWorld);

describe('sun', () => {
  test('zones rise, start at the camera and end at the asked distance', () => { const z = sunZones(0.05, 300); expect(z[0]).toBe(0.05); expect(z[4]).toBe(300); for (let i = 1; i < 5; i++) expect(z[i]!).toBeGreaterThan(z[i - 1]! * 1.5); expect(z[1]!).toBeLessThan(40); });
  test('every point the camera sees, up to the distance, lies inside its zone and its part of the map', () => {
    const { camera, s } = setup(); for (let i = 0; i < 4; i++) { const [from, to] = [Math.max(0.06, s._cascadeData[i]!.x), s._cascadeData[i]!.y]; const v = s.getViewport(i); for (const x of [-1, 0, 1]) for (const y of [-1, 0, 1]) for (const k of [0, 0.5, 1]) { const p = seen(camera, x, y, from + (to - from) * k); const q = p.clone().applyMatrix4(s.getMatrix(i)); expect(q.x).toBeGreaterThanOrEqual(v.x / 2 - 1e-3); expect(q.x).toBeLessThanOrEqual((v.x + v.z) / 2 + 1e-3); expect(q.y).toBeGreaterThanOrEqual(v.y / 2 - 1e-3); expect(q.y).toBeLessThanOrEqual((v.y + v.w) / 2 + 1e-3); expect(q.z).toBeGreaterThan(0); expect(q.z).toBeLessThan(1); } if (i) expect(from).toBeLessThan(s._cascadeData[i - 1]!.y); }
  });
  test('shadow pixels stay on the same ground while the camera moves', () => {
    const p = new THREE.Vector3(1, 0, -6); const [a, b] = [setup(new THREE.Vector3(3, 2, 9)), setup(new THREE.Vector3(3.137, 2.041, 8.873), new THREE.Vector3(-3.863, 1.041, -30.127))]; for (let i = 0; i < 4; i++) { const size = a.s.mapSize.x * 2; const [u, v] = [a, b].map(({ s }) => p.clone().applyMatrix4(s.getMatrix(i)).multiplyScalar(size)); for (const d of [u!.x - v!.x, u!.y - v!.y]) expect(Math.abs(d - Math.round(d))).toBeLessThan(0.02); expect(a.s._cascadeData[i]!.w).toBeCloseTo(b.s._cascadeData[i]!.w, 9); }
  });
  test('near pixels are far finer than one map over everything', () => { const { s } = setup(); expect(s._cascadeData[0]!.w).toBeLessThan(0.02); expect((2 * 240) / 4096 / s._cascadeData[0]!.w).toBeGreaterThan(6); });
});
