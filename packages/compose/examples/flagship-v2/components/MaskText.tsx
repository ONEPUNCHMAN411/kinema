/**
 * Mask-line text reveal. Each line sits in an overflow-hidden mask; every character slides up
 * from below the mask edge with a per-character stagger (STAGGER.chars frames by default).
 * A line can mix segments, so one segment can be the serif-italic emphasis word in its own
 * colour. Pure function of frame: the same frame always draws the same glyph positions.
 */

import { useFrame } from '../../../src/index.ts';
import { COLOR, EASE, FONT, LEADING, STAGGER, WEIGHT } from '../tokens.ts';
import { ramp } from './motion.ts';

export interface Segment {
  text: string;
  /** Serif italic (PT Serif). Used for the one emphasised word of a headline. */
  serif?: boolean;
  color?: string;
}

/** A line is plain text or a list of segments. */
export type MaskLine = string | Segment[];

export interface MaskTextProps {
  lines: MaskLine[];
  /** Frame (relative to the enclosing Sequence or composition) where the first character starts. */
  start: number;
  /** Font size in px. Headlines 140-220, never below 40. */
  size: number;
  color?: string;
  /** Lato weight for sans segments. */
  weight?: number;
  /** Frames between characters. */
  stagger?: number;
  /** Frames each character takes to rise into place. */
  duration?: number;
  align?: 'left' | 'center' | 'right';
  /** Left and top of the block in px, inside the 90% safe box. */
  left: number;
  top: number;
  leading?: number;
  /** Maximum characters per line for layout only; text is never truncated. */
  width?: number;
}

/** The per-character slide: from 110% below its line box to 0. */
export function charRise(frame: number, start: number, duration: number): number {
  return 1 - ramp(frame, start, duration, EASE.out);
}

export function MaskText({
  lines,
  start,
  size,
  color = COLOR.ink,
  weight = WEIGHT.bold,
  stagger = STAGGER.chars,
  duration = 18,
  align = 'left',
  left,
  top,
  leading = LEADING,
  width,
}: MaskTextProps) {
  const frame = useFrame();
  let index = 0;
  return (
    <div
      style={{
        position: 'absolute',
        left,
        top,
        width,
        fontSize: size,
        lineHeight: leading,
        textAlign: align,
        whiteSpace: 'pre',
        color,
      }}
    >
      {lines.map((line, lineIndex) => {
        const segments: Segment[] = typeof line === 'string' ? [{ text: line }] : line;
        return (
          <div key={lineIndex} style={{ overflow: 'hidden', height: size * leading, paddingBottom: size * 0.04 }}>
            {segments.map((segment, segIndex) => {
              const family = segment.serif ? FONT.serif : FONT.sans;
              const fontStyle = segment.serif ? 'italic' : 'normal';
              const segWeight = segment.serif ? 400 : weight;
              return (
                <span
                  key={segIndex}
                  style={{
                    fontFamily: family,
                    fontStyle,
                    fontWeight: segWeight,
                    color: segment.color ?? color,
                  }}
                >
                  {Array.from(segment.text).map((ch, chIndex) => {
                    const charStart = start + index * stagger;
                    index += 1;
                    const rise = charRise(frame, charStart, duration);
                    return (
                      <span
                        key={chIndex}
                        style={{
                          display: 'inline-block',
                          transform: `translateY(${rise * 110}%)`,
                          whiteSpace: 'pre',
                        }}
                      >
                        {ch}
                      </span>
                    );
                  })}
                </span>
              );
            })}
          </div>
        );
      })}
    </div>
  );
}

/**
 * Total frames a MaskText block takes to finish, counting every character on every line. Use it
 * to time what follows (an underline, the next line) without hard-coding the count.
 */
export function maskTextSpan(lines: MaskLine[], stagger = STAGGER.chars, duration = 18): number {
  let chars = 0;
  for (const line of lines) {
    const segments: Segment[] = typeof line === 'string' ? [{ text: line }] : line;
    for (const segment of segments) chars += Array.from(segment.text).length;
  }
  return Math.max(0, chars - 1) * stagger + duration;
}
