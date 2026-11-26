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

import { greeble } from '../src/three/greeble.ts';

describe('greebles (C4)', () => {
  const model = () => {
    const g = new THREE.Group();
    g.add(new THREE.Mesh(new THREE.BoxGeometry(4, 1, 2), new THREE.MeshStandardMaterial({ color: 0xcccccc })));
    return g;
  };
  test('parts are deterministic per seed and sit on the hull', () => {
    const a = greeble(model(), { seed: 5 });
    const b = greeble(model(), { seed: 5 });
    const count = (g: THREE.Group) => g.children.reduce((n, c) => n + (c as THREE.InstancedMesh).count, 0);
    expect(count(a)).toBeGreaterThan(100);
    expect(count(a)).toBe(count(b));
    const box = new THREE.Box3(new THREE.Vector3(-2.3, -0.8, -1.3), new THREE.Vector3(2.3, 0.8, 1.3));
    const m = new THREE.Matrix4();
    const p = new THREE.Vector3();
    for (const c of a.children as THREE.InstancedMesh[]) {
      for (let i = 0; i < c.count; i++) {
        c.getMatrixAt(i, m);
        expect(box.containsPoint(p.setFromMatrixPosition(m))).toBe(true);
      }
    }
  });
  test('an asymmetric model gets no mirrored parts off its surface', () => {
    const g = new THREE.Group();
    const m = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshStandardMaterial());
    m.position.x = 3; // entirely on +X: mirror points at -X are in empty space
    g.add(m);
    const parts = greeble(g, { seed: 2 });
    const mm = new THREE.Matrix4();
    const p = new THREE.Vector3();
    for (const c of parts.children as THREE.InstancedMesh[]) {
      for (let i = 0; i < c.count; i++) {
        c.getMatrixAt(i, mm);
        expect(p.setFromMatrixPosition(mm).x).toBeGreaterThan(2);
      }
    }
  });
});

import { navLights } from '../src/three/navLights.ts';

describe('nav lights (L1.5)', () => {
  test('red on the port extreme, green on starboard, strobes flash at the set rate', () => {
    const g = new THREE.Group();
    g.add(new THREE.Mesh(new THREE.BoxGeometry(6, 1, 10), new THREE.MeshStandardMaterial()));
    const nav = navLights(g, { strobeRate: 60 });
    const [port, star, tail] = nav.group.children as THREE.Mesh[];
    expect(port!.position.x).toBeCloseTo(-3, 5); // forward -Z: left is -X
    expect(star!.position.x).toBeCloseTo(3, 5);
    expect(tail!.position.z).toBeCloseTo(5, 5);
    expect((port!.material as THREE.MeshBasicMaterial).color.r).toBeGreaterThan((port!.material as THREE.MeshBasicMaterial).color.g);
    const strobe = nav.group.children[3]!;
    let flashes = 0;
    let prev = false;
    for (let f = 0; f < 600; f++) {
      nav.update(f / 60);
      if (strobe.visible && !prev) flashes++;
      prev = strobe.visible;
    }
    expect(flashes).toBe(10); // 60 per minute over 10 s
  });
});
