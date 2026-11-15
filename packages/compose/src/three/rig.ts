/**
 * Camera rig: a camera move as a pure function of the frame.
 *
 * Nothing here reads a clock or Math.random. `rigAt(frame, config)` returns the same pose for the
 * same inputs in any call order. Three parts:
 *
 * 1. `cameraPath`: a centripetal Catmull-Rom spline through the control points, sampled into a
 *    polyline and re-parameterised by arc length (u in [0, 1] is a fraction of the total length).
 *    Speed along the path is therefore set by the time profile alone, not by how far apart the
 *    control points are.
 * 2. `progressAt`: a bell-shaped time profile (minimum-jerk, so zero speed and zero acceleration at
 *    both ends) with a small skew, then a hold: after the move ends the progress stays at 1.
 * 3. A look-at follower: the aim point sits a fixed arc distance ahead on the path, and the aim is
 *    smoothed by two cascaded first-order lags (a critically damped second-order response, no
 *    overshoot). The lags are advanced exactly, one frame at a time, from frame 0. Results are
 *    cached per config only to save work; the cache never changes an answer.
 *
 * Camera guidance this follows (skills camera-language and 3d-stage): one motivated move, a 35 to
 * 50 mm look (vertical fov 25 to 35 degrees), no roll by default, speed and acceleration limits,
 * a calm final hold.
 */

export type Vec3 = [number, number, number];

export interface CameraPath {
  /** Total arc length in world units. */
  readonly length: number;
  /** Point at arc fraction u in [0, 1] (clamped). */
  pointAt(u: number): Vec3;
  /** Unit tangent at arc fraction u (direction of travel). */
  tangentAt(u: number): Vec3;
}

export interface TimeProfile {
  /** Frame at which the move starts. Before it the camera is at the path start. */
  start: number;
  /** Frames the move takes. After start + moveFrames the camera holds at the path end. */
  moveFrames: number;
  /** Shape skew in [-0.3, 0.3]. Positive moves the peak speed later (a slow start and a fast finish). */
  skew?: number;
}

export interface RigConfig extends TimeProfile {
  /** Control points of the camera path, in world units. At least 2. */
  path: Vec3[];
  /** Frames per second. The look-at follower advances by 1 / fps per frame. */
  fps: number;
  /** World units ahead on the path where the camera looks. */
  lookAhead: number;
  /** Constant offset added to the aim point (for example, to aim lower into the field). */
  aimOffset?: Vec3;
  /** Half-life of the look-at follower, in seconds. */
  lookHalfLife: number;
  /** Vertical field of view, degrees. */
  fov: number;
  /** Roll, radians. Leave unset for none: motion shots keep the horizon level. */
  roll?: number;
  /** Speed limit, world units per second. */
  maxSpeed: number;
  /** Acceleration limit, world units per second squared. */
  maxAccel: number;
}

export interface RigPose {
  position: Vec3;
  target: Vec3;
  up: Vec3;
  fov: number;
}

export interface Kinematics {
  /** Camera position at each frame 0..frames-1. */
  positions: Vec3[];
  /** Speed between frame k and k+1 (world units per second); length frames-1. */
  speed: number[];
  /** Acceleration magnitude at frame k+1 (from the second difference); length frames-2. */
  accel: number[];
  /** Jerk magnitude (third difference); length frames-3. */
  jerk: number[];
  peakSpeed: number;
  peakAccel: number;
  peakJerk: number;
  /** Largest change in speed between adjacent frame pairs. */
  maxSpeedJump: number;
  startSpeed: number;
  endSpeed: number;
}

// ---------------------------------------------------------------------------------------------
// Vector helpers

const EPS = 1e-9;

function sub(a: Vec3, b: Vec3): Vec3 {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
}

