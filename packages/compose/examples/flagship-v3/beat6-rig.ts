/**
 * Flagship v3, beat 6 camera rig: the one config shared by the beat (beat6.tsx and beat6-scene.ts)
 * and by rig-kinematics.ts, which writes data/06-rig-kinematics.json. Import it from both places;
 * do not copy its values, so the film and its checked numbers cannot drift apart.
 *
 * The camera flies down a street between two rows of matte slabs (beat6-scene.ts): a 6.7 unit push
 * in 3.0 s (180 frames at 60 fps), then a 0.5 s hold (30 frames), 210 frames in all. Minimum-jerk
 * time, no roll, a 28 degree lens, and a damped look-at. The speed limit (5.0 world units per second)
 * is the line the speed inset draws against.
 */

import type { RigConfig, Vec3 } from '../../src/three/rig.ts';

export const BEAT6_FPS = 60;
/** Frames of camera push. After this the camera holds at the end of the path. */
export const BEAT6_MOVE_FRAMES = 180;
/** Whole beat: the push plus a 30 frame hold (3.5 s). */
export const BEAT6_DURATION = 210;

/** Camera path: starts just in front of the first slab row and ends about 5.6 units down the street. */
export const BEAT6_PATH: Vec3[] = [
  [0.35, 1.25, 0.8],
  [-0.1, 1.2, -1.6],
  [-0.3, 1.1, -3.6],
  [-0.15, 1.05, -5.6],
];

export const BEAT6_RIG: RigConfig = {
  path: BEAT6_PATH,
  fps: BEAT6_FPS,
  start: 0,
  moveFrames: BEAT6_MOVE_FRAMES,
  skew: 0.1,
  lookAhead: 3.0,
  // A small downward aim: the street floor and the slab bases sit in the lower half of the frame.
  aimOffset: [0, -0.25, 0],
  lookHalfLife: 0.25,
  fov: 28,
  maxSpeed: 5,
  maxAccel: 5,
};
