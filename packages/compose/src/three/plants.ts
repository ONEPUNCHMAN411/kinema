/**
 * Trees, shrubs, ferns, flowers and grass, with wind, plus rules that decide where they grow.
 *
 *   const oak = tree({ species: 'oak', seed: 3 });            // one hero tree
 *   const woods = forest(points, { species: 'pine', focus }); // thousands, thinned with distance
 *   const lawn = grassField({ size: [60, 60], focus });       // blades
 *   const plan = scatter({ size: [400, 400], rules: BIOMES.temperate, height });
 *
 * Crowns grow by space colonization (after Runions, Lane and Prusinkiewicz 2007): branches reach for free
 * light, so no two trees of a species repeat. Branch thickness follows the pipe model. Far trees keep a
 * random share of their leaves, drawn larger, so the crown keeps its fullness (after Cook et al. 2007).
 *
 * Everything is a pure function of the options and the time given to `update(t)`.
 */
import * as THREE from 'three';
import { barkMaterial, cutLeaves, leafMaterial, tuft } from './film/leaves.ts';

export type Species = 'oak' | 'birch' | 'maple' | 'willow' | 'acacia' | 'pine' | 'spruce' | 'palm' | 'shrub';
export type Season = 'spring' | 'summer' | 'autumn' | 'bare';

export interface PlantWind {
  /** Direction the wind blows towards, in the ground plane (x, z). */
  direction?: [number, number];
  /** Metres per second: 2 is a light breeze, 8 moves whole branches, 16 is a storm. */
  speed?: number;
  /** How uneven the wind is, 0 to 1. Gusts travel across the field. */
  gust?: number;
}

export interface TreeOptions {
  species: Species;
  seed?: number;
  /** Metres. Default: a grown tree of the species. */
  height?: number;
  season?: Season;
  wind?: PlantWind;
  /** 1 for a hero tree, down to 0.02 for the horizon. */
  detail?: number;
  /** Share of leaves missing, 0 to 1: thin or sick crowns. */
  bareness?: number;
}

interface Habit {
  height: number;
  /** Crown: half width and half height as parts of the tree's height, and where its middle sits. */
  crown: [number, number, number];
  /** Attractors: how many, and how strongly they gather at the surface of the crown. */
  points: number; shell: number;
  /** Growth bend per step: up (+) or down (-). */
  tropism: number; wander: number;
  trunk: number; flare: number;
  leaf: { kind: number; length: number; width: number; perTwig: number; droop: number };
  colors: Record<Exclude<Season, 'bare'>, number[]>;
  bark: [number, number]; barkKind: number;
}

/** Leaf outlines: 0 oval, 1 lobed, 2 toothed, 3 needles, 4 palm leaflet, 5 star (maple). */
const HABITS: Record<Species, Habit> = {
  oak: { height: 15, crown: [0.52, 0.36, 0.62], points: 3600, shell: 0.45, tropism: 0.05, wander: 0.32, trunk: 0.034, flare: 1.1, leaf: { kind: 1, length: 0.17, width: 0.55, perTwig: 24, droop: 0.15 }, colors: { spring: [0x7f9a3a, 0x95ad48], summer: [0x3f5a1e, 0x4f6d26, 0x5d7a2e], autumn: [0x9a5a1e, 0x7a4418, 0xb5762a] }, bark: [0x3a2f26, 0x6d6054], barkKind: 0 },
  maple: { height: 14, crown: [0.4, 0.38, 0.6], points: 3400, shell: 0.4, tropism: 0.12, wander: 0.2, trunk: 0.026, flare: 0.8, leaf: { kind: 5, length: 0.17, width: 0.95, perTwig: 14, droop: 0.35 }, colors: { spring: [0x86a63c, 0xa3b84e], summer: [0x416324, 0x53762c, 0x64873a], autumn: [0xb8371a, 0xd4651c, 0xd99a2a, 0x8f2416] }, bark: [0x453c34, 0x7d7266], barkKind: 0 },
  birch: { height: 16, crown: [0.2, 0.4, 0.59], points: 2600, shell: 0.2, tropism: 0.03, wander: 0.16, trunk: 0.014, flare: 0.4, leaf: { kind: 2, length: 0.1, width: 0.78, perTwig: 30, droop: 0.6 }, colors: { spring: [0x9db84a, 0xb1c65e], summer: [0x587a2c, 0x6b8d38, 0x7b9c44], autumn: [0xd9a520, 0xe3b93a, 0xc48a1a] }, bark: [0x25211e, 0xd9d4ca], barkKind: 1 },
  willow: { height: 12, crown: [0.5, 0.3, 0.7], points: 1500, shell: 0.6, tropism: -0.02, wander: 0.22, trunk: 0.034, flare: 0.8, leaf: { kind: 0, length: 0.15, width: 0.17, perTwig: 12, droop: 0.85 }, colors: { spring: [0xa8bd58], summer: [0x6f8a3c, 0x829c4a, 0x92aa58], autumn: [0xc9ad3a, 0xb8952e] }, bark: [0x3c342a, 0x776a58], barkKind: 0 },
  acacia: { height: 9, crown: [0.78, 0.13, 0.86], points: 3000, shell: 0.2, tropism: 0.02, wander: 0.24, trunk: 0.03, flare: 0.5, leaf: { kind: 6, length: 0.22, width: 0.7, perTwig: 16, droop: 0.05 }, colors: { spring: [0x7d8f45], summer: [0x5c6f30, 0x6d803a, 0x7f8f46], autumn: [0x8a8240, 0x9c8c46] }, bark: [0x3b2e22, 0x7a6550], barkKind: 0 },
  shrub: { height: 1.6, crown: [0.62, 0.48, 0.52], points: 900, shell: 0.35, tropism: 0.05, wander: 0.3, trunk: 0.014, flare: 0, leaf: { kind: 0, length: 0.055, width: 0.5, perTwig: 9, droop: 0.1 }, colors: { spring: [0x86a040], summer: [0x3d5a22, 0x4d6c2a, 0x5e7c36], autumn: [0x8f4a1e, 0xa8682a] }, bark: [0x3a3026, 0x6a5c4a], barkKind: 0 },
  pine: { height: 19, crown: [0.17, 0.33, 0.67], points: 0, shell: 0, tropism: 0.35, wander: 0.2, trunk: 0.017, flare: 0.5, leaf: { kind: 3, length: 0.42, width: 0.62, perTwig: 1, droop: -0.25 }, colors: { spring: [0x46602c], summer: [0x2f4a22, 0x3a5628, 0x456230], autumn: [0x35502a, 0x46602e] }, bark: [0x4a2f20, 0x9a6844], barkKind: 0 },
  spruce: { height: 20, crown: [0.21, 0.46, 0.53], points: 0, shell: 0, tropism: -0.6, wander: 0.14, trunk: 0.015, flare: 0.5, leaf: { kind: 3, length: 0.36, width: 0.34, perTwig: 1, droop: 0.3 }, colors: { spring: [0x3c5a34], summer: [0x223a22, 0x2b472a, 0x365434], autumn: [0x2a4428, 0x334f30] }, bark: [0x3a2c22, 0x6e5a4a], barkKind: 0 },
  palm: { height: 10, crown: [0.3, 0.2, 1], points: 0, shell: 0, tropism: 0, wander: 0.06, trunk: 0.017, flare: 0.5, leaf: { kind: 4, length: 0.62, width: 0.11, perTwig: 1, droop: 0.5 }, colors: { spring: [0x5d7d33], summer: [0x4a6a2a, 0x5a7a34, 0x6a8a3c], autumn: [0x6a7a34, 0x8a7f3c] }, bark: [0x4f4336, 0x94846e], barkKind: 2 },
};

export function rng(seed: number): () => number {
  let a = (seed * 2654435761) >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z);
const noise2 = (x: number, y: number, seed: number): number => {
  const i = Math.floor(x); const j = Math.floor(y); const f = (t: number) => t * t * (3 - 2 * t); const u = f(x - i); const v = f(y - j);
  const h = (a: number, b: number) => { let n = Math.imul(a, 374761393) ^ Math.imul(b, 668265263) ^ Math.imul(seed, 1442695041); n = Math.imul(n ^ (n >>> 13), 1274126177); return ((n ^ (n >>> 16)) >>> 0) / 4294967296; };
  return (h(i, j) * (1 - u) + h(i + 1, j) * u) * (1 - v) + (h(i, j + 1) * (1 - u) + h(i + 1, j + 1) * u) * v;
};

// ------------------------------------------------------------------------------------------ skeleton

interface Twig { at: THREE.Vector3; dir: THREE.Vector3; size: number; depth: number }
interface Skeleton { pos: THREE.Vector3[]; parent: number[]; radius: number[]; twigs: Twig[]; centre: THREE.Vector3; reach: number }

