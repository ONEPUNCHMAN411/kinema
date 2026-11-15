/**
 * Depth and secondary-motion layers: a drifting dot grid, a parallax wrapper, colour-block
 * wipes and ghost copies for motion blur inside a comp. All positions are pure functions of
 * the frame passed in, so the same frame gives the same pixels.
 */

import type { ReactNode } from 'react';
import { DRIFT, FPS } from '../tokens.ts';
import { drift, parallax } from './motion.ts';

export interface DotGridProps {
  /** Unique id per grid on a page (SVG pattern ids are global). */
  id: string;
  width: number;
  height: number;
  spacing?: number;
  radius?: number;
  color: string;
  opacity?: number;
  /** Frame (relative) for the drift. */
  frame: number;
  /** Drift direction as unit-ish multipliers. Default: down and to the right. */
  dir?: [number, number];
  /** Speed in px per second. */
  pxPerSec?: number;
}

/**
 * A dot grid drifting at ~20 px/s. The pattern is offset by `drift(frame)` so the dots slide
 * continuously and the motion never resets. Use one per beat, faint, behind all content.
 */
export function DotGrid({ id, width, height, spacing = 48, radius = 2, color, opacity = 0.22, frame, dir = [1, 1], pxPerSec = DRIFT.gridPxPerSec }: DotGridProps) {
  const d = drift(frame, pxPerSec);
  const ox = (d * dir[0]) % spacing;
  const oy = (d * dir[1]) % spacing;
  return (
    <svg width={width} height={height} style={{ position: 'absolute', left: 0, top: 0 }} viewBox={`0 0 ${width} ${height}`}>
      <defs>
        <pattern id={id} x={ox} y={oy} width={spacing} height={spacing} patternUnits="userSpaceOnUse">
          <circle cx={spacing / 2} cy={spacing / 2} r={radius} fill={color} />
        </pattern>
      </defs>
      <rect x={-spacing} y={-spacing} width={width + spacing * 2} height={height + spacing * 2} fill={`url(#${id})`} opacity={opacity} />
    </svg>
  );
}

export interface ParallaxLayerProps {
  /** 0 = locked to the plate, 1 = moves exactly with the camera. Far layers use small values. */
  depth: number;
  /** Camera position in px along x and y at this frame. */
  camX?: number;
  camY?: number;
  children: ReactNode;
}

/** Wraps children so they move `camera * depth` px. The wrapper is absolute and full-frame. */
export function ParallaxLayer({ depth, camX = 0, camY = 0, children }: ParallaxLayerProps) {
  return (
    <div style={{ position: 'absolute', inset: 0, transform: `translate(${parallax(camX, depth)}px, ${parallax(camY, depth)}px)` }}>
      {children}
    </div>
  );
}

export interface WipeBlockProps {
  color: string;
  /** 0 hides the block, 1 shows all of it. Drive with wipeClip-style progress. */
  progress: number;
  direction?: 'left' | 'right' | 'up' | 'down';
  children?: ReactNode;
}

/** A solid colour block that wipes in. The wipe is a clip-path, so the block never leaves its box. */
export function WipeBlock({ color, progress, direction = 'left', children }: WipeBlockProps) {
  const hidden = (1 - Math.min(Math.max(progress, 0), 1)) * 100;
  const clip =
    direction === 'left'
      ? `inset(0 ${hidden}% 0 0)`
      : direction === 'right'
        ? `inset(0 0 0 ${hidden}%)`
        : direction === 'up'
          ? `inset(0 0 ${hidden}% 0)`
          : `inset(${hidden}% 0 0 0)`;
  return (
    <div style={{ position: 'absolute', inset: 0, background: color, clipPath: clip }}>{children}</div>
  );
}

export interface GhostsProps {
  /** Frames to look back. Each ghost is the child rendered at an earlier frame offset. */
  offsets: number[];
  /** Opacity of each ghost, aligned with offsets. */
  opacities: number[];
  children: (ghostFrameDelta: number, index: number) => ReactNode;
}

/**
 * Motion-blur ghosts inside a comp: the caller draws the same element at earlier frame offsets
 * with fading opacity. This is an echo of a fast move, not a Gaussian blur, and it is cheap.
 */
export function Ghosts({ offsets, opacities, children }: GhostsProps) {
  return (
    <>
      {offsets.map((delta, i) => (
        <g key={delta} opacity={opacities[i] ?? 0}>
          {children(delta, i)}
        </g>
      ))}
    </>
  );
}

/** Seconds of a frame offset, for labels that count time (timecode, ticks). */
export function timecode(frame: number): string {
  const total = Math.max(0, Math.floor(frame));
  const f = total % FPS;
  const s = Math.floor(total / FPS) % 60;
  const m = Math.floor(total / (FPS * 60));
  const pad = (n: number, w = 2) => String(n).padStart(w, '0');
  return `${pad(m)}:${pad(s)}:${pad(f)}`;
}
