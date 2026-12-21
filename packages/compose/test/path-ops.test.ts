import { describe, expect, test } from 'bun:test';
import { offsetPath, parsePath, pathLength, pointAt, repeatPath, roundCorners, toPathData, trimPath, wigglePath, type Path } from '../src/path/ops.ts';

const circle = (r: number) => `M${r} 0A${r} ${r} 0 1 1 ${-r} 0A${r} ${r} 0 1 1 ${r} 0Z`;
const SQUARE = 'M0 0H100V100H0Z';
/** Points along a path, straight from the cubics. */
const points = (p: Path, n = 24) => p.flatMap((s) => s.segs.flatMap((c) => Array.from({ length: n }, (_, i) => { const t = i / n; const u = 1 - t; const b = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]; return [b[0]! * c[0] + b[1]! * c[2] + b[2]! * c[4] + b[3]! * c[6], b[0]! * c[1] + b[1]! * c[3] + b[2]! * c[5] + b[3]! * c[7]] as [number, number]; })));
const area = (p: Path) => Math.abs(p.reduce((sum, s) => { const q = points([s]); return sum + q.reduce((a, [x, y], i) => { const [u, v] = q[(i + 1) % q.length]!; return a + (x * v - u * y) / 2; }, 0); }, 0));
const joined = (p: Path) => p.every((s) => s.segs.every((c, i) => i === 0 || Math.hypot(c[0] - s.segs[i - 1]![6], c[1] - s.segs[i - 1]![7]) < 1e-6) && (!s.closed || Math.hypot(s.segs[0]![0] - s.segs.at(-1)![6], s.segs[0]![1] - s.segs.at(-1)![7]) < 1e-6));

