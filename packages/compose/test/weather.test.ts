import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { dimming, dropsLarger, fallSpeed, weather } from '../src/three/weather.ts';

describe('weather', () => {
  test('the drops drawn add up to the rain asked for', () => {
    // Water passing down through a level surface: number x volume x speed, over all sizes.
    for (const rate of [2, 10, 35]) { let flow = 0; for (let d = 0.05; d < 8; d += 0.05) { const n = dropsLarger(d, rate) - dropsLarger(d + 0.05, rate); flow += n * (Math.PI / 6) * (d + 0.025) ** 3 * 1e-9 * fallSpeed(d + 0.025); } const mm = flow * 1000 * 3600; console.log(`${rate} mm/h asked, ${mm.toFixed(1)} mm/h falls`); expect(mm / rate).toBeGreaterThan(0.75); expect(mm / rate).toBeLessThan(1.35); }
  });
  test('large drops fall at the measured speeds', () => { expect(fallSpeed(1)).toBeCloseTo(4, 0); expect(fallSpeed(2)).toBeCloseTo(6.5, 0); expect(fallSpeed(5)).toBeCloseTo(9.1, 0); });
  test('snow hides more than rain, and harder rain hides more', () => { expect(dimming(5, true)).toBeGreaterThan(dimming(5, false) * 5); expect(dimming(40, false)).toBeGreaterThan(dimming(4, false) * 3); });
  test('a storm flashes, closes the sky, and stays in budget; fine weather leaves the sky alone', () => {
    const w = weather({ kind: 'storm', max: 20000, seed: 2 }); expect(w.drops).toBeLessThanOrEqual(20000); expect(w.flash(0.605)).toBeGreaterThan(0.8); expect(w.flash(2.4)).toBeLessThan(0.01); const s = w.sky({ sun: { elevation: 30 }, clouds: { coverage: 0.2 } }, 0.605); expect(s.clouds!.coverage!).toBeGreaterThan(0.9); expect(s.flash!.strength).toBeGreaterThan(1); expect(w.sky({ sun: { elevation: 30 } }, 2.4).flash).toBeUndefined();
    const c = weather({ kind: 'clear' }); const calm = c.sky({ sun: { elevation: 30 } }, 0); expect(calm.fog!.density).toBe(0); expect(c.drops).toBe(0);
  });
  test('wetting twice does not wet twice', () => { const m = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshStandardMaterial()); const w = weather({ kind: 'rain' }); w.wet(m); const f = m.material.onBeforeCompile; w.wet(m, { amount: 0.5 }); expect(m.material.onBeforeCompile).toBe(f); });
});
