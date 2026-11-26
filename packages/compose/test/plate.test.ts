import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { plateDepth } from '../src/three/plate.ts';

describe('depth-aware plates (E5)', () => {
  test('a plate distance maps to the same depth three.js stores for a point there', () => {
    const cam = new THREE.PerspectiveCamera(40, 16 / 9, 0.5, 500);
    cam.updateMatrixWorld();
    cam.updateProjectionMatrix();
    for (const [u, v, dist] of [[0.5, 0.5, 10], [0.1, 0.8, 37], [0.9, 0.2, 120]] as const) {
      // The world point `dist` along the ray through (u, v).
      const ndc = new THREE.Vector3(u * 2 - 1, v * 2 - 1, 0.5).unproject(cam);
      const dir = ndc.sub(cam.position).normalize();
      const p = cam.position.clone().addScaledVector(dir, dist).project(cam);
      expect(plateDepth(dist, [u, v], cam)).toBeCloseTo(p.z * 0.5 + 0.5, 5);
    }
  });

  test('nearer is smaller, and the far plane clamps to 1', () => {
    const cam = { near: 0.1, far: 100, fov: 50, aspect: 1.5 };
    expect(plateDepth(5, [0.5, 0.5], cam)).toBeLessThan(plateDepth(50, [0.5, 0.5], cam));
    expect(plateDepth(1000, [0.5, 0.5], cam)).toBe(1);
  });
});
