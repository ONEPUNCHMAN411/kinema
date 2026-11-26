import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { countTriangles, measureCoverage, setTier, tierBudgetProblems } from '../src/three/tier.ts';

function camera(): THREE.PerspectiveCamera {
  const c = new THREE.PerspectiveCamera(60, 16 / 9, 0.1, 1000);
  c.position.set(0, 0, 10);
  c.lookAt(0, 0, 0);
  c.updateMatrixWorld();
  c.updateProjectionMatrix();
  return c;
}

function box(size: number, z = 0): THREE.Mesh {
  const m = new THREE.Mesh(new THREE.BoxGeometry(size, size, size), new THREE.MeshBasicMaterial());
  m.position.z = z;
  m.updateMatrixWorld();
  return m;
}

describe('asset tiers', () => {
  test('a far small background asset covers little, a near one covers the frame', () => {
    const scene = new THREE.Scene();
    scene.add(setTier(box(0.5, -50), 'background', 'far-tower'));
    scene.add(setTier(box(4, 6), 'background', 'near-tower'));
    scene.updateMatrixWorld();
    const cov = Object.fromEntries(measureCoverage(scene, camera()).map((c) => [c.asset, c.share]));
    expect(cov['far-tower']).toBeLessThan(0.01);
    expect(cov['near-tower']).toBeGreaterThan(0.5);
  });

  test('an asset behind the camera covers nothing; one the camera sits inside covers everything', () => {
    const scene = new THREE.Scene();
    scene.add(setTier(box(1, 20), 'mid', 'behind'));
    scene.add(setTier(box(30, 10), 'hero', 'around'));
    scene.updateMatrixWorld();
    const cov = Object.fromEntries(measureCoverage(scene, camera()).map((c) => [c.asset, c.share]));
    expect(cov['behind']).toBe(0);
    expect(cov['around']).toBe(1);
  });

  test('only the outermost tag counts, and instances of one asset report the largest', () => {
    const scene = new THREE.Scene();
    const ship = setTier(new THREE.Group(), 'hero', 'ship');
    ship.add(setTier(box(1), 'background', 'bolt'));
    scene.add(ship);
    scene.add(setTier(box(0.2, -5), 'background', 'rock'));
    scene.add(setTier(box(2, 0), 'background', 'rock'));
    scene.updateMatrixWorld();
    const cov = measureCoverage(scene, camera());
    expect(cov.map((c) => c.asset).sort()).toEqual(['rock', 'ship']);
    const rock = cov.find((c) => c.asset === 'rock')!;
    expect(rock.share).toBeGreaterThan(0.02);
  });

  test('budgets count triangles against the tier', () => {
    const g = new THREE.Group();
    g.add(new THREE.Mesh(new THREE.SphereGeometry(1, 256, 128)));
    expect(countTriangles(g)).toBeGreaterThan(50_000);
    expect(tierBudgetProblems(g, 'background').length).toBe(1);
    expect(tierBudgetProblems(g, 'hero').length).toBe(0);
  });
});
