/**
 * Crowds (UPGRADE-PLAN M5). Kinema's own code.
 *
 * - `bakeCrowd`: agents walk a path graph (nodes and edges on the ground), each on a seeded route in
 *   its own lane at its own speed, steering around each other by anticipated collisions (the power-law
 *   time-to-collision model, Karamouzas, Skinner and Guy 2014), simulated at a fixed step so the bake
 *   is identical every time. Positions and headings per frame.
 * - `walkSpeedOf(figure, clip)`: the speed an in-place walk clip walks at, measured from the clip
 *   itself (a planted foot slides backwards at exactly that speed), so playback can match ground
 *   speed and feet do not skate (FOOT-SLIDE checks it).
 * - `CrowdView`: poses one figure per agent from the bake, the walk clip played at the rate that
 *   matches each agent's speed. Rule (M5): no close-up crowd faces.
 */
import * as THREE from 'three';
import { Figure } from './figure.ts';
import { seededRandom } from './energy.ts';

export interface CrowdGraph {
  /** Ground positions (x, z) in units. */
  nodes: [number, number][];
  /** Walkable segments between node indices. */
  edges: [number, number][];
}

export interface CrowdOptions {
  graph: CrowdGraph;
  count: number;
  frames: number;
  fps?: number;
  seed?: number;
  /** Walking speed range, units per second. Default 1.1-1.5 (people, in metres). */
  speed?: [number, number];
  /** Lane offset from an edge's centre line, units (each agent keeps one). Default 1.2. */
  laneWidth?: number;
  /** Personal radius, units. Default 0.28. */
  radius?: number;
  /** How far ahead (seconds) agents anticipate collisions. Default 3. */
  horizon?: number;
}

export interface CrowdBake {
  count: number;
  frames: number;
  fps: number;
  /** Per frame: x, z per agent. */
  positions: Float32Array[];
  /** Per frame: heading (radians about +Y, 0 = facing +Z) per agent. */
  headings: Float32Array[];
  /** Per frame: ground speed per agent. */
  speeds: Float32Array[];
  /** Closest approach between any two agents over the bake (units), for checks and tests. */
  minGap: number;
}

