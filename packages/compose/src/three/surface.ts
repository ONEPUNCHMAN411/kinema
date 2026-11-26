/**
 * Procedural surface detail (Workstream C2, the Substance idea, clean-room): the layer that stops a
 * model looking like plastic. Uniform materials are the main tell of cheap CG; real surfaces wear
 * at convex edges, collect dirt in crevices and vary in roughness and tone from panel to panel.
 *
 * Two steps:
 * 1. `bakeSurfaceMasks` measures the mesh once: an **edge** mask (convex creases, measured across
 *    split vertices so hard-edged game models work) and **ambient occlusion** (hemisphere rays with
 *    three-mesh-bvh against the whole model, so parts shadow each other). Both become vertex
 *    attributes; the bake is deterministic (fixed ray directions).
 * 2. `applyWear` wraps each standard material: chipped paint showing bright metal on edges,
 *    grime in occluded areas, 3D-noise roughness breakup and a per-panel tone shift, all in the
 *    object's own space so the pattern sticks to the model while it moves.
 */
import * as THREE from 'three';
import { MeshBVH } from 'three-mesh-bvh';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

export interface WearOptions {
  /** Edge wear amount 0-1. Default 0.6. */
  edgeWear?: number;
  /** Colour revealed by worn edges (bare metal). */
  wearColor?: THREE.ColorRepresentation;
  /** Grime in crevices 0-1. Default 0.6. */
  grime?: number;
  grimeColor?: THREE.ColorRepresentation;
  /** Roughness breakup 0-1. Default 0.35. */
  roughnessBreakup?: number;
  /** Width of the worn band along crease edges, in model units. Default 0.03. */
  wearWidth?: number;
  /** Per-panel tone variation 0-1 (as a fraction of value). Default 0.08. */
  panelTone?: number;
  /** Panel cell size in model units after normalisation. Default 0.25. */
  panelSize?: number;
  /** Noise feature size in model units. Default 0.08. */
  noiseScale?: number;
  /** AO rays per vertex. Default 16. */
  aoRays?: number;
  /** AO search distance as a fraction of the model's size. Default 0.12. */
  aoDistance?: number;
  seed?: number;
}

const DEFAULTS: Required<Omit<WearOptions, 'wearColor' | 'grimeColor'>> = {
  edgeWear: 0.6,
  wearWidth: 0.03,
  grime: 0.6,
  roughnessBreakup: 0.35,
  panelTone: 0.08,
  panelSize: 0.25,
  noiseScale: 0.08,
  aoRays: 16,
  aoDistance: 0.12,
  seed: 1,
};

/** Fixed, well-spread unit directions on the +Z hemisphere (cosine-weighted Fibonacci spiral). */
export function hemisphereDirections(n: number): THREE.Vector3[] {
  const out: THREE.Vector3[] = [];
  const golden = Math.PI * (3 - Math.sqrt(5));
  for (let i = 0; i < n; i++) {
    const u = (i + 0.5) / n;
    const r = Math.sqrt(u);
    const a = i * golden;
    out.push(new THREE.Vector3(r * Math.cos(a), r * Math.sin(a), Math.sqrt(Math.max(0, 1 - u))));
  }
  return out;
}

function key(x: number, y: number, z: number): string {
  return `${Math.round(x * 1e4)},${Math.round(y * 1e4)},${Math.round(z * 1e4)}`;
}

/**
 * Edge mask per vertex in [0, 1]: how sharply the surface turns at this point, counting only convex
 * turns (where paint chips). Split vertices at a hard edge share a position; their normals are
 * compared across the split.
 */