/** Branches that grow towards free space inside the crown. */
function colonize(h: Habit, H: number, seed: number): Skeleton {
  const r = rng(seed * 97 + 5); const [cw, ch, cy] = h.crown; const step = H * (h.points > 1000 ? 0.0155 : 0.03);
  const centre = V((r() - 0.5) * H * 0.06, H * cy, (r() - 0.5) * H * 0.06); const lob = V(r() * 9, r() * 9, r() * 9);
  // Free space: points in a lumpy crown, no two alike.
  const free: THREE.Vector3[] = [];
  while (free.length < h.points) {
    const z = r() * 2 - 1; const a = r() * Math.PI * 2; const s = Math.sqrt(1 - z * z); const d = V(s * Math.cos(a), z, s * Math.sin(a));
    const lump = 0.62 + 0.62 * noise2(d.x * 1.9 + lob.x + d.y, d.z * 1.9 + lob.y - d.y * 1.3, seed); const k = Math.cbrt(h.shell ** 3 + (1 - h.shell ** 3) * r());
    // Crowns are flat below and domed above.
    const y = d.y < 0 ? d.y * 0.72 : d.y;
    free.push(V(d.x * cw * H, y * ch * H, d.z * cw * H).multiplyScalar(lump * k).add(centre));
  }
  const pos = [V()]; const parent = [-1]; const kids: number[][] = [[]]; const dirs = [V(0, 1, 0)];
  const add = (p: number, at: THREE.Vector3, d: THREE.Vector3) => { pos.push(at); parent.push(p); dirs.push(d); kids.push([]); kids[p]!.push(pos.length - 1); return pos.length - 1; };
  const low = Math.min(...free.map((p) => p.y)); const lean = V((r() - 0.5) * 0.2, 1, (r() - 0.5) * 0.2);
  // Shrubs send up several stems; trees one trunk.
  const stems = H < 3 ? 6 : 1; const starts: number[] = [];
  for (let s = 0; s < stems; s++) {
    let at = 0; const d = stems > 1 ? V(Math.cos(s * 2.4) * 0.8, 1, Math.sin(s * 2.4) * 0.8).normalize() : lean.clone().normalize();
    const end = stems > 1 ? H * 0.25 : Math.max(low + H * 0.05, H * 0.12);
    while (pos[at]!.y < end) { d.add(V((r() - 0.5) * 0.12, 0.05, (r() - 0.5) * 0.12)).normalize(); at = add(at, pos[at]!.clone().addScaledVector(d, step), d.clone()); }
    starts.push(at);
  }
  const near = new Int32Array(free.length); const dist = new Float32Array(free.length).fill(1e9); const live = new Uint8Array(free.length).fill(1);
  let from = 0; const kill = step * 1.9; const see = H * 0.24;
  for (let round = 0; round < 260; round++) {
    const to = pos.length;
    for (let i = 0; i < free.length; i++) {
      if (!live[i]) continue; const f = free[i]!;
      for (let n = from; n < to; n++) { const q = pos[n]!; const d2 = (q.x - f.x) ** 2 + (q.y - f.y) ** 2 + (q.z - f.z) ** 2; if (d2 < dist[i]!) { dist[i] = d2; near[i] = n; } }
      if (dist[i]! < kill * kill) live[i] = 0;
    }
    const pull = new Map<number, THREE.Vector3>();
    for (let i = 0; i < free.length; i++) if (live[i] && (dist[i]! < see * see || round < 12)) { const n = near[i]!; (pull.get(n) ?? pull.set(n, V()).get(n)!).add(free[i]!.clone().sub(pos[n]!).normalize()); }
    if (pull.size === 0) break;
    from = to; let grew = 0;
    for (const [n, p] of pull) {
      p.normalize().addScaledVector(dirs[n]!, 0.55); p.y += h.tropism; p.add(V((r() - 0.5) * h.wander, (r() - 0.5) * h.wander, (r() - 0.5) * h.wander)).normalize();
      if (kids[n]!.length > 2 || kids[n]!.some((k) => dirs[k]!.dot(p) > 0.93)) continue;
      add(n, pos[n]!.clone().addScaledVector(p, step), p.clone()); grew++;
    }
    if (!grew) break;
  }
  // Zigzags from the growth steps smooth out; forks stay put.
  for (let pass = 0; pass < 2; pass++) for (let i = 1; i < pos.length; i++) if (kids[i]!.length === 1) pos[i]!.lerp(pos[parent[i]!]!.clone().add(pos[kids[i]![0]!]!).multiplyScalar(0.5), 0.5);
  const tip = H * 0.00042; const area = new Float64Array(pos.length); const depth = new Int32Array(pos.length); const E = 2.35;
  for (let i = pos.length - 1; i > 0; i--) { if (!kids[i]!.length) area[i] = tip ** E; area[parent[i]!]! += area[i]!; depth[parent[i]!] = Math.max(depth[parent[i]!]!, depth[i]! + 1); }
  const radius = [...area].map((a) => a ** (1 / E)); const want = H * h.trunk; const scale = Math.max(1, want / radius[0]!);
  for (let i = 0; i < pos.length; i++) { const t = Math.min(1, radius[i]! / radius[0]!); radius[i] = radius[i]! * (1 + (scale - 1) * t ** 0.6); }
  const twigs: Twig[] = [];
  for (let i = 1; i < pos.length; i++) if (depth[i]! < 8 && pos[i]!.y > H * 0.1) twigs.push({ at: pos[i]!, dir: dirs[i]!, size: step, depth: depth[i]! });
  return { pos, parent, radius, twigs, centre, reach: Math.max(cw, ch) * H };
}

/** Straight trunk with rings of side branches: spruce and pine. */
function whorls(h: Habit, H: number, seed: number, flat: boolean): Skeleton {
  const r = rng(seed * 89 + 7); const pos = [V()]; const parent = [-1]; const radius = [H * h.trunk]; const twigs: Twig[] = []; const N = 60; const spine: number[] = [0];
  const lean = [r() - 0.5, r() - 0.5]; const bend = r() * 6;
  for (let i = 1; i <= N; i++) { const y = i / N; pos.push(V(lean[0]! * H * 0.05 * y * y + Math.sin(y * 5 + bend) * H * 0.004, y * H, lean[1]! * H * 0.05 * y * y + Math.cos(y * 4 + bend) * H * 0.004)); parent.push(i - 1); radius.push(H * h.trunk * (1 - y) ** 0.85 + H * 0.0008); spine.push(i); }
  const start = h.crown[2] - h.crown[1]; const gap = flat ? 0.031 : 0.03; let turn = 0;
  for (let y = start + r() * 0.02; y < 0.985; y += gap * (0.7 + 0.6 * r()) * (1.15 - 0.6 * y)) {
    const k = (y - start) / (1 - start); const n = flat ? 3 + Math.floor(r() * 3) : 5 + Math.floor(r() * 3);
    for (let b = 0; b < n; b++) {
      turn += 2.399; const env = flat ? Math.sin(Math.min(1, k * 0.9 + 0.22) * Math.PI) ** 0.6 * (0.8 + 0.5 * r()) : ((1 - k) ** 0.82 * (0.62 + 0.62 * r()) + 0.03) * Math.min(1, 0.55 + k * 4);
      const L = env * h.crown[0] * H; if (L < 0.12) continue; const a = turn + (r() - 0.5) * 0.7;
      const base = Math.min(N - 1, Math.floor(y * N)); let at = base; let p = pos[base]!.clone().lerp(pos[base + 1]!, y * N - base);
      const d = V(Math.cos(a), flat ? 0.35 + 0.5 * k : 0.12 + 0.75 * k * k - 0.35 * (1 - k), Math.sin(a)).normalize(); const S = Math.max(3, Math.round(L / 0.32)); const step = L / S; const thick = Math.min(radius[base]! * 0.6, L * 0.014 + 0.006);
      const flatSide = V(-Math.sin(a), 0, Math.cos(a));
      for (let i = 1; i <= S; i++) {
        const t = i / S; d.y += (h.tropism * (t < 0.55 ? 1 : -1.1)) * 0.5 / S; d.add(V((r() - 0.5) * h.wander / S, (r() - 0.5) * h.wander / S, (r() - 0.5) * h.wander / S)).normalize(); p = p.clone().addScaledVector(d, step);
        pos.push(p); parent.push(at); radius.push(thick * (1 - t * 0.85)); at = pos.length - 1;
        // Side shoots on both sides, longest near the middle, each carrying needle sprays.
        if (t < (flat ? 0.45 : 0.12)) continue;
        const side = (flat ? 0.55 : L * 0.42 * (1.15 - t)) + 0.1;
        for (const s of [-1, 1]) {
          const sd = d.clone().multiplyScalar(0.75).addScaledVector(flatSide, s * (0.75 + 0.3 * r())).add(V(0, flat ? 0.35 * r() : -0.3 - 0.35 * (1 - k) * r(), 0)).normalize(); const m = Math.max(1, Math.round(side / 0.24));
          for (let j = 0; j < m; j++) twigs.push({ at: p.clone().addScaledVector(sd, side * j / m), dir: sd, size: 0.3, depth: 0 });
        }
        twigs.push({ at: p, dir: d.clone(), size: 0.3, depth: 0 });
        if (flat) for (let j = 0; j < 4; j++) twigs.push({ at: p, dir: d.clone().add(V(r() - 0.5, r() * 0.9, r() - 0.5).multiplyScalar(1.7)).normalize(), size: 0.3, depth: 0 });
      }
    }
  }
  twigs.push({ at: pos[N]!, dir: V(0, 1, 0), size: 0.3, depth: 0 });
  return { pos, parent, radius, twigs, centre: V(0, H * h.crown[2], 0), reach: h.crown[0] * H };
}

function palmSkeleton(h: Habit, H: number, seed: number): Skeleton {
  const r = rng(seed * 83 + 3); const pos = [V()]; const parent = [-1]; const radius = [H * h.trunk * 1.25]; const N = 46; const a = r() * 6.28; const lean = 0.1 + r() * 0.22;
  for (let i = 1; i <= N; i++) { const y = i / N; pos.push(V(Math.cos(a) * lean * H * y * y, H * y * (1 - lean * 0.12), Math.sin(a) * lean * H * y * y)); parent.push(i - 1); radius.push(H * h.trunk * (0.78 + 0.22 * (1 - y) + (y > 0.93 ? 0.2 : 0))); }
  const top = pos[N]!; const twigs: Twig[] = []; const fronds = 32 + Math.floor(r() * 6);
  for (let f = 0; f < fronds; f++) {
    const k = f / fronds; const yaw = f * 2.399 + r() * 0.3; const L = H * 0.4 * (0.8 + r() * 0.35); const d = V(Math.cos(yaw) * (0.35 + k), 1.25 - 1.55 * k, Math.sin(yaw) * (0.35 + k)).normalize(); let at = N; let p = top.clone(); const S = 26;
    const side = V(-Math.sin(yaw), 0, Math.cos(yaw));
    for (let i = 1; i <= S; i++) {
      const t = i / S; d.y -= (0.045 + 0.05 * k) * (0.5 + t); d.normalize(); p = p.clone().addScaledVector(d, L / S); pos.push(p); parent.push(at); radius.push(H * 0.0032 * (1.15 - t)); at = pos.length - 1; if (i < 4) continue;
      const len = Math.sin(Math.min(1, 0.22 + t * 0.86) * Math.PI) ** 0.6; const up = V().crossVectors(side, d).multiplyScalar(-1);
      for (const s of [-1, 1]) for (let j = 0; j < 2; j++) twigs.push({ at: p.clone().addScaledVector(d, (j * L) / S / 2), dir: side.clone().multiplyScalar(s).addScaledVector(d, 0.55 + 0.5 * t).addScaledVector(up, 0.12 - 0.3 * r()).normalize(), size: len, depth: -1 });
    }
  }
  return { pos, parent, radius, twigs, centre: top.clone(), reach: H * 0.3 };
}

