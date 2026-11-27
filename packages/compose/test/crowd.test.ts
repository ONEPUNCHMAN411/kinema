import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { bakeCrowd, walkSpeedOf } from '../src/three/crowd.ts';
import { Figure } from '../src/three/figure.ts';

// A 20 x 20 square with a cross through the middle.
const graph = {
  nodes: [[-10, -10], [10, -10], [10, 10], [-10, 10], [0, -10], [0, 10], [-10, 0], [10, 0], [0, 0]] as [number, number][],
  edges: [[0, 4], [4, 1], [1, 7], [7, 2], [2, 5], [5, 3], [3, 6], [6, 0], [4, 8], [8, 5], [6, 8], [8, 7]] as [number, number][],
};

describe('crowd', () => {
  test('a bake repeats exactly, keeps agents apart and near the paths', () => {
    const a = bakeCrowd({ graph, count: 30, frames: 120, seed: 4 });
    const b = bakeCrowd({ graph, count: 30, frames: 120, seed: 4 });
    expect(Array.from(a.positions[119]!)).toEqual(Array.from(b.positions[119]!));
    // Personal radius 0.28: centres rarely closer than one radius.
    expect(a.minGap).toBeGreaterThan(0.28);
    const segDist = (x: number, z: number) => Math.min(...graph.edges.map(([i, j]) => {
      const [ax, az] = graph.nodes[i]!, [bx, bz] = graph.nodes[j]!;
      const t = Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (z - az) * (bz - az)) / ((bx - ax) ** 2 + (bz - az) ** 2)));
      return Math.hypot(x - ax - t * (bx - ax), z - az - t * (bz - az));
    }));
    const P = a.positions[119]!;
    for (let i = 0; i < 30; i++) expect(segDist(P[2 * i]!, P[2 * i + 1]!)).toBeLessThan(1.2 + 1.5);
    const S = a.speeds[119]!;
    for (let i = 0; i < 30; i++) expect(S[i]!).toBeLessThan(1.5 * 1.3 + 1e-6);
  });
});

describe('walk speed from the clip', () => {
  test('an in-place walk measures its stride speed', () => {
    // A leg whose foot sweeps back 0.6 units over 0.5 s while planted, then lifts and returns.
    const scene = new THREE.Group();
    const hips = new THREE.Bone(); hips.name = 'Hips'; hips.position.set(0, 1, 0);
    const up = new THREE.Bone(); up.name = 'UpperLeg.L';
    const low = new THREE.Bone(); low.name = 'LowerLeg.L'; low.position.set(0, -0.5, 0);
    const foot = new THREE.Bone(); foot.name = 'Foot.L'; foot.position.set(0, -0.5, 0);
    hips.add(up); up.add(low); low.add(foot); scene.add(hips);
    // Move the foot via the lower leg's position: planted sweep from z +0.3 to -0.3, then a raised return.
    const times = [0, 0.5, 0.75, 1];
    const values = [0, -0.5, 0.3, 0, -0.5, -0.3, 0, -0.35, 0, 0, -0.5, 0.3];
    const clip = new THREE.AnimationClip('Walk', 1, [new THREE.VectorKeyframeTrack('LowerLeg.L.position', times, values)]);
    const f = new Figure({ scene, animations: [clip] });
    expect(walkSpeedOf(f, 'Walk', 80)).toBeCloseTo(1.2, 1);
  });
});
