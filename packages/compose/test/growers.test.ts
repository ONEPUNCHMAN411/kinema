/** Trees grown by helpers: a helper that fails says so, and another takes its place. */
import { describe, expect, test } from 'bun:test';
import { Growers } from '../src/three/film/growers.ts';

const sheet = (n: number) => { const p = new Float32Array(n * 9); const f = Uint32Array.from({ length: n * 3 }, (_, i) => i); for (let i = 0; i < n; i++) p.set([i, 0, 0, i + 1, 0, 0, i, 1, 0], i * 9); return { p, f }; };

describe('tree helpers', () => {
  test('a mesh that names points it does not have is refused, not waited for, and the next one is grown', async () => {
    const g = (await Growers.create(1))!; const good = sheet(64);
    try {
      const bad = good.f.slice(); bad[7] = 4_000_000_000; let said = ''; try { await g.grow(good.p, bad); } catch (e) { said = String(e); }
      expect(said).toContain('a tree worker failed'); expect(g.notes.length).toBe(1);
      const t = await g.grow(good.p, good.f); expect([...t.order].sort((a, b) => a - b)).toEqual(Array.from({ length: 64 }, (_, i) => i));
    } finally { g.dispose(); }
  }, 20_000);
});