/** Hanging shoots under a willow's branches. */
function weep(s: Skeleton, H: number, seed: number): void {
  const r = rng(seed * 71 + 1); const tips = s.twigs.filter((t) => t.depth < 2); s.twigs = [];
  for (const t of tips) {
    if (r() > 0.75) continue; let p = t.at.clone(); let at = s.pos.indexOf(t.at); const len = Math.min(p.y - H * 0.06, H * (0.14 + 0.32 * r())); const d = t.dir.clone().multiplyScalar(0.6); const n = Math.max(3, Math.round(len / 0.24));
    for (let i = 0; i < n; i++) { d.lerp(V(0, -1, 0), 0.42).add(V((r() - 0.5) * 0.12, 0, (r() - 0.5) * 0.12)).normalize(); p = p.clone().addScaledVector(d, len / n); s.pos.push(p); s.parent.push(at); s.radius.push(0.0035 * (1.2 - i / n)); at = s.pos.length - 1; s.twigs.push({ at: p, dir: d.clone(), size: 0.24, depth: 0 }); }
  }
}

// ------------------------------------------------------------------------------------------ geometry

/** Tubes along the branches. `min` skips anything thinner. aWind: phase, bend, flutter, height share. */
function woodGeometry(s: Skeleton, h: Habit, H: number, detail: number): THREE.BufferGeometry {
  const min = detail > 0.6 ? 0 : detail > 0.2 ? H * 0.0011 : H * 0.0028; const n = s.pos.length; const best = new Int32Array(n).fill(-1);
  for (let i = 1; i < n; i++) { const p = s.parent[i]!; if (best[p]! < 0 || s.radius[i]! > s.radius[best[p]!]!) best[p] = i; }
  const P: number[] = []; const N: number[] = []; const U: number[] = []; const W: number[] = []; const I: number[] = []; const q = V(); const side = V(); const up = V(); const nn = V();
  for (let i = 0; i < n; i++) {
    const p = s.parent[i]!; if (p >= 0 && best[p] === i && p !== 0) continue; if (p === 0 && best[0] !== i) { /* extra stem */ } else if (p === 0) continue;
    // One chain: from the parent it leaves, along the thickest child each time.
    const chain = p >= 0 ? [p, i] : [0]; for (let c = best[i]!; c >= 0; c = best[c]!) chain.push(c); const first = s.radius[chain[1] ?? 0]!; if (first < min || chain.length < 2) continue;
    const seg = Math.max(3, Math.min(detail > 0.6 ? 20 : 9, Math.round(3 + (first / H) * (detail > 0.6 ? 700 : 260)))); const phase = ((i * 7919) % 628) / 100; let along = 0; const start = P.length / 3; let rows = 0;
    side.set(1, 0, 0);
    for (let k = 0; k < chain.length; k++) {
      const a = s.pos[chain[k]!]!; const b = s.pos[chain[Math.min(k + 1, chain.length - 1)]!]!; const z = s.pos[chain[Math.max(k - 1, 0)]!]!; q.copy(b).sub(z).normalize(); if (k) along += a.distanceTo(z);
      if (k && s.radius[chain[k]!]! < min) break;
      if (Math.abs(q.dot(side)) > 0.95) side.set(0, 0, 1); side.addScaledVector(q, -side.dot(q)).normalize(); up.crossVectors(q, side);
      const r = k === 0 && p >= 0 ? Math.min(first, s.radius[p]! * 0.9) : s.radius[chain[k]!]!;
      for (let j = 0; j <= seg; j++) {
        const t = (j / seg) * Math.PI * 2; let rr = r;
        // Roots: the trunk widens into ridges at the ground.
        if (p < 0 && h.flare > 0) rr *= 1 + h.flare * Math.exp(-a.y / (H * 0.022)) * (0.55 + 0.45 * Math.sin(t * 5 + phase)) + 0.06 * Math.sin(t * 3 + a.y * 0.7);
        nn.copy(side).multiplyScalar(Math.cos(t)).addScaledVector(up, Math.sin(t)); P.push(a.x + nn.x * rr, a.y + nn.y * rr - (p < 0 && k === 0 ? H * 0.01 : 0), a.z + nn.z * rr); N.push(nn.x, nn.y, nn.z); U.push((j / seg) * Math.max(1, Math.round(r * 26)), along);
        const thin = 1 - Math.min(1, s.radius[chain[k]!]! / (H * h.trunk * 0.35)); W.push(phase, p < 0 ? 0 : thin * thin * Math.min(1, along / (H * 0.12) + 0.3), 0, r);
      }
      rows++;
    }
    for (let k = 0; k < rows - 1; k++) for (let j = 0; j < seg; j++) { const a = start + k * (seg + 1) + j; const b = a + seg + 1; I.push(a, a + 1, b, a + 1, b + 1, b); }
  }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(U, 2)); g.setAttribute('aWind', new THREE.Float32BufferAttribute(W, 4)); g.setIndex(I); return g;
}

/** Folded cards, one per leaf or per needle spray. The outline is cut in the shader. */
function leafGeometry(s: Skeleton, h: Habit, H: number, o: Required<Pick<TreeOptions, 'season' | 'bareness'>>, detail: number, seed: number): { geometry: THREE.BufferGeometry; cluster: number; leaves: number } {
  const r = rng(seed * 61 + 11); const per = h.leaf.perTwig; const total = s.twigs.length * per; const keep = Math.max(Math.min(total, h.leaf.kind === 3 ? 900 : 160), Math.round(total * (1 - o.bareness) * Math.min(1, detail)));
  const grow = Math.sqrt((total * (1 - o.bareness)) / keep); const cluster = h.leaf.kind === 3 || h.leaf.kind === 4 ? 1 : Math.max(1, Math.min(7, Math.round(grow))); const small = H < 3 ? 1 : 0.8 + 0.2 * Math.min(1.5, H / HABITS.oak.height);
  // A shuffled order, so any share of the leaves is an even sample of the crown.
  const order = Array.from({ length: total }, (_, i) => i); for (let i = total - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [order[i], order[j]] = [order[j]!, order[i]!]; }
  const pal = (o.season === 'bare' ? h.colors.summer : h.colors[o.season]).map((c) => new THREE.Color(c)); const mood = r();
  const P: number[] = []; const N: number[] = []; const U: number[] = []; const C: number[] = []; const W: number[] = []; const I: number[] = []; const d = V(); const x = V(); const n = V(); const out = V(); const p = V(); const v = V(); const c = new THREE.Color();
  const cards = h.leaf.kind === 3 && detail > 0.25 ? 2 : 1; const flat = detail < 0.2; // far leaves lose their fold
  const corners = flat ? [0, 2, 3, 5] : [0, 1, 2, 3, 4, 5];
  for (let k = 0; k < keep; k++) {
    const id = order[k]!; const tw = s.twigs[Math.floor(id / per)]!; const j = id % per; const a = j * 2.399 + (id % 97); const palm = tw.depth < 0;
    x.set(1, 0, 0); if (Math.abs(tw.dir.x) > 0.9) x.set(0, 0, 1); x.addScaledVector(tw.dir, -x.dot(tw.dir)).normalize(); n.crossVectors(tw.dir, x);
    if (palm || h.leaf.kind === 3) d.copy(tw.dir).add(v.set((r() - 0.5) * 0.25, (r() - 0.5) * 0.25 - (palm ? 0 : 0.1), (r() - 0.5) * 0.25)).normalize();
    else d.copy(tw.dir).multiplyScalar(0.45).addScaledVector(x, Math.cos(a)).addScaledVector(n, Math.sin(a)).add(v.set(0, -h.leaf.droop, 0)).normalize();
    p.copy(tw.at); if (!palm && h.leaf.kind !== 3) p.addScaledVector(tw.dir, (j / per - 0.5) * tw.size * 1.6).addScaledVector(d, tw.size * (0.1 + 1.25 * r()));
    out.copy(p).sub(s.centre); const far = Math.min(1.2, out.length() / s.reach); out.y += s.reach * 0.25; out.normalize();
    // Leaves turn their faces up and out, to the light.
    n.copy(out).multiplyScalar(0.55).add(v.set(r() - 0.5, 0.55 + r() * 0.4, r() - 0.5)); n.addScaledVector(d, -n.dot(d)).normalize(); x.crossVectors(d, n).normalize();
    const L = h.leaf.length * (0.72 + 0.56 * r()) * grow * (palm ? tw.size * (H / 10) : small); const w = L * h.leaf.width * (h.leaf.kind === 4 ? 1 : 1) * 0.5; const phase = r() * 6.28;
    c.copy(pal[Math.floor(Math.min(0.999, r() * 0.75 + mood * 0.25) * pal.length)]!); const hue = (h.leaf.kind === 3 ? 1.75 : 1.3) * (0.8 + 0.4 * r());
    const shade = Math.min(1, 0.45 + 0.55 * far ** 1.5); c.multiplyScalar(hue); // kept apart: colour in rgb, crown shade in a
    for (let q = 0; q < cards; q++) {
      if (q) { v.copy(n); n.copy(x); x.copy(v).negate(); }
      const at = P.length / 3; const fold = h.leaf.kind === 3 ? 0 : w * 0.35; const curl = h.leaf.kind === 3 ? 0.05 : 0.16;
      for (const m of corners) {
        const u = (m % 3) - 1; const t = m < 3 ? 0 : 1; const lift = (flat ? 0.5 : Math.abs(u)) * fold - t * t * L * curl;
        P.push(p.x + d.x * L * t + x.x * u * w + n.x * lift, p.y + d.y * L * t + x.y * u * w + n.y * lift, p.z + d.z * L * t + x.z * u * w + n.z * lift);
        // Half the leaf's own facing, half the crown's: the crown shades as one round mass with texture.
        v.copy(n).addScaledVector(x, -u * 0.3); if (v.dot(out) < 0) v.negate(); v.multiplyScalar(0.62).addScaledVector(out, 0.55).normalize(); N.push(v.x, v.y, v.z);
        U.push(u, t); C.push(c.r, c.g, c.b, shade); W.push(phase, 0.55 + 0.45 * far, t, k);
      }
      if (flat) I.push(at, at + 1, at + 2, at + 1, at + 3, at + 2);
      else I.push(at, at + 1, at + 3, at + 1, at + 4, at + 3, at + 1, at + 2, at + 4, at + 2, at + 5, at + 4);
    }
  }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(U, 2)); g.setAttribute('aLeaf', new THREE.Float32BufferAttribute(C, 4)); g.setAttribute('aWind', new THREE.Float32BufferAttribute(W, 4)); g.setIndex(I);
  return { geometry: g, cluster, leaves: keep };
}

// ------------------------------------------------------------------------------------------ materials

