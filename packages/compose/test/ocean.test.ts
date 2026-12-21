import { describe, expect, test } from 'bun:test';
import { inverseFft, Sea } from '../src/three/ocean.ts';

const N = 256;
const spread = (a: Float32Array) => { let m = 0; for (const v of a) m += v; m /= a.length; let s = 0; for (const v of a) s += (v - m) ** 2; return s / a.length; };

describe('ocean', () => {
  test('the transform equals the plain sum', () => {
    const re = new Float32Array(N * N); const im = new Float32Array(N * N); const terms = [[3, 5, 1, 0.5], [250, 7, -0.7, 0.2], [0, 131, 0.3, -1]] as const; for (const [x, z, a, b] of terms) { re[z * N + x] = a; im[z * N + x] = b; } inverseFft(re, im);
    for (const [px, pz] of [[0, 0], [17, 200], [255, 3]] as const) { let r = 0; let i = 0; for (const [x, z, a, b] of terms) { const p = (2 * Math.PI * (x * px + z * pz)) / N; r += a * Math.cos(p) - b * Math.sin(p); i += a * Math.sin(p) + b * Math.cos(p); } expect(re[pz * N + px]!).toBeCloseTo(r, 4); expect(im[pz * N + px]!).toBeCloseTo(i, 4); }
  });
  test('wave height matches the measured law for wind and fetch', () => {
    // JONSWAP: Hs = 0.0016 sqrt(g F / U^2) U^2 / g.
    for (const [U, F] of [[8, 60], [14, 200]] as const) { const want = (0.0016 * Math.sqrt((9.81 * F * 1000) / (U * U)) * U * U) / 9.81; const s = new Sea({ wind: U, fetch: F }); console.log(`wind ${U} m/s, fetch ${F} km: sea ${s.stats.significantHeight.toFixed(2)} m, law ${want.toFixed(2)} m`); expect(Math.abs(s.stats.significantHeight / want - 1)).toBeLessThan(0.08); }
  });
  test('the surface drawn has the height the spectrum promises, and it stays that way', () => {
    const s = new Sea({ wind: 9, fetch: 80, seed: 4 }); const at = (t: number) => { s.set(t); return 4 * Math.sqrt(s.patches.reduce((v, p) => v + spread(p.h), 0)); }; const mean = [0, 11, 23, 37, 55, 71].map(at).reduce((a, b) => a + b, 0) / 6; expect(Math.abs(mean / s.stats.significantHeight - 1)).toBeLessThan(0.12);
  });
  test('waves travel with the wind at the speed water allows', () => {
    // One long swell: 10 s period in deep water moves 15.6 m each second.
    const s = new Sea({ wind: 1, fetch: 1, swell: { height: 2, period: 10, direction: [1, 0] }, chop: 0, seed: 2 }); const L = s.patches[0]!.size; const line = (t: number) => { s.set(t); return Array.from({ length: 200 }, (_, i) => s.moved((i * L) / 200, 0)[1]); }; const a = line(0); let best = -1; let lag = 0; for (let v = -30; v <= 30; v += 0.5) { s.set(1); let c = 0; for (let i = 0; i < 200; i++) c += a[i]! * s.moved((i * L) / 200 + v, 0)[1]; if (c > best) { best = c; lag = v; } } expect(lag).toBeGreaterThan(13.5); expect(lag).toBeLessThan(17.5);
  });
  test('height under a point is the height of the water that is there', () => {
    const s = new Sea({ wind: 12, seed: 3 }); s.set(5.3); let worst = 0; for (let i = 0; i < 200; i++) { const [x, z] = [i * 3.7, i * 1.9]; const [dx, h, dz] = s.moved(x, z); worst = Math.max(worst, Math.abs(s.heightAt(x + dx, z + dz) - h)); } expect(worst).toBeLessThan(0.12);
  });
  test('more wind, more breaking; same options, same sea', () => {
    const [calm, storm] = [new Sea({ wind: 5 }), new Sea({ wind: 18 })]; expect(storm.stats.whitecaps).toBeGreaterThan(calm.stats.whitecaps * 20); const a = new Sea({ wind: 9, seed: 8 }); const b = new Sea({ wind: 9, seed: 8 }); a.set(2.5); b.set(2.5); expect(Buffer.from(a.patches[1]!.h.buffer).equals(Buffer.from(b.patches[1]!.h.buffer))).toBe(true);
  });
});
