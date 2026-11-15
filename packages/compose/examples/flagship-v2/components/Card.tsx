/**
 * Cards, the count-up numeral and the full-frame stage. The card is the only place the film's
 * one soft shadow (CARD_SHADOW in tokens.ts) is applied.
 */

import type { CSSProperties, ReactNode } from 'react';
import { useFrame, useTimeline } from '../../../src/index.ts';
import { CARD_SHADOW, COLOR, FONT, RADIUS, WEIGHT } from '../tokens.ts';
import { countValue, pushScale } from './motion.ts';

export interface CardProps {
  left: number;
  top: number;
  width: number;
  height: number;
  fill?: string;
  radius?: number;
  /** Set false for a flat card with no lift (for example a card on a flat card). */
  shadow?: boolean;
  style?: CSSProperties;
  children?: ReactNode;
}

/** A flat rounded card with the film's one soft shadow. Absolute position inside its parent. */
export function Card({ left, top, width, height, fill = COLOR.paper, radius = RADIUS.card, shadow = true, style, children }: CardProps) {
  return (
    <div
      style={{
        position: 'absolute',
        left,
        top,
        width,
        height,
        background: fill,
        borderRadius: radius,
        boxShadow: shadow ? CARD_SHADOW : 'none',
        overflow: 'hidden',
        ...style,
      }}
    >
      {children}
    </div>
  );
}

export interface CountUpProps {
  from?: number;
  to: number;
  /** Frame where the count starts (relative to the enclosing Sequence). */
  start: number;
  /** Frames the count takes (ease-out). */
  duration: number;
  /** Decimal places shown. */
  decimals?: number;
  fontSize: number;
  color?: string;
  left: number;
  top: number;
  /** Tabular Space Mono by default so digits do not jitter as they count. */
  family?: string;
  weight?: number;
}

/**
 * A count-up numeral. Digits are set in Space Mono by default: every digit has the same advance,
 * so the number does not shift as it changes. The count is a pure function of frame.
 */
export function CountUp({ from = 0, to, start, duration, decimals = 0, fontSize, color = COLOR.ink, left, top, family = FONT.mono, weight = WEIGHT.bold }: CountUpProps) {
  const frame = useFrame();
  const value = countValue(frame, start, duration, from, to);
  return (
    <div
      style={{
        position: 'absolute',
        left,
        top,
        fontFamily: family,
        fontWeight: weight,
        fontSize,
        lineHeight: 1,
        color,
        fontVariantNumeric: 'tabular-nums',
        whiteSpace: 'pre',
      }}
    >
      {value.toFixed(decimals)}
    </div>
  );
}

/**
 * The stage: a full-frame flat background plus a camera push over the whole beat. Every beat
 * wraps its content in one Stage, so the push is applied once and identically everywhere.
 */
export function Stage({ background, children }: { background: string; children: ReactNode }) {
  const { progress } = useTimeline();
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        background,
        overflow: 'hidden',
      }}
    >
      <div
        style={{
          position: 'absolute',
          inset: 0,
          transform: `scale(${pushScale(progress)})`,
          transformOrigin: '50% 50%',
        }}
      >
        {children}
      </div>
    </div>
  );
}
