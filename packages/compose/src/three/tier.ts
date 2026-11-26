/**
 * Asset tiers (UPGRADE-PLAN C1): hero, mid and background, with budgets, and the screen share
 * measure behind the ASSET-TIER check.
 *
 * A tier says how close the camera may come. A background tower is built cheap (low triangle
 * count, small textures), so it must stay small on screen; a hero ship carries full detail.
 * `setTier` tags an object; on every bake motion-sample frame the canvases record each tagged
 * object's share of the frame, and `kin check` warns when a background asset fills more than 15%.
 * The asset id ties the tag to the document: a tier set with `kin asset tier` wins over the tag.
 */

import * as THREE from 'three';

export type AssetTier = 'hero' | 'mid' | 'background';

/** [P] first-pass budgets to calibrate; the same numbers as `kin asset check --tier`. */
export const TIER_BUDGETS: Record<AssetTier, { triangles: number; texturePx: number }> = {
  hero: { triangles: 2_000_000, texturePx: 8192 },
  mid: { triangles: 300_000, texturePx: 4096 },
  background: { triangles: 50_000, texturePx: 2048 },
};

/** Largest frame share a background asset may cover before ASSET-TIER warns. */
export const BACKGROUND_MAX_SHARE = 0.15;

/** Tag an object (and so everything under it) with a tier and the asset id it came from. */
export function setTier<T extends THREE.Object3D>(object: T, tier: AssetTier, asset?: string): T {
  object.userData.kinemaTier = tier;
  object.userData.kinemaAsset = asset ?? (object.name !== '' ? object.name : object.uuid);
  return object;
}

export interface CoverageObject {
  asset: string;
  /** Absent for an object tagged only with a damage state. */
  tier?: AssetTier;
  /** Set by applyDamage (S18); read by DAMAGE-CONTINUITY. */
  damage?: 'intact' | 'damaged' | 'destroyed';
  /** Projected bounding box clipped to the frame, as a fraction of the frame (0-1). An upper bound. */
  share: number;
}

const corner = new THREE.Vector3();
const box = new THREE.Box3();

/**
 * Screen share of every tagged object, outermost tag only (a tagged object's tagged children are
 * part of it). The world bounding box's eight corners are projected; corners behind the camera are
 * pulled onto the near plane so a box the camera sits inside covers the frame instead of vanishing.
 */
export function measureCoverage(scene: THREE.Object3D, camera: THREE.Camera): CoverageObject[] {
  const out = new Map<string, CoverageObject>();
  camera.updateMatrixWorld();
  const viewProj = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
  const visit = (o: THREE.Object3D): void => {
    if (!o.visible) return;
    const raw = o.userData.kinemaTier as string | undefined;
    const tier = raw === 'hero' || raw === 'mid' || raw === 'background' ? raw : undefined;
    const damage = o.userData.kinemaDamage as CoverageObject['damage'];
    if (tier !== undefined || damage !== undefined) {
      const asset = String(o.userData.kinemaAsset ?? (o.name !== '' ? o.name : o.uuid));
      const share = projectedShare(o, viewProj);
      const prev = out.get(asset);
      // Several instances of one asset: the largest on screen is what the viewer judges.
      if (prev === undefined || share > prev.share) {
        const entry: CoverageObject = { asset, share };
        if (tier !== undefined) entry.tier = tier;
        if (damage !== undefined) entry.damage = damage;
        out.set(asset, entry);
      }
      return;
    }
    for (const c of o.children) visit(c);
  };
  visit(scene);
  return [...out.values()].map((c) => ({ ...c, share: Math.round(c.share * 10000) / 10000 }));
}

function projectedShare(o: THREE.Object3D, viewProj: THREE.Matrix4): number {
  box.setFromObject(o);
  if (box.isEmpty()) return 0;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let front = 0;
  const v = new THREE.Vector4();
  for (let i = 0; i < 8; i++) {
    corner.set(i & 1 ? box.max.x : box.min.x, i & 2 ? box.max.y : box.min.y, i & 4 ? box.max.z : box.min.z);
    v.set(corner.x, corner.y, corner.z, 1).applyMatrix4(viewProj);
    if (v.w <= 1e-6) {
      // Behind the camera: the box reaches past the frame edge on this side.
      minX = Math.min(minX, -1);
      minY = Math.min(minY, -1);
      maxX = Math.max(maxX, 1);
      maxY = Math.max(maxY, 1);
      continue;
    }
    front++;
    const x = v.x / v.w;
    const y = v.y / v.w;
    minX = Math.min(minX, x);
    minY = Math.min(minY, y);
    maxX = Math.max(maxX, x);
    maxY = Math.max(maxY, y);
  }
  if (front === 0) return 0;
  const w = Math.max(0, Math.min(1, maxX) - Math.max(-1, minX));
  const h = Math.max(0, Math.min(1, maxY) - Math.max(-1, minY));
  return (w * h) / 4;
}

/** Triangles under an object (indexed or not), for checking it against its tier budget. */
export function countTriangles(object: THREE.Object3D): number {
  let tris = 0;
  object.traverse((o) => {
    const mesh = o as THREE.Mesh;
    const g = mesh.geometry as THREE.BufferGeometry | undefined;
    if (!mesh.isMesh || g === undefined) return;
    const n = g.index !== null ? g.index.count : (g.getAttribute('position')?.count ?? 0);
    const instances = (mesh as THREE.InstancedMesh).isInstancedMesh ? (mesh as THREE.InstancedMesh).count : 1;
    tris += Math.floor(n / 3) * instances;
  });
  return tris;
}

/** Budget problems of an object against a tier: triangles and the largest texture side. */
export function tierBudgetProblems(object: THREE.Object3D, tier: AssetTier): string[] {
  const budget = TIER_BUDGETS[tier];
  const problems: string[] = [];
  const tris = countTriangles(object);
  if (tris > budget.triangles) problems.push(`${tris} triangles over the ${tier} budget of ${budget.triangles}`);
  let largest = 0;
  object.traverse((o) => {
    const mats = ([] as THREE.Material[]).concat(((o as THREE.Mesh).material as THREE.Material | THREE.Material[] | undefined) ?? []);
    for (const m of mats) {
      for (const value of Object.values(m)) {
        const tex = value as THREE.Texture | null;
        if (tex !== null && typeof tex === 'object' && (tex as THREE.Texture).isTexture) {
          const img = tex.image as { width?: number; height?: number } | undefined;
          largest = Math.max(largest, img?.width ?? 0, img?.height ?? 0);
        }
      }
    }
  });
  if (largest > budget.texturePx) problems.push(`a ${largest} px texture over the ${tier} budget of ${budget.texturePx} px`);
  return problems;
}
