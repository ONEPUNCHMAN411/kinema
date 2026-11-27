import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { FABRICS, applyDrape, bakeDrape, bakeHash, bakeStrands, framePositions, refineMesh, simInventory, weldGeometry } from '../src/three/drape.ts';

/** A 0.4 x 1 m strip hanging from its top edge. */
function strip(): THREE.BufferGeometry {
  const g = new THREE.PlaneGeometry(0.4, 1, 6, 16);
  g.translate(0, -0.5, 0);
  return g;
}
const top = (p: THREE.Vector3) => p.y > -1e-6;

describe('cloth', () => {
  test('a bake is identical every time (determinism contract)', () => {
    const opts = { fabric: 'silk' as const, pin: top, wind: { velocity: [3, 0, 0.5] as [number, number, number], gust: 0.5, turbulence: 0.4 }, seed: 3 };
    expect(bakeHash(bakeDrape(strip(), 30, opts))).toBe(bakeHash(bakeDrape(strip(), 30, opts)));
  });

  test('pins hold, cloth hangs without stretching, and wind pushes it downwind', () => {
    const still = bakeDrape(strip(), 45, { fabric: 'cotton', pin: top });
    const last = still.positions[44]!;
    const rest = still.mesh.rest;
    for (let i = 0; i < still.mesh.rest.length / 3; i++) if (rest[3 * i + 1]! > -1e-6) expect(last[3 * i + 1]).toBeCloseTo(rest[3 * i + 1]!, 5);
    expect(Math.max(...still.stats.map((s) => s.maxStrain))).toBeLessThan(0.03);
    // Wind across the face pushes it downwind; wind along it (edge-on) still pulls by skin friction.
    const mean = (p: Float32Array, k: number) => { let s = 0; for (let i = k; i < p.length; i += 3) s += p[i]!; return s / (p.length / 3); };
    const across = bakeDrape(strip(), 45, { fabric: 'silk', pin: top, wind: { velocity: [0, 0, 6], turbulence: 0 } });
    expect(mean(across.positions[44]!, 2)).toBeGreaterThan(mean(still.positions[44]!, 2) + 0.1);
    const along = bakeDrape(strip(), 45, { fabric: 'silk', pin: top, wind: { velocity: [0, -8, 0], turbulence: 0 } });
    expect(mean(along.positions[44]!, 1)).toBeLessThan(mean(still.positions[44]!, 1));
  });

  test('gravity matches free fall in the chosen units', () => {
    // An unpinned scrap falls 0.5 g t^2: after 0.5 s that is 1.226 m, or 122.6 units at 1 cm per unit.
    const g = new THREE.PlaneGeometry(0.01, 0.01, 1, 1);
    g.rotateX(-Math.PI / 2);
    const m = bakeDrape(g, 16, { fabric: { ...FABRICS.leather, drag: 0 }, fps: 30, metresPerUnit: 1 });
    const cm = bakeDrape(g.clone().scale(100, 100, 100), 16, { fabric: { ...FABRICS.leather, drag: 0 }, fps: 30, metresPerUnit: 0.01 });
    const t = 15 / 30;
    expect(-m.positions[15]![1]!).toBeCloseTo(0.5 * 9.81 * t * t, 1);
    expect(-cm.positions[15]![1]! / 100).toBeCloseTo(0.5 * 9.81 * t * t, 1);
  });

  test('nothing ends up inside a collider', () => {
    const g = new THREE.PlaneGeometry(1.2, 1.2, 16, 16);
    g.rotateX(-Math.PI / 2);
    g.translate(0, 0.6, 0);
    const b = bakeDrape(g, 40, { fabric: 'cotton', colliders: [{ type: 'sphere', center: [0, 0, 0], radius: 0.4 }], thickness: 0.01 });
    const p = b.positions[39]!;
    for (let i = 0; i < p.length; i += 3) expect(Math.hypot(p[i]!, p[i + 1]!, p[i + 2]!)).toBeGreaterThan(0.4);
  });

  test('inflate pillows a closed box without tearing it', () => {
    const g = refineMesh(new THREE.BoxGeometry(0.6, 0.6, 0.2), 0.1);
    const welded = weldGeometry(g);
    const vol = (pos: ArrayLike<number>) => {
      let v = 0;
      const T = welded.tris;
      for (let e = 0; e < T.length; e += 3) {
        const [a, b, c] = [3 * T[e]!, 3 * T[e + 1]!, 3 * T[e + 2]!];
        v += pos[a]! * (pos[b + 1]! * pos[c + 2]! - pos[b + 2]! * pos[c + 1]!) - pos[a + 1]! * (pos[b]! * pos[c + 2]! - pos[b + 2]! * pos[c]!) + pos[a + 2]! * (pos[b]! * pos[c + 1]! - pos[b + 1]! * pos[c]!);
      }
      return v / 6;
    };
    const b = bakeDrape(g, 60, { fabric: { density: 0.2, stretch: 2e-6, bend: 0.05, damping: 3, drag: 0.3 }, gravity: 0, stylisedTime: true, inflate: { pressure: 2 } });
    // The eye reads the 98th-percentile stretch; the corner edges of an inflated box always peak.
    const v0 = vol(welded.rest);
    // A flat box gains volume by pillowing even with nearly inextensible fabric.
    expect(vol(b.positions[59]!) / v0).toBeGreaterThan(1.15);
    expect(b.failedAt).toBeUndefined();
    expect(Math.max(...b.stats.map((s) => s.strainP98))).toBeLessThan(0.05);
  });

  test('applyDrape poses the mesh, blends fractional frames and tags the manifest record', () => {
    const geo = strip();
    const b = bakeDrape(geo, 10, { fabric: 'silk', pin: top, name: 'sash', wind: { velocity: [4, 0, 0] } });
    const mesh = new THREE.Mesh(geo, new THREE.MeshBasicMaterial());
    const scene = new THREE.Scene();
    scene.add(mesh);
    applyDrape(mesh, b, 5.5);
    const mid = framePositions(b, 5.5);
    const a = b.positions[5]!, c = b.positions[6]!;
    expect(mid[30]).toBeCloseTo((a[30]! + c[30]!) / 2, 6);
    const inv = simInventory(scene);
    expect(inv.length).toBe(1);
    expect(inv[0]!.name).toBe('sash');
    expect(inv[0]!.gravityRatio).toBe(1);
  });
});

