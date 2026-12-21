import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { brokenMesh, destroy, fracture, type DestroyBake } from '../src/three/destruct.ts';

const V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
const cube = (s = 1) => fracture(new THREE.BoxGeometry(s, s, s), { pieces: 1 });
/** Where a piece's centre is on a frame. */
const at = (b: DestroyBake, p: number, f: number) => { const k = (f * b.pieces.length + p) * 7; return b.pieces[p]!.centre.clone().applyQuaternion(new THREE.Quaternion().fromArray(b.poses, k + 3)).add(new THREE.Vector3().fromArray(b.poses, k)); };
const strong = { density: 1000, strength: 1e12, friction: 0.6, bounce: 0 };

describe('fracture', () => {
  test.each(['chunks', 'glass', 'splinters'] as const)('%s: pieces fill the solid exactly and touch their neighbours', (pattern) => {
    const size = pattern === 'glass' ? [2, 1.5, 0.02] : [2, 1, 0.5]; const f = fracture(new THREE.BoxGeometry(...(size as [number, number, number])), { pieces: 90, pattern, rough: 0, seed: 3, focus: [V(0.3, 0.1, 0)] }); const want = size[0]! * size[1]! * size[2]!;
    expect(f.pieces.length).toBeGreaterThan(50); expect(Math.abs(f.volume - want) / want).toBeLessThan(1e-3); expect(f.bonds.length).toBeGreaterThan(f.pieces.length);
    if (pattern === 'splinters') { let tall = 0; for (const p of f.pieces) { p.geometry.computeBoundingBox(); const s = p.geometry.boundingBox!.getSize(V(0, 0, 0)); if (s.y > Math.max(s.x, s.z)) tall++; } expect(tall / f.pieces.length).toBeGreaterThan(0.8); }
  });
  test('rough faces of a crack still fit: total volume is unchanged', () => {
    const f = fracture(new THREE.BoxGeometry(2, 2, 2), { pieces: 40, rough: 0.05 }); expect(Math.abs(f.volume - 8) / 8).toBeLessThan(2e-3);
  });
  test('a solid with a hole is cut with booleans and keeps its volume', () => {
    const ring = new THREE.TorusGeometry(1, 0.35, 16, 32); const f = fracture(ring, { pieces: 24, seed: 2 }); const g = ring.toNonIndexed().getAttribute('position'); let want = 0; const [a, b, c] = [V(0, 0, 0), V(0, 0, 0), V(0, 0, 0)]; for (let i = 0; i < g.count; i += 3) { a.fromBufferAttribute(g, i); b.fromBufferAttribute(g, i + 1); c.fromBufferAttribute(g, i + 2); want += a.dot(b.cross(c)) / 6; }
    expect(Math.abs(f.volume - want) / want).toBeLessThan(0.02);
  });
});

describe('rigid bodies', () => {
  test('free fall follows g t^2 / 2, and a landed cube rests on the ground', () => {
    const b = destroy({ frames: 72, solids: [{ fracture: cube(), material: strong, position: V(0, 5, 0) }] });
    expect(at(b, 0, 12).y).toBeCloseTo(5 - 4.905 * 0.25, 1); expect(Math.abs(at(b, 0, 71).y - 0.5)).toBeLessThan(0.01); expect(b.stats.deepest).toBeLessThan(0.08);
  });
  test('a stack of eight stays standing', () => {
    const b = destroy({ frames: 120, solids: Array.from({ length: 8 }, (_, i) => ({ fracture: cube(0.5), material: strong, position: V(0, 0.25 + i * 0.501, 0) })) });
    for (let i = 0; i < 8; i++) { const p = at(b, i, 119); expect(Math.hypot(p.x, p.z)).toBeLessThan(0.02); expect(Math.abs(p.y - 0.25 - i * 0.5)).toBeLessThan(0.02); }
  });
  test('friction holds a block on a gentle slope and lets it slide on a steep one', () => {
    const run = (deg: number) => { const q = new THREE.Quaternion().setFromAxisAngle(V(0, 0, 1), THREE.MathUtils.degToRad(deg)); const ramp = new THREE.BoxGeometry(12, 0.4, 3).applyQuaternion(q); const b = destroy({ frames: 48, ground: null, statics: [ramp], solids: [{ fracture: cube(0.5), material: strong, rotation: q, position: V(0, 0.452, 0).applyQuaternion(q) }] }); return at(b, 0, 47).distanceTo(at(b, 0, 0)); };
    // Friction of the pair is sqrt(0.6 x 0.5) = 0.55: the limit is 28.7 degrees. At 40 it slides by (sin - mu cos) g t^2 / 2.
    expect(run(24)).toBeLessThan(0.03); const t = 47 / 24; const a = THREE.MathUtils.degToRad(40); expect(Math.abs(run(40) - (Math.sin(a) - Math.sqrt(0.3) * Math.cos(a)) * 4.905 * t * t)).toBeLessThan(0.05);
  });
  test('a collision in free space keeps the total momentum', () => {
    const b = destroy({ frames: 40, ground: null, gravity: 0, solids: [{ fracture: cube(1), material: strong, position: V(-2, 0, 0), velocity: V(4, 0, 0) }, { fracture: cube(0.7), material: strong, position: V(1, 0.3, 0.1) }] });
    const v = (p: number) => at(b, p, 39).sub(at(b, p, 35)).multiplyScalar(24 / 4); const total = v(0).multiplyScalar(1).add(v(1).multiplyScalar(0.343)); expect(total.x).toBeCloseTo(4, 1); expect(Math.abs(total.y)).toBeLessThan(0.05); expect(v(1).x).toBeGreaterThan(1);
  });
});

