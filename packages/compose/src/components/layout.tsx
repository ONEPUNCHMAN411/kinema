import type { CSSProperties, ReactNode } from 'react';

export interface FillProps {
  style?: CSSProperties;
  children?: ReactNode;
}

/** Absolutely positioned to the full composition, centring its children. */
export function Fill({ style, children }: FillProps) {
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        ...style,
      }}
    >
      {children}
    </div>
  );
}

export interface StackProps {
  direction?: 'row' | 'column';
  /** Space between children, in composition pixels. */
  gap?: number;
  /** Cross-axis alignment, as CSS align-items. */
  align?: CSSProperties['alignItems'];
  /** Main-axis distribution, as CSS justify-content. */
  justify?: CSSProperties['justifyContent'];
  style?: CSSProperties;
  children?: ReactNode;
}

/** A flex box with a fixed gap. Position it yourself, or nest it in a Fill. */
export function Stack({ direction = 'column', gap = 0, align = 'center', justify = 'flex-start', style, children }: StackProps) {
  return (
    <div
      style={{
        display: 'flex',
        flexDirection: direction,
        gap,
        alignItems: align,
        justifyContent: justify,
        ...style,
      }}
    >
      {children}
    </div>
  );
}
