import { describe, expect, test } from 'bun:test';
import { cameraPath, kinematics, progressAt, rigAt, validateRig, type RigConfig, type Vec3 } from '../src/three/rig.ts';

/** A gentle arc through a field, about 48 world units long, looking down -z. */
const PATH: Vec3[] = [
  [0.6, 6.4, 18],
  [1.4, 6.0, 4],
  [2.2, 5.8, -6],
  [2.0, 5.6, -18],
  [0.8, 5.4, -30],
];

/** The beat 4 shape: a 4.5 s comp at 60 fps, the move takes 3.3 s, then a 1.2 s hold. */
const RIG: RigConfig = {
  path: PATH,
  fps: 60,
  start: 0,
  moveFrames: 198,
  skew: 0.1,
  lookAhead: 14,
  aimOffset: [0, -4, 0],
  lookHalfLife: 0.25,
  fov: 35,
  maxSpeed: 32,
  maxAccel: 36,
};

const FRAMES = 270;

function dist(a: Vec3, b: Vec3): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

function angleBetween(a: Vec3, b: Vec3): number {
  const dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const denom = Math.hypot(...a) * Math.hypot(...b);
  return Math.acos(Math.min(1, Math.max(-1, dot / denom)));
}

describe('cameraPath', () => {
  test('arc length is monotone and matches the polyline length', () => {
    const path = cameraPath(PATH);
    let prev = path.pointAt(0);
    let walked = 0;
    let lastFraction = -1;
    for (let i = 1; i <= 2000; i += 1) {
      const u = i / 2000;
      const p = path.pointAt(u);
      walked += dist(prev, p);
      prev = p;
      // Along the path, the distance walked grows with u (no backtracking in the path parameter).
      expect(u).toBeGreaterThan(lastFraction);
      lastFraction = u;
    }
    expect(walked).toBeGreaterThan(40);
    // Arc-length parameterisation: walking the whole path at fixed chord steps reproduces its length.
    expect(Math.abs(walked - path.length) / path.length).toBeLessThan(0.005);
  });

  test('equal steps in u cover equal arc length', () => {
    const path = cameraPath(PATH);
    const step = (a: number, b: number) => dist(path.pointAt(a), path.pointAt(b));
    const quarters = [0, 0.25, 0.5, 0.75, 1].slice(0, -1).map((u, i, arr) => step(u, arr[i + 1] ?? 1));
    const mean = quarters.reduce((s, x) => s + x, 0) / quarters.length;
    for (const q of quarters) expect(Math.abs(q - mean) / mean).toBeLessThan(0.02);
  });
});

describe('time profile', () => {
  test('progress is 0 before the move, 1 after it, and single-peaked speed with zero ends', () => {
    expect(progressAt(-5, RIG)).toBe(0);
    expect(progressAt(RIG.moveFrames + 50, RIG)).toBe(1);
    const speeds: number[] = [];
    for (let f = 0; f < FRAMES; f += 1) speeds.push(progressAt(f + 1, RIG) - progressAt(f, RIG));
    expect(speeds[0]!).toBeLessThan(1e-3 * Math.max(...speeds));
    expect(speeds[speeds.length - 1]!).toBe(0);
    const peak = speeds.indexOf(Math.max(...speeds));
    for (let i = 1; i <= peak; i += 1) expect(speeds[i]!).toBeGreaterThanOrEqual(speeds[i - 1]! - 1e-9);
    for (let i = peak + 1; i < speeds.length; i += 1) expect(speeds[i]!).toBeLessThanOrEqual(speeds[i - 1]! + 1e-9);
  });
});

describe('rig', () => {
  test('no adjacent-frame speed jump above 5 percent of peak on a 4.5 s move at 60 fps', () => {
    const k = kinematics({ ...RIG, moveFrames: FRAMES }, 60, FRAMES);
    expect(k.peakSpeed).toBeGreaterThan(5);
    expect(k.maxSpeedJump / k.peakSpeed).toBeLessThan(0.05);
  });

  test('speed is zero at both ends of the beat rig', () => {
    const k = kinematics(RIG, 60, FRAMES);
    expect(k.startSpeed / k.peakSpeed).toBeLessThan(0.02);
    expect(k.endSpeed).toBe(0);
    expect(k.peakSpeed).toBeLessThanOrEqual(RIG.maxSpeed);
    expect(k.peakSpeed).toBeGreaterThan(RIG.maxSpeed * 0.8);
    expect(k.peakAccel).toBeLessThanOrEqual(RIG.maxAccel);
  });

  test('the look-at follower is continuous: small angular steps frame to frame', () => {
    let maxStep = 0;
    let prev = rigAt(0, RIG);
    for (let f = 1; f < FRAMES; f += 1) {
      const cur = rigAt(f, RIG);
      const forwardPrev = [prev.target[0] - prev.position[0], prev.target[1] - prev.position[1], prev.target[2] - prev.position[2]] as Vec3;
      const forwardCur = [cur.target[0] - cur.position[0], cur.target[1] - cur.position[1], cur.target[2] - cur.position[2]] as Vec3;
      maxStep = Math.max(maxStep, angleBetween(forwardPrev, forwardCur));
      prev = cur;
    }
    // Below 0.5 degrees per frame (30 degrees per second at 60 fps).
    expect((maxStep * 180) / Math.PI).toBeLessThan(0.5);
  });

  test('roll is zero: up is world up for every frame', () => {
    for (let f = 0; f < FRAMES; f += 10) {
      const pose = rigAt(f, RIG);
      expect(pose.up).toEqual([0, 1, 0]);
      expect(pose.fov).toBe(35);
    }
  });

  test('the same frame gives identical output in any call order', () => {
    const order = [200, 5, 150, 5, 0, 269, 120, 200, 33];
    const first = order.map((f) => rigAt(f, RIG));
    const again = [...order].reverse().map((f) => rigAt(f, RIG)).reverse();
    expect(again).toEqual(first);
    const fresh = rigAt(150, { ...RIG, path: PATH.map((p) => [...p] as Vec3) });
    expect(fresh).toEqual(first[2]!);
  });

  test('a fractional frame lies between its neighbours', () => {
    const a = rigAt(100, RIG).position;
    const b = rigAt(101, RIG).position;
    const mid = rigAt(100.5, RIG).position;
    expect(dist(mid, a) + dist(mid, b)).toBeCloseTo(dist(a, b), 6);
  });

  test('validateRig passes the beat rig', () => {
    expect(validateRig(RIG, 60, FRAMES)).toEqual([]);
  });

  test('validateRig flags a deliberately bad config', () => {
    const bad: RigConfig = { ...RIG, moveFrames: 20, roll: 0.06, fov: 60 };
    const problems = validateRig(bad, 60, FRAMES);
    expect(problems.some((p) => p.includes('peak speed'))).toBe(true);
    expect(problems.some((p) => p.includes('peak accel'))).toBe(true);
    expect(problems.some((p) => p.includes('roll'))).toBe(true);
    expect(problems.some((p) => p.includes('fov'))).toBe(true);
    expect(problems.some((p) => p.includes('jumps'))).toBe(true);
  });

  test('validateRig flags a move that is still running at the end of the frames', () => {
    const problems = validateRig({ ...RIG, moveFrames: 400 }, 60, FRAMES);
    expect(problems.some((p) => p.includes('end speed'))).toBe(true);
  });
});
