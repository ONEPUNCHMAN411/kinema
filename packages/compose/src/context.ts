/**
 * React contexts that carry the timeline. Frame and fps come from here and nowhere else:
 * there is no wall clock in this package, so the same frame always renders the same pixels.
 */

import { createContext, useContext } from 'react';
import { KinemaComposeError } from './errors.ts';

export interface VideoConfig {
  id: string;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
}

/** The frame the enclosing Sequence (or Composition) is at, relative to its own start. */
export const FrameContext = createContext<number | null>(null);

export const VideoConfigContext = createContext<VideoConfig | null>(null);

/**
 * Where the enclosing Sequence starts on the composition timeline (`offset`) and where it
 * ends, exclusive (`end`), both in absolute composition frames. Used by Audio to place
 * itself on the absolute timeline.
 */
export interface SequenceScope {
  offset: number;
  end: number;
}

export const SequenceContext = createContext<SequenceScope | null>(null);

/** The current frame, relative to the nearest enclosing Sequence (or the composition). */
export function useFrame(): number {
  const frame = useContext(FrameContext);
  if (frame === null) {
    throw new KinemaComposeError('BAD_ARGS', 'useFrame() was called outside a <Composition> or <Sequence>', {
      hint: 'render the component inside the component prop of a <Composition>, or inside a <Sequence>',
    });
  }
  return frame;
}

/** Frame rate, size and length of the composition this component is rendering. */
export function useVideoConfig(): VideoConfig {
  const config = useContext(VideoConfigContext);
  if (config === null) {
    throw new KinemaComposeError('BAD_ARGS', 'useVideoConfig() was called outside a <Composition>', {
      hint: 'render the component inside the component prop of a <Composition>',
    });
  }
  return config;
}

/** Internal: the absolute timeline scope of the nearest Sequence or Composition. */
export function useSequenceScope(): SequenceScope {
  const scope = useContext(SequenceContext);
  if (scope === null) {
    throw new KinemaComposeError('BAD_ARGS', 'this hook was called outside a <Composition>', {
      hint: 'render the component inside the component prop of a <Composition>',
    });
  }
  return scope;
}

/**
 * The timeline as one value: `frame` is relative to the nearest Sequence (like useFrame),
 * `durationInFrames` is the whole composition, `progress` runs 0..1 from its first frame to
 * its last (0 for a one-frame composition), and `seconds` is `frame / fps`.
 */
export interface TimelineInfo {
  frame: number;
  fps: number;
  durationInFrames: number;
  progress: number;
  seconds: number;
}

export function useTimeline(): TimelineInfo {
  const frame = useFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const last = durationInFrames - 1;
  const progress = last > 0 ? Math.min(1, Math.max(0, frame / last)) : 0;
  return { frame, fps, durationInFrames, progress, seconds: frame / fps };
}
