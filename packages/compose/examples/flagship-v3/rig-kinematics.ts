/**
 * Beat 6 rig kinematics. Runs kinematics() and validateRig() from src/three/rig.ts on BEAT6_RIG, the
 * same config beat6.tsx renders (both import beat6-rig.ts, so they cannot drift), and writes the
 * per-frame camera speed to the file given as the first argument.
 *
 * Usage: bun rig-kinematics.ts <out.json>
 */

import { writeFileSync } from "node:fs";
import { kinematics, validateRig } from "../../src/three/rig.ts";
import { BEAT6_DURATION, BEAT6_FPS, BEAT6_MOVE_FRAMES, BEAT6_RIG } from "./beat6-rig.ts";

const FPS = BEAT6_FPS;
const DURATION = BEAT6_DURATION;
const RIG = BEAT6_RIG;

const out = process.argv[2];
if (!out) {
  console.error("usage: bun rig-kinematics.ts <out.json>");
  process.exit(2);
}

const k = kinematics(RIG, FPS, DURATION);
const problems = validateRig(RIG, FPS, DURATION);

const record = {
  source: "packages/compose/src/three/rig.ts kinematics() and validateRig(); config from examples/flagship-v3/beat6-rig.ts (BEAT6_RIG)",
  fps: FPS,
  frames: DURATION,
  move_frames: BEAT6_MOVE_FRAMES,
  units: { speed: "world units per second", accel: "world units per second squared", jerk: "world units per second cubed" },
  config: { path: RIG.path, start: RIG.start, moveFrames: RIG.moveFrames, skew: RIG.skew, fov: RIG.fov, maxSpeed: RIG.maxSpeed, maxAccel: RIG.maxAccel, lookHalfLife: RIG.lookHalfLife, lookAhead: RIG.lookAhead, aimOffset: RIG.aimOffset },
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