export function bakeCrowd(o: CrowdOptions): CrowdBake {
  const fps = o.fps ?? 30;
  const rnd = seededRandom(o.seed ?? 1);
  const g = o.graph;
  const adj: number[][] = g.nodes.map(() => []);
  for (const [a, b] of g.edges) {
    adj[a]!.push(b);
    adj[b]!.push(a);
  }
  const [smin, smax] = o.speed ?? [1.1, 1.5];
  const lane = o.laneWidth ?? 1.2;
  const R = o.radius ?? 0.28;
  const T = o.horizon ?? 3;
  const n = o.count;
  // Agent state: the edge it walks (from, to), its lane offset, preferred speed, position, velocity.
  const from = new Int32Array(n), to = new Int32Array(n);
  const offset = new Float64Array(n), pref = new Float64Array(n);
  const px = new Float64Array(n), pz = new Float64Array(n), vx = new Float64Array(n), vz = new Float64Array(n);
  const edgeDir = (a: number, b: number) => {
    const dx = g.nodes[b]![0] - g.nodes[a]![0], dz = g.nodes[b]![1] - g.nodes[a]![1];
    const l = Math.hypot(dx, dz) || 1;
    return [dx / l, dz / l, l] as const;
  };
  for (let i = 0; i < n; i++) {
    const e = g.edges[Math.floor(rnd() * g.edges.length)]!;
    const flip = rnd() < 0.5;
    from[i] = flip ? e[1] : e[0];
    to[i] = flip ? e[0] : e[1];
    offset[i] = (rnd() * 2 - 1) * lane;
    pref[i] = smin + (smax - smin) * rnd();
    const [dx, dz, l] = edgeDir(from[i]!, to[i]!);
    const s = rnd() * l;
    px[i] = g.nodes[from[i]!]![0] + dx * s - dz * offset[i]!;
    pz[i] = g.nodes[from[i]!]![1] + dz * s + dx * offset[i]!;
  }
  const positions: Float32Array[] = [];
  const headings: Float32Array[] = [];
  const speeds: Float32Array[] = [];
  const head = new Float64Array(n);
  let minGap = Infinity;
  const dt = 1 / fps / 2; // two substeps per frame
  const record = () => {
    const P = new Float32Array(n * 2), H = new Float32Array(n), S = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      P[2 * i] = px[i]!;
      P[2 * i + 1] = pz[i]!;
      const sp = Math.hypot(vx[i]!, vz[i]!);
      if (sp > 0.05) head[i] = Math.atan2(vx[i]!, vz[i]!);
      H[i] = head[i]!;
      S[i] = sp;
    }
    positions.push(P);
    headings.push(H);
    speeds.push(S);
  };
  for (let f = 0; f < o.frames; f++) {
    if (f > 0) {
      for (let k = 0; k < 2; k++) {
        const fx = new Float64Array(n), fz = new Float64Array(n);
        for (let i = 0; i < n; i++) {
          // Goal: the lane point ahead on the current edge; at its end, pick the next edge (no U-turn
          // unless it is a dead end).
          const [dx, dz] = edgeDir(from[i]!, to[i]!);
          const ex = g.nodes[to[i]!]![0] - dz * offset[i]!, ez = g.nodes[to[i]!]![1] + dx * offset[i]!;
          if (Math.hypot(ex - px[i]!, ez - pz[i]!) < 0.6) {
            const opts = adj[to[i]!]!.filter((m) => m !== from[i]);
            const next = (opts.length ? opts : adj[to[i]!]!)[Math.floor(rnd() * (opts.length || adj[to[i]!]!.length))]!;
            from[i] = to[i]!;
            to[i] = next;
          }
          const [ndx, ndz] = edgeDir(from[i]!, to[i]!);
          const gx = g.nodes[to[i]!]![0] - ndz * offset[i]!, gz = g.nodes[to[i]!]![1] + ndx * offset[i]!;
          const gl = Math.hypot(gx - px[i]!, gz - pz[i]!) || 1;
          // Goal force: relax towards the preferred velocity in half a second.
          fx[i] += ((pref[i]! * (gx - px[i]!)) / gl - vx[i]!) / 0.5;
          fz[i] += ((pref[i]! * (gz - pz[i]!)) / gl - vz[i]!) / 0.5;
        }
        // Anticipation (power law on time to collision), pairwise in a fixed order.
        for (let i = 0; i < n; i++) {
          for (let j = i + 1; j < n; j++) {
            const rx = px[j]! - px[i]!, rz = pz[j]! - pz[i]!;
            const dist = Math.hypot(rx, rz);
            if (dist > 8) continue;
            const ux = vx[i]! - vx[j]!, uz = vz[i]! - vz[j]!;
            const a = ux * ux + uz * uz;
            const b = -(rx * ux + rz * uz);
            const c = rx * rx + rz * rz - (2 * R) * (2 * R);
            let tau = Infinity;
            if (c < 0) tau = 0;
            else if (a > 1e-9) {
              const disc = b * b - a * c;
              if (disc > 0) {
                const t1 = (b - Math.sqrt(disc)) / a;
                if (t1 > 0) tau = t1;
              }
            }
            if (tau > T) continue;
            // Push apart along where they would be at the collision.
            const t = Math.min(tau, T);
            let cx = -rx + ux * t, cz = -rz + uz * t;
            const cl = Math.hypot(cx, cz) || 1;
            cx /= cl;
            cz /= cl;
            const mag = Math.min(8, 1.5 * Math.exp(-t / T) * (2 / (t + 0.15)) * (1 / (t + 0.15)));
            fx[i] += cx * mag;
            fz[i] += cz * mag;
            fx[j] -= cx * mag;
            fz[j] -= cz * mag;
          }
        }
        for (let i = 0; i < n; i++) {
          vx[i] += fx[i]! * dt;
          vz[i] += fz[i]! * dt;
          const sp = Math.hypot(vx[i]!, vz[i]!);
          const cap = pref[i]! * 1.3;
          if (sp > cap) {
            vx[i] *= cap / sp;
            vz[i] *= cap / sp;
          }
          px[i] += vx[i]! * dt;
          pz[i] += vz[i]! * dt;
        }
      }
    }
    for (let i = 0; i < n; i++)
      for (let j = i + 1; j < n; j++) minGap = Math.min(minGap, Math.hypot(px[j]! - px[i]!, pz[j]! - pz[i]!));
    record();
  }
  return { count: n, frames: o.frames, fps, positions, headings, speeds, minGap };
}

/**
 * The ground speed an in-place walk clip walks at, in the figure's units per second at playback rate
 * 1: the median backward speed of the planted foot (the lowest foot, within 3% of the figure's height
 * of the ground). Pose the figure's root at rest first; the figure is left posed at the clip's end.
 */
