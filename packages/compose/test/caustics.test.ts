/** Sunlight under water: nothing is lost, and a curved surface focuses where optics says. */
import { expect, test } from 'bun:test';
import * as THREE from 'three';
import { bentSun, caustics } from '../src/three/film/caustics.ts';
const at = (c: ReturnType<typeof caustics>, x: number, z: number, d: number) => { const [M, , S] = c.n; const i = Math.round(((x - c.low[0]) / c.side) * M - 0.5); const j = Math.round(((z - c.low[1]) / c.side) * M - 0.5); const q = Math.round((d / c.deep) * S - 0.5); return 16 * (c.data[(q * M + j) * M + i]! / 255) ** 2; };
test('the sun bends by the law of Snell', () => { const s = new THREE.Vector3(Math.sin(0.9), Math.cos(0.9), 0); const d = bentSun(s); expect(d.length()).toBeCloseTo(1, 6); expect(-d.x * 1.333).toBeCloseTo(s.x, 6); });
test('calm water leaves the light even, waves keep its sum', () => {
  const o = { centre: [0, 0] as [number, number], side: 8, deep: 6, cells: 96, layers: 12, sun: new THREE.Vector3(0.4, 0.8, 0.1) }; const flat = caustics(() => 0, o); let [lo, hi] = [99, 0]; for (const v of flat.data) { const e = 16 * (v / 255) ** 2; lo = Math.min(lo, e); hi = Math.max(hi, e); } expect(lo).toBeGreaterThan(0.97); expect(hi).toBeLessThan(1.03);
  const w = caustics((x, z) => 0.012 * Math.sin(x * 3) + 0.006 * Math.sin(z * 4 + x), o); const m = 96 * 96; for (const q of [1, 5, 10]) { let s = 0; for (let i = 0; i < m; i++) s += 16 * (w.data[q * m + i]! / 255) ** 2; expect(s / m).toBeGreaterThan(0.93); expect(s / m).toBeLessThan(1.05); }
});
test('a ridge gathers light at its focus', () => {
  // A crest of curvature 1/R across focuses at R n / (n - 1): 1 m gives 4 m.
  const c = caustics((x) => (Math.abs(x) < 0.5 ? -x * x / 2 : -0.125), { centre: [0, 0], side: 4, deep: 8, cells: 200, layers: 32, sun: new THREE.Vector3(0, 1, 0) }); const line = [0.6, 2, 4, 6.5].map((d) => at(c, 0.01, 0, d)); console.log('over the crest at 0.6, 2, 4, 6.5 m:', line.map((v) => v.toFixed(2)).join(' ')); expect(line[2]!).toBeGreaterThan(line[0]! * 3); expect(line[2]!).toBeGreaterThan(line[1]! * 1.5); expect(line[2]!).toBeGreaterThan(line[3]! * 1.3);
});
