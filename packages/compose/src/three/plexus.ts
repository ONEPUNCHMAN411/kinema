/**
 * Network-of-points look (UPGRADE-PLAN P13, Plexus-type; Kinema's own code): points drifting in a
 * volume, lines between neighbours closer than `reach` (fading with distance), optional triangles
 * where three points are mutually close, and an audio or beat level that widens the reach and
 * brightens the web. Deterministic: point motion is seeded noise of time, so any frame renders alone.
 */
import * as THREE from 'three';

export interface PlexusOptions {
  /** Number of points and the box they live in (centred on the origin). */
  count?: number;
  size?: THREE.Vector3Tuple;
  /** Lines join points closer than this (units); triangles need all three sides under `reach x triangleReach`. */
  reach?: number;
  triangles?: boolean;
  triangleReach?: number;
  /** Drift distance (units) and speed (cycles per second). */
  drift?: number;
  speed?: number;
  color?: THREE.ColorRepresentation;
  /** Peak line brightness (additive) and triangle fill. Defaults 0.9 and 0.12. */
  brightness?: number;
  fill?: number;
  /** Point sprite size in pixels (0 = no points). Default 3. */
  pointSize?: number;
  /** A level 0-1 per seconds (audio loudness, beat envelope): widens the reach and brightens. */
  level?: (t: number) => number;
  /** How much the level widens the reach (fraction). Default 0.6. */
  levelReach?: number;
  seed?: number;
}

function hash(i: number, seed: number): number {
  let n = Math.imul(i ^ Math.imul(seed, 0x27d4eb2d), 0x165667b1);
  n = Math.imul(n ^ (n >>> 15), 0x85ebca77);
  return ((n ^ (n >>> 13)) >>> 0) / 4294967295;
}

/** A plexus web. Call `update(t)` each frame. */
export class Plexus extends THREE.Group {
  readonly opts: PlexusOptions;
  private base: Float32Array;
  private phase: Float32Array;
  private lines: THREE.LineSegments;
  private tris: THREE.Mesh;
  private dots: THREE.Points;
  /** Counts from the last update (for tests and agents). */
  lastLines = 0;
  lastTriangles = 0;

