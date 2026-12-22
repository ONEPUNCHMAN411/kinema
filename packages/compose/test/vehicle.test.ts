/** Vehicles against what a physics book says. */
import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { drive } from '../src/three/vehicle.ts';

const line = (n: number): Array<[number, number]> => [[0, 0], [0, n / 2], [0, n]];
describe('vehicles', () => {
  test('stands still at its height, each spring carrying a quarter', () => {
    const r = drive({ path: line(50), speed: 0, seconds: 2 }); const p = r.pose(2); expect(Math.abs(p.position.y - 0.55)).toBeLessThan(0.004); for (const w of p.wheels) expect(w.load / ((1450 * 9.81) / 4)).toBeCloseTo(1, 1); expect(Math.hypot(p.position.x, p.position.z)).toBeLessThan(0.05);
  });
  test('brakes no better than its tyres allow, and dives', () => {
    const r = drive({ path: line(200), speed: [[0, 25], [0.1, 25], [0.101, 0], [1, 0]], seconds: 6 }); let start = 0; while (r.pose(start).speed > 20) start += 0.01; const g = (r.pose(start).speed - r.pose(start + 1).speed) / 9.81; console.info(`braking ${g.toFixed(2)} g over a second`); expect(g).toBeGreaterThan(0.8); expect(g).toBeLessThan(1.08); expect(r.pose(6).speed).toBeLessThan(0.5); let dive = 0; for (let t = 0.5; t < 4; t += 0.05) dive = Math.min(dive, new THREE.Vector3(0, 0, 1).applyQuaternion(r.pose(t).quaternion).y); expect(dive).toBeLessThan(-0.008);
  });
  test('takes a bend at v squared over r, leans outwards, and slides wide when that is more than the grip', () => {
    const arc = (r: number): Array<[number, number]> => Array.from({ length: 40 }, (_, i) => { const a = (i / 39) * 4.5; return [r - r * Math.cos(a), r * Math.sin(a)]; }); const ok = drive({ path: arc(40), speed: 15, seconds: 7 }); const lean = new THREE.Vector3(1, 0, 0).applyQuaternion(ok.pose(5).quaternion).y; console.info(`bend: ${ok.stats.sideG.toFixed(2)} g wanted ${(225 / 40 / 9.81).toFixed(2)}, ${ok.stats.offPath.toFixed(2)} m off the line, lean ${((lean * 180) / Math.PI).toFixed(1)} deg`);
    expect(Math.abs(ok.stats.sideG / (225 / 40 / 9.81) - 1)).toBeLessThan(0.12); expect(ok.stats.offPath).toBeLessThan(1.2); expect(Math.abs(lean)).toBeGreaterThan(0.01); const wet = drive({ path: arc(40), speed: 22, seconds: 6, car: { grip: 0.55 } }); console.info(`too fast in the wet: ${wet.stats.offPath.toFixed(1)} m wide, ${wet.events.length} dust events`); expect(wet.stats.offPath).toBeGreaterThan(3); expect(wet.events.length).toBeGreaterThan(50);
  });
  test('flies off a ramp as a thrown thing does, lands and settles', () => {
    const ramp = (_x: number, z: number) => (z > 30 && z < 36 ? (z - 30) * 0.2 : 0); const r = drive({ path: line(160), speed: 20, seconds: 5, ground: ramp, car: { travel: 0.28 } }); let off = 0; let on = 0; for (let t = 1; t < 4; t += 1 / 240) { const touch = r.pose(t).wheels.some((w) => w.touching); if (!touch && !off) off = t; if (touch && off && !on) on = t; } const a = r.pose(off); const b = r.pose(on); const flight = on - off; const up = (r.pose(off + 0.02).position.y - a.position.y) / 0.02; const sum = a.position.y + up * flight - 4.905 * flight ** 2; console.info(`in the air ${flight.toFixed(2)} s, lands at ${b.position.y.toFixed(2)} m, by hand ${sum.toFixed(2)}`); expect(flight).toBeGreaterThan(0.4); expect(Math.abs(b.position.y - sum)).toBeLessThan(0.15); expect(Math.abs(r.pose(5).position.y - 0.55)).toBeLessThan(0.05); expect(new THREE.Vector3(0, 1, 0).applyQuaternion(r.pose(5).quaternion).y).toBeGreaterThan(0.99);
  });
  test('the same every time', () => { const f = () => drive({ path: [[0, 0], [10, 30], [-5, 60], [0, 90]], speed: 16, seconds: 4, handbrake: [[2, 2.6]] }).pose(3.7).position.toArray(); expect(f()).toEqual(f()); });
});