const HASH = /* glsl */ `
float ph(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float pn(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(ph(i), ph(i + vec2(1, 0)), f.x), mix(ph(i + vec2(0, 1)), ph(i + vec2(1, 1)), f.x), f.y); }`;
/** Wind at a ground point: a mean push with gusts that travel downwind. Returns 0 to about 2. */
const WIND = /* glsl */ `
uniform vec4 uWind; uniform float uGust; uniform float uTall;
float gustAt(vec2 p) { vec2 q = p - uWind.xy * uWind.z * uWind.w * 0.8; return mix(1.0, 0.35 + 1.6 * pn(q * 0.045) * (0.55 + 0.9 * pn(q * 0.16 + 7.0)), uGust); }`;
const SWAY = /* glsl */ `
{
  mat4 im = mat4(1.0);
  #ifdef USE_INSTANCING
    im = instanceMatrix;
  #endif
  vec3 base = (modelMatrix * im * vec4(0.0, 0.0, 0.0, 1.0)).xyz; mat3 m3 = mat3(modelMatrix) * mat3(im); float sc = length(m3[1]);
  float g = gustAt(base.xz + 0.6 * (m3 * transformed).xz) * uWind.z; float ph0 = pn(base.xz * 0.7) * 6.28; float ht = clamp(transformed.y / uTall, 0.0, 1.3); float T = uWind.w;
  float push_ = min(g * g * 0.0011 + g * 0.0035, 0.32);
  // Slow sway of the whole plant, faster swing of branches, quick flutter of leaves.
  vec3 off = vec3(uWind.x, 0.0, uWind.y) * uTall * ht * ht * push_ * (1.0 + 0.45 * sin(T * (1.1 + 2.2 / sqrt(uTall)) + ph0));
  float br = aWind.y * uTall * 0.0024 * g; float w = T * (1.7 + 0.13 * g);
  off += br * vec3(sin(w + aWind.x), 0.7 * sin(w * 1.27 + aWind.x * 1.7), cos(w * 0.91 + aWind.x * 2.3));
  off += vec3(uWind.x, 0.0, uWind.y) * br * 1.2;
  #ifdef PLANT_LEAF
    float fl = aWind.z * min(0.012 + 0.006 * g, 0.075) * uLeafSize; off += fl * vec3(sin(T * 6.1 + aWind.x * 5.0), sin(T * 7.3 + aWind.x * 3.0) * 1.3, cos(T * 5.3 + aWind.x * 4.0)) * step(0.01, uWind.z);
  #endif
  off.y -= dot(off.xz, off.xz) / max(2.0 * uTall * max(ht, 0.05), 0.01);
  transformed += transpose(m3) * off / (sc * sc) * sc;
}`;
/** Leaf outline; > 0 inside. u in -1..1 across, v in 0..1 along. */
const OUTLINE = /* glsl */ `
float oneLeaf(vec2 q, float kind) {
  float v = clamp(q.y, 0.0, 1.0), u = abs(q.x); if (q.y < 0.0 || q.y > 1.0) return -1.0;
  float oval = pow(max(sin(3.14159 * pow(v, 0.82)), 0.0), 0.75);
  if (kind < 0.5) return oval * 0.96 - u;
  if (kind < 1.5) return pow(max(sin(3.14159 * pow(v, 1.15)), 0.0), 0.7) * (0.68 + 0.3 * cos(v * 6.2832 * 3.6 - 0.6)) - u; // lobes
  if (kind < 2.5) return min(1.0, 4.6 * v) * (1.0 - v) * 1.22 * (0.93 + 0.09 * abs(fract(v * 11.0) - 0.5) * 2.0) - u; // birch: a toothed triangle
  if (kind < 3.5) { float tip = 1.0 - smoothstep(0.72, 1.0, v + 0.22 * u); float along = v * 30.0 - u * 9.0; float nd = abs(fract(along) - 0.5) * 2.0; return max(tip * (0.42 - nd) * step(u, 0.95), 0.05 - u); } // needles on a shoot
  if (kind < 4.5) return min(1.0, v * 9.0) * (1.0 - pow(v, 2.2)) - u; // palm leaflet
  if (kind < 5.5) { vec2 c = vec2(q.x, (v - 0.3) * 1.9); float a = atan(c.x, c.y), r = length(c); float pt = 0.46 + 0.5 * pow(abs(cos(a * 2.5)), 1.6) * (1.0 - 0.28 * abs(a) / 1.6); return max((a > 2.5 || a < -2.5 ? 0.3 : pt) - r, step(v, 0.3) * (0.05 - u)); } // maple star
  float leaflet = abs(fract(v * 9.0) - 0.5) * 2.0; return max((0.62 - leaflet) * step(u, oval), 0.04 - u); // acacia: rows of leaflets
}
float leafShape(vec2 uv_, float kind, float cluster, float id, out vec2 at) {
  at = uv_; if (cluster < 1.5) return oneLeaf(uv_, kind);
  // Far away one card stands for several leaves.
  vec2 g = vec2(uv_.x * 0.5 + 0.5, uv_.y) * cluster, c0 = floor(g); float best = -1.0;
  for (int j = -1; j <= 1; j++) for (int i = -1; i <= 1; i++) { vec2 c = c0 + vec2(i, j); if (any(lessThan(c, vec2(0.0))) || any(greaterThanEqual(c, vec2(cluster)))) continue; float h = ph(c + id * 0.37); float a = h * 6.28; vec2 q = g - c - 0.5 - 0.35 * (vec2(ph(c + 3.1 + id), ph(c + 7.7 + id)) - 0.5); q = mat2(cos(a), -sin(a), sin(a), cos(a)) * q; vec2 l = vec2(q.x * 2.4, q.y * 0.86 + 0.5); float s = oneLeaf(l, kind); if (s > best) { best = s; at = l; } }
  return best;
}`;

interface Shared { uWind: { value: THREE.Vector4 }; uGust: { value: number } }
const windUniforms = (w: PlantWind = {}): Shared => { const [x, z] = w.direction ?? [1, 0.35]; const l = Math.hypot(x, z) || 1; return { uWind: { value: new THREE.Vector4(x / l, z / l, w.speed ?? 3, 0) }, uGust: { value: w.gust ?? 0.7 } }; };

