import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { BIOMES, forest, grassField, scatter, tree, type Species } from '../src/three/plants.ts';

const mesh = (o: THREE.Object3D, name: string) => o.getObjectByName(name) as THREE.Mesh;
const ALL: Species[] = ['oak', 'maple', 'birch', 'willow', 'acacia', 'pine', 'spruce', 'palm', 'shrub'];

describe('plants', () => {
  test.each(ALL)('%s grows whole: rooted, inside its size, and the same every time', (species) => {
    const a = tree({ species, seed: 5, detail: 0.3 }); const b = tree({ species, seed: 5, detail: 0.3 }); const p = mesh(a.object, `${species}_leaves`).geometry.getAttribute('position');
    expect([...p.array.slice(0, 300)]).toEqual([...mesh(b.object, `${species}_leaves`).geometry.getAttribute('position').array.slice(0, 300)]);
    const box = new THREE.Box3(); for (const m of ['wood', 'leaves']) { const g = mesh(a.object, `${species}_${m}`).geometry; g.computeBoundingBox(); box.union(g.boundingBox!); for (const v of g.getAttribute('position').array) if (!Number.isFinite(v)) throw new Error('not a number'); }
    expect(box.min.y).toBeGreaterThan(-0.6); expect(box.min.y).toBeLessThan(0.05); expect(box.max.y).toBeGreaterThan(a.height * 0.75); expect(box.max.y).toBeLessThan(a.height * 1.35);
    const other = tree({ species, seed: 6, detail: 0.3 }); expect(other.triangles).not.toBe(a.triangles);
  });
  test('far trees use few triangles but keep the crown full', () => {
    const area = (d: number) => { const t = tree({ species: 'oak', seed: 2, height: 15, detail: d }); const g = mesh(t.object, 'oak_leaves').geometry; const p = g.getAttribute('position'); const u = (i: number) => new THREE.Vector3().fromBufferAttribute(p, i); const n = g.index!; let sum = 0; for (let i = 0; i < n.count; i += 3) sum += u(n.getX(i + 1)).sub(u(n.getX(i))).cross(u(n.getX(i + 2)).sub(u(n.getX(i)))).length() / 2; return { sum, tris: t.triangles }; };
    const near = area(1); const far = area(0.03); expect(near.tris / far.tris).toBeGreaterThan(15); expect(far.sum / near.sum).toBeGreaterThan(0.85); expect(far.sum / near.sum).toBeLessThan(1.15);
  });
  test('winter has no leaves on broadleaf trees and still needles on spruce', () => {
    expect(tree({ species: 'birch', season: 'bare', detail: 0.3 }).leaves).toBe(0); expect(tree({ species: 'spruce', season: 'bare', detail: 0.3 }).leaves).toBeGreaterThan(500);
  });
  test('scatter keeps its rules', () => {
    const height = (x: number, z: number) => 0.6 * Math.max(0, x) + 0 * z; const road = { points: [new THREE.Vector3(-80, 0, -20), new THREE.Vector3(80, 0, -20)], radius: 4 };
    const plan = scatter({ size: [160, 160], rules: BIOMES.temperate.map((r) => ({ ...r, slope: r.id === 'oak' ? 20 : r.slope })), height, avoid: [road], seed: 4 });
    const big = ['oak', 'maple', 'birch', 'shrub'].flatMap((id) => plan[id]!.map((s) => ({ ...s, r: BIOMES.temperate.find((r) => r.id === id)!.radius * s.scale })));
    expect(big.length).toBeGreaterThan(80); expect(plan.fern!.length).toBeGreaterThan(100);
    for (let i = 0; i < big.length; i++) { expect(Math.abs(big[i]!.position.z + 20)).toBeGreaterThan(4); for (let j = i + 1; j < big.length; j++) expect(big[i]!.position.distanceTo(big[j]!.position)).toBeGreaterThan(big[i]!.r + big[j]!.r - 1e-6); }
    // The slope for x > 0 is 31 degrees: too steep for these oaks.
    expect(plan.oak!.every((s) => s.position.x < 1)).toBe(true); expect(plan.maple!.some((s) => s.position.x > 5)).toBe(true);
    for (const f of plan.fern!) expect(Math.min(...plan.oak!.map((o) => Math.hypot(o.position.x - f.position.x, o.position.z - f.position.z)))).toBeLessThan(9);
    expect(scatter({ size: [160, 160], rules: BIOMES.meadow, seed: 4 })).toEqual(scatter({ size: [160, 160], rules: BIOMES.meadow, seed: 4 }));
  });
  test('grass and forests stay inside a budget, densest at the camera', () => {
    const focus = [new THREE.Vector3(0, 1.5, 40)]; const g = grassField({ size: [80, 80], density: 2000, focus, max: 60000 }); expect(g.blades).toBeLessThan(62000); expect(g.blades).toBeGreaterThan(20000);
    const at = g.object.geometry.getAttribute('aAt').array; const near = (z0: number, z1: number) => { let n = 0; for (let i = 2; i < at.length; i += 4) if (at[i]! >= z0 && at[i]! < z1) n++; return n; }; expect(near(30, 40)).toBeGreaterThan(near(-40, -30) * 3);
    const spots = Array.from({ length: 400 }, (_, i) => ({ position: new THREE.Vector3((i % 20) * 12 - 120, 0, 30 - Math.floor(i / 20) * 14) })); const f = forest(spots, { species: 'spruce', focus, variants: 2 }); console.log(`400 spruces: ${(f.triangles / 1e6).toFixed(1)}M triangles`); expect(f.triangles).toBeLessThan(400 * 16000);
  });
});
