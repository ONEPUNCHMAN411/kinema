/**
 * Speed ramps (Workstream B7): play part of a composition slower or faster with eased changes of
 * speed, the way an editor time-remaps a clip for slow motion on a beat.
 *
 * Inside <TimeRemap keys={...}>, `useFrame()` returns the *source* frame (a float): the integral of
 * the speed curve from frame 0 to the current output frame. `useSpeed()` returns the speed at this
 * frame, so CineCanvas shortens its shutter in slow motion, as a high-speed camera would.
 *
 * Keys are output frames where a new speed starts; `ease` is how many frames the change takes
 * (smoothstep). Speed before the first key is 1. Everything is a pure function of the frame.
 */
import { createContext, useContext, type ReactNode } from 'react';
import { FrameContext, useFrame } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';

export interface SpeedKey {
  /** Output frame (relative to the enclosing timeline) where this speed is reached or starts. */
  at: number;
  /** Playback speed: 1 normal, 0.25 quarter-speed slow motion, 2 double speed. Must be > 0. */
  speed: number;
  /** Frames the change into this speed takes, ending at `at`. Default 0 (a cut in speed). */
  ease?: number;
}

export const SpeedContext = createContext<number>(1);

/** The playback speed at this frame (1 outside any TimeRemap). */
export function useSpeed(): number {
  return useContext(SpeedContext);
}

function check(keys: SpeedKey[]): SpeedKey[] {
  for (const k of keys) {
    if (!(k.speed > 0) || !Number.isFinite(k.speed)) {
      throw new KinemaComposeError('BAD_ARGS', `TimeRemap speed must be > 0, got ${k.speed}`, { hint: 'use 0.25 for quarter-speed slow motion; to freeze, hold a frame instead' });
    }
    if (!Number.isFinite(k.at) || (k.ease ?? 0) < 0) {
      throw new KinemaComposeError('BAD_ARGS', `TimeRemap key at ${k.at} is invalid`, { hint: 'at is a frame number, ease a non-negative frame count' });
    }
  }
  return [...keys].sort((a, b) => a.at - b.at);
}

/** Speed at output frame `f`: the previous key's speed, blending into each next key over its `ease` frames. */
export function speedAt(f: number, keys: SpeedKey[]): number {
  const ks = check(keys);
  let speed = 1;
  for (const k of ks) {
    const ease = k.ease ?? 0;
    const start = k.at - ease;
    if (f >= k.at) {
      speed = k.speed;
      continue;
    }
    if (ease > 0 && f > start) {
      const x = (f - start) / ease;
      const s = x * x * (3 - 2 * x);
      return speed + (k.speed - speed) * s;
    }
    break;
  }
  return speed;
}

/** Source frame shown at output frame `f`: the integral of the speed curve from 0 (trapezoid, 1/8-frame steps). */
export function remapTime(f: number, keys: SpeedKey[]): number {
  if (keys.length === 0) return f;
  const steps = Math.max(1, Math.ceil(Math.abs(f) * 8));
  const h = f / steps;
  let acc = 0;
  let prev = speedAt(0, keys);
  for (let i = 1; i <= steps; i++) {
    const cur = speedAt(i * h, keys);
    acc += ((prev + cur) / 2) * h;
    prev = cur;
  }
  return acc;
}

export interface TimeRemapProps {
  keys: SpeedKey[];
  children?: ReactNode;
}

export function TimeRemap({ keys, children }: TimeRemapProps) {
  const f = useFrame();
  const parent = useSpeed();
  return (
    <SpeedContext.Provider value={parent * speedAt(f, keys)}>
      <FrameContext.Provider value={remapTime(f, keys)}>{children}</FrameContext.Provider>
    </SpeedContext.Provider>
  );
}