function sway(m: THREE.Material, own: Record<string, { value: unknown }>, shared: Shared, leaf: boolean, key: string): void {
  m.defines = { ...(m.defines ?? {}), ...(leaf ? { PLANT_LEAF: 1 } : {}) };
  m.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, own, shared);
    s.vertexShader = s.vertexShader.replace('#include <common>', `#include <common>\nattribute vec4 aWind; ${leaf ? 'attribute vec4 aLeaf; varying vec4 vLeaf; varying float vId; uniform float uLeafSize;' : 'varying vec3 vBark; varying float vThick;'} varying vec2 vPuv; ${HASH} ${WIND}`)
      .replace('#include <begin_vertex>', `#include <begin_vertex>\nvPuv = uv; ${leaf ? 'vLeaf = aLeaf; vId = mod(aWind.w, 977.0);\n#ifdef USE_INSTANCING\nvLeaf.rgb *= 0.82 + 0.36 * ph(instanceMatrix[3].xz);\n#endif\n' : 'vBark = position; vThick = aWind.w;'} ${SWAY}`);
    const frag = s.fragmentShader;
    if (leaf) {
      s.fragmentShader = frag.replace('#include <common>', `#include <common>\nvarying vec4 vLeaf; varying vec2 vPuv; varying float vId; uniform vec2 uShape; uniform vec3 uThrough; ${HASH} ${OUTLINE}`)
        .replace('#include <clipping_planes_fragment>', '#include <clipping_planes_fragment>\nvec2 leafAt; float leafIn = leafShape(vPuv, uShape.x, uShape.y, vId, leafAt); if (leafIn < 0.0) discard;')
        .replace('#include <color_fragment>', 'float vein = smoothstep(0.05, 0.0, abs(leafAt.x)) * 0.5 + smoothstep(0.1, 0.0, abs(fract(leafAt.y * 7.0 - abs(leafAt.x) * 2.2) - 0.5)) * 0.14; if (uShape.x > 2.5 && uShape.x < 4.5) vein = 0.0; diffuseColor.rgb = vLeaf.rgb * (1.0 + vein) * (0.55 + 0.45 * vLeaf.a);')
        .replace('#include <normal_fragment_begin>', 'float faceDirection = 1.0; vec3 normal = normalize(vNormal); vec3 nonPerturbedNormal = normal;')
        // Sunlight passes through a leaf: yellower and more saturated than what it reflects.
        .replace('#include <lights_physical_pars_fragment>', `#include <lights_physical_pars_fragment>
void RE_Direct_Leaf(const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight) {
  RE_Direct_Physical(directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight);
  float back = 0.25 + 0.75 * saturate(-dot(geometryNormal, directLight.direction)); float into = pow(saturate(-dot(geometryViewDir, directLight.direction)), 3.0);
  reflectedLight.directDiffuse += directLight.color * vLeaf.rgb * uThrough * back * (0.55 + 1.3 * into) * RECIPROCAL_PI;
}
#undef RE_Direct
#define RE_Direct RE_Direct_Leaf`)
        .replace('#include <aomap_fragment>', '#include <aomap_fragment>\n// Leaves light each other: light bounced inside a crown is green and fills its shadows.\nreflectedLight.indirectDiffuse *= mix(0.55, 1.0, vLeaf.a) * (vec3(1.0) + 3.2 * vLeaf.rgb); reflectedLight.indirectSpecular *= vLeaf.a * 0.6;');
    } else {
      s.fragmentShader = frag.replace('#include <common>', `#include <common>\nvarying vec3 vBark; varying float vThick; varying vec2 vPuv; uniform vec3 uBarkA, uBarkB; uniform float uBarkKind; uniform vec4 uMoss; ${HASH}
float barkAt(vec2 p, float kind) {
  if (kind > 1.5) return 0.35 + 0.65 * smoothstep(0.0, 0.25, abs(fract(p.y * 7.0 + 0.12 * pn(p * 3.0)) - 0.5)) * (0.7 + 0.5 * pn(p * vec2(20.0, 60.0)));
  if (kind > 0.5) { float l = smoothstep(0.7, 0.8, pn(p * vec2(1.6, 26.0)) * (0.62 + 0.62 * pn(p * vec2(3.0, 3.0) + 5.0))); return 1.0 - 0.9 * l - 0.12 * pn(p * vec2(8.0, 40.0)); }
  vec2 q = p * vec2(3.0, 5.5); q.x += 0.9 * pn(q * vec2(1.0, 0.5)); float r = 1.0 - abs(2.0 * pn(q * vec2(1.0, 0.42)) - 1.0); r = pow(r, 1.6); return clamp(1.0 - r + 0.32 * (pn(q * 6.0) - 0.5) + 0.2 * (pn(q * 15.0) - 0.5), 0.0, 1.0);
}`)
        .replace('#include <color_fragment>', 'float bk = barkAt(vPuv, vThick < 0.012 ? 9.0 * 0.0 : uBarkKind); float young = smoothstep(0.03, 0.008, vThick); vec3 barkC = mix(uBarkA, uBarkB, mix(bk, 0.45, young * 0.6)); float moss = uMoss.w * smoothstep(0.42, 0.7, pn(vPuv * vec2(1.4, 1.9)) * 0.7 + 0.45 * exp(-vBark.y * 0.7)) * smoothstep(0.03, 0.08, vThick); diffuseColor.rgb = mix(barkC, uMoss.rgb * (0.6 + 0.8 * pn(vPuv * 22.0)), moss);')
        .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
{ vec3 px = dFdx(-vViewPosition), py = dFdy(-vViewPosition); float h0 = barkAt(vPuv, uBarkKind); float dx = barkAt(vPuv + dFdx(vPuv), uBarkKind) - h0, dy = barkAt(vPuv + dFdy(vPuv), uBarkKind) - h0; vec3 r1 = cross(py, normal), r2 = cross(normal, px); float det = dot(px, r1); float amp = min(vThick * 0.35, 0.03) * (uBarkKind > 0.5 && uBarkKind < 1.5 ? 0.15 : 1.0); vec3 gr = sign(det) * (dx * r1 + dy * r2) * amp; vec3 bent = abs(det) * normal - gr; if (dot(bent, bent) > 1e-20) normal = normalize(bent); }`);
    }
  };
  m.customProgramCacheKey = () => key;
}

function depthTwin(own: Record<string, { value: unknown }>, shared: Shared, leaf: boolean): THREE.MeshDepthMaterial {
  const m = new THREE.MeshDepthMaterial({ side: THREE.DoubleSide }); m.depthPacking = THREE.RGBADepthPacking; if (leaf) m.defines = { PLANT_LEAF: 1 };
  m.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, own, shared);
    s.vertexShader = s.vertexShader.replace('#include <common>', `#include <common>\nattribute vec4 aWind; varying float vId; varying vec2 vPuv; ${leaf ? 'uniform float uLeafSize;' : ''} ${HASH} ${WIND}`).replace('#include <begin_vertex>', `#include <begin_vertex>\nvPuv = uv; vId = mod(aWind.w, 977.0); ${SWAY}`);
    if (leaf) s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\nvarying vec2 vPuv; varying float vId; uniform vec2 uShape; ${HASH} ${OUTLINE}`).replace('#include <clipping_planes_fragment>', '#include <clipping_planes_fragment>\nvec2 leafAt; if (leafShape(vPuv, uShape.x, uShape.y, vId, leafAt) < 0.0) discard;');
  };
  m.customProgramCacheKey = () => `plant-depth-${leaf}`;
  return m;
}

/** How a plant bends in the film renderer: the whole of it, by a shear of its place. */
const bent = (m: THREE.Matrix4, shared: Shared, tall: number, out: THREE.Matrix4): THREE.Matrix4 => { const w = shared.uWind.value; const e = m.elements; const [x, z] = [e[12]!, e[14]!]; const T = w.w; const n = (a: number, b: number) => 0.5 + 0.25 * (Math.sin(a * 1.7 + b * 1.1) + Math.sin(a * 0.6 - b * 2.3 + 1.3)); const q = [x - w.x * w.z * T * 0.8, z - w.y * w.z * T * 0.8] as const; const g = (1 - shared.uGust.value + shared.uGust.value * (0.35 + 1.6 * n(q[0] * 0.09, q[1] * 0.09))) * w.z; const push = Math.min(g * g * 0.0011 + g * 0.0035, 0.32) * (1 + 0.45 * Math.sin(T * (1.1 + 2.2 / Math.sqrt(tall)) + ((x * 12.9 + z * 7.3) % 6.28))) * 0.7; const s = new THREE.Matrix4().set(1, w.x * push, 0, 0, 0, 1, 0, 0, 0, w.y * push, 1, 0, 0, 0, 0, 1); out.copy(m).setPosition(0, 0, 0).premultiply(s); const o = out.elements; o[12] = x; o[13] = e[13]!; o[14] = z; return out; };

interface Built { wood: THREE.BufferGeometry; leaves: THREE.BufferGeometry | null; cluster: number; leafCount: number; height: number; radius: number }
const cache = new Map<string, Skeleton>();

function build(o: TreeOptions, detail: number): Built {
  const h = HABITS[o.species]; const seed = o.seed ?? 1; const r = rng(seed * 31 + 2); const H = o.height ?? h.height * (0.85 + 0.3 * r()); const key = `${o.species}|${seed}|${H}`; let s = cache.get(key);
  if (!s) {
    s = o.species === 'palm' ? palmSkeleton(h, H, seed) : o.species === 'pine' || o.species === 'spruce' ? whorls(h, H, seed, o.species === 'pine') : colonize(h, H, seed);
    if (o.species === 'willow') weep(s, H, seed); if (cache.size > 40) cache.clear(); cache.set(key, s);
  }
  const evergreen = ['pine', 'spruce', 'palm'].includes(o.species); const wood = woodGeometry(s, h, H, detail); const leafless = o.season === 'bare' && !evergreen;
  const l = leafless ? null : leafGeometry(s, h, H, { season: o.season ?? 'summer', bareness: o.bareness ?? 0 }, detail, seed); let radius = 0; for (const p of s.pos) radius = Math.max(radius, Math.hypot(p.x, p.z));
  return { wood, leaves: l?.geometry ?? null, cluster: l?.cluster ?? 1, leafCount: l?.leaves ?? 0, height: H, radius };
}

function materials(o: TreeOptions, b: Built, shared: Shared) {
  const h = HABITS[o.species]; const lit = (c: number) => new THREE.Color(c);
  const woodU = { uTall: { value: b.height }, uBarkA: { value: lit(h.bark[0]) }, uBarkB: { value: lit(h.bark[1]) }, uBarkKind: { value: h.barkKind }, uMoss: { value: new THREE.Vector4(0.09, 0.13, 0.03, ['oak', 'maple', 'spruce'].includes(o.species) ? 0.85 : 0.25) } };
  const leafU = { uTall: { value: b.height }, uLeafSize: { value: h.leaf.length * b.cluster }, uShape: { value: new THREE.Vector2(h.leaf.kind, b.cluster) }, uThrough: { value: h.leaf.kind === 3 ? new THREE.Color(0.25, 0.3, 0.1) : new THREE.Color(1.25, 1.35, 0.4) } };
  const wood = new THREE.MeshStandardMaterial({ roughness: 0.92 }); sway(wood, woodU, shared, false, 'plant-wood');
  const leaf = new THREE.MeshStandardMaterial({ roughness: h.leaf.kind === 3 ? 0.7 : 0.52, side: THREE.DoubleSide }); sway(leaf, leafU, shared, true, 'plant-leaf');
  return { wood, leaf, woodDepth: depthTwin(woodU, shared, false), leafDepth: depthTwin(leafU, shared, true) };
}

/** The same plants made of real leaves and bark, for the film renderer; made when it first asks. */
function twin(parts: Array<{ b: Built; light?: Built; spots: THREE.Matrix4[] }>, o: TreeOptions, shared: Shared): () => THREE.Object3D {
  let made: THREE.Group | null = null; let at = Number.NaN; const h = HABITS[o.species]; const moved = new THREE.Matrix4();
  return () => {
    if (!made) { made = new THREE.Group(); const bark = barkMaterial(h.barkKind, new THREE.Color(h.bark[0]), new THREE.Color(h.bark[1]), ['oak', 'maple', 'spruce'].includes(o.species) ? 0.7 : 0.2); const leaf = leafMaterial(h.leaf.kind); const cut = (b: Built) => (b.leaves ? cutLeaves(b.leaves, h.leaf.kind, b.cluster, b.leaves.attributes.position!.count / b.leaves.index!.count > 0.6) : null); for (const { b, light, spots } of parts) for (const [g, m, how] of [[b.wood, bark, {}], [cut(b), leaf, light ? { direct: true } : {}], [light ? cut(light) : null, leaf, { hidden: true }]] as const) { if (!g) continue; const x = new THREE.InstancedMesh(g, m, spots.length); x.userData = { spots, film: how }; made.add(x); } }
    const t = shared.uWind.value.w; if (t !== at) { at = t; for (const x of made.children as THREE.InstancedMesh[]) (x.userData.spots as THREE.Matrix4[]).forEach((s, i) => x.setMatrixAt(i, shared.uWind.value.z > 0 ? bent(s, shared, h.height, moved) : s)); } return made;
  };
}

export interface Plant { object: THREE.Object3D; height: number; radius: number; leaves: number; triangles: number; update(t: number): void }
const tris = (g: THREE.BufferGeometry | null) => (g ? (g.index ? g.index.count : g.getAttribute('position').count) / 3 : 0);

/** One plant at the origin, roots at y = 0. */
export function tree(o: TreeOptions): Plant {
  const shared = windUniforms(o.wind); const b = build(o, o.detail ?? 1); const m = materials(o, b, shared); const object = new THREE.Group(); object.name = o.species;
  const put = (g: THREE.BufferGeometry | null, mat: THREE.Material, depth: THREE.Material, name: string) => { if (!g) return; const x = new THREE.Mesh(g, mat); x.name = `${o.species}_${name}`; x.castShadow = x.receiveShadow = true; x.customDepthMaterial = depth; x.frustumCulled = false; object.add(x); };
  put(b.wood, m.wood, m.woodDepth, 'wood'); put(b.leaves, m.leaf, m.leafDepth, 'leaves');
  object.userData.film = { instead: twin([{ b, light: b.leaves && (o.detail ?? 1) > 0.1 ? build(o, 0.05) : undefined, spots: [new THREE.Matrix4()] }], o, shared) };
  return { object, height: b.height, radius: b.radius, leaves: b.leafCount, triangles: tris(b.wood) + tris(b.leaves), update(t) { shared.uWind.value.w = t; } };
}

export interface Spot { position: THREE.Vector3; scale: number; yaw: number; id: string; variant: number; normal: THREE.Vector3 }

export interface ForestOptions extends Omit<TreeOptions, 'detail'> {
  /** Camera positions during the shot: trees are thinned by their nearest distance to these. */
  focus?: THREE.Vector3[];
  /** Different individuals. Default 5. */
  variants?: number;
  /** Multiplies the distance at which trees get simpler. Above 1 for hero shots. */
  quality?: number;
}

/** Many trees in few draw calls, each as detailed as its distance needs. Levels are fixed for the shot, so nothing pops. */
export function forest(spots: Array<Pick<Spot, 'position'> & Partial<Spot>>, o: ForestOptions): Plant {
  const shared = windUniforms(o.wind); const object = new THREE.Group(); object.name = `forest_${o.species}`; const variants = o.variants ?? 5; const H = o.height ?? HABITS[o.species].height; const q = o.quality ?? 1;
  const LEVELS = [{ to: 2, detail: 1 }, { to: 6, detail: 0.45 }, { to: 16, detail: 0.14 }, { to: 40, detail: 0.03 }, { to: Infinity, detail: 0.006 }];
  const bins = new Map<string, typeof spots>(); const pick = rng((o.seed ?? 1) * 17 + 9);
  for (const s of spots) { const v = s.variant === undefined ? Math.floor(pick() * variants) : s.variant % variants; const d = o.focus?.length ? Math.min(...o.focus.map((f) => f.distanceTo(s.position))) : 0; const l = LEVELS.findIndex((x) => d < x.to * H * q); const k = `${v}|${l}`; (bins.get(k) ?? bins.set(k, []).get(k)!).push(s); }
  const film: Array<{ b: Built; light?: Built; spots: THREE.Matrix4[] }> = []; const m4 = new THREE.Matrix4(); const quat = new THREE.Quaternion(); const up = V(0, 1, 0); let leaves = 0; let triangles = 0; let height = 0; let radius = 0;
  for (const [k, list] of [...bins].sort((a, b) => (a[0] < b[0] ? -1 : 1))) {
    const [v, l] = k.split('|').map(Number) as [number, number]; const opt = { ...o, seed: (o.seed ?? 1) * 101 + v }; const b = build(opt, LEVELS[l]!.detail); const m = materials(opt, b, shared); height = Math.max(height, b.height); radius = Math.max(radius, b.radius); leaves += b.leafCount * list.length; film.push({ b, light: l < 3 && b.leaves ? build(opt, 0.05) : undefined, spots: list.map((s) => { const c = s.scale ?? 1; return new THREE.Matrix4().compose(s.position, new THREE.Quaternion().setFromAxisAngle(up, s.yaw ?? 0), V(c, c, c)); }) }); triangles += (tris(b.wood) + tris(b.leaves)) * list.length;
    for (const [g, mat, dep, n] of [[b.wood, m.wood, m.woodDepth, 'wood'], [b.leaves, m.leaf, m.leafDepth, 'leaves']] as const) {
      if (!g) continue; const x = new THREE.InstancedMesh(g, mat, list.length); x.name = `${o.species}_${n}_${v}_${l}`; x.castShadow = x.receiveShadow = true; x.customDepthMaterial = dep; x.frustumCulled = false;
      list.forEach((s, i) => { const c = s.scale ?? 1; x.setMatrixAt(i, m4.compose(s.position, quat.setFromAxisAngle(up, s.yaw ?? 0), V(c, c, c))); }); object.add(x);
    }
  }
  object.userData.film = { instead: twin(film, o, shared) }; return { object, height, radius, leaves, triangles, update(t) { shared.uWind.value.w = t; } };
}

// ----------------------------------------------------------------------------- grass and ground plants

export interface GrassOptions {
  size: [number, number]; center?: [number, number];
  /** Blades per square metre near the camera. Lawns 3000+, meadows 600 to 1500. */
  density?: number;
  /** Blade height in metres and its spread. */
  height?: number; vary?: number;
  /** Ground height, and where grass grows: 0 none, 1 full. */
  ground?: (x: number, z: number) => number; mask?: (x: number, z: number) => number;
  /** Tip colours, picked in patches. */
  colors?: THREE.ColorRepresentation[]; dry?: number;
  wind?: PlantWind;
  /** Camera positions during the shot. Density falls with distance while blades widen. */
  focus?: THREE.Vector3[];
  /** Most blades to make. Default 400,000. */
  max?: number;
  seed?: number;
}

/** Grass for the film renderer: a few squares of real blades, copied over the field and tilted with the ground. */
function field(plan: Array<[number, number, number, number]>, o: GrassOptions, H: number, pal: THREE.Color[], shared: Shared, ground: (x: number, z: number) => number): () => THREE.Object3D {
  let made: THREE.Group | null = null; let at = Number.NaN; return () => {
    if (!made) {
      made = new THREE.Group(); const cell = Math.max(0.5, Math.sqrt((o.size[0] * o.size[1]) / 40000)); const r = rng((o.seed ?? 1) * 71 + 5); const levels = [1, 0.35, 0.1, 0.03]; const bins = new Map<string, Array<[THREE.Matrix4, THREE.Color]>>(); const up = V(0, 1, 0);
      for (const [x0, z0, , thin] of plan) { const x = x0 + (r() - 0.5) * cell * 0.3; const z = z0 + (r() - 0.5) * cell * 0.3; if (o.mask && r() > o.mask(x, z)) continue; const patch = noise2(x * 0.35, z * 0.35, 7); const l = thin < 1.8 ? 0 : thin < 6 ? 1 : thin < 30 ? 2 : 3; const e = cell * 0.5; const n = V(ground(x - e, z) - ground(x + e, z), 2 * e, ground(x, z - e) - ground(x, z + e)).normalize(); const s = 0.6 + 0.8 * patch; const m = new THREE.Matrix4().compose(V(x, ground(x, z) - 0.01, z), new THREE.Quaternion().setFromUnitVectors(up, n).multiply(new THREE.Quaternion().setFromAxisAngle(up, Math.floor(r() * 4) * 1.5708)), V(1, s, 1)); const k = `${l}|${Math.floor(r() * 4)}`; const c = new THREE.Color(1, 1, 1).multiplyScalar(0.75 + 0.5 * r()); (bins.get(k) ?? bins.set(k, []).get(k)!).push([m, c]); }
      const leaf = leafMaterial(0); leaf.roughness = 0.5; for (const [k, list] of bins) { const [l, v] = k.split('|').map(Number) as [number, number]; const side = cell * 1.25; const g = tuft(Math.max(6, Math.round((o.density ?? 1200) * levels[l]! * side * side)), H, pal, o.dry ?? 0.12, v * 7 + l + 1, side, l < 2 ? 3 : 2); const x = new THREE.InstancedMesh(g, leaf, list.length); list.forEach(([m, c], i) => { x.setMatrixAt(i, m); x.setColorAt(i, c); }); x.userData.spots = list.map((q) => q[0]); made.add(x); }
    }
    const t = shared.uWind.value.w; if (t !== at) { at = t; const q = new THREE.Matrix4(); const w = shared.uWind.value; const s = new THREE.Matrix4(); for (const x of made.children as THREE.InstancedMesh[]) (x.userData.spots as THREE.Matrix4[]).forEach((m, i) => { const [a, b] = [m.elements[12]!, m.elements[14]!]; const gust = (0.4 + 1.1 * noise2((a - w.x * w.z * t * 0.8) * 0.16, (b - w.y * w.z * t * 0.8) * 0.16, 3)) * w.z; const p = Math.min(gust * 0.05 + 0.003 * gust * gust, 1.2) * (1 + 0.15 * Math.sin(t * 4.1 + a * 3 + b * 5)); s.set(1, w.x * p, 0, 0, 0, 1 / Math.sqrt(1 + p * p * 0.6), 0, 0, 0, w.y * p, 1, 0, 0, 0, 0, 1); q.copy(m).setPosition(0, 0, 0).premultiply(s).setPosition(a, m.elements[13]!, b); x.setMatrixAt(i, q); }); } return made;
  };
}

export function grassField(o: GrassOptions): { object: THREE.Mesh; blades: number; update(t: number): void } {
  const r = rng((o.seed ?? 1) * 53 + 1); const [w, d] = o.size; const [cx, cz] = o.center ?? [0, 0]; const H = o.height ?? 0.35; const vary = o.vary ?? 0.5; const max = o.max ?? 400000; const ground = o.ground ?? (() => 0); const near = 5;
  // Cells of the field, each with the blades its distance deserves.
  const cell = Math.max(0.5, Math.sqrt((w * d) / 40000)); const nx = Math.ceil(w / cell); const nz = Math.ceil(d / cell); const plan: Array<[number, number, number, number]> = []; let want = 0;
  for (let j = 0; j < nz; j++) for (let i = 0; i < nx; i++) {
    const x = cx - w / 2 + (i + 0.5) * cell; const z = cz - d / 2 + (j + 0.5) * cell; const y = ground(x, z); let far = 0; if (o.focus?.length) far = Math.min(...o.focus.map((f) => Math.hypot(f.x - x, f.y - y, f.z - z)));
    const thin = Math.max(1, far / near) ** 1.5; const n = ((o.density ?? 1200) * cell * cell) / thin; want += n; plan.push([x, z, n, thin]);
  }
  const share = Math.min(1, max / want); const at: number[] = []; const shape: number[] = []; const tint: number[] = []; const pal = (o.colors ?? [0x5f7f2c, 0x7a9438, 0x4d6e28, 0x8ea04a]).map((c) => new THREE.Color(c)); const dry = new THREE.Color(0xb8a468); const c = new THREE.Color();
  for (const [x0, z0, n, thin] of plan) {
    const count = Math.floor(n * share + r()); const fat = Math.min(9, Math.sqrt(thin / share));
    for (let k = 0; k < count; k++) {
      const x = x0 + (r() - 0.5) * cell; const z = z0 + (r() - 0.5) * cell; if (o.mask && r() > o.mask(x, z)) continue;
      // Tufts: blades crowd together, and neighbours share height and colour.
      const tuft = noise2(x * 5.1, z * 5.1, 3); if (r() > 0.35 + tuft) continue; const patch = noise2(x * 0.35, z * 0.35, 7); const tall = H * (1 + vary * (r() - 0.5) * 1.4) * (0.6 + 0.8 * patch) * (0.75 + 0.5 * tuft);
      at.push(x, ground(x, z), z, r() * 6.2832); shape.push(tall, (0.0019 + 0.0021 * r()) * (0.6 + H) * fat, 0.12 + 1.1 * r() * r(), r());
      c.copy(pal[Math.floor(Math.min(0.999, patch * 0.65 + r() * 0.35) * pal.length)]!); if (r() < (o.dry ?? 0.12)) c.lerp(dry, 0.4 + 0.6 * r()); tint.push(c.r, c.g, c.b);
    }
  }
  const g = new THREE.InstancedBufferGeometry(); const P: number[] = []; const I: number[] = []; const R = 4;
  for (let i = 0; i <= R; i++) for (const s of i === R ? [0] : [-1, 1]) P.push(s, i / R, 0);
  for (let i = 0; i < R - 1; i++) { const a = i * 2; I.push(a, a + 1, a + 2, a + 1, a + 3, a + 2); } I.push((R - 1) * 2, (R - 1) * 2 + 1, R * 2);
  g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(P.map((_, i) => (i % 3 === 1 ? 1 : 0)), 3)); g.setIndex(I);
  g.setAttribute('aAt', new THREE.InstancedBufferAttribute(new Float32Array(at), 4)); g.setAttribute('aShape', new THREE.InstancedBufferAttribute(new Float32Array(shape), 4)); g.setAttribute('aTint', new THREE.InstancedBufferAttribute(new Float32Array(tint), 3)); g.instanceCount = at.length / 4;
  const shared = windUniforms(o.wind); const own = { uTall: { value: H } };
  const VERT = /* glsl */ `
  float gt = position.y; float ga = aAt.w; vec2 face = vec2(cos(ga), sin(ga)); float gg = gustAt(aAt.xz) * uWind.z;
  float bend = aShape.z + 0.0; vec2 lean = face * bend + uWind.xy * min(gg * 0.055 + 0.0035 * gg * gg, 1.6) + face.yx * 0.035 * gg * sin(uWind.w * (3.0 + 2.5 * aShape.w) + aShape.w * 40.0) * min(1.0, uWind.z);
  float ll = length(lean); float al = atan(ll) * gt; vec2 ld = ll > 1e-4 ? lean / ll : face; float arc = al > 1e-3 ? sin(al) / al : 1.0; // a circular arc keeps the blade's length
  vec3 stem = vec3(ld * (al > 1e-3 ? (1.0 - cos(al)) / al : 0.0), arc).xzy * gt * aShape.x; vec3 gn = normalize(vec3(-ld * 0.0, 0.0).xzy + vec3(-ld.x * cos(al), sin(al) + 0.25, -ld.y * cos(al)));
  vec2 across = vec2(-face.y, face.x) * position.x * aShape.y * (1.0 - gt * gt * 0.85);
  transformed = aAt.xyz + stem + vec3(across.x, 0.0, across.y);`;
  const mat = new THREE.MeshStandardMaterial({ roughness: 0.6, side: THREE.DoubleSide });
  const head = `attribute vec4 aAt, aShape; attribute vec3 aTint; ${HASH} ${WIND}`;
  mat.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, own, shared);
    s.vertexShader = s.vertexShader.replace('#include <common>', `#include <common>\n${head} varying vec4 vBlade; varying float vSide;`).replace('#include <beginnormal_vertex>', 'vec3 objectNormal = vec3(0.0, 1.0, 0.0);').replace('#include <defaultnormal_vertex>', `vec3 transformed; ${VERT} vec3 transformedNormal = normalMatrix * normalize(vec3(0.0, 0.9, 0.0) + gn * 0.5 + 0.55 * vec3(-face.y, 0.0, face.x) * position.x); vBlade = vec4(aTint, gt); vSide = position.x;`).replace('#include <begin_vertex>', '');
    s.fragmentShader = s.fragmentShader.replace('#include <common>', '#include <common>\nvarying vec4 vBlade; varying float vSide;').replace('#include <color_fragment>', 'diffuseColor.rgb = vBlade.rgb * mix(0.4, 1.35, pow(vBlade.a, 0.8)) * (0.9 + 0.35 * smoothstep(0.16, 0.0, abs(vSide)) + 0.1 * abs(vSide));').replace('#include <normal_fragment_begin>', 'float faceDirection = 1.0; vec3 normal = normalize(vNormal); vec3 nonPerturbedNormal = normal;')
      .replace('#include <lights_physical_pars_fragment>', `#include <lights_physical_pars_fragment>
void RE_Direct_Blade(const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight) {
  RE_Direct_Physical(directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight);
  reflectedLight.directDiffuse += directLight.color * vBlade.rgb * vec3(1.1, 1.2, 0.4) * vBlade.a * (0.25 + 1.5 * pow(saturate(-dot(geometryViewDir, directLight.direction)), 3.0)) * RECIPROCAL_PI;
}
#undef RE_Direct
#define RE_Direct RE_Direct_Blade`).replace('#include <aomap_fragment>', '#include <aomap_fragment>\nreflectedLight.indirectDiffuse *= mix(0.4, 1.0, vBlade.a) * (vec3(1.0) + 2.5 * vBlade.rgb); reflectedLight.indirectSpecular *= vBlade.a * 0.5;');
  };
  mat.customProgramCacheKey = () => 'plant-grass';
  const depth = new THREE.MeshDepthMaterial({ side: THREE.DoubleSide }); depth.depthPacking = THREE.RGBADepthPacking;
  depth.onBeforeCompile = (s) => { Object.assign(s.uniforms, own, shared); s.vertexShader = s.vertexShader.replace('#include <common>', `#include <common>\n${head}`).replace('#include <begin_vertex>', `vec3 transformed; ${VERT}`); };
  depth.customProgramCacheKey = () => 'plant-grass-depth';
  const object = new THREE.Mesh(g, mat); object.name = 'grass'; object.frustumCulled = false; object.receiveShadow = true; object.castShadow = true; object.customDepthMaterial = depth;
  object.userData.film = { instead: field(plan, o, H, pal, shared, ground) };
  return { object, blades: g.instanceCount, update(t) { shared.uWind.value.w = t; } };
}

