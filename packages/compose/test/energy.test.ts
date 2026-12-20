import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { EnergyPath, Lightning, glyphOutlines, lightningBolt, ringPath, strikeIndex, strikeIntensity } from '../src/three/energy.ts';
import type { TypefaceData } from '../src/three/text3d.ts';

const A = new THREE.Vector3(0, 5, 0);
const B = new THREE.Vector3(0.5, 0, 0);
const res = new THREE.Vector2(640, 360);

describe('lightning', () => {
  test('a bolt is deterministic, joins its ends and branches', () => {
    const a = lightningBolt(A, B, { seed: 4 });
    const b = lightningBolt(A, B, { seed: 4 });
    expect(JSON.stringify(a)).toBe(JSON.stringify(b));
    expect(JSON.stringify(lightningBolt(A, B, { seed: 5 }))).not.toBe(JSON.stringify(a));
    const main = a[0]!.points;
    expect(main.length).toBe(2 ** 7 + 1);
    expect(main[0]!.distanceTo(A)).toBe(0);
    expect(main[main.length - 1]!.distanceTo(B)).toBe(0);
    expect(a.length).toBeGreaterThan(1);
    expect(a.slice(1).every((c) => c.weight < 1)).toBe(true);
  });

  test('the channel wanders but stays near the straight line', () => {
    const main = lightningBolt(A, B, { seed: 9, displacement: 0.22 })[0]!.points;
    const line = new THREE.Line3(A, B);
    const far = Math.max(...main.map((p) => line.closestPointToPoint(p, true, new THREE.Vector3()).distanceTo(p)));
    const len = A.distanceTo(B);
    expect(far).toBeGreaterThan(0.02 * len);
    expect(far).toBeLessThan(0.5 * len);
  });

  test('strikes flash, restrike and decay', () => {
    const o = { start: 0.5, strokes: 3, seed: 2 };
    expect(strikeIntensity(0.4, o)).toBe(0);
    expect(strikeIntensity(0.5 + 0.004, o)).toBeCloseTo(1, 5);
    expect(strikeIntensity(0.5 + 0.03, o)).toBeLessThan(0.6);
    // A later stroke brightens it again before the end.
    const series = Array.from({ length: 300 }, (_, i) => strikeIntensity(0.5 + i * 0.001, o));
    let rises = 0;
    for (let i = 1; i < series.length; i++) if (series[i]! > series[i - 1]! + 0.05) rises++;
    expect(rises).toBeGreaterThanOrEqual(1);
    expect(strikeIntensity(2.0, o)).toBeLessThan(1e-3);
    expect(strikeIndex(3.3, { start: 0.3, every: 1 })).toBe(3);
  });

  test('the Lightning object lights the scene only while it flashes', () => {
    const l = new Lightning({ from: [0, 5, 0], to: [0.5, 0, 0], start: 0.2, resolution: res, light: 50, lights: 3 });
    l.update(0.1);
    expect(l.lightsOn.every((x) => x.intensity === 0)).toBe(true);
    expect(l.visible).toBe(false);
    l.update(0.2 + 0.004);
    expect(l.lightsOn[0]!.intensity).toBeCloseTo(50, 3);
    expect(l.visible).toBe(true);
    expect(l.channels.length).toBeGreaterThan(0);
    expect(l.lightsOn.every((x) => x.userData.kinemaVfx?.layer === 'light')).toBe(true);
  });
});

describe('energy paths', () => {
  test('the wobble stays within its distance and crawls with time', () => {
    const e = new EnergyPath([ringPath(1)], { wobble: 0.03, resolution: res, seed: 3 });
    const a = e.pointsAt(0)[0]!;
    const b = e.pointsAt(0.5)[0]!;
    for (const p of a) expect(Math.abs(Math.hypot(p.x, p.y, p.z) - 1)).toBeLessThan(0.03 * 1.2);
    let moved = 0;
    for (let i = 0; i < a.length; i++) moved = Math.max(moved, a[i]!.distanceTo(b[i]!));
    expect(moved).toBeGreaterThan(0.001);
    expect(JSON.stringify(e.pointsAt(0.5))).toBe(JSON.stringify(new EnergyPath([ringPath(1)], { wobble: 0.03, resolution: res, seed: 3 }).pointsAt(0.5)));
  });

  test('glyph outlines are closed loops laid out left to right', () => {
    const font: TypefaceData = { glyphs: { I: { ha: 300, o: 'm 0 0 l 100 0 l 100 700 l 0 700' } } } as unknown as TypefaceData;
    const loops = glyphOutlines(font, 'II', 0.001);
    expect(loops.length).toBe(2);
    for (const l of loops) expect(l[0]!.distanceTo(l[l.length - 1]!)).toBeLessThan(1e-9);
    expect(Math.min(...loops[1]!.map((p) => p.x))).toBeCloseTo(0.3, 6);
  });
});
