import { describe, expect, test } from 'bun:test';
import { PyroSim, type PyroSpec } from '../src/three/pyro.ts';

const fire: PyroSpec = { n: 20, sources: [{ at: [0.5, 0.15, 0.5], radius: 0.12, fuel: 6, temperature: 2, velocity: [0, 0.3, 0], stop: 0.6 }] };

describe('pyro solver (E4)', () => {
  test('projection makes the velocity field (nearly) divergence-free', () => {
    const s = new PyroSim({ n: 16, sources: [] });
    // A smooth, divergent field. Collocated central differences
    // cannot see checkerboard modes, so a smooth field is the meaningful test.
    const n = s.n;
    for (let z = 0; z < n; z++) for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      const i = (z * n + y) * n + x;
      // Zero net flux (a closed box cannot drain a net source; no projection could remove one).
      s.u[i] = Math.sin(((2 * Math.PI) * x) / (n - 1)) * Math.cos(((2 * Math.PI) * y) / (n - 1));
      s.v[i] = Math.sin(((2 * Math.PI) * y) / (n - 1)) * 0.8;
      s.w[i] = Math.sin(((2 * Math.PI) * z) / (n - 1)) * 0.6;
    }
    const before = s.divergence();
    s.project(600);
    expect(s.divergence()).toBeLessThan(before * 0.35);
  });

  test('hot smoke rises: the centre of mass of smoke goes up over time', () => {
    const s = new PyroSim(fire);
    const height = () => {
      const n = s.n;
      let m = 0, y = 0;
      for (let z = 0; z < n; z++) for (let yy = 0; yy < n; yy++) for (let x = 0; x < n; x++) {
        const d = s.density[(z * n + yy) * n + x]!;
        m += d;
        y += d * yy;
      }
      return y / Math.max(1e-9, m);
    };
    s.at(0.4);
    const early = height();
    s.at(1.4);
    expect(height()).toBeGreaterThan(early + 1);
    expect(s.total(s.temperature)).toBeGreaterThan(0);
  });

  test('scrubbing back gives the same field as playing forward, and a time scale speeds it up', () => {
    const a = new PyroSim(fire);
    a.at(1.0);
    const at05 = Array.from(a.at(0.5).density.slice(0, 400));
    const b = new PyroSim(fire);
    expect(Array.from(b.at(0.5).density.slice(0, 400))).toEqual(at05);
    const fast = new PyroSim({ ...fire, timeScale: (t) => (t < 0.3 ? 2.5 : 1) });
    fast.at(0.3);
    const slow = new PyroSim(fire).at(0.3);
    expect(fast.total(fast.density)).toBeGreaterThan(slow.total(slow.density));
  });
});