/** Ferns and flowers, built around the origin. */
export function groundPlant(o: { kind: 'fern' | 'flower'; seed?: number; size?: number; petals?: THREE.ColorRepresentation }): THREE.BufferGeometry {
  const r = rng((o.seed ?? 1) * 41 + 3); const P: number[] = []; const N: number[] = []; const C: number[] = []; const I: number[] = []; const S = o.size ?? (o.kind === 'fern' ? 0.55 : 0.32);
  const leaf = (a: THREE.Vector3, d: THREE.Vector3, up: THREE.Vector3, L: number, w: number, c: THREE.Color, sag = 0.1) => {
    const x = V().crossVectors(d, up).normalize(); const i = P.length / 3; const pt = (t: number, u: number) => a.clone().addScaledVector(d, L * t).addScaledVector(x, u * w).addScaledVector(up, -sag * L * t * t);
    for (const p of [pt(0, 0), pt(0.4, -1), pt(0.4, 1), pt(1, 0), pt(0.45, 0)]) { P.push(p.x, p.y, p.z); N.push(up.x, up.y, up.z); C.push(c.r, c.g, c.b); } I.push(i, i + 1, i + 4, i, i + 4, i + 2, i + 1, i + 3, i + 4, i + 4, i + 3, i + 2);
  };
  if (o.kind === 'fern') {
    const n = 9 + Math.floor(r() * 5);
    for (let f = 0; f < n; f++) {
      const yaw = f * 2.399 + r() * 0.4; const L = S * (0.75 + 0.5 * r()); let p = V(); const d = V(Math.cos(yaw) * 0.55, 1, Math.sin(yaw) * 0.55).normalize(); const side = V(-Math.sin(yaw), 0, Math.cos(yaw)); const c = new THREE.Color(0x4a6e28).lerp(new THREE.Color(0x7d9a3c), r());
      for (let i = 0; i < 22; i++) { const t = i / 22; d.y -= 0.085; d.normalize(); p = p.clone().addScaledVector(d, L / 22); const len = L * 0.3 * Math.sin(Math.min(1, 0.12 + t * 0.95) * Math.PI) ** 0.7 * (1.1 - 0.4 * t); const up = V().crossVectors(side, d).normalize(); if (up.y < 0) up.negate(); for (const s of [-1, 1]) leaf(p, side.clone().multiplyScalar(s).addScaledVector(d, 0.45).normalize(), up, len, len * 0.13 + 0.002, c, 0.2); }
    }
  } else {
    const stem = new THREE.Color(0x5b7a32); const petal = new THREE.Color(o.petals ?? 0xf3f0e6); const lean = V((r() - 0.5) * 0.25, 1, (r() - 0.5) * 0.25).normalize();
    for (let k = 0; k < 3; k++) { const a = k * 2.09; const i = P.length / 3; for (const [y, b] of [[0, a], [0, a + 2.09], [1, a], [1, a + 2.09]] as const) { const p = lean.clone().multiplyScalar(S * y); P.push(p.x + Math.cos(b) * S * 0.008, p.y, p.z + Math.sin(b) * S * 0.008); N.push(Math.cos(b), 0.2, Math.sin(b)); C.push(stem.r, stem.g, stem.b); } I.push(i, i + 1, i + 2, i + 1, i + 3, i + 2); }
    for (let k = 0; k < 5; k++) { const a = k * 2.4; leaf(lean.clone().multiplyScalar(S * 0.12 * k), V(Math.cos(a), 0.7, Math.sin(a)).normalize(), V(-Math.cos(a) * 0.5, 1, -Math.sin(a) * 0.5).normalize(), S * 0.3, S * 0.03, stem); }
    const top = lean.clone().multiplyScalar(S); const n = 11 + Math.floor(r() * 5); const x = V(1, 0, 0).addScaledVector(lean, -lean.x).normalize(); const z = V().crossVectors(lean, x);
    for (let k = 0; k < n; k++) { const a = (k / n) * 6.2832; const d = x.clone().multiplyScalar(Math.cos(a)).addScaledVector(z, Math.sin(a)).addScaledVector(lean, 0.22).normalize(); leaf(top, d, lean, S * 0.13, S * 0.02, petal.clone().multiplyScalar(0.85 + 0.2 * r()), 0.15); }
    for (let k = 0; k < 8; k++) { const a = k * 0.785; leaf(top.clone().addScaledVector(lean, S * 0.012), x.clone().multiplyScalar(Math.cos(a)).addScaledVector(z, Math.sin(a)), lean, S * 0.034, S * 0.013, new THREE.Color(0xd99a1c), 0.4); }
  }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3)); g.setAttribute('color', new THREE.Float32BufferAttribute(C, 3)); g.setIndex(I); return g;
}

