/**
 * Energy and lightning (UPGRADE-PLAN P12; Saber- and Sapphire-type looks, Kinema's own code).
 *
 * - `lightningBolt(a, b, opts)`: a bolt by seeded midpoint displacement (each level splits every
 *   segment and kicks its midpoint sideways by a share of the segment's length) with branches that
 *   fork off midpoints, thinner and shorter, recursively.
 * - `strikeIntensity(t, opts)`: how real strikes flicker: a leader, then a return stroke and two or
 *   three restrikes, each a fast attack and an exponential decay, a new bolt shape per strike.
 * - `Lightning`: a scene object that draws the bolt (white core plus coloured glow, camera-facing
 *   lines in world units) and lights the scene with point lights along it, posed per frame.
 * - `EnergyPath`: glowing energy along any path (a ring, a curve, a text outline from
 *   `glyphOutlines`): noise wobble that crawls along the path, flicker, and a travelling pulse.
 *
 * Everything is a pure function of the seed and the time, so renders repeat exactly. Objects are
 * tagged as VFX layers ('glow' and 'light'), so the VFX checks see the light.
 */
import * as THREE from 'three';
import { LineSegments2 } from 'three/examples/jsm/lines/LineSegments2.js';
import { LineSegmentsGeometry } from 'three/examples/jsm/lines/LineSegmentsGeometry.js';
import { LineMaterial } from 'three/examples/jsm/lines/LineMaterial.js';
import { tagVfx } from './vfxLayers.ts';
import { glyphShapes, type TypefaceData } from './text3d.ts';

// ------------------------------------------------------------------------------------------ random