function lerp3(a: Vec3, b: Vec3, t: number): Vec3 {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

function len(a: Vec3): number {
  return Math.hypot(a[0], a[1], a[2]);
}

function norm(a: Vec3): Vec3 {
  const l = len(a);
  return l < EPS ? [0, 0, 0] : [a[0] / l, a[1] / l, a[2] / l];
}

function cross(a: Vec3, b: Vec3): Vec3 {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}

function clamp(x: number, lo: number, hi: number): number {
  return Math.min(Math.max(x, lo), hi);
}

// ---------------------------------------------------------------------------------------------
// Centripetal Catmull-Rom spline, arc-length parameterised

/** One centripetal (alpha = 0.5) Catmull-Rom segment between p1 and p2, at t in [0, 1]. Barry-Goldman. */
function crSegment(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: number): Vec3 {
  const t0 = 0;
  const t1 = t0 + Math.sqrt(Math.max(len(sub(p1, p0)), 1e-6));
  const t2 = t1 + Math.sqrt(Math.max(len(sub(p2, p1)), 1e-6));
  const t3 = t2 + Math.sqrt(Math.max(len(sub(p3, p2)), 1e-6));
  const u = t1 + (t2 - t1) * t;
  const a1 = lerp3(p0, p1, (u - t0) / (t1 - t0));
  const a2 = lerp3(p1, p2, (u - t1) / (t2 - t1));
  const a3 = lerp3(p2, p3, (u - t2) / (t3 - t2));
  const b1 = lerp3(a1, a2, (u - t0) / (t2 - t0));
  const b2 = lerp3(a2, a3, (u - t1) / (t3 - t1));
  return lerp3(b1, b2, (u - t1) / (t2 - t1));
}

const SAMPLES_PER_SEGMENT = 256;

/**
 * A camera path through `points`: a centripetal Catmull-Rom spline, sampled densely and
 * re-parameterised by arc length (the `getPointAt` idea). The end segments reflect their
 * neighbours, so the path leaves and enters its end points with a smooth tangent.
 */
export function cameraPath(points: Vec3[]): CameraPath {
  if (points.length < 2) throw new Error('cameraPath needs at least 2 points');
  const n = points.length;
  const first = points[0]!;
  const second = points[1]!;
  const last = points[n - 1]!;
  const beforeLast = points[n - 2]!;
  // Phantom end points: E[k] = points[k - 1] for k in 1..n, reflected at both ends.
  const ext: Vec3[] = [
    [2 * first[0] - second[0], 2 * first[1] - second[1], 2 * first[2] - second[2]],
    ...points,
    [2 * last[0] - beforeLast[0], 2 * last[1] - beforeLast[1], 2 * last[2] - beforeLast[2]],
  ];

  const poly: Vec3[] = [];
  const cum: number[] = [0];
  for (let s = 0; s < n - 1; s += 1) {
    for (let k = 0; k <= SAMPLES_PER_SEGMENT; k += 1) {
      if (s > 0 && k === 0) continue; // the joint is already in the polyline
      const p = crSegment(ext[s]!, ext[s + 1]!, ext[s + 2]!, ext[s + 3]!, k / SAMPLES_PER_SEGMENT);
      if (poly.length > 0) cum.push(cum[cum.length - 1]! + len(sub(p, poly[poly.length - 1]!)));
      poly.push(p);
    }
  }
  const length = cum[cum.length - 1]!;

  /** Index j with cum[j] <= d <= cum[j + 1]. */
  function segmentOf(d: number): number {
    let lo = 0;
    let hi = cum.length - 2;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (cum[mid]! <= d) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  function pointAt(u: number): Vec3 {
    if (length < EPS) return poly[0]!;
    const d = clamp(u, 0, 1) * length;
    const j = segmentOf(d);
    const span = cum[j + 1]! - cum[j]!;
    const f = span < EPS ? 0 : (d - cum[j]!) / span;
    return lerp3(poly[j]!, poly[j + 1]!, f);
  }

  function tangentAt(u: number): Vec3 {
    const h = 1e-4;
    return norm(sub(pointAt(u + h), pointAt(u - h)));
  }

  return { length, pointAt, tangentAt };
}

// ---------------------------------------------------------------------------------------------
// Time profile

/**
 * Progress along the path in [0, 1] at a (possibly fractional) frame. Minimum-jerk
 * m(w) = 10w^3 - 15w^4 + 6w^5 applied to a skewed time w: zero speed and zero acceleration at
 * both ends, one peak, smooth inside the move. The skew warps time with w = x^p / (x^p + (1 - x)^p),
 * p = exp(skew), which keeps w monotone and the ends flat for |skew| <= 0.3.
 */
export function progressAt(frame: number, profile: TimeProfile): number {
  const x = (frame - profile.start) / Math.max(profile.moveFrames, EPS);
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  const p = Math.exp(clamp(profile.skew ?? 0, -0.3, 0.3));
  const xp = Math.pow(x, p);
  const w = xp / (xp + Math.pow(1 - x, p));
  return w * w * w * (10 - 15 * w + 6 * w * w);
}

// ---------------------------------------------------------------------------------------------
// Look-at follower: two cascaded first-order lags = critically damped response

/** Solves (1 + x) e^-x = 1/2 for the cascade of two equal lags: x = t / tau at the half-life. */
const HALF_LIFE_IN_TAUS = 1.6783469900166608;

interface RigCache {
  path: CameraPath;
  /** Stage 1 and stage 2 states, one per integer frame from 0. */
  s1: Vec3[];
  s2: Vec3[];
  alpha: number;
  config: RigConfig;
}

const cacheMap = new Map<string, RigCache>();

function cacheFor(config: RigConfig): RigCache {
  const key = JSON.stringify(config);
  const hit = cacheMap.get(key);
  if (hit !== undefined) return hit;
  if (cacheMap.size >= 16) cacheMap.clear();
  const path = cameraPath(config.path);
  const tau = config.lookHalfLife / HALF_LIFE_IN_TAUS;
  const fresh: RigCache = {
    path,
    s1: [],
    s2: [],
    alpha: tau > 0 ? Math.exp(-1 / (config.fps * tau)) : 0,
    config,
  };
  cacheMap.set(key, fresh);
  return fresh;
}

/**
 * Aim point at an integer frame: a point a fixed arc distance ahead of the camera, plus the offset.
 * Past the end of the path the aim keeps going straight along the final tangent, so it never
 * stops ahead of a camera that is still closing in (a clamped aim would swing the view down).
 */
function aimAt(cache: RigCache, frame: number): Vec3 {
  const { config, path } = cache;
  const reach = progressAt(frame, config) * path.length + config.lookAhead;
  let base: Vec3;
  if (reach <= path.length) {
    base = path.pointAt(reach / Math.max(path.length, EPS));
  } else {
    const end = path.pointAt(1);
    const dir = path.tangentAt(1);
    const over = reach - path.length;
    base = [end[0] + dir[0] * over, end[1] + dir[1] * over, end[2] + dir[2] * over];
  }
  const off = config.aimOffset ?? [0, 0, 0];
  return [base[0] + off[0], base[1] + off[1], base[2] + off[2]];
}

/** Extend the lag states up to and including `frame`, starting from rest at frame 0. */
function extendTo(cache: RigCache, frame: number): void {
  if (cache.s1.length === 0) {
    const a0 = aimAt(cache, 0);
    cache.s1.push(a0);
    cache.s2.push(a0);
  }
  const a = cache.alpha;
  for (let k = cache.s1.length; k <= frame; k += 1) {
    const target = aimAt(cache, k);
    const prev1 = cache.s1[k - 1]!;
    const prev2 = cache.s2[k - 1]!;
    // Exact update of y' = (target - y) / tau for a target held over one frame.
    const y1: Vec3 = [
      target[0] + (prev1[0] - target[0]) * a,
      target[1] + (prev1[1] - target[1]) * a,
      target[2] + (prev1[2] - target[2]) * a,
    ];
    const y2: Vec3 = [
      y1[0] + (prev2[0] - y1[0]) * a,
      y1[1] + (prev2[1] - y1[1]) * a,
      y1[2] + (prev2[2] - y1[2]) * a,
    ];
    cache.s1.push(y1);
    cache.s2.push(y2);
  }
}

function followedAt(cache: RigCache, frame: number): Vec3 {
  const i = Math.floor(frame);
  const f = frame - i;
  extendTo(cache, i + 1);
  return lerp3(cache.s2[i]!, cache.s2[i + 1]!, f);
}

// ---------------------------------------------------------------------------------------------
// Public API

/** The camera pose at a (possibly fractional) frame. Pure: the same inputs give the same pose. */
export function rigAt(frame: number, config: RigConfig): RigPose {
  const cache = cacheFor(config);
  const f = Math.max(0, frame);
  const position = cache.path.pointAt(progressAt(f, config));
  const target = followedAt(cache, f);
  const roll = config.roll ?? 0;
  let up: Vec3 = [0, 1, 0];
  if (roll !== 0) {
    const forward = norm(sub(target, position));
    const right = norm(cross(forward, [0, 1, 0]));
    // Rotate world up about the view axis by the roll: up' = cos(r) * up + sin(r) * right.
    up = norm([Math.sin(roll) * right[0], Math.cos(roll) + Math.sin(roll) * right[1], Math.sin(roll) * right[2]]);
  }
  return { position, target, up, fov: config.fov };
}

/** Speed, acceleration and jerk of the camera position for frames 0..frames-1 at `fps`. */
export function kinematics(config: RigConfig, fps: number, frames: number): Kinematics {
  const cfg: RigConfig = { ...config, fps };
  const positions: Vec3[] = [];
  for (let k = 0; k < frames; k += 1) positions.push(rigAt(k, cfg).position);

  const speed: number[] = [];
  for (let k = 0; k + 1 < positions.length; k += 1) {
    speed.push(len(sub(positions[k + 1]!, positions[k]!)) * fps);
  }
  const accel: number[] = [];
  const accelVec: Vec3[] = [];
  for (let k = 0; k + 2 < positions.length; k += 1) {
    const d = sub(positions[k + 2]!, positions[k + 1]!);
    const e = sub(positions[k + 1]!, positions[k]!);
    const v: Vec3 = [(d[0] - e[0]) * fps * fps, (d[1] - e[1]) * fps * fps, (d[2] - e[2]) * fps * fps];
    accelVec.push(v);
    accel.push(len(v));
  }
  const jerk: number[] = [];
  for (let k = 0; k + 1 < accelVec.length; k += 1) {
    jerk.push(len(sub(accelVec[k + 1]!, accelVec[k]!)) * fps);
  }
  let maxSpeedJump = 0;
  for (let k = 0; k + 1 < speed.length; k += 1) {
    maxSpeedJump = Math.max(maxSpeedJump, Math.abs(speed[k + 1]! - speed[k]!));
  }
  return {
    positions,
    speed,
    accel,
    jerk,
    peakSpeed: Math.max(0, ...speed),
    peakAccel: Math.max(0, ...accel),
    peakJerk: Math.max(0, ...jerk),
    maxSpeedJump,
    startSpeed: speed[0] ?? 0,
    endSpeed: speed[speed.length - 1] ?? 0,
  };
}

/**
 * Checks a rig against its limits over frames 0..frames-1. Returns a list of problems; an empty
 * list means the rig passes. Checks: roll, field of view outside 25 to 35 degrees, peak speed and
 * acceleration over their limits, a speed jump between adjacent frames above 5 percent of peak
 * speed, and a start or end speed above 2 percent of peak.
 */
export function validateRig(config: RigConfig, fps: number, frames: number): string[] {
  const k = kinematics(config, fps, frames);
  const problems: string[] = [];
  if (config.roll !== undefined && config.roll !== 0) {
    problems.push(`roll set to ${config.roll} rad; motion shots keep the horizon level`);
  }
  if (config.fov < 25 || config.fov > 35) {
    problems.push(`fov ${config.fov} deg is outside the 25 to 35 degree look`);
  }
  if (k.peakSpeed > config.maxSpeed) {
    problems.push(`peak speed ${k.peakSpeed.toFixed(2)} exceeds maxSpeed ${config.maxSpeed}`);
  }
  if (k.peakAccel > config.maxAccel) {
    problems.push(`peak accel ${k.peakAccel.toFixed(2)} exceeds maxAccel ${config.maxAccel}`);
  }
  if (k.maxSpeedJump > 0.05 * k.peakSpeed) {
    problems.push(`speed jumps ${k.maxSpeedJump.toFixed(3)} between adjacent frames (over 5% of peak)`);
  }
  const edge = 0.02 * k.peakSpeed;
  if (k.startSpeed > edge) problems.push(`nonzero start speed ${k.startSpeed.toFixed(3)}`);
  if (k.endSpeed > edge) problems.push(`nonzero end speed ${k.endSpeed.toFixed(3)}`);
  return problems;
}
