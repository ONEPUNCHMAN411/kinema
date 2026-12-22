import { describe, expect, test } from 'bun:test';
import { apertureAt, bend, fromLensfun, LENSES, overscan, unbend } from '../src/three/glass.ts';

describe('glass', () => {
  test('bending and straightening undo each other, for every lens', () => { for (const l of Object.values(LENSES)) { const g = l.glass as { k1?: number; k2?: number }; for (let r = 0.05; r <= 1; r += 0.05) expect(unbend(bend(r, g.k1 ?? 0, g.k2 ?? 0), g.k1 ?? 0, g.k2 ?? 0)).toBeCloseTo(r, 6); } });
  test('a bulging lens needs a wider picture, a pinching one does not', () => { expect(overscan({ k1: -0.1 }, 16 / 9)).toBeGreaterThan(1.08); expect(overscan({ k1: 0.05 }, 16 / 9)).toBeLessThan(1.01); });
  test('blades give their polygon, squeeze an oval, and the aperture is filled evenly', () => {
    const n = 6000; const p = Array.from({ length: n }, (_, i) => apertureAt(i, n, { blades: 6, round: 0 })); const flat = Math.cos(Math.PI / 6); const at = (deg: number) => Math.max(...p.filter(([x, y]) => Math.abs(Math.atan2(y, x) - (deg * Math.PI) / 180) < 0.02).map(([x, y]) => Math.hypot(x, y))); expect(at(0)).toBeGreaterThan(0.97); expect(at(30)).toBeCloseTo(flat, 1); expect(at(60)).toBeGreaterThan(0.97);
    const o = Array.from({ length: n }, (_, i) => apertureAt(i, n, { squeeze: 2 })); expect(Math.max(...o.map((q) => q[0]))).toBeCloseTo(0.5, 1); expect(Math.max(...o.map((q) => q[1]))).toBeCloseTo(1, 1); const d = Array.from({ length: n }, (_, i) => apertureAt(i, n)); expect(d.filter(([x, y]) => Math.hypot(x, y) < Math.SQRT1_2).length / n).toBeCloseTo(0.5, 2); expect(Math.abs(d.reduce((s, q) => s + q[0], 0) / n)).toBeLessThan(0.01);
  });
  test('a Lensfun entry bends the picture as Lensfun does', () => {
    const xml = '<lensdatabase><lens><maker>X</maker><model>Test 18-55mm</model><calibration><distortion model="ptlens" focal="18" a="0.01" b="-0.03" c="0.005"/><distortion model="poly3" focal="55" k1="0.004"/></calibration></lens></lensdatabase>'; const g = fromLensfun(xml, '18-55', 20); const u = Math.hypot(1.5, 1); const lf = (r: number) => { const x = r * u; return (x * (0.01 * x ** 3 - 0.03 * x * x + 0.005 * x + 1.015)) / u / 1.015; }; for (const r of [0.2, 0.5, 0.8, 1]) expect(Math.abs(bend(r, g.k1!, g.k2!) - lf(r))).toBeLessThan(0.004); expect(fromLensfun(xml, 'test', 60).k1!).toBeGreaterThan(0); expect(() => fromLensfun(xml, 'Zeiss', 50)).toThrow(/Zeiss/);
  });
});
