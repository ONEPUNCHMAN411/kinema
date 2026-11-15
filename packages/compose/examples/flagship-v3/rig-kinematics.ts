/**
 * Beat 6 rig kinematics. Runs kinematics() and validateRig() from src/three/rig.ts on the same rig
 * that beat6.tsx renders (its RIG constant is not exported, so the config is copied here: keep the
 * two in step), and writes the per-frame camera speed to the file given as the first argument.
 *
 * Usage: bun rig-kinematics.ts <out.json>
 */

import { writeFileSync } from "node:fs";
import { kinematics, validateRig, type RigConfig, type Vec3 } from "../../src/three/rig.ts";

// Same values as flagship-v3/beat6.tsx and flagship-v2/tokens.ts (FPS = 60, sec(4.0) = 240 frames).
const FPS = 60;
const DURATION = 240;
const MOVE_FRAMES = 204; // sec(3.4)

const PATH: Vec3[] = [
  [0.6, 1.0, 10.0],
  [0.0, 0.95, 7.0],
  [-0.2, 0.9, 4.4],
];

const RIG: RigConfig = {
  path: PATH,
  fps: FPS,
  start: 0,
  moveFrames: MOVE_FRAMES,
  skew: 0.1,
  lookAhead: 4.4,
  aimOffset: [0, -0.3, 0],
  lookHalfLife: 0.25,
  fov: 28,
  maxSpeed: 5,
  maxAccel: 5,
};

const out = process.argv[2];
if (!out) {
  console.error("usage: bun rig-kinematics.ts <out.json>");
  process.exit(2);
}

const k = kinematics(RIG, FPS, DURATION);
const problems = validateRig(RIG, FPS, DURATION);

const record = {
  source: "packages/compose/src/three/rig.ts kinematics() and validateRig(); config copied from flagship-v3/beat6.tsx",
  fps: FPS,
  frames: DURATION,
  units: { speed: "world units per second", accel: "world units per second squared", jerk: "world units per second cubed" },
  config: { path: PATH, start: RIG.start, moveFrames: RIG.moveFrames, skew: RIG.skew, fov: RIG.fov, maxSpeed: RIG.maxSpeed, maxAccel: RIG.maxAccel, lookHalfLife: RIG.lookHalfLife, lookAhead: RIG.lookAhead, aimOffset: RIG.aimOffset },
  ok: problems.length === 0,
  problems,
  peak_speed: k.peakSpeed,
  peak_accel: k.peakAccel,
  peak_jerk: k.peakJerk,
  max_speed_jump: k.maxSpeedJump,
  start_speed: k.startSpeed,
  end_speed: k.endSpeed,
  // speed[i] is the speed between frame i and frame i + 1.
  speed: k.speed,
};

writeFileSync(out, JSON.stringify(record, null, 2) + "\n");
console.log(`rig: ${problems.length === 0 ? "ok" : problems.length + " problem(s)"}, peak speed ${k.peakSpeed.toFixed(3)} wu/s over ${k.speed.length} steps`);
