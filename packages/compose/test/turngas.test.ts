import { expect, test } from 'bun:test';
import * as THREE from 'three';
import type { GasData } from '../src/three/film/film.ts';
import { turnGas } from '../src/three/volume.ts';

const sample = (): GasData => { const n: [number, number, number] = [6, 4, 10]; const smoke = new Uint8Array(240); const fire = new Uint8Array(480); for (let i = 0; i < 240; i++) { smoke[i] = (i * 37) % 251; fire[i * 2] = (i * 13) % 200; fire[i * 2 + 1] = (i * 7) % 255; } return { version: 1, n, smoke, fire, low: new THREE.Vector3(-3, 0, -1), size: new THREE.Vector3(6, 4, 10), thick: 1, albedo: new THREE.Color(1, 1, 1), glow: 1, hotter: 0, smokeTop: 1, flameTop: 1 }; };
/** What the gas holds at a point in the world. */
const held = (g: GasData, p: THREE.Vector3): number => { const q = p.clone().sub(g.low).divide(g.size); const [x, y, z] = [q.x * g.n[0], q.y * g.n[1], q.z * g.n[2]].map(Math.floor) as [number, number, number]; return x < 0 || y < 0 || z < 0 || x >= g.n[0] || y >= g.n[1] || z >= g.n[2] ? 0 : g.smoke[(z * g.n[1] + y) * g.n[0] + x]!; };

test('a gas turned by a quarter is the same gas, every cell of it, where the turn puts it', () => {
  const g = sample(); for (const a of [Math.PI / 2, -Math.PI / 2, Math.PI]) { const q = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), a); const t = turnGas(g, q, 2); expect(t.n.reduce((x, y) => x * y)).toBe(240);
    for (let z = 0; z < 10; z++) for (let y = 0; y < 4; y++) for (let x = 0; x < 6; x++) { const p = new THREE.Vector3(-3 + x + 0.5, y + 0.5, -1 + z + 0.5); expect(held(t, p.clone().applyQuaternion(q))).toBe(held(g, p)); } const lit = (d: GasData) => { let [f, h] = [0, 0]; for (let i = 0; i < d.fire!.length; i += 2) if (d.fire![i]) { f += d.fire![i]!; h += d.fire![i + 1]!; } return [f, h]; }; expect(lit(t)).toEqual(lit(g)); }
});
test('turned by any angle it keeps how much there is, and its middle goes with it', () => {
  const n: [number, number, number] = [24, 24, 24]; const g = { ...sample(), n, smoke: new Uint8Array(24 ** 3), fire: null, low: new THREE.Vector3(1, 0, 0), size: new THREE.Vector3(6, 6, 6) }; for (let z = 0; z < 24; z++) for (let y = 0; y < 24; y++) for (let x = 0; x < 24; x++) g.smoke[(z * 24 + y) * 24 + x] = Math.round(200 * Math.exp(-((x - 11.5) ** 2 + (y - 8) ** 2 + (z - 14) ** 2) / 18));
  const sum = (d: GasData) => { let s = 0; const m = new THREE.Vector3(); const w = d.size.clone().divide(new THREE.Vector3(...d.n)); for (let z = 0, p = 0; z < d.n[2]; z++) for (let y = 0; y < d.n[1]; y++) for (let x = 0; x < d.n[0]; x++, p++) { const v = d.smoke[p]!; s += v; m.add(new THREE.Vector3(x + 0.5, y + 0.5, z + 0.5).multiply(w).add(d.low).multiplyScalar(v)); } return { all: s * w.x * w.y * w.z, mid: m.divideScalar(s) }; };
  const q = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.3, 0.7, -0.4)); const [was, is] = [sum(g), sum(turnGas(g, q, 2))]; expect(Math.abs(is.all / was.all - 1)).toBeLessThan(0.03); expect(is.mid.distanceTo(was.mid.applyQuaternion(q))).toBeLessThan(0.05);
});
