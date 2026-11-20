/**
 * Flagship v4 design tokens: the one place colour, type, motion and the join geometry are set.
 * Values come from docs/FLAGSHIP-V4-LOOK.md.
 *
 * The look is a pale, lit room: a blue-white ground with a soft light travelling across it, opaque
 * white surfaces with one soft shadow, ink type in Lato at four sizes, one accent with one job
 * (the thing being made). Nothing is flat ink, nothing is cobalt, nothing is terminal chrome.
 *
 * Motion: the camera is always mid-move, on the corpus's long-drift curve, and every element move
 * is the corpus bell. No linear travel is written anywhere in the film.
 */

import { cubicBezier, interpolate } from '../../src/index.ts';

// ---- Frame -----------------------------------------------------------------------------------

export const FPS = 60;
export const WIDTH = 1920;
export const HEIGHT = 1080;

/** Seconds to frames at 60 fps. */
export function sec(seconds: number): number {
  return Math.round(seconds * FPS);
}

// ---- Palette ---------------------------------------------------------------------------------

/**
 * Oklab chroma of the accent is 0.197 at hue 262: one saturated family, so `PALETTE` sees one
 * accent. Every neutral below sits under chroma 0.02, and the ground ramp is a blue-white, not a
 * coloured field. Ink on the ground is 16:1; muted is 6.4:1; the accent on the ground is 3.9:1,
 * which is why accent is only ever used at 46 px or larger.
 */
export const COLOR = {
  /** The ground ramp: white, then two steps of pale blue. */
  ground0: '#FCFDFF',
  ground1: '#EFF4FD',
  ground2: '#DCE8FA',
  /** Type. */
  ink: '#0E1319',
  muted: '#55647A',
  /** The accent, and its only job: the thing being made, checked or cut. */
  accent: '#2E6BE6',
  /** A tint of the accent for a shadow of a shape, under chroma 0.05. */
  accentPale: '#D7E3FB',
  /** Surfaces: white, slightly translucent, with a bright rim. */
  surface: 'rgba(255,255,255,0.90)',
  edge: 'rgba(255,255,255,0.99)',
} as const;

/** The film's one shadow. Nothing else in the film casts one. */
export const SHADOW = '0 28px 64px rgba(20,40,84,0.13), 0 3px 10px rgba(20,40,84,0.06)';

// ---- Type ------------------------------------------------------------------------------------

/** Lato at two weights, and nothing else: one family, structural contrast from size and weight. */
export const FONT = {
  sans: "'Kinema Lato', 'Lato', Helvetica, Arial, sans-serif",
} as const;

/** Four sizes, all above the 40 px floor the type gate enforces at 1080p. */
export const TYPE = {
  display: 116,
  headline: 78,
  sub: 46,
  data: 40,
} as const;

/** Display tracking. Body and data keep tracking 0. */
export const TRACK = '-0.02em';

// ---- Motion ----------------------------------------------------------------------------------

/** The corpus bell: 97.7 per cent of measured moves. */
export const EASE_BELL = cubicBezier(0.333, 0, 0.667, 1);
/** The long drift, for anything over 100 frames: the camera, the light, a slow reveal. */
export const EASE_DRIFT = cubicBezier(0.333, -0.217, 0.667, 1);
/** An exit that leaves: accelerates away. */
export const EASE_IN = cubicBezier(0.4, 0, 1, 1);
/** An arrival that is already fast on its first frame, then settles: a reveal opening out. */
export const EASE_OUT = cubicBezier(0, 0.55, 0.25, 1);

/** Progress 0..1 of a move that starts at `start` and runs `duration` frames. Clamped. */
export function progress(frame: number, start: number, duration: number, easing = EASE_BELL): number {
  if (duration <= 0) return frame >= start ? 1 : 0;
  return interpolate(frame, [start, start + duration], [0, 1], {
    easing,
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
}

export function mix(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

/** A blur that reads as speed. CSS filter, so the element keeps its box. */
export function speedBlur(px: number): string {
  return px <= 0.01 ? 'none' : `blur(${px.toFixed(2)}px)`;
}

// ---- Join geometry ---------------------------------------------------------------------------

/**
 * The chip that closes shot 1 and opens shot 2: the same rect, the same label position and size on
 * both sides of the cut, so the cut has nothing to hide behind.
 */
export const CHIP = {
  x: 160,
  y: 452,
  w: 332,
  h: 104,
  r: 52,
  tx: 204,
  ty: 477,
  size: TYPE.sub,
} as const;

/**
 * The live field that shot 2 types into and shot 3 carries up the frame, and which stays as the
 * film's quiet header in shots 4 and 5.
 */
export const FIELD = {
  x: 160,
  y: 600,
  w: 1240,
  h: 120,
  r: 60,
  tx: 204,
  ty: 632,
  size: TYPE.sub,
} as const;

/**
 * The hero pill: shot 3's scrolling row arrives here, shot 4 keeps it while its label changes,
 * and shot 5 keeps it while its label counts and then blurs out. One rect, three shots.
 *
 * It sits under the field rather than beside it: the field never moves after shot 2, because the
 * text manifest records one box per run at its first frame, and a line that travels through
 * another line's box is reported as an overlap for the rest of the film.
 */
export const HERO = {
  x: 340,
  y: 760,
  w: 600,
  h: 180,
  r: 90,
  tx: 410,
  ty: 809,
  size: TYPE.headline,
} as const;

/** The row geometry shot 3 scrolls. */
export const ROW = { x: 160, w: 1240, h: 118, r: 59 } as const;

// ---- The film clock --------------------------------------------------------------------------

/** 27.2 s at 60 fps: the whole film, not one shot. */
export const FILM_FRAMES = 1632;

/**
 * The camera runs on the film's clock, not on each shot's.
 *
 * This is the one thing that makes six hard cuts read as one continuous move: because every shot
 * evaluates the same curve at the same film frame, the outgoing and incoming frames of a cut are
 * the *same* camera state, so the object that carries the join does not jump scale or position. A
 * per-shot camera pushed ~4 % inside each shot and snapped back at every cut, which measured as a
 * 62 px shift of the same chip across the first join.
 *
 * One slow push and one slow drift, over 27 s, on the corpus's long-drift curve.
 */
export const CAM = {
  push: 0.03,
  pan: { x: -6, y: -22 },
  /**
   * A slow float on top of the drift: two sine terms read off the film frame, so the move never has
   * a constant speed (a perfectly steady drift is `CAMERA-LINEAR`) and the frame still never jumps
   * at a cut. 16 px of sway is about 0.05 px per frame — felt, not seen.
   */
  sway: { x: 16, periodX: 150, y: 12, periodY: 180 },
} as const;

/** Where each shot starts in the film, in frames. Mirrors assemble.ts. */
export const SHOT_START = [0, 216, 456, 720, 936, 1152, 1392] as const;