/** Many ferns or flowers. */
export function undergrowth(spots: Spot[], o: { kind: 'fern' | 'flower'; seed?: number; size?: number; petals?: THREE.ColorRepresentation[]; variants?: number }): { object: THREE.Group } {
  const object = new THREE.Group(); object.name = o.kind; const n = o.variants ?? 4; const mat = new THREE.MeshStandardMaterial({ vertexColors: true, side: THREE.DoubleSide, roughness: 0.6 }); const m4 = new THREE.Matrix4(); const q = new THREE.Quaternion();
  for (let v = 0; v < n; v++) { const list = spots.filter((s) => s.variant % n === v); if (!list.length) continue; const m = new THREE.InstancedMesh(groundPlant({ kind: o.kind, seed: (o.seed ?? 1) * 13 + v, size: o.size, petals: o.petals?.[v % o.petals.length] }), mat, list.length); m.name = `${o.kind}_${v}`; m.castShadow = m.receiveShadow = true; m.frustumCulled = false; list.forEach((s, i) => m.setMatrixAt(i, m4.compose(s.position, q.setFromAxisAngle(V(0, 1, 0), s.yaw), V(s.scale, s.scale, s.scale)))); object.add(m); }
  return { object };
}

// ------------------------------------------------------------------------------------------- scatter

