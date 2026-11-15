/**
 * Extra always-moving layers used to keep quiet stretches alive (the "frames" motif of the film).
 * Both are pure functions of the frame passed in; positions are constant-velocity, so the motion
 * never eases to a stop. Added after the first full render showed seconds 1-3, 4-6 and 8-9 with
 * near-zero energy (see docs/FLAGSHIP-V2-GAPS.md G27).
 */

import type { ReactNode } from 'react';
import { FrameSvg } from './components/index.ts';
import { COLOR, FONT, HEIGHT, WEIGHT, WIDTH } from './tokens.ts';

export interface FrameRowProps {
  frame: number;
  /** Frame at which the row starts moving (it is off-screen right until then). */
  from: number;
  /** Top edge of the squares. */
  y: number;
  /** Square side in px. */
  size?: number;
  /** Gap between squares. */
  gap?: number;
  /** Squares in the row. */
  count?: number;
  /** Velocity in px per frame; negative moves left. */
  v: number;
  /** Frame number written in the first square. */
  firstNumber?: number;
  stroke: string;
  text: string;
  /** Index of the square drawn filled in cobalt (the "current frame"), or -1. */
  hot?: number;
  opacity?: number;
}

/** A row of numbered frame squares sliding across the stage at constant speed. */
export function FrameRow({ frame, from, y, size = 130, gap = 70, count = 9, v, firstNumber = 1, stroke, text, hot = -1, opacity = 1 }: FrameRowProps) {
  const pitch = size + gap;
  const start = v < 0 ? WIDTH + 60 : -(size + 60) - (count - 1) * pitch;
  const items: ReactNode[] = [];
  for (let i = 0; i < count; i += 1) {
    const x = start + i * pitch + v * Math.max(0, frame - from);
    if (x > WIDTH + 10 || x < -size - 10) continue;
    const isHot = i === hot;
    items.push(
      // Each numbered square is its own block: its label colour is tied to its own fill.
      <g key={i} data-block={`frame-row-${y}-cell-${i}`}>
        <rect x={x} y={y} width={size} height={size} rx={18} fill={isHot ? COLOR.cobalt : 'none'} stroke={isHot ? COLOR.cobalt : stroke} strokeWidth={4} />
        <text
          x={x + size / 2}
          y={y + size / 2 + 15}
          textAnchor="middle"
          fontFamily={FONT.mono}
          fontWeight={WEIGHT.bold}
          fontSize={44}
          fill={isHot ? COLOR.paper : text}
        >
          {String(firstNumber + i).padStart(2, '0')}
        </text>
      </g>,
    );
  }
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <g opacity={opacity}>{items}</g>
    </FrameSvg>
  );
}

export interface TickerProps {
  frame: number;
  /** Baseline y of the text. */
  y: number;
  color: string;
  /** Px per frame, negative moves left. */
  v: number;
  opacity?: number;
  /** Prefix for each token, e.g. "f". */
  prefix?: string;
}

/** A scrolling strip of frame counters in Space Mono: `f0412   f0413   ...`, 40 px, full width. */
export function Ticker({ frame, y, color, v, opacity = 0.55, prefix = 'f' }: TickerProps) {
  const pitch = 230;
  const shift = v * frame;
  const first = Math.floor(-shift / pitch) - 1;
  const items: ReactNode[] = [];
  for (let k = first; k * pitch + shift < WIDTH + pitch; k += 1) {
    const x = k * pitch + shift;
    if (x < -pitch) continue;
    items.push(
      <text key={k} x={x} y={y} fontFamily={FONT.mono} fontSize={40} fill={color}>
        {`${prefix}${String(k + 12).padStart(4, '0')}`}
      </text>,
    );
  }
  return (
    <FrameSvg width={WIDTH} height={HEIGHT}>
      <g opacity={opacity}>{items}</g>
    </FrameSvg>
  );
}