export function edgeMask(geometry: THREE.BufferGeometry): Float32Array {
  const pos = geometry.attributes.position as THREE.BufferAttribute;
  const nor = geometry.attributes.normal as THREE.BufferAttribute;
  const n = pos.count;
  const out = new Float32Array(n);
  if (!nor) return out;
  // Average normal per welded position.
  const sum = new Map<string, THREE.Vector3>();
  const centroid = new Map<string, { p: THREE.Vector3; c: THREE.Vector3; k: number; d: number }>();
  const idx = geometry.index;
  const tri = idx ? idx.count / 3 : n / 3;
  const v = (i: number) => (idx ? idx.getX(i) : i);
  for (let i = 0; i < n; i++) {
    const k = key(pos.getX(i), pos.getY(i), pos.getZ(i));
    const s = sum.get(k) ?? new THREE.Vector3();
    s.add(new THREE.Vector3(nor.getX(i), nor.getY(i), nor.getZ(i)));
    sum.set(k, s);
  }
  // Neighbour centroid per welded position (from triangle adjacency): below the tangent plane = convex.
  for (let t = 0; t < tri; t++) {
    const ids = [v(t * 3), v(t * 3 + 1), v(t * 3 + 2)];
    for (let a = 0; a < 3; a++) {
      const i = ids[a]!;
      const k = key(pos.getX(i), pos.getY(i), pos.getZ(i));
      const e = centroid.get(k) ?? { p: new THREE.Vector3(pos.getX(i), pos.getY(i), pos.getZ(i)), c: new THREE.Vector3(), k: 0, d: 0 };
      for (let b = 0; b < 3; b++) {
        if (b === a) continue;
        const j = ids[b]!;
        const q = new THREE.Vector3(pos.getX(j), pos.getY(j), pos.getZ(j));
        e.c.add(q);
        e.d += q.distanceTo(e.p);
        e.k++;
      }
      centroid.set(k, e);
    }
  }
  for (let i = 0; i < n; i++) {
    const k = key(pos.getX(i), pos.getY(i), pos.getZ(i));
    const avg = sum.get(k)!.clone().normalize();
    const own = new THREE.Vector3(nor.getX(i), nor.getY(i), nor.getZ(i)).normalize();
    // A split vertex sits on a hard crease: creaseEdges measures that per pixel, not per vertex.
    if (own.dot(avg) < 0.98) {
      out[i] = 0;
      continue;
    }
    const e = centroid.get(k);
    if (!e || e.k === 0) continue;
    const toNeighbours = e.c.clone().divideScalar(e.k).sub(e.p);
    const spread = Math.max(1e-9, e.d / e.k);
    // Convex curvature: neighbours fall below the tangent plane. Relative to the neighbour spacing,
    // so it measures how sharply the surface turns, not the mesh density.
    // About the turn angle per edge in radians: 0 on flat, ~0.15 on a 24-segment tube, 1 on a sharp corner.
    out[i] = Math.max(0, Math.min(1, ((-toNeighbours.dot(avg) / spread) * 2 - 0.12) * 2.5));
  }
  return out;
}

/**
 * Crease edges for hard-surface models (C2). Low-poly models have vertices only at corners, so a
 * per-vertex mask smears across whole faces. Instead each triangle stores, for each of its three
 * edges, the triangle's altitude to that edge if the edge is a convex crease (else -1), plus the
 * corner's barycentric coordinate. The shader then knows each pixel's true distance to the nearest
 * crease: bary_i * altitude_i. Needs non-indexed geometry (each triangle owns its vertices).
 */
