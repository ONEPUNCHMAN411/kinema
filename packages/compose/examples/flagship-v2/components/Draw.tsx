/**
 * SVG draw-on helpers. `DrawPath` strokes a path from nothing to all of it as `progress` goes
 * 0 to 1. `Connector` is a straight cobalt line between two points that draws on. Both use
 * `pathLength={1}` and a dash offset, so no length measurement is needed and the result is exact.
 */

import type { CSSProperties, ReactNode } from 'react';
import { COLOR } from '../tokens.ts';
import { drawOn } from './motion.ts';

export interface DrawPathProps {
  d: string;
  /** 0 draws nothing, 1 draws the whole path. */
  progress: number;
  stroke?: string;
  width?: number;
  fill?: string;
  linecap?: 'butt' | 'round' | 'square';
  linejoin?: 'miter' | 'round' | 'bevel';
  opacity?: number;
}

export function DrawPath({ d, progress, stroke = COLOR.cobalt, width = 8, fill = 'none', linecap = 'round', linejoin = 'round', opacity = 1 }: DrawPathProps) {
  // At zero progress the dash pattern still leaves a round-capped dot at the path start or end.
  // Draw nothing instead, so an undrawn path is truly absent.
  if (progress <= 0) return null;
  return (
    <path
      d={d}
      pathLength={1}
      fill={fill}
      stroke={stroke}
      strokeWidth={width}
      strokeLinecap={linecap}
      strokeLinejoin={linejoin}
      opacity={opacity}
      {...drawOn(progress)}
    />
  );
}

export interface ConnectorProps {
  from: [number, number];
  to: [number, number];
  progress: number;
  color?: string;
  width?: number;
}

/** A straight line from `from` to `to` that draws on. Rendered inside a full-frame SVG layer. */
export function Connector({ from, to, progress, color = COLOR.cobalt, width = 3 }: ConnectorProps) {
  const d = `M ${from[0]} ${from[1]} L ${to[0]} ${to[1]}`;
  return <DrawPath d={d} progress={progress} stroke={color} width={width} />;
}

/** A full-frame SVG layer with the frame's pixel size. Children draw in frame coordinates. */
export function FrameSvg({ width, height, style, children }: { width: number; height: number; style?: CSSProperties; children: ReactNode }) {
  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      style={{ position: 'absolute', left: 0, top: 0, overflow: 'visible', ...style }}
    >
      {children}
    </svg>
  );
}
