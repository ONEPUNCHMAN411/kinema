/**
 * Vertex animation playback (UPGRADE-PLAN P7): plays a simulation baked by
 * `tools/blender/vat_export.py` (cloth, soft bodies, fracture with constant topology) in any tier.
 *
 * Playback writes the frame's positions and normals into the mesh's buffers, interpolating between
 * baked frames for sub-frame times (motion-blur samples, slow motion). That works unchanged in
 * CineCanvas, PathCanvas (rebuild its BVH after `play` when the mesh moves) and the live preview,
 * with any material. For very dense bakes a GPU path (positions in a texture, sampled in the vertex
 * shader) is the next step; the file format already allows it.
 */

import * as THREE from 'three';

export interface VatMeta {
  schema: 'kinema.vat/1';
  name: string;
  vertices: number;
  triangles: number;
  frames: number;
  frame_start: number;
  fps: number;
  bounds: { min: [number, number, number]; max: [number, number, number] };
  offsets: { indices: number; uv: number; positions: number; normals: number };
  bin: string;
}

export interface Vat {
  meta: VatMeta;
  geometry: THREE.BufferGeometry;
  /** Show the simulation at time t (seconds from the bake's first frame); clamps at the ends. */
  play(t: number): void;
  /** The baked frame index (fractional) shown at time t. */
  frameAt(t: number): number;
}

/** Build a playable geometry from a VAT JSON and its bin (an ArrayBuffer, e.g. from fetch). */
export function vatFromBuffer(meta: VatMeta, buffer: ArrayBuffer): Vat {
  const v = meta.vertices;
  const indices = new Uint32Array(buffer, meta.offsets.indices, meta.triangles * 3);
  const uv = new Float32Array(buffer, meta.offsets.uv, v * 2);
  const positions = new Float32Array(buffer, meta.offsets.positions, meta.frames * v * 3);
  const normals = new Int8Array(buffer, meta.offsets.normals, meta.frames * v * 3);
  const geometry = new THREE.BufferGeometry();
  const pos = new THREE.BufferAttribute(new Float32Array(v * 3), 3);
  const nrm = new THREE.BufferAttribute(new Float32Array(v * 3), 3);
  geometry.setAttribute('position', pos);
  geometry.setAttribute('normal', nrm);
  geometry.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(uv), 2));
  geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(indices), 1));
  geometry.boundingBox = new THREE.Box3(new THREE.Vector3(...meta.bounds.min), new THREE.Vector3(...meta.bounds.max));
  geometry.boundingSphere = geometry.boundingBox.getBoundingSphere(new THREE.Sphere());
  const frameAt = (t: number) => Math.min(meta.frames - 1, Math.max(0, t * meta.fps));
  const play = (t: number) => {
    const f = frameAt(t);
    const a = Math.floor(f);
    const b = Math.min(meta.frames - 1, a + 1);
    const w = f - a;
    const pa = a * v * 3, pb = b * v * 3;
    const P = pos.array as Float32Array, N = nrm.array as Float32Array;
    for (let i = 0; i < v * 3; i++) {
      P[i] = positions[pa + i]! + (positions[pb + i]! - positions[pa + i]!) * w;
      N[i] = (normals[pa + i]! + (normals[pb + i]! - normals[pa + i]!) * w) / 127;
    }
    pos.needsUpdate = true;
    nrm.needsUpdate = true;
  };
  play(0);
  return { meta, geometry, play, frameAt };
}

/** Load `<name>.vat.json` and its bin from a URL or asset path (fetch). */
export async function loadVat(jsonUrl: string): Promise<Vat> {
  const meta = (await (await fetch(jsonUrl)).json()) as VatMeta;
  if (meta.schema !== 'kinema.vat/1') throw new Error(`${jsonUrl} is not a Kinema VAT file`);
  // The bin sits beside the JSON: replace the last path segment (works for URLs and plain paths).
  const binUrl = jsonUrl.replace(/[^/]*$/, meta.bin);
  const buffer = await (await fetch(binUrl)).arrayBuffer();
  return vatFromBuffer(meta, buffer);
}