export function creaseEdges(geometry: THREE.BufferGeometry, creaseDeg = 25): { bary: Float32Array; alt: Float32Array } {
  const pos = geometry.attributes.position as THREE.BufferAttribute;
  const n = pos.count;
  const tris = n / 3;
  const bary = new Float32Array(n * 3);
  const alt = new Float32Array(n * 3).fill(-1);
  const P = (i: number) => new THREE.Vector3(pos.getX(i), pos.getY(i), pos.getZ(i));
  const faceN: THREE.Vector3[] = [];
  const edges = new Map<string, Array<{ t: number; opposite: number }>>();
  for (let t = 0; t < tris; t++) {
    const a = P(t * 3);
    const b = P(t * 3 + 1);
    const c = P(t * 3 + 2);
    faceN.push(new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a)).normalize());
    for (let k = 0; k < 3; k++) {
      // Edge opposite corner k joins the other two corners.
      const i = t * 3 + ((k + 1) % 3);
      const j = t * 3 + ((k + 2) % 3);
      const ki = key(pos.getX(i), pos.getY(i), pos.getZ(i));
      const kj = key(pos.getX(j), pos.getY(j), pos.getZ(j));
      const ek = ki < kj ? `${ki}|${kj}` : `${kj}|${ki}`;
      const list = edges.get(ek) ?? [];
      list.push({ t, opposite: k });
      edges.set(ek, list);
    }
  }
  const cosLimit = Math.cos((creaseDeg * Math.PI) / 180);
  for (const list of edges.values()) {
    for (const e of list) {
      const t = e.t;
      let crease = list.length === 1; // an open boundary (a thin panel's rim) wears too
      for (const o of list) {
        if (o.t === t) continue;
        if (faceN[t]!.dot(faceN[o.t]!) < cosLimit) {
          // Convex if the other triangle's far corner lies behind this triangle's plane.
          const far = P(o.t * 3 + o.opposite);
          const here = P(t * 3);
          if (far.sub(here).dot(faceN[t]!) < 0) crease = true;
        }
      }
      if (!crease) continue;
      const a = P(t * 3);
      const b = P(t * 3 + 1);
      const c = P(t * 3 + 2);
      const area2 = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a)).length();
      const corners = [a, b, c];
      const len = corners[(e.opposite + 1) % 3]!.distanceTo(corners[(e.opposite + 2) % 3]!);
      const altitude = len > 0 ? area2 / len : -1;
      for (let v = 0; v < 3; v++) alt[(t * 3 + v) * 3 + e.opposite] = altitude;
    }
  }
  for (let t = 0; t < tris; t++) for (let v = 0; v < 3; v++) bary[(t * 3 + v) * 3 + v] = 1;
  return { bary, alt };
}