/** A small seeded generator (mulberry32): the same seed gives the same sequence everywhere. */
export function seededRandom(seed: number): () => number {
  let a = seed >>> 0 || 1;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function noise1(x: number, seed: number): number {
  const h = (i: number) => {
    let n = Math.imul(i ^ Math.imul(seed, 0x9e3779b1), 0x85ebca6b);
    n = Math.imul(n ^ (n >>> 13), 0xc2b2ae35);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
  };
  const i = Math.floor(x);
  const f = x - i;
  const u = f * f * (3 - 2 * f);
  return (h(i) * (1 - u) + h(i + 1) * u) * 2 - 1;
}

// ------------------------------------------------------------------------------------------ bolts

export interface BoltOptions {
  seed?: number;
  /** Subdivision levels: 2^detail segments on the main channel. Default 7. */
  detail?: number;
  /** Sideways kick at the first level, as a share of the bolt's length; halves each level. Default 0.22. */
  displacement?: number;
  /** Branchiness: a channel forks about branchChance x 8 times (from its finest midpoints). Default 0.35. */
  branchChance?: number;
  /** Branch length as a share of the remaining main channel. Default 0.45. */
  branchLength?: number;
  /** Largest angle between a branch and its parent, degrees. Default 38. */
  branchAngle?: number;
  /** Branches may branch this many times. Default 2. */
  depth?: number;
}

export interface BoltChannel {
  points: THREE.Vector3[];
  /** 1 for the main channel, smaller for branches (their width and brightness scale). */
  weight: number;
}

/** A bolt from `a` to `b`: the main channel first, then branches. Deterministic per seed. */
export function lightningBolt(a: THREE.Vector3, b: THREE.Vector3, opts: BoltOptions = {}): BoltChannel[] {
  const rnd = seededRandom(opts.seed ?? 1);
  const detail = Math.max(1, Math.min(12, Math.round(opts.detail ?? 7)));
  const out: BoltChannel[] = [];
  const grow = (from: THREE.Vector3, to: THREE.Vector3, weight: number, levels: number, depth: number) => {
    let pts = [from.clone(), to.clone()];
    const length = from.distanceTo(to);
    let kick = (opts.displacement ?? 0.22) * length;
    const pending: { at: number; dir: THREE.Vector3; level: number }[] = [];
    for (let level = 0; level < levels; level++) {
      const next: THREE.Vector3[] = [pts[0]!];
      for (let i = 0; i + 1 < pts.length; i++) {
        const p = pts[i]!, q = pts[i + 1]!;
        const dir = q.clone().sub(p);
        const mid = p.clone().add(q).multiplyScalar(0.5);
        // A random direction perpendicular to the segment.
        const helper = Math.abs(dir.y) < 0.9 * dir.length() ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
        const u = dir.clone().cross(helper).normalize();
        const v = dir.clone().cross(u).normalize();
        const ang = rnd() * Math.PI * 2;
        const amt = (rnd() * 2 - 1) * kick;
        mid.addScaledVector(u, Math.cos(ang) * amt).addScaledVector(v, Math.sin(ang) * amt);
        next.push(mid, q);
        // Branches fork from midpoints of the finest level, away from both ends; the chance per
        // midpoint is sized so a channel averages about branchChance x 8 forks.
        const along = (i + 0.5) / (pts.length - 1);
        if (depth > 0 && level === levels - 1 && along > 0.08 && along < 0.85 && rnd() < ((opts.branchChance ?? 0.35) * 8) / 2 ** (levels - 1)) {
          pending.push({ at: next.length - 2, dir: dir.clone().normalize(), level });
        }
      }
      pts = next;
      kick *= 0.5;
    }
    out.push({ points: pts, weight });
    for (const br of pending) {
      const start = pts[br.at]!;
      const remaining = start.distanceTo(to);
      const len = remaining * (opts.branchLength ?? 0.45) * (0.5 + rnd() * 0.5);
      const maxA = THREE.MathUtils.degToRad(opts.branchAngle ?? 38);
      const axis = new THREE.Vector3(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5).cross(br.dir).normalize();
      const d = br.dir.clone().applyAxisAngle(axis.lengthSq() > 0 ? axis : new THREE.Vector3(1, 0, 0), (0.35 + 0.65 * rnd()) * maxA);
      grow(start, start.clone().addScaledVector(d, len), weight * 0.45, Math.max(2, levels - 2), depth - 1);
    }
  };
  grow(a, b, 1, detail, Math.max(0, Math.round(opts.depth ?? 2)));
  return out;
}

// ------------------------------------------------------------------------------------------ flicker

export interface StrikeOptions {
  /** Seconds the first strike starts. Default 0. */
  start?: number;
  /** Seconds between strikes (the bolt re-forms each time). 0 = one strike. Default 0. */
  every?: number;
  /** Return strokes per strike, 1-6. Default 3. */
  strokes?: number;
  /** Decay time of each stroke, seconds. Default 0.045. */
  decay?: number;
  seed?: number;
}

/** Stroke times within a strike, seconds after its start (fixed per strike, from the seed). */
function strokeTimes(strike: number, o: StrikeOptions): number[] {
  const rnd = seededRandom((o.seed ?? 1) * 7919 + strike * 104729);
  const n = Math.max(1, Math.min(6, Math.round(o.strokes ?? 3)));
  const times = [0];
  for (let k = 1; k < n; k++) times.push(times[k - 1]! + 0.04 + rnd() * 0.09);
  return times;
}

/** Which strike is showing at `t` (for re-seeding the bolt shape), or -1 before the first. */
export function strikeIndex(t: number, o: StrikeOptions = {}): number {
  const s = o.start ?? 0;
  if (t < s) return -1;
  return o.every && o.every > 0 ? Math.floor((t - s) / o.every) : 0;
}

/** Brightness 0-1 at `t`: each stroke a 4 ms attack and an exponential decay; the first is strongest. */
export function strikeIntensity(t: number, o: StrikeOptions = {}): number {
  const k = strikeIndex(t, o);
  if (k < 0) return 0;
  const local = t - (o.start ?? 0) - (o.every && o.every > 0 ? k * o.every : 0);
  const decay = o.decay ?? 0.045;
  let v = 0;
  strokeTimes(k, o).forEach((st, i) => {
    const dt = local - st;
    if (dt < 0) return;
    const amp = i === 0 ? 1 : 0.55 + 0.25 * Math.cos(i * 1.7);
    v = Math.max(v, amp * (dt < 0.004 ? dt / 0.004 : Math.exp(-(dt - 0.004) / decay)));
  });
  return v;
}

// ------------------------------------------------------------------------------------------ drawing

/** Cores use normal blending: segments overlap at their joints, and additive cores showed beads there.
 * Glows stay additive (soft, so the overlaps do not show). */
function lineMaterial(color: THREE.ColorRepresentation, width: number, opacity: number, resolution: THREE.Vector2, additive = true): LineMaterial {
  const m = new LineMaterial({ color: new THREE.Color(color).getHex(), linewidth: width, worldUnits: true, transparent: true, opacity, depthWrite: false, blending: additive ? THREE.AdditiveBlending : THREE.NormalBlending });
  m.resolution.copy(resolution);
  return m;
}

function segmentsOf(chs: { points: THREE.Vector3[] }[], filter: (i: number) => boolean): number[] {
  const out: number[] = [];
  chs.forEach((c, i) => {
    if (!filter(i)) return;
    for (let k = 0; k + 1 < c.points.length; k++) {
      const p = c.points[k]!, q = c.points[k + 1]!;
      out.push(p.x, p.y, p.z, q.x, q.y, q.z);
    }
  });
  return out;
}

export interface LightningOptions extends BoltOptions, StrikeOptions {
  from: THREE.Vector3Tuple;
  to: THREE.Vector3Tuple;
  /** Glow colour (the core is near white). Default a cool violet-blue. */
  color?: THREE.ColorRepresentation;
  /** Core width in units for the main channel; the glow is `glow` times wider. Defaults 0.02 and 9. */
  width?: number;
  glow?: number;
  /** Peak light intensity (candela) of each of `lights` point lights along the channel. Defaults 40 and 3. */
  light?: number;
  lights?: number;
  /** Light range in units (0 = infinite). Default the bolt's length x 1.5. */
  range?: number;
  /** Render size, for line widths (LineMaterial needs it). */
  resolution: THREE.Vector2;
  name?: string;
}

/** A lightning bolt that flickers through strikes and lights its surroundings. Call `update(t)`. */
export class Lightning extends THREE.Group {
  readonly opts: LightningOptions;
  private core: LineSegments2;
  private glowMesh: LineSegments2;
  private branchCore: LineSegments2;
  private branchGlow: LineSegments2;
  readonly lightsOn: THREE.PointLight[] = [];
  private shownStrike = -2;
  private channel: BoltChannel[] = [];

  constructor(opts: LightningOptions) {
    super();
    this.opts = opts;
    const color = opts.color ?? 0x9fb0ff;
    const w = opts.width ?? 0.02;
    const g = opts.glow ?? 9;
    const r = opts.resolution;
    const mk = (m: LineMaterial) => new LineSegments2(new LineSegmentsGeometry(), m);
    this.core = mk(lineMaterial(0xf4f6ff, w, 1, r, false));
    this.glowMesh = mk(lineMaterial(color, w * g, 0.35, r));
    this.branchCore = mk(lineMaterial(0xe8ecff, w * 0.5, 0.9, r, false));
    this.branchGlow = mk(lineMaterial(color, w * g * 0.5, 0.25, r));
    for (const m of [this.core, this.glowMesh, this.branchCore, this.branchGlow]) {
      m.frustumCulled = false;
      tagVfx(m, 'glow', opts.name ?? 'lightning');
      this.add(m);
    }
    const length = new THREE.Vector3(...opts.from).distanceTo(new THREE.Vector3(...opts.to));
    for (let i = 0; i < (opts.lights ?? 3); i++) {
      const l = new THREE.PointLight(color, 0, opts.range ?? length * 1.5, 2);
      tagVfx(l, 'light', opts.name ?? 'lightning');
      this.lightsOn.push(l);
      this.add(l);
    }
    this.update(0);
  }

  /** The channels of the strike showing now (for agents and tests). */
  get channels(): BoltChannel[] {
    return this.channel;
  }

  update(t: number): void {
    const k = strikeIndex(t, this.opts);
    const amp = strikeIntensity(t, this.opts);
    if (k !== this.shownStrike) {
      this.shownStrike = k;
      this.channel = k < 0 ? [] : lightningBolt(new THREE.Vector3(...this.opts.from), new THREE.Vector3(...this.opts.to), { ...this.opts, seed: (this.opts.seed ?? 1) * 31 + k * 977 });
      const main = segmentsOf(this.channel, (i) => i === 0);
      const branches = segmentsOf(this.channel, (i) => i > 0);
      for (const [mesh, data] of [[this.core, main], [this.glowMesh, main], [this.branchCore, branches], [this.branchGlow, branches]] as const) {
        mesh.geometry.dispose();
        const geo = new LineSegmentsGeometry();
        if (data.length) geo.setPositions(data);
        mesh.geometry = geo;
        mesh.visible = data.length > 0;
      }
      // Lights spread along the main channel.
      const pts = this.channel[0]?.points ?? [];
      this.lightsOn.forEach((l, i) => {
        if (!pts.length) return;
        l.position.copy(pts[Math.round(((i + 0.5) / this.lightsOn.length) * (pts.length - 1))]!);
      });
    }
    // Branches fade faster than the main channel; the glow follows the core.
    (this.core.material as LineMaterial).opacity = amp;
    (this.glowMesh.material as LineMaterial).opacity = 0.35 * amp;
    (this.branchCore.material as LineMaterial).opacity = 0.9 * amp * amp;
    (this.branchGlow.material as LineMaterial).opacity = 0.25 * amp * amp;
    this.visible = amp > 0.002;
    for (const l of this.lightsOn) l.intensity = (this.opts.light ?? 40) * amp;
  }
}

// ------------------------------------------------------------------------------------------ energy paths

export interface EnergyOptions {
  /** Glow colour; the core is a paler version. Default warm gold. */
  color?: THREE.ColorRepresentation;
  /** Core width in units; the glow is `glow` times wider. Defaults 0.015 and 7. */
  width?: number;
  glow?: number;
  /** Wobble: distance in units, wavelength along the path in units, and crawl speed (units/s). */
  wobble?: number;
  wavelength?: number;
  crawl?: number;
  /** Flicker depth 0-1 and rate (Hz). Defaults 0.25 and 9. */
  flicker?: number;
  flickerRate?: number;
  /** A brighter pulse travelling along the path: speed in path lengths per second (0 = none), and its length as a share of the path. */
  pulse?: number;
  pulseLength?: number;
  /** Points along each path (resampled evenly). Default 240. */
  samples?: number;
  /** Light the scene: point lights spread along the paths (0 = none), peak intensity. */
  lights?: number;
  light?: number;
  seed?: number;
  resolution: THREE.Vector2;
  name?: string;
}

function resample(points: THREE.Vector3[], n: number, closed: boolean): { pts: THREE.Vector3[]; length: number } {
  const src = closed ? [...points, points[0]!] : points;
  const cum = [0];
  for (let i = 1; i < src.length; i++) cum.push(cum[i - 1]! + src[i]!.distanceTo(src[i - 1]!));
  const L = cum[cum.length - 1]!;
  const out: THREE.Vector3[] = [];
  let j = 0;
  for (let k = 0; k < n; k++) {
    const s = (k / (closed ? n : n - 1)) * L;
    while (j < cum.length - 2 && cum[j + 1]! < s) j++;
    const seg = cum[j + 1]! - cum[j]! || 1;
    out.push(src[j]!.clone().lerp(src[j + 1]!, (s - cum[j]!) / seg));
  }
  return { pts: out, length: L };
}

/** Glowing energy along one or more paths (closed when first and last points nearly meet). */
export class EnergyPath extends THREE.Group {
  readonly opts: EnergyOptions;
  private paths: { pts: THREE.Vector3[]; normals: THREE.Vector3[]; binormals: THREE.Vector3[]; length: number; closed: boolean }[] = [];
  private core: LineSegments2;
  private glowMesh: LineSegments2;
  private pulseMesh: LineSegments2;
  readonly lightsOn: THREE.PointLight[] = [];

  constructor(paths: THREE.Vector3[][], opts: EnergyOptions) {
    super();
    this.opts = opts;
    const n = opts.samples ?? 240;
    for (const p of paths) {
      if (p.length < 2) continue;
      const closed = p[0]!.distanceTo(p[p.length - 1]!) < 1e-3 * (p[0]!.length() + 1);
      const { pts, length } = resample(closed ? p.slice(0, -1) : p, n, closed);
      // A frame per point for the wobble (perpendicular to the path, stable along it).
      const normals: THREE.Vector3[] = [];
      const binormals: THREE.Vector3[] = [];
      for (let i = 0; i < pts.length; i++) {
        const t = pts[(i + 1) % pts.length]!.clone().sub(pts[(i - 1 + pts.length) % pts.length]!).normalize();
        const helper = Math.abs(t.z) < 0.9 ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(1, 0, 0);
        const nrm = t.clone().cross(helper).normalize();
        normals.push(nrm);
        binormals.push(t.clone().cross(nrm).normalize());
      }
      this.paths.push({ pts, normals, binormals, length, closed });
    }
    const color = new THREE.Color(opts.color ?? 0xffb347);
    const pale = color.clone().lerp(new THREE.Color(0xffffff), 0.7);
    const w = opts.width ?? 0.015;
    const r = opts.resolution;
    const mk = (m: LineMaterial) => {
      const s = new LineSegments2(new LineSegmentsGeometry(), m);
      s.frustumCulled = false;
      tagVfx(s, 'glow', opts.name ?? 'energy');
      this.add(s);
      return s;
    };
    this.core = mk(lineMaterial(pale, w, 1, r, false));
    this.glowMesh = mk(lineMaterial(color, w * (opts.glow ?? 7), 0.3, r));
    this.pulseMesh = mk(lineMaterial(pale, w * 2.5, 1, r, false));
    for (let i = 0; i < (opts.lights ?? 0); i++) {
      const l = new THREE.PointLight(color, 0, 0, 2);
      tagVfx(l, 'light', opts.name ?? 'energy');
      this.lightsOn.push(l);
      this.add(l);
    }
    this.update(0);
  }

  /** The displaced points at `t` (for tests and agents). */
  pointsAt(t: number): THREE.Vector3[][] {
    const o = this.opts;
    const wob = o.wobble ?? 0.02;
    const wl = o.wavelength ?? 0.25;
    const crawl = o.crawl ?? 0.6;
    const seed = o.seed ?? 1;
    return this.paths.map((p, pi) =>
      p.pts.map((q, i) => {
        const s = (i / p.pts.length) * p.length;
        const a = noise1((s - crawl * t) / wl, seed + pi * 13) + 0.5 * noise1((s + crawl * 1.7 * t) / (wl * 0.45), seed + pi * 13 + 5);
        const b = noise1((s + crawl * t) / wl + 31.7, seed + pi * 13 + 9);
        return q.clone().addScaledVector(p.normals[i]!, (wob * a) / 1.5).addScaledVector(p.binormals[i]!, wob * b * 0.6);
      }),
    );
  }

  update(t: number): void {
    const o = this.opts;
    const all = this.pointsAt(t);
    const seg: number[] = [];
    const pulse: number[] = [];
    const speed = o.pulse ?? 0.35;
    const plen = o.pulseLength ?? 0.12;
    all.forEach((pts, pi) => {
      const closed = this.paths[pi]!.closed;
      const n = pts.length;
      const head = ((t * speed + pi * 0.37) % 1 + 1) % 1;
      for (let i = 0; i < (closed ? n : n - 1); i++) {
        const p = pts[i]!, q = pts[(i + 1) % n]!;
        seg.push(p.x, p.y, p.z, q.x, q.y, q.z);
        if (speed > 0) {
          const u = i / n;
          const d = closed ? ((head - u) % 1 + 1) % 1 : head - u;
          if (d >= 0 && d < plen) pulse.push(p.x, p.y, p.z, q.x, q.y, q.z);
        }
      }
    });
    const set = (m: LineSegments2, data: number[]) => {
      m.geometry.dispose();
      const g = new LineSegmentsGeometry();
      if (data.length) g.setPositions(data);
      m.geometry = g;
      m.visible = data.length > 0;
    };
    set(this.core, seg);
    set(this.glowMesh, seg);
    set(this.pulseMesh, pulse);
    const fl = 1 - (o.flicker ?? 0.25) * (0.5 + 0.5 * noise1(t * (o.flickerRate ?? 9), (o.seed ?? 1) + 77));
    (this.core.material as LineMaterial).opacity = fl;
    (this.glowMesh.material as LineMaterial).opacity = 0.3 * fl;
    const flat = all.flat();
    this.lightsOn.forEach((l, i) => {
      if (!flat.length) return;
      l.position.copy(flat[Math.round(((i + 0.5) / this.lightsOn.length) * (flat.length - 1))]!);
      l.intensity = (o.light ?? 6) * fl;
    });
  }
}

/** Outline paths of `text` in `font` (each glyph contour, closed), laid out left to right at `scale`. */
export function glyphOutlines(font: TypefaceData, text: string, scale: number, letterSpacing = 0): THREE.Vector3[][] {
  const out: THREE.Vector3[][] = [];
  let x = 0;
  for (const ch of text) {
    const g = font.glyphs[ch] ?? font.glyphs['?'];
    for (const shape of glyphShapes(font, ch, scale)) {
      const pts = shape.extractPoints(12);
      for (const loop of [pts.shape, ...pts.holes]) {
        if (loop.length < 2) continue;
        const path = loop.map((p) => new THREE.Vector3(p.x + x, p.y, 0));
        path.push(path[0]!.clone());
        out.push(path);
      }
    }
    x += (g?.ha ?? 600) * scale + letterSpacing;
  }
  return out;
}

/** A circle of `radius` in the XY plane (closed), for energy rings and halos. */
export function ringPath(radius: number, points = 256): THREE.Vector3[] {
  const out: THREE.Vector3[] = [];
  for (let i = 0; i <= points; i++) {
    const a = (i / points) * Math.PI * 2;
    out.push(new THREE.Vector3(Math.cos(a) * radius, Math.sin(a) * radius, 0));
  }
  return out;
}