describe('destruction', () => {
  const wall = () => fracture(new THREE.BoxGeometry(4, 2.5, 0.25).translate(0, 1.25, 0), { pieces: 120, seed: 2, focus: [V(0.4, 1.4, 0)] });
  const held = (c: THREE.Vector3) => c.y < 0.25;
  test('an untouched wall stands still; a blast opens it; the same options give the same bytes', () => {
    const calm = destroy({ frames: 24, solids: [{ fracture: wall(), material: 'concrete', anchored: held }] }); expect(calm.stats.brokenBonds).toBe(0);
    const go = () => destroy({ frames: 48, solids: [{ fracture: wall(), material: 'brick', anchored: held }], blasts: [{ t: 0.25, at: V(0.4, 1.4, -0.4), radius: 0.9, speed: 8 }] }); const a = go(); const b = go();
    expect(a.stats.brokenBonds).toBeGreaterThan(40); expect(Buffer.from(a.poses.buffer).equals(Buffer.from(b.poses.buffer))).toBe(true); expect(a.events.length).toBeGreaterThan(40); for (const v of a.poses) if (!Number.isFinite(v)) throw new Error('not a number');
    for (let p = 0; p < a.pieces.length; p++) expect(at(a, p, 47).y).toBeGreaterThan(-0.1); console.log(`wall: ${a.pieces.length} pieces, ${a.stats.bodies} bodies, ${Math.round(a.stats.ms)} ms for 2 s, deepest overlap ${(a.stats.deepest * 1000).toFixed(1)} mm`);
  });
  test('weight alone brings down a roof whose support is gone, but not one that is held', () => {
    const slab = () => fracture(new THREE.BoxGeometry(9, 0.3, 1.2).translate(0, 3, 0), { pieces: 110, seed: 5 }); const both = destroy({ frames: 24, solids: [{ fracture: slab(), material: 'concrete', anchored: (c) => Math.abs(c.x) > 4 }] }); const weak = destroy({ frames: 36, solids: [{ fracture: slab(), material: { density: 2400, strength: 6e4, friction: 0.7, bounce: 0.05 }, anchored: (c) => c.x < -4 }] });
    expect(both.stats.brokenBonds).toBe(0); expect(weak.stats.brokenBonds).toBeGreaterThan(5); let low = 9; for (let p = 0; p < weak.pieces.length; p++) low = Math.min(low, at(weak, p, 35).y); expect(low).toBeLessThan(1);
  });
  test('a falling block breaks when it lands hard, not when it is set down', () => {
    const drop = (y: number) => destroy({ frames: 40, solids: [{ fracture: fracture(new THREE.BoxGeometry(1, 1, 1), { pieces: 40, seed: 4 }), material: 'plaster', position: V(0, 0.5 + y, 0), rotation: new THREE.Quaternion().setFromEuler(new THREE.Euler(y > 0.1 ? 0.3 : 0, 0, y > 0.1 ? 0.2 : 0)) }] }).stats.brokenBonds; expect(drop(0.01)).toBe(0); expect(drop(5)).toBeGreaterThan(5);
  });
  test('a wrecking ball tears a hole in a held wall, and nothing leaves faster than physics allows', () => {
    const pose = (t: number, p: THREE.Vector3) => { p.set(0.4, 1.4, 3 - 10 * t); }; const b = destroy({ frames: 24, solids: [{ fracture: wall(), material: 'brick', anchored: (c) => held(c) || Math.abs(c.x) > 1.85 }], movers: [{ geometry: new THREE.IcosahedronGeometry(0.45, 1), pose }] }); let fast = 0; let gone = 0;
    for (let p = 0; p < b.pieces.length; p++) { for (let f = 1; f < 24; f++) fast = Math.max(fast, at(b, p, f).distanceTo(at(b, p, f - 1)) * 24); if (Math.hypot(b.pieces[p]!.centre.x - 0.4, b.pieces[p]!.centre.y - 1.4) < 0.3 && at(b, p, 23).distanceTo(b.pieces[p]!.centre) > 0.5) gone++; }
    expect(gone).toBeGreaterThan(5); expect(fast).toBeGreaterThan(8); expect(fast).toBeLessThan(22); // an elastic hit by something far heavier: at most twice its speed
  });
  test('the view follows the bake between frames', () => {
    const b = destroy({ frames: 12, solids: [{ fracture: cube(), material: strong, position: V(0, 5, 0) }] }); const m = brokenMesh(b); m.update(6.5); const mat = new THREE.Matrix4(); (m.object.children[0] as THREE.BatchedMesh).getMatrixAt(0, mat); const y = b.pieces[0]!.centre.clone().applyMatrix4(mat).y; expect(y).toBeCloseTo((at(b, 0, 6).y + at(b, 0, 7).y) / 2, 4);
  });
});