describe('refinement and failure', () => {
  test('refineMesh splits long edges and keeps a closed mesh closed (no T-junctions)', () => {
    const g = refineMesh(new THREE.BoxGeometry(1, 0.3, 0.2), 0.08);
    const w = weldGeometry(g);
    const uses = new Map<string, number>();
    for (let t = 0; t < w.tris.length; t += 3)
      for (let k = 0; k < 3; k++) {
        const a = w.tris[t + k]!, b = w.tris[t + ((k + 1) % 3)]!;
        const key = a < b ? `${a}_${b}` : `${b}_${a}`;
        uses.set(key, (uses.get(key) ?? 0) + 1);
      }
    expect([...uses.values()].every((c) => c === 2)).toBe(true);
    let longest = 0;
    for (let t = 0; t < w.tris.length; t += 3)
      for (let k = 0; k < 3; k++) {
        const a = w.tris[t + k]!, b = w.tris[t + ((k + 1) % 3)]!;
        longest = Math.max(longest, Math.hypot(w.rest[3 * a]! - w.rest[3 * b]!, w.rest[3 * a + 1]! - w.rest[3 * b + 1]!, w.rest[3 * a + 2]! - w.rest[3 * b + 2]!));
      }
    expect(longest).toBeLessThanOrEqual(0.08 + 1e-9);
  });

  test('a solver blow-up freezes the bake and is recorded', () => {
    const g = new THREE.PlaneGeometry(0.4, 0.4, 4, 4);
    const b = bakeDrape(g, 20, { fabric: 'cotton', gravity: Number.MAX_VALUE, stylisedTime: true });
    expect(b.failedAt).toBeDefined();
    expect(b.positions.every((p) => p.every(Number.isFinite))).toBe(true);
    expect(b.positions.length).toBe(20);
  });
});

describe('strands', () => {
  test('strands keep their length and their roots follow the root transform', () => {
    const roots: [number, number, number][] = [[0, 1, 0], [0.1, 1, 0]];
    const dirs: [number, number, number][] = [[0, -1, 0], [0, -1, 0]];
    const b = bakeStrands(30, { roots, directions: dirs, length: 0.5, segments: 10, fabric: 'hair', rootMatrix: (t) => new THREE.Matrix4().makeTranslation(t, 0, 0) });
    const p = b.positions[29]!;
    const t = 29 / 30;
    expect(p[0]).toBeCloseTo(t, 6);
    let len = 0;
    for (let i = 0; i < 10; i++) len += Math.hypot(p[3 * (i + 1)]! - p[3 * i]!, p[3 * (i + 1) + 1]! - p[3 * i + 1]!, p[3 * (i + 1) + 2]! - p[3 * i + 2]!);
    expect(len).toBeCloseTo(0.5, 2);
  });
});
