/**
 * Gaussian Splats integration (UPGRADE-PLAN Step 16: P1).
 *
 * Wraps `@sparkjsdev/spark` (MIT, World Labs Technologies, Inc.) for loading photoreal captured
 * places and objects (.ply, .spz, .splat, .ksplat, .sog) directly inside Kinema three.js scenes,
 * while enforcing UPGRADE-PLAN Rule 4 / P1 data-licence scope (demo vs personal).
 */
import * as THREE from 'three';
import { SparkRenderer, SplatMesh, getSplatFileType, type SparkRendererOptions } from '@sparkjsdev/spark';
import { assetUrl } from './studio.ts';

export const SPLAT_EXTENSIONS = ['.ply', '.spz', '.splat', '.ksplat', '.sog'] as const;

export type SplatScope = 'public' | 'personal';

export interface SplatAssetRecord {
  url: string;
  licence: string;
  trainer: string;
  scope: SplatScope;
}

export interface SplatPlacementOptions {
  /** Path or URL to a .ply / .spz / .splat / .ksplat / .sog file. */
  url: string;
  position?: [number, number, number];
  rotation?: [number, number, number];
  scale?: number | [number, number, number];
  opacity?: number;
  /** Data scope (Rule 4 / P1): 'public' (demo OK) or 'personal' (private scenes only). */
  scope?: SplatScope;
}

/** Return true if `path` has a supported Gaussian splat file extension. */
export function isSplatPath(path: string): boolean {
  const clean = path.split('?')[0]!.split('#')[0]!.toLowerCase();
  return SPLAT_EXTENSIONS.some((ext) => clean.endsWith(ext));
}

/**
 * Enforce UPGRADE-PLAN Rule 4 / P1 splat data rights:
 * non-commercial / research-trained splats (`scope: 'personal'`) are refused in `demo` projects.
 */
export function checkSplatLicence(
  record: SplatAssetRecord,
  projectPurpose: 'demo' | 'personal',
): { ok: boolean; code?: 'LICENCE-SCOPE'; message?: string } {
  if (projectPurpose === 'demo' && record.scope !== 'public') {
    return {
      ok: false,
      code: 'LICENCE-SCOPE',
      message: `Splat "${record.url}" (${record.licence}, trainer ${record.trainer}) is personal-scope only and cannot be used in a demo project`,
    };
  }
  return { ok: true };
}

/** Create a positioned Spark `SplatMesh` with Kinema `assetUrl` resolution (P1). */
export function createSplatMesh(opts: SplatPlacementOptions): SplatMesh {
  const mesh = new SplatMesh({ url: assetUrl(opts.url) });
  if (opts.position) mesh.position.set(...opts.position);
  if (opts.rotation) mesh.rotation.set(...opts.rotation);
  if (opts.scale !== undefined) {
    if (typeof opts.scale === 'number') mesh.scale.setScalar(opts.scale);
    else mesh.scale.set(...opts.scale);
  }
  if (opts.opacity !== undefined) mesh.opacity = opts.opacity;
  mesh.name = 'kinema-splat';
  mesh.userData.kinemaSplat = { url: opts.url, scope: opts.scope ?? 'public' };
  return mesh;
}

/** Attach a `SparkRenderer` to a three.js scene for rendering `SplatMesh` nodes (P1). */
export function attachSparkRenderer(
  scene: THREE.Scene,
  renderer: THREE.WebGLRenderer,
  opts: Partial<Omit<SparkRendererOptions, 'renderer'>> = {},
): SparkRenderer {
  const spark = new SparkRenderer({ renderer, ...opts });
  spark.name = 'kinema-spark-renderer';
  scene.add(spark);
  return spark;
}

export { SparkRenderer, SplatMesh, getSplatFileType };
