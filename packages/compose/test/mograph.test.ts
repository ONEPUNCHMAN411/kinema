import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import {
  cloneLayout,
  buildInstancedClones,
  checkCloneBudget,
  applyField,
  plainEffector,
  randomEffector,
  pushApartEffector,
  inheritanceEffector,
  deformGeometry,
  signals,
  motionPreset,
} from '../src/three/index.ts';

describe('motion systems (Step 8: Workstream D, P14, P15, P19)', () => {
  test('cloners generate exact counts and deterministic layouts', () => {
    expect(cloneLayout({ kind: 'linear', count: 5, step: [1, 0, 0], centered: true }).length).toBe(5);
    expect(cloneLayout({ kind: 'grid', count: [2, 3, 2], spacing: [1, 1, 1] }).length).toBe(12);
    const rad = cloneLayout({ kind: 'radial', count: 6, radius: 3, align: true });
    expect(rad.length).toBe(6);
    expect(rad[0]!.position.length()).toBeCloseTo(3, 5);
    expect(cloneLayout({ kind: 'spiral', count: 8, radiusStart: 1, radiusEnd: 4, turns: 2, height: 5 }).length).toBe(8);
    expect(cloneLayout({ kind: 'honeycomb', cols: 3, rows: 4, spacing: 1 }).length).toBe(12);
    expect(cloneLayout({ kind: 'spline', count: 10, points: [[0, 0, 0], [2, 1, 0], [4, 0, 2]], align: true }).length).toBe(10);
  });

  test('fields, effectors, push-apart and inheritance work cleanly', () => {
    const a = cloneLayout({ kind: 'linear', count: 5, step: [1, 0, 0], centered: true });
    applyField(a, { kind: 'spherical', center: [0, 0, 0], radius: 1.5 });
    expect(a[2]!.weight).toBeCloseTo(1, 5);
    expect(a[0]!.weight).toBeCloseTo(0, 5);
    plainEffector(a, { position: [0, 2, 0] });
    expect(a[2]!.position.y).toBeCloseTo(2, 5);
    expect(a[0]!.position.y).toBeCloseTo(0, 5);

    const dup = cloneLayout({ kind: 'linear', count: 3, step: [0.1, 0, 0] });
    pushApartEffector(dup, 1.0, 8);
    expect(dup[0]!.position.distanceTo(dup[1]!.position)).toBeGreaterThan(0.95);

    const b = cloneLayout({ kind: 'radial', count: 5, radius: 4 });
    const blended = inheritanceEffector(a, b, 0.5);
    expect(blended.length).toBe(5);
  });

  test('deformGeometry, CLONE-BUDGET, signals and motionPreset are deterministic', () => {
    const box = new THREE.BoxGeometry(1, 2, 1, 2, 6, 2);
    const twisted = deformGeometry(box, { kind: 'twist', anglePerUnit: Math.PI * 0.5 });
    expect(twisted.attributes.position.count).toBe(box.attributes.position.count);
    expect(checkCloneBudget(box, 100, 100_000).ok).toBe(true);
    expect(checkCloneBudget(box, 100_000, 1000).ok).toBe(false);
    const mesh = buildInstancedClones(box, new THREE.MeshStandardMaterial(), cloneLayout({ kind: 'linear', count: 4, step: [1, 0, 0] }));
    expect(mesh.count).toBe(4);
    expect(signals.pingPong(0.5, 1.0)).toBeCloseTo(1.0, 6);
    expect(motionPreset('dropSettle', 1.0).offsetY).toBeCloseTo(0, 6);
    expect(motionPreset('unfold', 0.0).rotX).toBeCloseTo(-Math.PI * 0.5, 6);
  });
});
