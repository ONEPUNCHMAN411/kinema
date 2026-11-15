/**
 * Pure motion helpers for flagship v2. Every function is a pure function of its arguments (a
 * frame number and constants), so a frame drawn twice gives the same pixels. No clocks, no
 * randomness, no state. Components call these from inside useFrame()-driven render code.
 */

import { interpolate, spring, type SpringConfig } from '../../../src/index.ts';
import { DRIFT, EASE, FPS, PUSH, SPRING } from '../tokens.ts';

type Easing = (t: number) => number;

/**
 * Progress of a move that starts at `start` (frame) and runs for `duration` frames, clamped to
 * [0, 1]. The default easing is the entrance curve (ease-out).
 */
export function ramp(frame: number, start: number, duration: number, easing: Easing = EASE.out): number {
  if (duration <= 0) return frame >= start ? 1 : 0;
  return interpolate(frame, [start, start + duration], [0, 1], {
    easing,
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
}

/**
 * A spring from 0 to 1 that starts at `start`. Before the start it is exactly 0. The value can
 * overshoot slightly (see SPRING in tokens.ts); callers that must not overshoot clamp it.
 */
export function springIn(frame: number, start: number, fps: number = FPS, config: SpringConfig = SPRING.settle): number {
  if (frame < start) return 0;
  return spring({ frame: frame - start, fps, config });
}

/** A value that moves from `from` to `to` over a ramp. Convenience for px and degree tracks. */
export function between(frame: number, start: number, duration: number, from: number, to: number, easing: Easing = EASE.out): number {
  return from + (to - from) * ramp(frame, start, duration, easing);
}

/**
 * Stroke draw-on for an SVG path or line that carries `pathLength={1}`. Returns the props to
 * spread onto the element: the dash pattern covers exactly one unit, and the offset hides
 * the part not yet drawn. `progress` 0 draws nothing, 1 draws the whole path.
 */
export function drawOn(progress: number): { strokeDasharray: string; strokeDashoffset: number } {
  const p = Math.min(Math.max(progress, 0), 1);
  return { strokeDasharray: '1 1', strokeDashoffset: 1 - p };
}

/** Count-up value. Ease-out from `from` to `to` over `duration` frames starting at `start`. */
export function countValue(frame: number, start: number, duration: number, from: number, to: number): number {
  return from + (to - from) * ramp(frame, start, duration, EASE.out);
}

/**
 * Colour-block wipe as a CSS clip-path. `direction` is the side the wipe grows from. At
 * progress 0 nothing shows; at 1 the whole block shows.
 */
export function wipeClip(progress: number, direction: 'left' | 'right' | 'up' | 'down' = 'left'): string {
  const hidden = (1 - Math.min(Math.max(progress, 0), 1)) * 100;
  switch (direction) {
    case 'left':
      return `inset(0 ${hidden}% 0 0)`;
    case 'right':
      return `inset(0 0 0 ${hidden}%)`;
    case 'up':
      return `inset(0 0 ${hidden}% 0)`;
    case 'down':
      return `inset(${hidden}% 0 0 0)`;
  }
}

/**
 * Whip offset for a lateral transition: a fast slide that starts at `start` and runs for
 * `duration` frames. Returns the horizontal offset in px (from `distance` to 0). Use with
 * ghost copies (see components/Whip.tsx) to suggest motion blur inside a comp; the real
 * whip between beats is Kinema's `kin transitions apply whip-left`, a paired exit and entrance with a shutter.
 */
export function whipOffset(frame: number, start: number, duration: number, distance: number, easing: Easing = EASE.in): number {
  return distance * (1 - ramp(frame, start, duration, easing));
}

/** Parallax: a layer of depth `depth` moves `camera * depth` px. 0 is locked, 1 moves with the camera. */
export function parallax(camera: number, depth: number): number {
  return camera * depth;
}

/** Camera push over the whole beat: scale from 1 to 1 + PUSH.beat, linear so it never reads as a move. */
export function pushScale(progress: number): number {
  return 1 + PUSH.beat * Math.min(Math.max(progress, 0), 1);
}

/** Drift offset in px for secondary life. `pxPerSec` at 60 fps, wrapping is not needed at beat lengths. */
export function drift(frame: number, pxPerSec: number = DRIFT.gridPxPerSec): number {
  return (frame / FPS) * pxPerSec;
}

/** Sine float in px: amplitude `amp`, period `periodFrames`, phase in frames. Deterministic. */
export function float(frame: number, amp: number = DRIFT.floatPx, periodFrames = 240, phaseFrames = 0): number {
  return amp * Math.sin(((frame + phaseFrames) / periodFrames) * Math.PI * 2);
}

/** A hard cut hold: 1 before `at`, 0 from `at` on. Use to end a layer at a cut without a fade. */
export function hardCut(frame: number, at: number): number {
  return frame < at ? 1 : 0;
}
