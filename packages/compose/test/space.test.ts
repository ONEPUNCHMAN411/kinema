import { describe, expect, test } from 'bun:test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import * as THREE from 'three';
import { asteroidField, asteroidGeometry, gasGiant, ringSystem } from '../src/three/space.ts';
import { renderStill } from '../src/render/renderer.ts';

describe('space', () => {
  test('asteroids: small ones dominate, none touch, and the path stays clear', () => {
    const points = [new THREE.Vector3(0, 0, 60), new THREE.Vector3(0, 0, -60)];
    const f = asteroidField({ count: 600, box: [60, 25, 60], size: [0.3, 6], seed: 3, detail: 2, clear: { points, radius: 4 } });
    expect(f.rocks.length).toBe(600);
    const over = (r: number) => f.rocks.filter((x) => x.radius > r).length;
    // Twice the size, about 2^2.5 = 5.7 times fewer.
    expect(over(0.4) / over(0.8)).toBeGreaterThan(4); expect(over(0.4) / over(0.8)).toBeLessThan(8);
    for (let i = 0; i < 600; i++) {
      const a = f.rocks[i]!; expect(Math.hypot(a.position.x, a.position.y)).toBeGreaterThan(4 + a.radius);
      for (let j = i + 1; j < 600; j++) expect(a.position.distanceTo(f.rocks[j]!.position)).toBeGreaterThan(a.radius + f.rocks[j]!.radius);
    }
    const again = asteroidField({ count: 600, box: [60, 25, 60], size: [0.3, 6], seed: 3, detail: 2, clear: { points, radius: 4 } });
    expect(again.rocks[599]!.position.toArray()).toEqual(f.rocks[599]!.position.toArray());
  });
  test('a rock stays inside the room its neighbours leave it, and has no open seams', () => {
    for (let seed = 1; seed < 8; seed++) {
      const g = asteroidGeometry(seed, 3); g.computeBoundingBox(); const p = g.getAttribute('position'); let far = 0;
      for (let i = 0; i < p.count; i++) far = Math.max(far, Math.hypot(p.getX(i), p.getY(i), p.getZ(i)));
      expect(far).toBeLessThan(2.4); expect(far).toBeGreaterThan(0.8); expect(Number.isFinite(far)).toBe(true);
      const edges = new Map<string, number>(); const key = (i: number) => `${p.getX(i).toFixed(5)},${p.getY(i).toFixed(5)},${p.getZ(i).toFixed(5)}`;
      for (let i = 0; i < p.count; i += 3) for (let k = 0; k < 3; k++) { const e = [key(i + k), key(i + (k + 1) % 3)].sort().join('|'); edges.set(e, (edges.get(e) ?? 0) + 1); }
      expect([...edges.values()].every((n) => n === 2)).toBe(true);
    }
  });
  test('rings and planet shadow each other', () => {
    const sun = new THREE.Vector3(1, 1, 0); const g = gasGiant({ radius: 5, sun }); const r = ringSystem({ inner: 7, outer: 12, sun }); r.mesh.rotation.x = 0.4; g.castOn(r);
    expect((r.mesh.material as THREE.ShaderMaterial).uniforms.uPlanet!.value.w).toBe(5);
    const u = (g.mesh.material as THREE.ShaderMaterial).uniforms; expect(u.uRing!.value.w).toBe(1); expect(u.uRingN!.value.z).toBeCloseTo(Math.sin(0.4), 5);
  });
  test('the black hole casts the shadow general relativity predicts', async () => {
    const out = path.join(mkdtempSync(path.join(tmpdir(), 'space-')), 's.png');
    await renderStill({ entry: path.join(import.meta.dir, '../examples/space-lab/index.tsx'), compositionId: 'space-lab', frame: 0, props: { shot: 'shadow' }, outFile: out });
    const raw = Bun.spawnSync(['ffmpeg', '-nostdin', '-v', 'error', '-i', out, '-f', 'rawvideo', '-pix_fmt', 'gray', '-']).stdout; let dark = 0;
    for (let y = 150; y < 390; y++) for (let x = 360; x < 600; x++) if (raw[y * 960 + x]! < 40) dark++;
    // Light closer than 3 sqrt(3) / 2 horizon radii falls in; seen from 24 radii away.
    const h = Math.sqrt(6.75 / (1 + 6.75 / 24 ** 3)); const want = Math.tan(Math.asin(h / 24)) * 270 / Math.tan(25 * Math.PI / 180);
    const got = Math.sqrt(dark / Math.PI); console.log(`shadow radius: ${got.toFixed(2)} px, theory ${want.toFixed(2)} px`);
    expect(Math.abs(got - want)).toBeLessThan(want * 0.02);
  }, 60000);
});
