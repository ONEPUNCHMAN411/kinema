/**
 * Booleans (P5) with three-bvh-csg (MIT): cut real geometry into hulls, the hard-surface workflow
 * behind L1: recessed hatches, panel seams and vents that catch light and shadow, instead of
 * painted-on lines.
 */
import * as THREE from 'three';
import { ADDITION, Brush, Evaluator, INTERSECTION, SUBTRACTION } from 'three-bvh-csg';
import { createRandom } from '../math/random.ts';

export type CsgOp = 'subtract' | 'add' | 'intersect';

/** A op B as a new mesh (A's material). Both meshes' world transforms are respected. */
export function csg(a: THREE.Mesh, b: THREE.Mesh, op: CsgOp): THREE.Mesh {
  const ba = new Brush(a.geometry, a.material as THREE.Material);
  ba.applyMatrix4(a.matrixWorld);
  ba.updateMatrixWorld();
  const bb = new Brush(b.geometry, b.material as THREE.Material);
  bb.applyMatrix4(b.matrixWorld);
  bb.updateMatrixWorld();
  const ev = new Evaluator();
  ev.useGroups = false;
  const out = ev.evaluate(ba, bb, op === 'subtract' ? SUBTRACTION : op === 'add' ? ADDITION : INTERSECTION);
  return new THREE.Mesh(out.geometry, a.material);
}

export interface HatchOptions {
  seed?: number;
  /** Number of recessed hatches. Default 12. */
  count?: number;
  /** Hatch size as a fraction of the mesh's size. Default 0.04. */
  size?: number;
  /** Recess depth as a fraction of the hatch size. Default 0.15. */
  depth?: number;
}

/**
 * Cut recessed hatches into a closed mesh: thin boxes pressed into upward- and sideways-facing
 * flat areas. Returns the cut mesh in world space (replace the original with it).
 */
export function cutHatches(mesh: THREE.Mesh, opts: HatchOptions = {}): THREE.Mesh {
  const rnd = createRandom(`hatch-${opts.seed ?? 1}`);
  mesh.updateMatrixWorld(true);
  const pos = mesh.geometry.attributes.position as THREE.BufferAttribute;
  const idx = mesh.geometry.index;
  const n = idx ? idx.count : pos.count;
  const tris: Array<{ c: THREE.Vector3; nrm: THREE.Vector3; area: number }> = [];
  const box = new THREE.Box3();
  for (let k = 0; k + 2 < n; k += 3) {
    const P = (i: number) => new THREE.Vector3(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(mesh.matrixWorld);
    const a = P(idx ? idx.getX(k) : k);
    const b = P(idx ? idx.getX(k + 1) : k + 1);
    const c = P(idx ? idx.getX(k + 2) : k + 2);
    const cr = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
    const area = cr.length() / 2;
    box.expandByPoint(a).expandByPoint(b).expandByPoint(c);
    if (area > 0 && cr.normalize().y > -0.3) tris.push({ c: a.add(b).add(c).divideScalar(3), nrm: cr, area });
  }
  const size = box.getSize(new THREE.Vector3()).length() * (opts.size ?? 0.04);
  const big = tris.filter((t) => t.area > size * size * 0.5);
  if (big.length === 0) return mesh;
  let current = new Brush(mesh.geometry, mesh.material as THREE.Material);
  current.applyMatrix4(mesh.matrixWorld);
  current.updateMatrixWorld();
  const ev = new Evaluator();
  ev.useGroups = false;
  for (let k = 0; k < (opts.count ?? 12); k++) {
    const t = big[Math.floor(rnd() * big.length)]!;
    const w = size * (0.6 + 0.8 * rnd());
    const h = size * (0.4 + 0.6 * rnd());
    const d = size * (opts.depth ?? 0.15);
    const cutter = new Brush(new THREE.BoxGeometry(w, d * 2, h));
    cutter.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), t.nrm);
    cutter.rotateY(Math.floor(rnd() * 4) * (Math.PI / 2));
    cutter.position.copy(t.c);
    cutter.updateMatrixWorld();
    current = ev.evaluate(current, cutter, SUBTRACTION) as Brush;
  }
  const out = new THREE.Mesh(current.geometry, mesh.material);
  out.geometry.computeVertexNormals();
  return out;
}