export function walkSpeedOf(figure: Figure, clip: string, samples = 60): number {
  const c = figure.clips.get(clip);
  if (!c) throw new Error(`no clip "${clip}"`);
  figure.setStrips([{ clip, start: 0, loop: true }]);
  const feet: THREE.Object3D[] = [];
  figure.root.traverse((o) => {
    if ((o as THREE.Bone).isBone && /(foot|ankle)/i.test(o.name) && o.parent && /leg|shin|calf|knee/i.test(o.parent.name)) feet.push(o);
  });
  if (feet.length === 0) throw new Error('walkSpeedOf: no feet found');
  // The figure's height from its bones (a skeleton without a mesh has an empty bounding box).
  figure.pose(0);
  const box = new THREE.Box3();
  figure.root.traverse((o) => {
    if ((o as THREE.Bone).isBone) box.expandByPoint(o.getWorldPosition(new THREE.Vector3()));
  });
  const tall = box.isEmpty() ? 1 : Math.max(1e-3, box.max.y - box.min.y);
  const dt = c.duration / samples;
  const v = new THREE.Vector3();
  const prev: THREE.Vector3[] = [];
  const speeds: number[] = [];
  for (let s = 0; s <= samples; s++) {
    figure.pose(s * dt);
    const pos = feet.map((f) => f.getWorldPosition(v.clone()));
    const low = Math.min(...pos.map((p) => p.y));
    if (s > 0) {
      pos.forEach((p, k) => {
        if (p.y - low < 0.03 * tall && prev[k]!.y - low < 0.03 * tall) speeds.push(Math.hypot(p.x - prev[k]!.x, p.z - prev[k]!.z) / dt);
      });
    }
    prev.splice(0, prev.length, ...pos);
  }
  speeds.sort((a, b) => a - b);
  return speeds.length ? speeds[Math.floor(speeds.length / 2)]! : 0;
}

export interface CrowdViewOptions {
  /** The walk clip (in place) and the speed it walks at, units/s at rate 1 (use walkSpeedOf). */
  clip: string;
  clipSpeed: number;
  /** Figures are built by this (a fresh Figure per agent, e.g. `() => new Figure(gltf, {...})`). */
  make: (index: number) => Figure;
}

/** One figure per agent, placed, turned and played at the rate that matches its ground speed. */
export class CrowdView extends THREE.Group {
  readonly figures: Figure[] = [];
  private bake: CrowdBake;
  private opts: CrowdViewOptions;
  /** Each agent's walk-cycle phase, integrated from its speed so the playback rate can change smoothly. */
  private phase: Float64Array[] = [];

  constructor(bake: CrowdBake, opts: CrowdViewOptions) {
    super();
    this.bake = bake;
    this.opts = opts;
    for (let i = 0; i < bake.count; i++) {
      const f = opts.make(i);
      f.setStrips([{ clip: opts.clip, start: 0, loop: true }]);
      f.root.name = `crowd-${i}`;
      this.figures.push(f);
      this.add(f.root);
    }
    // Clip time per frame, integrated from ground speed (rate = speed / clipSpeed).
    const n = bake.count;
    let acc = new Float64Array(n).map((_, i) => (i * 0.37) % 1);
    for (let fr = 0; fr < bake.frames; fr++) {
      if (fr > 0) {
        const s = bake.speeds[fr]!;
        acc = acc.map((t, i) => t + s[i]! / Math.max(1e-6, opts.clipSpeed) / bake.fps);
      }
      this.phase.push(Float64Array.from(acc));
    }
  }

  update(frame: number): void {
    const f = Math.min(this.bake.frames - 1, Math.max(0, frame));
    const f0 = Math.floor(f), f1 = Math.min(this.bake.frames - 1, f0 + 1), u = f - f0;
    const P0 = this.bake.positions[f0]!, P1 = this.bake.positions[f1]!;
    const H0 = this.bake.headings[f0]!, H1 = this.bake.headings[f1]!;
    this.figures.forEach((fig, i) => {
      fig.root.position.set(P0[2 * i]! + (P1[2 * i]! - P0[2 * i]!) * u, 0, P0[2 * i + 1]! + (P1[2 * i + 1]! - P0[2 * i + 1]!) * u);
      let dh = H1[i]! - H0[i]!;
      dh = Math.atan2(Math.sin(dh), Math.cos(dh));
      fig.root.rotation.y = H0[i]! + dh * u;
      const t = this.phase[f0]![i]! + (this.phase[f1]![i]! - this.phase[f0]![i]!) * u;
      fig.pose(t);
    });
  }
}