export interface ScatterRule {
  id: string;
  /** Per 100 square metres on perfect ground. */
  density: number;
  /** Room each one needs, metres: nothing with a `radius` stands closer than the two added together. */
  radius: number;
  scale?: [number, number];
  /** Steepest ground, degrees. */
  slope?: number;
  /** Height range in metres, with a soft edge of a tenth of the range. */
  altitude?: [number, number];
  /** Wanted wetness, 0 dry to 1 wet, and how fussy: 0 anywhere, 1 only there. */
  moisture?: [number, number];
  /** Groves: size in metres and strength 0 to 1. */
  clump?: [number, number];
  /** Grow near others of an earlier rule: within so many metres of one. */
  near?: { id: string; within: number };
  /** Keep out of the shade of an earlier rule's plants. */
  apart?: { id: string; by: number };
  variants?: number;
}

export interface ScatterOptions {
  size: [number, number]; center?: [number, number]; rules: ScatterRule[];
  height?: (x: number, z: number) => number; moisture?: (x: number, z: number) => number;
  /** Nothing grows within so many metres of these: roads, the camera path, buildings. */
  avoid?: Array<{ points: THREE.Vector3[]; radius: number }>;
  seed?: number;
}

/** Rules in order of size, big ones first: each takes the ground the ones before it left. */
export const BIOMES: Record<'temperate' | 'boreal' | 'meadow' | 'savanna' | 'coast', ScatterRule[]> = {
  temperate: [{ id: 'oak', density: 0.55, radius: 3.2, scale: [0.7, 1.15], slope: 30, clump: [70, 0.6] }, { id: 'maple', density: 0.45, radius: 2.8, scale: [0.6, 1.1], slope: 32, clump: [50, 0.6] }, { id: 'birch', density: 0.5, radius: 1.6, scale: [0.6, 1.1], slope: 38, clump: [35, 0.9], moisture: [0.7, 0.5] }, { id: 'shrub', density: 2.2, radius: 0.8, scale: [0.6, 1.4], slope: 40, clump: [18, 0.8] }, { id: 'fern', density: 26, radius: 0.22, scale: [0.6, 1.4], slope: 45, clump: [9, 0.9], moisture: [0.75, 0.6], near: { id: 'oak', within: 9 } }, { id: 'flower', density: 22, radius: 0.08, scale: [0.7, 1.3], slope: 30, clump: [7, 0.95], apart: { id: 'oak', by: 7 } }],
  boreal: [{ id: 'spruce', density: 2.6, radius: 1.7, scale: [0.35, 1.15], slope: 42, clump: [60, 0.6] }, { id: 'pine', density: 0.8, radius: 2, scale: [0.6, 1.1], slope: 38, clump: [45, 0.7], moisture: [0.25, 0.5] }, { id: 'birch', density: 0.35, radius: 1.5, scale: [0.5, 0.9], slope: 35, clump: [30, 0.9], moisture: [0.8, 0.6] }, { id: 'shrub', density: 1.5, radius: 0.7, scale: [0.4, 0.9], slope: 40, clump: [15, 0.8] }, { id: 'fern', density: 14, radius: 0.2, scale: [0.5, 1.1], slope: 45, clump: [8, 0.9], moisture: [0.8, 0.7] }],
  meadow: [{ id: 'oak', density: 0.035, radius: 5, scale: [0.9, 1.3], slope: 20 }, { id: 'shrub', density: 0.3, radius: 0.9, scale: [0.6, 1.2], slope: 30, clump: [25, 0.9] }, { id: 'flower', density: 90, radius: 0.06, scale: [0.6, 1.4], slope: 35, clump: [8, 0.85] }],
  savanna: [{ id: 'acacia', density: 0.12, radius: 6, scale: [0.6, 1.2], slope: 20, clump: [90, 0.5] }, { id: 'shrub', density: 0.6, radius: 0.9, scale: [0.5, 1.2], slope: 30, clump: [25, 0.8] }],
  coast: [{ id: 'palm', density: 0.6, radius: 2.4, scale: [0.6, 1.2], slope: 25, clump: [30, 0.8] }, { id: 'shrub', density: 1.6, radius: 0.8, scale: [0.4, 1], slope: 35, clump: [14, 0.8] }],
};

/** Decide where everything grows. The same options always give the same places. */
export function scatter(o: ScatterOptions): Record<string, Spot[]> {
  const seed = o.seed ?? 1; const r = rng(seed * 47 + 13); const [w, d] = o.size; const [cx, cz] = o.center ?? [0, 0]; const height = o.height ?? (() => 0); const wet = o.moisture ?? ((x: number, z: number) => 0.65 * noise2(x / 60, z / 60, seed + 5) + 0.35 * noise2(x / 17, z / 17, seed + 6));
  const biggest = Math.max(...o.rules.map((x) => x.radius)); const cell = Math.max(0.25, biggest * 2); const grid = new Map<number, Array<{ x: number; z: number; r: number; id: string }>>(); const key = (i: number, j: number) => (i + 32768) * 65536 + (j + 32768); const out: Record<string, Spot[]> = {};
  const fine = new Map<number, Array<{ x: number; z: number; r: number }>>(); const FINE = 1;
  const lines = (o.avoid ?? []).map((a) => ({ r: a.radius, seg: a.points.length === 1 ? [[a.points[0]!, a.points[0]!] as const] : a.points.slice(1).map((p, i) => [a.points[i]!, p] as const) }));
  const blocked = (x: number, z: number, extra: number) => lines.some((l) => l.seg.some(([a, b]) => { const ux = b.x - a.x; const uz = b.z - a.z; const t = Math.max(0, Math.min(1, ((x - a.x) * ux + (z - a.z) * uz) / (ux * ux + uz * uz || 1))); return Math.hypot(x - a.x - ux * t, z - a.z - uz * t) < l.r + extra; }));
  const soft = (v: number, a: number, b: number) => { const e = (b - a) * 0.1 || 1; return Math.max(0, Math.min(1, (v - a) / e + 0.5)) * Math.max(0, Math.min(1, (b - v) / e + 0.5)); };
  o.rules.forEach((rule, index) => {
    const list: Spot[] = (out[rule.id] ??= []); const tries = Math.round((w * d * rule.density) / 100); const big = rule.radius >= 0.4; const [lo, hi] = rule.scale ?? [0.8, 1.2];
    for (let k = 0; k < tries; k++) {
      const x = cx + (r() - 0.5) * w; const z = cz + (r() - 0.5) * d; const luck = r(); const size = lo + (hi - lo) * r() ** 1.4; const yaw = r() * 6.2832; const variant = Math.floor(r() * 1000); let chance = 1;
      if (rule.clump) { const n = noise2(x / rule.clump[0] + index * 31, z / rule.clump[0], seed + index) * 0.7 + noise2((x / rule.clump[0]) * 2.7, (z / rule.clump[0]) * 2.7 + index * 17, seed + index) * 0.3; chance *= 1 - rule.clump[1] + rule.clump[1] * Math.max(0, Math.min(1, (n - 0.38) / 0.22)); }
      if (rule.moisture) chance *= 1 - rule.moisture[1] * Math.min(1, Math.abs(wet(x, z) - rule.moisture[0]) / 0.45); if (luck > chance) continue;
      const y = height(x, z); const e = 0.5; const nx = (height(x - e, z) - height(x + e, z)) / (2 * e); const nz = (height(x, z - e) - height(x, z + e)) / (2 * e); const steep = Math.atan(Math.hypot(nx, nz)) * 57.2958; if (steep > (rule.slope ?? 45)) continue;
      if (rule.altitude && luck > chance * soft(y, ...rule.altitude)) continue; const room = rule.radius * size; if (blocked(x, z, room)) continue;
      const i = Math.floor(x / cell); const j = Math.floor(z / cell); let ok = true; let close = !rule.near; const reach = Math.max(rule.near?.within ?? 0, rule.apart?.by ?? 0, biggest * 2); const R = Math.ceil(reach / cell);
      for (let a = -R; a <= R && ok; a++) for (let b = -R; b <= R && ok; b++) for (const q of grid.get(key(i + a, j + b)) ?? []) { const far = Math.hypot(q.x - x, q.z - z); if (far < q.r * (big ? 1 : 0.35) + room) { ok = false; break; } if (rule.near && q.id === rule.near.id && far < rule.near.within) close = true; if (rule.apart && q.id === rule.apart.id && far < rule.apart.by) { ok = false; break; } }
      if (!ok || !close) continue;
      if (!big) { const fi = Math.floor(x / FINE); const fj = Math.floor(z / FINE); for (let a = -1; a <= 1 && ok; a++) for (let b = -1; b <= 1 && ok; b++) for (const q of fine.get(key(fi + a, fj + b)) ?? []) if (Math.hypot(q.x - x, q.z - z) < q.r + room) { ok = false; break; } if (!ok) continue; const fk = key(fi, fj); (fine.get(fk) ?? fine.set(fk, []).get(fk)!).push({ x, z, r: room }); }
      else { const gk = key(i, j); (grid.get(gk) ?? grid.set(gk, []).get(gk)!).push({ x, z, r: room, id: rule.id }); }
      list.push({ position: V(x, y, z), scale: size, yaw, id: rule.id, variant, normal: V(nx, 1, nz).normalize() });
    }
  });
  return out;
}
