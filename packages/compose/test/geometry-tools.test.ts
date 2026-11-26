import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { csg, cutHatches } from '../src/three/booleans.ts';
import { buildLod, lodReady, simplifyGeometry, triangles } from '../src/three/lod.ts';

describe('LOD with meshoptimizer (S15)', () => {
  test('a dense sphere simplifies to about the asked ratio', async () => {
    await lodReady();
    const g = new THREE.SphereGeometry(1, 64, 48);
    const full = triangles(g);
    const low = simplifyGeometry(g, 0.1, 0.05);
    expect(triangles(low)).toBeLessThan(full * 0.2);
    expect(triangles(low)).toBeGreaterThan(full * 0.02);
  });
  test('buildLod makes one level per ratio', async () => {
    await lodReady();
    const m = new THREE.Mesh(new THREE.TorusKnotGeometry(1, 0.3, 128, 16), new THREE.MeshStandardMaterial());
    const lod = buildLod(m);
    expect(lod.levels.length).toBe(3);
  });
});

describe('booleans with three-bvh-csg (P5)', () => {
  test('subtracting a box from a box removes volume', () => {
    const a = new THREE.Mesh(new THREE.BoxGeometry(2, 2, 2), new THREE.MeshStandardMaterial());
    const b = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshStandardMaterial());
    b.position.set(1, 1, 1);
    a.updateMatrixWorld();
    b.updateMatrixWorld();
    const out = csg(a, b, 'subtract');
    out.geometry.computeBoundingBox();
    expect(triangles(out.geometry)).toBeGreaterThan(12);
  });
  test('hatches are cut into a hull', () => {
    const hull = new THREE.Mesh(new THREE.BoxGeometry(4, 1, 2), new THREE.MeshStandardMaterial());
    hull.updateMatrixWorld();
    const cut = cutHatches(hull, { count: 4, seed: 2, size: 0.08 });
    expect(triangles(cut.geometry)).toBeGreaterThan(12);
  });
});
