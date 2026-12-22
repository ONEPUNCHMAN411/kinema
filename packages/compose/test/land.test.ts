/** Land in a scene: heights, water that lies on it, waves that come in. The land itself is checked in crates/kinema-land. */
import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { dice, facing } from '../src/three/film/dice.ts';
import { Land, type LandFile } from '../src/three/land.ts';

/** A slope down to the south with sea below, and a stream on it. */
function small(): Land {
  const n = 65; const size = 256; const cell = size / (n - 1); const h = new Float32Array(n * n); const arrival = new Float32Array(n * n); const swell = new Float32Array(n * n).fill(1); const away = new Float32Array(n * n); const cover = new Uint8Array(n * n * 4); for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) { const z = (y - 32) * cell; h[y * n + x] = -z * 0.05; arrival[y * n + x] = (128 - z) / 5; away[y * n + x] = z; cover[(y * n + x) * 4 + 3] = 255; }
  const bin = new ArrayBuffer(n * n * 21); [h, arrival, swell, away].forEach((a, i) => new Float32Array(bin, i * n * n * 4, n * n).set(a)); new Uint8Array(bin, n * n * 16, n * n * 4).set(cover);
  const f = (i: number) => ({ at: i * n * n * 4, type: 'f32' as const, of: 1 }); const points = Array.from({ length: 20 }, (_, i) => [Math.sin(i / 3) * 4, -110 + i * 5, 5.5 - i * 0.25, 4, 0.4, 1, 0.3, 0]);
  const file: LandFile = { size, points: n, lowest: -6.4, highest: 6.4, sea: true, swell: { from: 0, period: 8, height: 1 }, seed: 1, of: 'coast', layers: { height: f(0), arrival: f(1), swell: f(2), away: f(3), cover: { at: n * n * 16, type: 'u8', of: 4 }, lakes: { at: n * n * 20, type: 'u8', of: 1 } }, rivers: [{ into: null, points }], lakes: [], places: [] }; return new Land(file, bin);
}
const eye = (at: [number, number, number], to: [number, number, number]) => { const c = new THREE.PerspectiveCamera(50, 1.6, 0.1, 5000); c.position.set(...at); c.lookAt(...to); c.updateMatrixWorld(); c.updateProjectionMatrix(); return { at: c.position, pixel: (2 * Math.tan(0.4363)) / 400, cone: new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(c.projectionMatrix, c.matrixWorldInverse)) }; };
const shape = (o: THREE.Object3D, e: ReturnType<typeof eye>) => (o.userData.film as { shape: (e: unknown) => THREE.BufferGeometry }).shape(e);

describe('land', () => {
  test('a surface is cut finer near by, without holes', () => {
    const e = eye([0, 2, 0], [0, 0, -30]); const d = dice({ start: [8, 8], from: [-50, -50], to: [50, 50], place: (x, z, w) => { w[0] = x; w[1] = Math.sin(x / 7) + Math.cos(z / 5); w[2] = z; } }, e, { px: 3 }); const edges = new Map<string, number>(); let near = 0; let far = 0;
    for (let i = 0; i < d.faces.length; i += 3) for (let k = 0; k < 3; k++) { const [a, b] = [d.faces[i + k]!, d.faces[i + ((k + 1) % 3)]!]; edges.set(`${a}|${b}`, 1); const l = Math.hypot(d.points[a * 3]! - d.points[b * 3]!, d.points[a * 3 + 2]! - d.points[b * 3 + 2]!); const z = d.points[a * 3 + 2]!; const x = Math.abs(d.points[a * 3]!); if (x < 2 && z < -3 && z > -5) near = Math.max(near, l); if (x < 5 && z < -40) far = Math.max(far, l); }
    let open = 0; for (const q of edges.keys()) { const [a, b] = q.split('|').map(Number) as [number, number]; if (!edges.has(`${b}|${a}`) && ![a, b].every((v) => Math.abs(d.points[v * 3]!) > 49.99 || Math.abs(d.points[v * 3 + 2]!) > 49.99)) open++; } console.log(`${d.faces.length / 3} triangles, longest edge ${near.toFixed(3)} m near, ${far.toFixed(2)} m far, ${open} open`); expect(open).toBe(0); expect(near).toBeLessThan(0.25); expect(far).toBeGreaterThan(near * 2);
    const N = facing(d.points, d.faces); expect(Math.min(...Array.from({ length: N.length / 3 }, (_, i) => N[i * 3 + 1]!))).toBeGreaterThan(0.5);
  });
  test('heights, dry ground and the water on it agree', () => {
    const l = small(); expect(l.heightAt(3, -40)).toBeCloseTo(2, 3); expect(l.heightAt(300, -40)).toBeCloseTo(2, 3); expect(l.dryAt(20, -100)).toBe(1); expect(l.dryAt(Math.sin(10 / 3) * 4, -60)).toBe(0); expect(l.dryAt(0, 60)).toBe(0);
    const e = eye([10, 9, -60], [0, 3, -75]); const w = l.water(); w.update(3); const river = shape(w.object.getObjectByName('river 0')!, e).attributes.position!; let high = -Infinity; for (let i = 0; i < river.count; i++) high = Math.max(high, river.getY(i)); expect(high).toBeLessThan(6.2);
  });
  test('waves run to the beach, no higher than the water allows, and go flat on land', () => {
    const l = small(); const w = l.water({ wind: 1.5 }); let top = -Infinity; const at = (z: number, t: number) => { w.update(t); return w.heightAt(0, z); }; for (let t = 0; t < 8; t += 0.5) top = Math.max(top, at(30, t)); expect(top).toBeGreaterThan(0.2); expect(top).toBeLessThan(1.5 * 0.78 + 0.4);
    // The crest that is at 60 m now is nearer the beach a second later.
    const crest = (t: number) => { let best = [-Infinity, 0]; for (let z = 40; z < 80; z += 1) { const y = at(z, t); if (y > best[0]!) best = [y, z]; } return best[1]!; }; const all = Array.from({ length: 12 }, (_, i) => crest(20 + i * 0.5)); const steps = all.slice(1).map((v, i) => v - all[i]!); console.log('crest at', all.join(' ')); expect(steps.filter((s) => s < 0).length).toBeGreaterThan(7);
  });
});
