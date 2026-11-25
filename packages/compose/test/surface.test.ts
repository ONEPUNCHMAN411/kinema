import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { creaseEdges, edgeMask, hemisphereDirections } from '../src/three/surface.ts';

describe('surface masks (C2)', () => {
  test('every edge of a box is a convex crease; altitudes are set only for crease edges', () => {
    const g = new THREE.BoxGeometry(1, 1, 1).toNonIndexed();
    const { alt, bary } = creaseEdges(g);
    // Each triangle has two outer edges (creases) and one diagonal (flat): 2 of 3 altitudes set.
    for (let t = 0; t < g.attributes.position!.count / 3; t++) {
      const a = [alt[t * 9], alt[t * 9 + 1], alt[t * 9 + 2]];
      expect(a.filter((x) => x! > 0).length).toBe(2);
    }
    expect(Array.from(bary.slice(0, 9))).toEqual([1, 0, 0, 0, 1, 0, 0, 0, 1]);
  });

  test('a flat plane has no creases inside, only its open rim', () => {
    const g = new THREE.PlaneGeometry(1, 1, 2, 2).toNonIndexed();
    const { alt } = creaseEdges(g);
    const set = Array.from(alt).filter((x) => x > 0).length / 3; // per-vertex copies of each triangle value
    expect(set).toBe(8); // the 8 triangles touching the rim each have one rim edge
  });

  test('the vertex mask is 0 on split (hard) vertices and on flat smooth areas', () => {
    const box = new THREE.BoxGeometry(1, 1, 1).toNonIndexed();
    box.computeVertexNormals();
    expect(Math.max(...edgeMask(box))).toBe(0);
    const flat = new THREE.PlaneGeometry(1, 1, 4, 4);
    expect(Math.max(...edgeMask(flat))).toBeLessThan(0.01);
  });

  test('hemisphere directions are unit length and above the surface', () => {
    for (const d of hemisphereDirections(32)) {
      expect(d.length()).toBeCloseTo(1, 6);
      expect(d.z).toBeGreaterThan(0);
    }
  });
});
