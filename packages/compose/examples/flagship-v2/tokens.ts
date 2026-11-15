/**
 * Flagship v2 design tokens: the single source for colour, type, motion, safe area and the one
 * card shadow. Every beat and component imports from here; nothing else sets a palette value.
 * Values come from docs/FLAGSHIP-V2.md ("Design system"). Pure constants, no side effects.
 */

import { cubicBezier } from '../../src/index.ts';

// ---- Frame -----------------------------------------------------------------------------------

export const FPS = 60;
export const WIDTH = 1920;
export const HEIGHT = 1080;

/** Seconds to frames at 60 fps. Beat timings in the storyboard are written in seconds. */
export function sec(seconds: number): number {
  return Math.round(seconds * FPS);
}

// ---- Safe area -------------------------------------------------------------------------------

/** The 90% title-safe box: 5% margin on every side. Text and key graphics stay inside it. */
export const SAFE = {
  left: WIDTH * 0.05, // 96
  top: HEIGHT * 0.05, // 54
  right: WIDTH * 0.95, // 1824
  bottom: HEIGHT * 0.95, // 1026
} as const;

// ---- Palette ---------------------------------------------------------------------------------

/**
 * Flat colours only. Backgrounds are paper or ink; nothing else fills a frame edge to edge.
 * Meaning: cobalt = the thing being made or active, coral = the old way or an error,
 * mint = verified or shipped.
 */
export const COLOR = {
  paper: '#F4F2ED',
  ink: '#111214',
  /** A panel on ink (code window). One step lighter than ink. */
  ink2: '#1A1C20',
  dim: '#8B8F98',
  cobalt: '#2B50FF',
  coral: '#FF5C39',
  mint: '#19C37D',
} as const;

/**
 * Text-on-ink tints. Cobalt, coral and mint are too dark for body text on ink at 4.5:1, so the
 * code window uses these lighter tints of the same hues (contrast on ink #111214 in comments).
 */
export const INK_TEXT = {
  /** Keyword tint of cobalt. About 7:1 on ink. */
  cobaltTint: '#8FA6FF',
  /** Paper, for identifiers and plain text. About 17:1. */
  plain: COLOR.paper,
  /** Mint, for strings. About 7.5:1. */
  mint: COLOR.mint,
  /** Coral, for numbers and flags. About 6:1. */
  coral: COLOR.coral,
  /** Dim grey, for comments and secondary labels. About 5.6:1. */
  dim: COLOR.dim,
} as const;

/** Syntax colours for CodeWindow on the ink panel (ink2). */
export const SYNTAX = {
  keyword: INK_TEXT.cobaltTint,
  string: INK_TEXT.mint,
  number: INK_TEXT.coral,
  flag: INK_TEXT.dim,
  plain: INK_TEXT.plain,
  comment: INK_TEXT.dim,
} as const;

// ---- Type ------------------------------------------------------------------------------------

/** Family names as registered by fonts.ts (bundled OFL fonts only). */
export const FONT = {
  /** Lato: headlines and UI. */
  sans: "'Kinema Lato', 'Lato', Helvetica, Arial, sans-serif",
  /** Space Mono: code, numbers and labels. */
  mono: "'Kinema Space Mono', 'Space Mono', ui-monospace, monospace",
  /** PT Serif italic: the one emphasised word of a headline. */
  serif: "'Kinema PT Serif', 'PT Serif', Georgia, serif",
} as const;

/**
 * Type scale in px. Headlines 140-220. Every on-screen size is at least 40 (the brief's gate).
 * Code is 40, not the storyboard's 34, because 34 breaks that gate (see FLAGSHIP-V2-GAPS.md).
 */
export const TYPE = {
  display: 220,
  headline: 200,
  title: 150,
  numeral: 300,
  body: 56,
  label: 44,
  code: 40,
  /** Lowest size allowed for any on-screen text in the film. */
  min: 40,
} as const;

export const WEIGHT = { regular: 400, bold: 700 } as const;

/** Line height for headline masks. Tight enough for display sizes, loose enough for descenders. */
export const LEADING = 1.02;

// ---- Motion ----------------------------------------------------------------------------------

/** CSS-style curves. Use with interpolate({ easing }) and with CSS `transition-timing-function`. */
export const EASE_CSS = {
  /** Entrances. */
  out: 'cubic-bezier(0,0,0.2,1)',
  /** Exits. */
  in: 'cubic-bezier(0.4,0,1,1)',
  /** Moves. */
  inOut: 'cubic-bezier(0.4,0,0.2,1)',
} as const;

/** The same three curves as functions for interpolate(). Evaluated in JS, so they are exact. */
export const EASE = {
  out: cubicBezier(0, 0, 0.2, 1),
  in: cubicBezier(0.4, 0, 1, 1),
  inOut: cubicBezier(0.4, 0, 0.2, 1),
} as const;

/**
 * Spring presets. Lightly damped: the overshoot of `punch` is about 4%, of `settle` about 2%,
 * which keeps every spring inside the brief's 6% limit. Pass as `config` to spring().
 */
export const SPRING = {
  /** A dot landing with a small overshoot (about 4%). */
  punch: { mass: 1, stiffness: 260, damping: 23 },
  /** A card or panel settling (about 2%). */
  settle: { mass: 1, stiffness: 170, damping: 24 },
  /** A text line or number entering (no visible overshoot). */
  text: { mass: 1, stiffness: 200, damping: 30 },
} as const;

/** Stagger spacing. Siblings are 3 to 6 frames apart; 4 is the default for characters. */
export const STAGGER = {
  chars: 4,
  siblings: 6,
  cards: 8,
} as const;

/** Secondary life: slow drifts, never a primary move. Units are px per second. */
export const DRIFT = {
  gridPxPerSec: 20,
  floatPx: 6,
  parallaxPx: 8,
} as const;

/** Camera: the stage pushes this much over a whole beat (2%), never more than the brief allows. */
export const PUSH = {
  beat: 0.02,
} as const;

// ---- Elevation -------------------------------------------------------------------------------

/**
 * The one soft card shadow. This is the only box-shadow in the film. Every card, panel and
 * code window that needs lift uses this exact value; do not add a second shadow style.
 */
export const CARD_SHADOW = '0 18px 40px rgba(17, 18, 20, 0.16), 0 2px 6px rgba(17, 18, 20, 0.10)';

/** Corner radii. One family, so cards and panels read as one system. */
export const RADIUS = {
  card: 28,
  panel: 24,
  tile: 56,
  pill: 999,
} as const;
