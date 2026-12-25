import { expect, test } from 'bun:test';
import { herd } from '../src/three/herd.ts';

const ball = (t: number): [number, number] => [20 - 5.2 * t, 0]; const R = 1.05;
const people = Array.from({ length: 24 }, (_, i) => ({ at: [-14 + i * 1.25, (i % 4) * 0.8 - 1.2] as [number, number], to: [-14 + i * 1.25 + (i % 2 ? 8 : -8), (i % 4) * 0.8 - 1.2] as [number, number] })); const far = { at: [0, 30] as [number, number], to: [9, 30] as [number, number] };
const walls: Array<[[number, number], [number, number]]> = [[[-40, 4], [40, 4]], [[-40, -4], [40, -4]]];

test('a ball that rolls through a crowd touches nobody, they jump aside and look after it, and who is far off walks on', () => {
  const h = herd({ people: [...people, far], seconds: 8, walls, dangers: [{ at: ball, radius: R }] }); let least = Infinity; const leapt = new Set<number>(); let fastest = 0; let step = 0;
  for (let t = 0; t < 7.9; t += 1 / 24) for (let i = 0; i < people.length; i++) { const p = h.paths[i]!.at(t); const [x, z] = ball(t); least = Math.min(least, Math.hypot(p.x - x, p.z - z) - R); const q = h.at(i, t); if (q.dodging) { leapt.add(i); fastest = Math.max(fastest, q.speed); } const next = h.paths[i]!.at(t + 1 / 24); step = Math.max(step, Math.hypot(next.x - p.x, next.z - p.z) * 24); expect(Math.abs(p.z)).toBeLessThan(4); }
  expect(least).toBeGreaterThan(0.25); expect(leapt.size).toBeGreaterThan(10); expect(fastest).toBeGreaterThan(1.8); expect(step).toBeLessThan(7);
  const end = h.at(people.length, 7.5); expect(end.x).toBeGreaterThan(7);
  // Not all at the same moment: some see it early, some late.
  const first = [...leapt].map((i) => { for (let t = 0; ; t += 1 / 30) if (h.at(i, t).dodging) return Math.abs(ball(t)[0] - h.at(i, t).x); }); expect(Math.max(...first) - Math.min(...first)).toBeGreaterThan(3);
});
test('without a danger nothing is different', () => { const a = herd({ people, seconds: 4 }); const b = herd({ people, seconds: 4, dangers: [] }); for (let i = 0; i < people.length; i++) expect(a.at(i, 3.3)).toEqual(b.at(i, 3.3)); });