/** Ambient occlusion per vertex in [0, 1] (1 = open) against a BVH of the whole model. */
export function aoMask(geometry: THREE.BufferGeometry, world: THREE.Matrix4, bvh: MeshBVH, distance: number, rays: number): Float32Array {
  const pos = geometry.attributes.position as THREE.BufferAttribute;
  const nor = geometry.attributes.normal as THREE.BufferAttribute;
  const out = new Float32Array(pos.count).fill(1);
  if (!nor) return out;
  const dirs = hemisphereDirections(rays);
  const normalMatrix = new THREE.Matrix3().getNormalMatrix(world);
  const ray = new THREE.Ray();
  const p = new THREE.Vector3();
  const nrm = new THREE.Vector3();
  const t = new THREE.Vector3();
  const b = new THREE.Vector3();
  const q = new THREE.Quaternion();
  const zUp = new THREE.Vector3(0, 0, 1);
  // Split vertices share a position (and often a normal): ray-cast each distinct pair once.
  const cache = new Map<string, number>();
  for (let i = 0; i < pos.count; i++) {
    const ck = `${key(pos.getX(i), pos.getY(i), pos.getZ(i))}|${Math.round(nor.getX(i) * 20)},${Math.round(nor.getY(i) * 20)},${Math.round(nor.getZ(i) * 20)}`;
    const known = cache.get(ck);
    if (known !== undefined) {
      out[i] = known;
      continue;
    }
    p.set(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(world);
    nrm.set(nor.getX(i), nor.getY(i), nor.getZ(i)).applyMatrix3(normalMatrix).normalize();
    q.setFromUnitVectors(zUp, nrm);
    let hit = 0;
    for (const d of dirs) {
      t.copy(d).applyQuaternion(q);
      ray.origin.copy(p).addScaledVector(nrm, distance * 0.002);
      ray.direction.copy(t);
      const h = bvh.raycastFirst(ray, THREE.DoubleSide);
      if (h && h.distance < distance) hit += 1 - h.distance / distance;
    }
    out[i] = 1 - hit / dirs.length;
    cache.set(ck, out[i]!);
  }
  void b;
  return out;
}

/** Measure edges and AO for every mesh under `root` and store them as vertex attributes `kEdge`, `kAO`. */
export function bakeSurfaceMasks(root: THREE.Object3D, opts: WearOptions = {}): void {
  const o = { ...DEFAULTS, ...opts };
  root.updateMatrixWorld(true);
  const meshes: THREE.Mesh[] = [];
  root.traverse((m) => {
    if ((m as THREE.Mesh).isMesh && !(m as THREE.InstancedMesh).isInstancedMesh) meshes.push(m as THREE.Mesh);
  });
  if (meshes.length === 0) return;
  // One BVH for the whole model in root space, so parts occlude each other.
  const inv = new THREE.Matrix4().copy(root.matrixWorld).invert();
  const parts = meshes.map((m) => {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', (m.geometry.attributes.position as THREE.BufferAttribute).clone());
    if (m.geometry.index) g.setIndex(m.geometry.index.clone());
    g.applyMatrix4(new THREE.Matrix4().multiplyMatrices(inv, m.matrixWorld));
    return g.index ? g.toNonIndexed() : g;
  });
  const merged = mergeGeometries(parts, false)!;
  const bvh = new MeshBVH(merged);
  const size = new THREE.Box3().setFromBufferAttribute(merged.attributes.position as THREE.BufferAttribute).getSize(new THREE.Vector3()).length();
  for (const m of meshes) {
    if (m.geometry.index) m.geometry = m.geometry.toNonIndexed();
    const g = m.geometry;
    if (!g.attributes.normal) g.computeVertexNormals();
    const cr = creaseEdges(g);
    g.setAttribute('kBary', new THREE.BufferAttribute(cr.bary, 3));
    g.setAttribute('kAlt', new THREE.BufferAttribute(cr.alt, 3));
    const local = new THREE.Matrix4().multiplyMatrices(inv, m.matrixWorld);
    g.setAttribute('kEdge', new THREE.BufferAttribute(edgeMask(g), 1));
    g.setAttribute('kAO', new THREE.BufferAttribute(aoMask(g, local, bvh, size * o.aoDistance, o.aoRays), 1));
  }
  for (const p of parts) p.dispose();
  merged.dispose();
}

const NOISE_GLSL = /* glsl */ `
float kHash(vec3 p) { p = fract(p * 0.3183099 + 0.1); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float kNoise(vec3 x) {
  vec3 i = floor(x); vec3 f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(kHash(i), kHash(i + vec3(1,0,0)), f.x), mix(kHash(i + vec3(0,1,0)), kHash(i + vec3(1,1,0)), f.x), f.y),
             mix(mix(kHash(i + vec3(0,0,1)), kHash(i + vec3(1,0,1)), f.x), mix(kHash(i + vec3(0,1,1)), kHash(i + vec3(1,1,1)), f.x), f.y), f.z);
}
float kFbm(vec3 p) { return 0.5 * kNoise(p) + 0.25 * kNoise(p * 2.03 + 7.1) + 0.125 * kNoise(p * 4.07 + 3.3) + 0.0625 * kNoise(p * 8.11 + 1.7); }
`;

/**
 * Wrap the standard materials under `root` with wear. Call `bakeSurfaceMasks` first (it is called
 * here if the masks are missing). Materials are cloned, so shared materials elsewhere are untouched.
 */
export function applyWear(root: THREE.Object3D, opts: WearOptions = {}): void {
  const o = { ...DEFAULTS, ...opts };
  let needsBake = false;
  root.traverse((m) => {
    if ((m as THREE.Mesh).isMesh && !(m as THREE.Mesh).geometry.attributes.kEdge) needsBake = true;
  });
  if (needsBake) bakeSurfaceMasks(root, opts);
  const wearColor = new THREE.Color(opts.wearColor ?? 0xb9bcc0);
  const grimeColor = new THREE.Color(opts.grimeColor ?? 0x1a1612);
  root.traverse((m) => {
    const mesh = m as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry.attributes.kEdge) return;
    const wrap = (mat: THREE.Material): THREE.Material => {
      if (!(mat as THREE.MeshStandardMaterial).isMeshStandardMaterial) return mat;
      const c = (mat as THREE.MeshStandardMaterial).clone();
      c.onBeforeCompile = (shader) => {
        Object.assign(shader.uniforms, {
          kEdgeWear: { value: o.edgeWear },
          kWearWidth: { value: o.wearWidth },
          kGrime: { value: o.grime },
          kRough: { value: o.roughnessBreakup },
          kPanel: { value: o.panelTone },
          kPanelSize: { value: o.panelSize },
          kNoiseScale: { value: o.noiseScale },
          kSeed: { value: o.seed },
          kWearColor: { value: wearColor },
          kGrimeColor: { value: grimeColor },
        });
        shader.vertexShader = shader.vertexShader
          .replace('#include <common>', '#include <common>\nattribute float kEdge;\nattribute float kAO;\nattribute vec3 kBary;\nattribute vec3 kAlt;\nvarying float vKEdge;\nvarying float vKAO;\nvarying vec3 vKPos;\nvarying vec3 vKBary;\nvarying vec3 vKAlt;')
          .replace('#include <begin_vertex>', '#include <begin_vertex>\nvKEdge = kEdge;\nvKAO = kAO;\nvKPos = position;\nvKBary = kBary;\nvKAlt = kAlt;');
        shader.fragmentShader = shader.fragmentShader
          .replace(
            '#include <common>',
            `#include <common>\nuniform float kEdgeWear; uniform float kWearWidth; uniform float kGrime; uniform float kRough; uniform float kPanel; uniform float kPanelSize; uniform float kNoiseScale; uniform float kSeed; uniform vec3 kWearColor; uniform vec3 kGrimeColor;\nvarying float vKEdge; varying float vKAO; varying vec3 vKPos; varying vec3 vKBary; varying vec3 vKAlt;\n${NOISE_GLSL}`,
          )
          .replace(
            '#include <color_fragment>',
            `#include <color_fragment>
  vec3 kp = vKPos / kNoiseScale + kSeed * 13.1;
  float kn = kFbm(kp);
  // Per-panel tone: a value step per cell of the object's space.
  float kCell = kHash(floor(vKPos / kPanelSize) + kSeed);
  diffuseColor.rgb *= 1.0 + (kCell - 0.5) * 2.0 * kPanel;
  // Edge wear: convex edges, broken up by noise, show bare metal.
  // Distance to the nearest convex crease of this triangle, in model units (alt < 0 = not a crease).
  float kCrease = 0.0;
  for (int i = 0; i < 3; i++) {
    float a = vKAlt[i];
    if (a > 0.0) kCrease = max(kCrease, 1.0 - smoothstep(0.0, kWearWidth * (0.4 + 1.2 * kn), vKBary[i] * a));
  }
  float kWear = max(smoothstep(0.35, 0.75, vKEdge * (0.55 + kn)), kCrease * smoothstep(0.25, 0.6, kn + 0.25)) * kEdgeWear;
  diffuseColor.rgb = mix(diffuseColor.rgb, kWearColor, kWear);
  // Grime: occluded areas, modulated by a larger noise.
  float kG = smoothstep(0.15, 0.85, (1.0 - vKAO) * (0.6 + kFbm(kp * 0.35))) * kGrime;
  diffuseColor.rgb = mix(diffuseColor.rgb, kGrimeColor, kG * 0.85);`,
          )
          .replace(
            '#include <roughnessmap_fragment>',
            `#include <roughnessmap_fragment>
  roughnessFactor = clamp(roughnessFactor + (kn - 0.5) * kRough + kG * 0.3 - kWear * 0.35, 0.04, 1.0);`,
          )
          .replace(
            '#include <metalnessmap_fragment>',
            `#include <metalnessmap_fragment>
  metalnessFactor = mix(metalnessFactor, 0.75, kWear);`,
          );
      };
      c.customProgramCacheKey = () => `kinema-wear-${o.seed}`;
      return c;
    };
    mesh.material = Array.isArray(mesh.material) ? mesh.material.map(wrap) : wrap(mesh.material);
  });
}
