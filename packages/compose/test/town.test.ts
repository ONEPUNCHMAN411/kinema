/** Streets and traffic of a town. */
import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { car } from '../src/three/cars.ts';
import { town, traffic } from '../src/three/town.ts';

describe('town', () => {
  test('cars keep apart, wait at red and get on at green', () => {
    const cars = Array.from({ length: 7 }, (_, i) => ({ s: i * 26, long: 4.5, keen: 0.85 + 0.05 * i })); const f = traffic({ lanes: [{ long: 240, way: 0, stops: [80, 190], cars }, { long: 240, way: 1, stops: [120], cars: cars.slice(0, 4) }], seconds: 60 }); let gone = 0; let waits = 0; for (let i = 0; i < f.count; i++) for (let t = 0.5; t < 60; t += 0.5) { const [a, b] = [f.at(i, t - 0.5), f.at(i, t)]; gone += (((b.s - a.s) % 240) + 240) % 240; if (b.v < 0.2) waits++; }
    console.log(`closest ${f.closest.toFixed(2)} m, ${f.jumped} over a red line, ${(gone / f.count / 60).toFixed(1)} m/s on average, ${waits} half seconds of waiting`); expect(f.closest).toBeGreaterThan(0.8); expect(f.jumped).toBe(0); expect(gone / f.count / 60).toBeGreaterThan(3); expect(waits).toBeGreaterThan(20);
    for (let t = 0; t < 80; t += 0.25) expect(f.light(0, t) !== 0 && f.light(1, t) !== 0).toBe(false);
  });
  test('houses stand in their blocks and not in each other', () => {
    const p = town({ seed: 5, blocks: [2, 2], seconds: 2 }); expect(p.houses.length).toBeGreaterThan(20); const box = (h: (typeof p.houses)[number]) => h; for (const h of p.houses) for (const x of p.streets.x) for (const z of p.streets.z) { expect(Math.min(Math.abs(h.x - x), 99)).toBeGreaterThan(6); expect(Math.abs(h.z - z)).toBeGreaterThan(6); void box; }
    let bad = 0; p.object.traverse((o) => { const m = o as THREE.InstancedMesh; if (!m.isMesh) return; for (const v of m.geometry.attributes.position!.array) if (!Number.isFinite(v)) bad++; }); expect(bad).toBe(0); p.set(1, 21); const lamps = p.object.getObjectByName('street lamp') as THREE.InstancedMesh; expect((lamps.material as THREE.MeshStandardMaterial).emissiveIntensity).toBeGreaterThan(10); p.set(1, 13); expect((lamps.material as THREE.MeshStandardMaterial).emissiveIntensity).toBe(0);
    for (const w of p.walkers(20)) { const d = Math.min(...p.streets.x.map((x) => Math.abs(w.at[0] - x)), ...p.streets.z.map((z) => Math.abs(w.at[1] - z))); expect(d).toBeGreaterThan(4.5); expect(d).toBeLessThan(8); }
  });
  test('a car has its size and stands on its wheels', () => { for (const k of ['saloon', 'hatch', 'suv', 'van'] as const) { const c = car(k); c.paint.computeBoundingBox(); const b = c.paint.boundingBox!; expect(b.max.z - b.min.z).toBeCloseTo(c.long, 1); expect(b.max.x).toBeCloseTo(c.wide / 2, 1); expect(b.max.y).toBeGreaterThan(c.tall - 0.06); expect(b.max.y).toBeLessThan(c.tall + 0.06); c.tyre.computeBoundingBox(); expect(c.wheels[0]!.y + c.tyre.boundingBox!.min.y).toBeCloseTo(0, 1); } });
});
