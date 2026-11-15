/**
 * Flagship v3, beat 6 camera rig: the one config shared by the beat (beat6.tsx and beat6-scene.ts)
 * and by rig-kinematics.ts, which writes data/06-rig-kinematics.json. Import it from both places;
 * do not copy its values, so the film and its checked numbers cannot drift apart.
 *
 * The camera flies down the avenue of the city model (beat6-scene.ts) along -z, down the middle of
 * the street (x about 0.4 m), 28 m above the road. A 50 m push in 3.0 s (180 frames at 60 fps), then
 * a 0.5 s hold (30 frames), 210 frames in all. Minimum-jerk time with a small skew, no roll, a 28
 * degree lens, and a damped look-at that aims about 40 m ahead and 5 m low, so the frame looks
 * slightly down the avenue and the towers fill the sides. The speed and acceleration limits are the
 * lines the speed inset draws against, sized to this push: a minimum-jerk move peaks at about 1.9
 * times its average speed (50 m over 3 s peaks at 34.5 m/s with skew 0.1; the limit is 36 m/s, and the
 * peak acceleration 37.5 m/s^2 against a limit of 40).
 */

import type { RigConfig, Vec3 } from '../../src/three/rig.ts';

export const BEAT6_FPS = 60;
/** Frames of camera push. After this the camera holds at the end of the path. */
export const BEAT6_MOVE_FRAMES = 180;
/** Whole beat: the push plus a 30 frame hold (3.5 s). */
export const BEAT6_DURATION = 210;

/** Camera path: down the avenue from z = 34 to z = -16 (50 m), 28 m above the road. */
export const BEAT6_PATH: Vec3[] = [
  [0.4, 28.0, 34.0],
  [0.4, 27.8, 17.0],
  [0.4, 27.6, 0.0],
  [0.4, 27.4, -16.0],
];

export const BEAT6_RIG: RigConfig = {
  path: BEAT6_PATH,
  fps: BEAT6_FPS,
  start: 0,
  moveFrames: BEAT6_MOVE_FRAMES,
  skew: 0.1,
  lookAhead: 40.0,
  // A small downward aim: the far avenue and the base of the towers sit in the lower half of the frame.
  aimOffset: [0, -5, 0],
  lookHalfLife: 0.25,
  fov: 28,
  maxSpeed: 36,
  maxAccel: 40,
};