describe('reading and writing', () => {
  test('lengths of known shapes', () => { expect(pathLength(parsePath(circle(50)))).toBeCloseTo(Math.PI * 100, 1); expect(pathLength(parsePath(SQUARE))).toBeCloseTo(400, 6); expect(pathLength(parsePath('M0 0Q50 100 100 0'))).toBeCloseTo(147.894, 2); });
  test('all command forms', () => {
    expect(toPathData(parsePath('m10 10l10 0 0 10-10 0z'))).toBe(toPathData(parsePath('M10 10L20 10L20 20L10 20Z')));
    expect(parsePath('M.5.5L1.5-2')[0]!.segs[0]!.slice(0, 2)).toEqual([0.5, 0.5]); expect(parsePath('M.5.5L1.5-2')[0]!.segs[0]!.slice(6)).toEqual([1.5, -2]);
    const a = parsePath('M0 0a10 10 0 0110 10'); expect(a[0]!.segs.at(-1)!.slice(6).map((v) => +v.toFixed(6))).toEqual([10, 10]); expect(pathLength(a)).toBeCloseTo((Math.PI * 10) / 2, 2);
    const s = parsePath('M0 0C0 10 10 10 10 0S20-10 20 0')[0]!.segs[1]!; expect(s.slice(2, 4)).toEqual([10, -10]); const t = parsePath('M0 0Q5 10 10 0T20 0'); expect(pointAt(t, 0.75).y).toBeLessThan(-3);
    expect(parsePath('M0 0H10ZM20 20H30').length).toBe(2); expect(parsePath('M0 0H10ZM20 20H30').map((x) => x.closed)).toEqual([true, false]); expect(parsePath('M0 0H10V10ZL5 5')[1]!.segs[0]!.slice(0, 2)).toEqual([0, 0]);
  });
  test('writing and reading back changes nothing', () => { const p = parsePath(`${circle(40)}${SQUARE}M5 5C1 2 3 4 9 9`); expect(toPathData(parsePath(toPathData(p, 6)), 3)).toBe(toPathData(p, 3)); });
});
describe('trim', () => {
  test('keeps the asked share of the length', () => { for (const [a, b] of [[0, 0.25], [0.1, 0.9], [0.33, 0.34]] as const) expect(pathLength(trimPath(parsePath(circle(50)), a, b))).toBeCloseTo((b - a) * Math.PI * 100, 1); });
  test('starts and ends in the right places', () => { const p = trimPath(parsePath(SQUARE), 0.125, 0.375); expect(p[0]!.segs[0]!.slice(0, 2)).toEqual([50, 0]); expect(p[0]!.segs.at(-1)!.slice(6)).toEqual([100, 50]); expect(p[0]!.closed).toBe(false); });
  test('a piece across the seam of a closed path is one line', () => { const p = trimPath(parsePath(SQUARE), 0, 0.5, 0.75); expect(p.length).toBe(1); expect(joined(p)).toBe(true); expect(pathLength(p)).toBeCloseTo(200, 4); expect(p[0]!.segs[0]!.slice(0, 2)).toEqual([0, 100]); });
  test('all, each, nothing and everything', () => { const two = parsePath('M0 0H100M0 10H300'); expect(pathLength(trimPath(two, 0, 0.25))).toBeCloseTo(100, 6); expect(trimPath(two, 0, 0.25).length).toBe(1); expect(trimPath(two, 0, 0.5, 0, 'each').map((s) => pathLength([s]))).toEqual([50, 150]); expect(trimPath(two, 0.4, 0.4)).toEqual([]); const whole = trimPath(parsePath(SQUARE), 0, 1); expect(whole[0]!.closed).toBe(true); expect(pathLength(whole)).toBeCloseTo(400, 6); });
});
describe('offset', () => {
  test('a circle stays a circle', () => { for (const d of [12, -20]) for (const [x, y] of points(offsetPath(parsePath(circle(50)), d))) expect(Math.abs(Math.hypot(x, y) - 50 - d)).toBeLessThan(0.06); });
  test('a square grows by its joins, whichever way it is drawn', () => { for (const d of [SQUARE, 'M0 0V100H100V0Z']) { const p = parsePath(d); expect(area(offsetPath(p, 10, { join: 'miter' }))).toBeCloseTo(14400, 0); expect(area(offsetPath(p, 10, { join: 'round' }))).toBeCloseTo(10000 + 4000 + Math.PI * 100, 0); expect(area(offsetPath(p, 10, { join: 'bevel' }))).toBeCloseTo(10000 + 4000 + 200, 0); expect(area(offsetPath(p, -10))).toBeCloseTo(6400, 0); } });
  test('a curve keeps its distance', () => { const p = parsePath('M0 0C40 80 120 -60 200 30'); const base = points(p, 600); for (const [x, y] of points(offsetPath(p, 8), 20)) expect(Math.abs(Math.min(...base.map(([u, v]) => Math.hypot(u - x, v - y))) - 8)).toBeLessThan(0.15); expect(joined(offsetPath(p, 8))).toBe(true); });
});
describe('round, wiggle, repeat', () => {
  test('rounded square has the right area and stays inside', () => { const p = roundCorners(parsePath(SQUARE), 20); expect(area(p)).toBeCloseTo(10000 - (4 - Math.PI) * 400, -1); expect(joined(p)).toBe(true); expect(area(roundCorners(parsePath(SQUARE), 999))).toBeCloseTo(Math.PI * 2500, -2); });
  test('wiggle is repeatable, continuous, bounded and closed', () => {
    const p = parsePath(circle(60)); const o = { size: 5, detail: 10, seed: 4 }; expect(wigglePath(p, { ...o, time: 1 })).toEqual(wigglePath(p, { ...o, time: 1 })); expect(wigglePath(p, { ...o, seed: 5 })).not.toEqual(wigglePath(p, o)); const [a, b] = [points(wigglePath(p, { ...o, time: 1 })), points(wigglePath(p, { ...o, time: 1.01 }))]; expect(a.length).toBe(b.length); const step = Math.max(...a.map(([x, y], i) => Math.hypot(x - b[i]![0], y - b[i]![1]))); expect(step).toBeGreaterThan(0); expect(step).toBeLessThan(0.5);
    const far = a.map(([x, y]) => Math.abs(Math.hypot(x, y) - 60)); expect(Math.max(...far)).toBeLessThan(8); expect(Math.max(...far)).toBeGreaterThan(1); expect(joined(wigglePath(p, o))).toBe(true); expect(pathLength(wigglePath(p, { ...o, size: 0 }))).toBeCloseTo(pathLength(p), 0);
  });
  test('repeat turns and scales about its anchor', () => { const p = repeatPath(parsePath('M10 0L20 0'), { copies: 4, rotate: 90 }); expect(p.length).toBe(4); expect(p[1]!.segs[0]!.slice(0, 2).map((v) => +v.toFixed(6))).toEqual([0, 10]); const q = repeatPath(parsePath('M10 0L20 0'), { copies: 3, move: [5, 0], scale: 0.5 }); expect(pathLength([q[2]!])).toBeCloseTo(2.5, 6); });
});
