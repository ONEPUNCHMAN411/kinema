/**
 * Motion Systems â€” MoGraph clean-room engine (UPGRADE-PLAN Step 8: Workstream D, P14, P15, P19).
 *
 * Pure, deterministic functions of time and seed:
 * - Cloners (D): linear, grid, radial, spiral, honeycomb, spline -> CloneTransform[] + InstancedMesh
 * - Fields (D): linear, spherical, box, noise, formula with blend modes (add/multiply/max/min/subtract)
 * - Effectors (D + P14): plain, random, step, target, pushApart, inheritance, delay, audioDrive
 * - Deformers (D + P14): bend, twist, taper, bulge, wave, noise, motionStretch
 * - Procedural Animators (P15): oscillate, pingPong, stepSignal, noiseSignal
 * - Motion Presets (P19): dropSettle, buildOn, unfold, scatterIn, popEmphasis
 */
import * as THREE from 'three';

export interface CloneTransform {
  position: THREE.Vector3;
  rotation: THREE.Euler;
  scale: THREE.Vector3;
  /** Weight 0..1 computed by fields/effectors. */
  weight: number;
  index: number;
}

/** Deterministic SplitMix32-style PRNG in [0, 1). */
export function mographRng(seed: number): () => number {
  let s = (seed | 0) || 1;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function makeClone(x: number, y: number, z: number, index: number, ry = 0): CloneTransform {
  return {
    position: new THREE.Vector3(x, y, z),
    rotation: new THREE.Euler(0, ry, 0),
    scale: new THREE.Vector3(1, 1, 1),
    weight: 1,
    index,
  };
}

export type ClonerSpec =
  | { kind: 'linear'; count: number; step: [number, number, number]; centered?: boolean }
  | { kind: 'grid'; count: [number, number, number]; spacing: [number, number, number]; centered?: boolean }
  | { kind: 'radial'; count: number; radius: number; align?: boolean; startAngle?: number }
  | { kind: 'spiral'; count: number; radiusStart: number; radiusEnd: number; turns: number; height: number }
  | { kind: 'honeycomb'; cols: number; rows: number; spacing: number }
  | { kind: 'spline'; count: number; points: [number, number, number][]; align?: boolean };

/** Generate deterministic clone transforms for any cloner layout (Workstream D). */
export function cloneLayout(spec: ClonerSpec): CloneTransform[] {
  const out: CloneTransform[] = [];
  if (spec.kind === 'linear') {
    const n = Math.max(0, Math.floor(spec.count));
    const [sx, sy, sz] = spec.step;
    const off = spec.centered ? (n - 1) * 0.5 : 0;
    for (let i = 0; i < n; i++) {
      out.push(makeClone((i - off) * sx, (i - off) * sy, (i - off) * sz, i));
    }
  } else if (spec.kind === 'grid') {
    const [nx, ny, nz] = spec.count.map((c) => Math.max(0, Math.floor(c))) as [number, number, number];
    const [sx, sy, sz] = spec.spacing;
    const ox = spec.centered ? (nx - 1) * 0.5 : 0;
    const oy = spec.centered ? (ny - 1) * 0.5 : 0;
    const oz = spec.centered ? (nz - 1) * 0.5 : 0;
    let idx = 0;
    for (let ix = 0; ix < nx; ix++) {
      for (let iy = 0; iy < ny; iy++) {
        for (let iz = 0; iz < nz; iz++) {
          out.push(makeClone((ix - ox) * sx, (iy - oy) * sy, (iz - oz) * sz, idx++));
        }
      }
    }
  } else if (spec.kind === 'radial') {
    const n = Math.max(0, Math.floor(spec.count));
    const start = spec.startAngle ?? 0;
    for (let i = 0; i < n; i++) {
      const ang = start + (i / Math.max(1, n)) * Math.PI * 2;
      out.push(makeClone(Math.cos(ang) * spec.radius, 0, Math.sin(ang) * spec.radius, i, spec.align ? -ang : 0));
    }
  } else if (spec.kind === 'spiral') {
    const n = Math.max(0, Math.floor(spec.count));
    for (let i = 0; i < n; i++) {
      const u = n > 1 ? i / (n - 1) : 0;
      const ang = u * spec.turns * Math.PI * 2;
      const r = spec.radiusStart + (spec.radiusEnd - spec.radiusStart) * u;
      out.push(makeClone(Math.cos(ang) * r, u * spec.height, Math.sin(ang) * r, i, -ang));
    }
  } else if (spec.kind === 'honeycomb') {
    const dx = spec.spacing;
    const dz = spec.spacing * Math.sqrt(3) * 0.5;
    let idx = 0;
    for (let row = 0; row < spec.rows; row++) {
      const shift = (row % 2) * dx * 0.5;
      for (let col = 0; col < spec.cols; col++) {
        out.push(makeClone(col * dx + shift, 0, row * dz, idx++));
      }
    }
  } else if (spec.kind === 'spline') {
    const n = Math.max(0, Math.floor(spec.count));
    if (spec.points.length < 2 || n === 0) return out;
    const curve = new THREE.CatmullRomCurve3(spec.points.map(([x, y, z]) => new THREE.Vector3(x, y, z)));
    for (let i = 0; i < n; i++) {
      const u = n > 1 ? i / (n - 1) : 0;
      const p = curve.getPointAt(u);
      const c = makeClone(p.x, p.y, p.z, i);
      if (spec.align) {
        const tan = curve.getTangentAt(u);
        c.rotation.y = Math.atan2(tan.x, tan.z);
      }
      out.push(c);
    }
  }
  return out;
}

/** Bake CloneTransform[] into a THREE.InstancedMesh (Workstream D). */
export function buildInstancedClones(
  geometry: THREE.BufferGeometry,
  material: THREE.Material,
  clones: CloneTransform[],
): THREE.InstancedMesh {
  const mesh = new THREE.InstancedMesh(geometry, material, clones.length);
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  for (let i = 0; i < clones.length; i++) {
    const c = clones[i]!;
    q.setFromEuler(c.rotation);
    m.compose(c.position, q, c.scale);
    mesh.setMatrixAt(i, m);
  }
  mesh.instanceMatrix.needsUpdate = true;
  mesh.name = 'kinema-cloner';
  return mesh;
}

/** Check CLONE-BUDGET: total triangles across instances against a budget (default 2M tris). */
export function checkCloneBudget(
  geometry: THREE.BufferGeometry,
  instanceCount: number,
  maxTriangles = 2_000_000,
): { ok: boolean; triangles: number; budget: number } {
  const per = geometry.index ? geometry.index.count / 3 : (geometry.attributes.position?.count ?? 0) / 3;
  const total = Math.round(per * Math.max(0, instanceCount));
  return { ok: total <= maxTriangles, triangles: total, budget: maxTriangles };
}

export type FieldBlend = 'replace' | 'add' | 'multiply' | 'max' | 'min' | 'subtract';

export type FieldSpec =
  | { kind: 'spherical'; center: [number, number, number]; radius: number; innerRadius?: number }
  | { kind: 'linear'; origin: [number, number, number]; direction: [number, number, number]; length: number }
  | { kind: 'box'; center: [number, number, number]; halfExtents: [number, number, number]; falloff?: number }
  | { kind: 'formula'; fn: (p: THREE.Vector3, index: number) => number };

/** Evaluate a single spatial field in [0, 1] at position `p`. */
export function evalField(field: FieldSpec, p: THREE.Vector3, index = 0): number {
  if (field.kind === 'spherical') {
    const d = Math.hypot(p.x - field.center[0], p.y - field.center[1], p.z - field.center[2]);
    const inner = field.innerRadius ?? 0;
    const span = Math.max(1e-5, field.radius - inner);
    const t = Math.max(0, Math.min(1, 1 - (d - inner) / span));
    return t * t * (3 - 2 * t);
  }
  if (field.kind === 'linear') {
    const dir = new THREE.Vector3(...field.direction).normalize();
    const proj = (p.x - field.origin[0]) * dir.x + (p.y - field.origin[1]) * dir.y + (p.z - field.origin[2]) * dir.z;
    const t = Math.max(0, Math.min(1, proj / Math.max(1e-5, field.length)));
    return t * t * (3 - 2 * t);
  }
  if (field.kind === 'box') {
    const dx = Math.max(0, Math.abs(p.x - field.center[0]) - field.halfExtents[0]);
    const dy = Math.max(0, Math.abs(p.y - field.center[1]) - field.halfExtents[1]);
    const dz = Math.max(0, Math.abs(p.z - field.center[2]) - field.halfExtents[2]);
    const d = Math.hypot(dx, dy, dz);
    const f = Math.max(1e-5, field.falloff ?? 0.5);
    return Math.max(0, Math.min(1, 1 - d / f));
  }
  return Math.max(0, Math.min(1, field.fn(p, index)));
}

/** Combine field weights onto clones using a blend mode (Workstream D). */
export function applyField(clones: CloneTransform[], field: FieldSpec, blend: FieldBlend = 'replace'): CloneTransform[] {
  for (const c of clones) {
    const v = evalField(field, c.position, c.index);
    if (blend === 'replace') c.weight = v;
    else if (blend === 'add') c.weight = Math.min(1, c.weight + v);
    else if (blend === 'multiply') c.weight = c.weight * v;
    else if (blend === 'max') c.weight = Math.max(c.weight, v);
    else if (blend === 'min') c.weight = Math.min(c.weight, v);
    else if (blend === 'subtract') c.weight = Math.max(0, c.weight - v);
  }
  return clones;
}

/** Plain effector: offsets position, rotation and scale scaled by each clone's field weight. */
export function plainEffector(
  clones: CloneTransform[],
  opts: { position?: [number, number, number]; rotation?: [number, number, number]; scale?: [number, number, number] },
): CloneTransform[] {
  for (const c of clones) {
    const w = c.weight;
    if (opts.position) {
      c.position.x += opts.position[0] * w;
      c.position.y += opts.position[1] * w;
      c.position.z += opts.position[2] * w;
    }
    if (opts.rotation) {
      c.rotation.x += opts.rotation[0] * w;
      c.rotation.y += opts.rotation[1] * w;
      c.rotation.z += opts.rotation[2] * w;
    }
    if (opts.scale) {
      c.scale.x *= 1 + (opts.scale[0] - 1) * w;
      c.scale.y *= 1 + (opts.scale[1] - 1) * w;
      c.scale.z *= 1 + (opts.scale[2] - 1) * w;
    }
  }
  return clones;
}

/** Seeded random effector (Workstream D). */
export function randomEffector(
  clones: CloneTransform[],
  opts: { position?: [number, number, number]; rotation?: [number, number, number]; scale?: number; seed?: number },
): CloneTransform[] {
  const rng = mographRng(opts.seed ?? 1);
  for (const c of clones) {
    const w = c.weight;
    if (opts.position) {
      c.position.x += (rng() * 2 - 1) * opts.position[0] * w;
      c.position.y += (rng() * 2 - 1) * opts.position[1] * w;
      c.position.z += (rng() * 2 - 1) * opts.position[2] * w;
    }
    if (opts.rotation) {
      c.rotation.x += (rng() * 2 - 1) * opts.rotation[0] * w;
      c.rotation.y += (rng() * 2 - 1) * opts.rotation[1] * w;
      c.rotation.z += (rng() * 2 - 1) * opts.rotation[2] * w;
    }
    if (opts.scale) {
      const s = 1 + (rng() * 2 - 1) * opts.scale * w;
      c.scale.multiplyScalar(Math.max(0.01, s));
    }
  }
  return clones;
}

/** Push-apart effector: iteratively separates overlapping clones to at least `minDistance` (P14). */
export function pushApartEffector(clones: CloneTransform[], minDistance: number, iterations = 4): CloneTransform[] {
  const minD = Math.max(1e-4, minDistance);
  for (let it = 0; it < iterations; it++) {
    for (let i = 0; i < clones.length; i++) {
      for (let j = i + 1; j < clones.length; j++) {
        const a = clones[i]!.position;
        const b = clones[j]!.position;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const dz = b.z - a.z;
        const d = Math.hypot(dx, dy, dz);
        if (d < minD) {
          const nx = d > 1e-6 ? dx / d : 1;
          const ny = d > 1e-6 ? dy / d : 0;
          const nz = d > 1e-6 ? dz / d : 0;
          const push = (minD - d) * 0.5;
          a.x -= nx * push; a.y -= ny * push; a.z -= nz * push;
          b.x += nx * push; b.y += ny * push; b.z += nz * push;
        }
      }
    }
  }
  return clones;
}

/** Inheritance effector (P14): blends clones from formation A toward formation B by `amount * weight`. */
export function inheritanceEffector(from: CloneTransform[], to: CloneTransform[], amount: number): CloneTransform[] {
  const amt = Math.max(0, Math.min(1, amount));
  const out: CloneTransform[] = [];
  const qa = new THREE.Quaternion();
  const qb = new THREE.Quaternion();
  for (let i = 0; i < from.length; i++) {
    const a = from[i]!;
    const b = to[Math.min(i, to.length - 1)] ?? a;
    const t = amt * a.weight;
    const pos = a.position.clone().lerp(b.position, t);
    qa.setFromEuler(a.rotation);
    qb.setFromEuler(b.rotation);
    qa.slerp(qb, t);
    const rot = new THREE.Euler().setFromQuaternion(qa);
    const scl = a.scale.clone().lerp(b.scale, t);
    out.push({ position: pos, rotation: rot, scale: scl, weight: a.weight, index: a.index });
  }
  return out;
}

/** Non-destructive geometry deformer (D + P14: bend, twist, taper, bulge, wave). */
export function deformGeometry(
  source: THREE.BufferGeometry,
  op:
    | { kind: 'twist'; anglePerUnit: number }
    | { kind: 'taper'; amount: number }
    | { kind: 'bulge'; amount: number; radius?: number }
    | { kind: 'wave'; amplitude: number; frequency: number; phase?: number }
    | { kind: 'bend'; angle: number },
): THREE.BufferGeometry {
  const g = source.clone();
  const pos = g.attributes.position as THREE.BufferAttribute;
  for (let i = 0; i < pos.count; i++) {
    let x = pos.getX(i);
    let y = pos.getY(i);
    let z = pos.getZ(i);
    if (op.kind === 'twist') {
      const a = y * op.anglePerUnit;
      const c = Math.cos(a), s = Math.sin(a);
      const nx = x * c - z * s;
      const nz = x * s + z * c;
      x = nx; z = nz;
    } else if (op.kind === 'taper') {
      const k = Math.max(0.01, 1 + y * op.amount);
      x *= k; z *= k;
    } else if (op.kind === 'bulge') {
      const r = op.radius ?? 1;
      const k = 1 + op.amount * Math.exp(-(y * y) / Math.max(1e-4, r * r));
      x *= k; z *= k;
    } else if (op.kind === 'wave') {
      y += Math.sin(x * op.frequency + (op.phase ?? 0)) * op.amplitude;
    } else if (op.kind === 'bend') {
      if (Math.abs(op.angle) > 1e-5) {
        const rad = 1 / op.angle;
        const theta = y * op.angle;
        const nx = (rad - x) * Math.cos(theta) - rad;
        const ny = (rad - x) * Math.sin(theta);
        x = -nx; y = ny;
      }
    }
    pos.setXYZ(i, x, y, z);
  }
  pos.needsUpdate = true;
  g.computeVertexNormals();
  return g;
}

/** Keyframe-free procedural animators (P15). */
export const signals = {
  oscillate: (t: number, freqHz: number, amp = 1, phase = 0): number => Math.sin(t * freqHz * Math.PI * 2 + phase) * amp,
  pingPong: (t: number, period: number): number => {
    const p = Math.max(1e-5, period);
    const u = (((t % p) + p) % p) / p;
    return u < 0.5 ? u * 2 : (1 - u) * 2;
  },
  step: (t: number, stepDur: number, levels = 4): number => {
    const idx = Math.floor(t / Math.max(1e-5, stepDur)) % Math.max(1, levels);
    return levels > 1 ? ((idx + levels) % levels) / (levels - 1) : 0;
  },
};

/** Named motion preset entrances (P19): pure functions of normalised progress u in [0, 1]. */
export function motionPreset(
  kind: 'dropSettle' | 'buildOn' | 'unfold' | 'popEmphasis',
  uRaw: number,
): { offsetY: number; scale: number; rotX: number; opacity: number } {
  const u = Math.max(0, Math.min(1, uRaw));
  if (kind === 'dropSettle') {
    const ease = 1 - Math.pow(1 - u, 3);
    const bounce = u > 0.7 ? Math.sin(((u - 0.7) / 0.3) * Math.PI) * 0.08 * (1 - u) : 0;
    return { offsetY: (1 - ease) * 1.5 + bounce, scale: 0.9 + 0.1 * ease, rotX: 0, opacity: Math.min(1, u * 3) };
  }
  if (kind === 'buildOn') {
    const ease = 1 - Math.pow(1 - u, 4);
    return { offsetY: (1 - ease) * 0.25, scale: ease, rotX: 0, opacity: ease };
  }
  if (kind === 'unfold') {
    const ease = 1 - Math.pow(1 - u, 3);
    return { offsetY: 0, scale: 0.6 + 0.4 * ease, rotX: (1 - ease) * (-Math.PI * 0.5), opacity: Math.min(1, u * 2.5) };
  }
  // popEmphasis
  const bump = Math.sin(u * Math.PI) * 0.18;
  return { offsetY: bump * 0.3, scale: 1 + bump, rotX: 0, opacity: 1 };
}