  constructor(opts: PlexusOptions = {}) {
    super();
    this.opts = opts;
    const n = opts.count ?? 160;
    const [sx, sy, sz] = opts.size ?? [4, 2.4, 1.5];
    const seed = opts.seed ?? 1;
    this.base = new Float32Array(n * 3);
    this.phase = new Float32Array(n * 3);
    for (let i = 0; i < n; i++) {
      this.base[3 * i] = (hash(3 * i, seed) - 0.5) * sx;
      this.base[3 * i + 1] = (hash(3 * i + 1, seed) - 0.5) * sy;
      this.base[3 * i + 2] = (hash(3 * i + 2, seed) - 0.5) * sz;
      for (let k = 0; k < 3; k++) this.phase[3 * i + k] = hash(7919 + 3 * i + k, seed) * Math.PI * 2;
    }
    const color = new THREE.Color(opts.color ?? 0x7fd4ff);
    const add = { transparent: true, depthWrite: false, blending: THREE.AdditiveBlending } as const;
    this.lines = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ vertexColors: true, ...add }));
    this.tris = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshBasicMaterial({ color, opacity: 1, side: THREE.DoubleSide, vertexColors: true, ...add }));
    this.dots = new THREE.Points(new THREE.BufferGeometry(), new THREE.PointsMaterial({ color, size: opts.pointSize ?? 3, sizeAttenuation: false, ...add }));
    for (const o of [this.lines, this.tris, this.dots]) o.frustumCulled = false;
    this.add(this.tris, this.lines, this.dots);
    this.update(0);
  }

  /** Point positions at `t`. */
  pointsAt(t: number): Float32Array {
    const n = this.base.length / 3;
    const drift = this.opts.drift ?? 0.25;
    const w = (this.opts.speed ?? 0.08) * Math.PI * 2;
    const out = new Float32Array(n * 3);
    for (let i = 0; i < 3 * n; i++) out[i] = this.base[i]! + drift * Math.sin(w * t * (0.7 + 0.6 * ((i * 0.618) % 1)) + this.phase[i]!);
    return out;
  }

  update(t: number): void {
    const o = this.opts;
    const p = this.pointsAt(t);
    const n = p.length / 3;
    const level = Math.max(0, Math.min(1, o.level?.(t) ?? 0));
    const reach = (o.reach ?? 0.55) * (1 + (o.levelReach ?? 0.6) * level);
    const bright = (o.brightness ?? 0.9) * (0.7 + 0.3 * level);
    const col = new THREE.Color(o.color ?? 0x7fd4ff);
    // Neighbours through a grid of reach-sized cells (fixed order: deterministic output).
    const cells = new Map<string, number[]>();
    const key = (x: number, y: number, z: number) => `${Math.floor(x / reach)},${Math.floor(y / reach)},${Math.floor(z / reach)}`;
    for (let i = 0; i < n; i++) {
      const k = key(p[3 * i]!, p[3 * i + 1]!, p[3 * i + 2]!);
      const l = cells.get(k);
      if (l) l.push(i);
      else cells.set(k, [i]);
    }
    const near: number[][] = Array.from({ length: n }, () => []);
    const lp: number[] = [];
    const lc: number[] = [];
    for (let i = 0; i < n; i++) {
      const cx = Math.floor(p[3 * i]! / reach), cy = Math.floor(p[3 * i + 1]! / reach), cz = Math.floor(p[3 * i + 2]! / reach);
      for (let dx = -1; dx <= 1; dx++)
        for (let dy = -1; dy <= 1; dy++)
          for (let dz = -1; dz <= 1; dz++) {
            for (const j of cells.get(`${cx + dx},${cy + dy},${cz + dz}`) ?? []) {
              if (j <= i) continue;
              const ex = p[3 * i]! - p[3 * j]!, ey = p[3 * i + 1]! - p[3 * j + 1]!, ez = p[3 * i + 2]! - p[3 * j + 2]!;
              const d = Math.sqrt(ex * ex + ey * ey + ez * ez);
              if (d >= reach) continue;
              near[i]!.push(j);
              const a = bright * (1 - d / reach) ** 1.5;
              lp.push(p[3 * i]!, p[3 * i + 1]!, p[3 * i + 2]!, p[3 * j]!, p[3 * j + 1]!, p[3 * j + 2]!);
              for (let r = 0; r < 2; r++) lc.push(col.r * a, col.g * a, col.b * a);
            }
          }
    }
    const tp: number[] = [];
    const tc: number[] = [];
    if (o.triangles ?? true) {
      const tr = reach * (o.triangleReach ?? 0.7);
      const fill = (o.fill ?? 0.12) * (0.6 + 0.4 * level);
      for (let i = 0; i < n; i++) {
        const ni = near[i]!;
        for (let a = 0; a < ni.length; a++)
          for (let b = a + 1; b < ni.length; b++) {
            const j = ni[a]!, k = ni[b]!;
            const d = (u: number, v: number) => Math.hypot(p[3 * u]! - p[3 * v]!, p[3 * u + 1]! - p[3 * v + 1]!, p[3 * u + 2]! - p[3 * v + 2]!);
            const m = Math.max(d(i, j), d(i, k), d(j, k));
            if (m >= tr) continue;
            const f = fill * (1 - m / tr);
            for (const v of [i, j, k]) {
              tp.push(p[3 * v]!, p[3 * v + 1]!, p[3 * v + 2]!);
              tc.push(col.r * f, col.g * f, col.b * f);
            }
          }
      }
    }
    const set = (g: THREE.BufferGeometry, pos: ArrayLike<number>, colors?: number[]) => {
      g.setAttribute('position', new THREE.BufferAttribute(Float32Array.from(pos), 3));
      if (colors) g.setAttribute('color', new THREE.BufferAttribute(Float32Array.from(colors), 3));
      g.computeBoundingSphere();
    };
    set(this.lines.geometry, lp, lc);
    set(this.tris.geometry, tp, tc);
    set(this.dots.geometry, p);
    this.dots.visible = (o.pointSize ?? 3) > 0;
    this.lastLines = lp.length / 6;
    this.lastTriangles = tp.length / 9;
  }
}
