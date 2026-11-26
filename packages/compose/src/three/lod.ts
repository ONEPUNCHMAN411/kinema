/**
 * Levels of detail (gap audit S15) with meshoptimizer (MIT): simplified copies of a model for the
 * mid and far tiers, so a fleet of hero-quality ships costs little when most are far away.
 * `await lodReady()` once (the simplifier is WebAssembly), then `buildLod(model)`.
 */
import * as THREE from 'three';
import { MeshoptSimplifier } from 'meshoptimizer';
import { mergeVertices } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

export function lodReady(): Promise<void> {
  return MeshoptSimplifier.ready;
}

/**
 * A simplified copy of `geometry` keeping about `ratio` of its triangles, within `error` (a fraction
 * of the mesh's extent). Normals and UVs are kept on the surviving vertices.
 */
export function simplifyGeometry(geometry: THREE.BufferGeometry, ratio: number, error = 0.01): THREE.BufferGeometry {
  const welded = mergeVertices(geometry.index ? geometry : geometry, 1e-5);
  const pos = welded.attributes.position as THREE.BufferAttribute;
  const index = welded.index ? (welded.index.array as Uint32Array | Uint16Array) : null;
  if (index === null) return welded;
  const indices = new Uint32Array(index);
  const target = Math.max(3, Math.floor((indices.length / 3) * ratio) * 3);
  const positions = new Float32Array(pos.array as ArrayLike<number>);
  const [out] = MeshoptSimplifier.simplify(indices, positions, 3, target, error);
  const g = welded.clone();
  g.setIndex(new THREE.BufferAttribute(out, 1));
  return g;
}

/** Triangle count of a geometry. */
export function triangles(g: THREE.BufferGeometry): number {
  return (g.index ? g.index.count : (g.attributes.position as THREE.BufferAttribute).count) / 3;
}

export interface LodOptions {
  /** Triangle ratios per level, highest first. Default [1, 0.35, 0.1]. */
  ratios?: number[];
  /** Switch distances per level in world units. Default [0, 4x size, 12x size]. */
  distances?: number[];
}

/** A THREE.LOD holding `model` and simplified copies of it. */
export function buildLod(model: THREE.Object3D, opts: LodOptions = {}): THREE.LOD {
  const ratios = opts.ratios ?? [1, 0.35, 0.1];
  const size = new THREE.Box3().setFromObject(model).getSize(new THREE.Vector3()).length();
  const distances = opts.distances ?? ratios.map((_, i) => (i === 0 ? 0 : size * (i === 1 ? 4 : 12)));
  const lod = new THREE.LOD();
  ratios.forEach((r, i) => {
    const copy = model.clone(true);
    if (r < 1) {
      copy.traverse((o) => {
        const m = o as THREE.Mesh;
        if (m.isMesh && !(m as THREE.InstancedMesh).isInstancedMesh) m.geometry = simplifyGeometry(m.geometry, r);
      });
    }
    lod.addLevel(copy, distances[i] ?? 0);
  });
  return lod;
}
