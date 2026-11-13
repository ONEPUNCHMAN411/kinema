import { useId } from 'react';
import { useSequenceScope } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';
import { store } from '../runtime/store.ts';

export interface AudioProps {
  /** Path to a local audio file (absolute, or relative to the entry file). */
  src: string;
  /** Frame, relative to the enclosing Sequence, where playback begins. Default 0. */
  startFrom?: number;
  /** How many frames it plays. Default: until the enclosing Sequence ends. */
  durationInFrames?: number;
  /** A constant gain, or a function of the frame relative to the audio start. */
  volume?: number | ((localFrame: number) => number);
}

/**
 * Registers an audio placement for the manifest. It renders nothing. The renderer's audio
 * pass evaluates `volume` for every frame of the placement, so the curve is recorded in
 * the manifest instead of being left to the mixer.
 */
export function Audio({ src, startFrom = 0, durationInFrames, volume = 1 }: AudioProps) {
  const scope = useSequenceScope();
  const id = useId();
  if (typeof src !== 'string' || src.length === 0) {
    throw new KinemaComposeError('ASSET_NOT_FOUND', '<Audio> needs a src path', {
      hint: 'pass src="path/to/file.wav"',
    });
  }
  if (!Number.isFinite(startFrom) || startFrom < 0) {
    throw new KinemaComposeError('BAD_ARGS', `<Audio startFrom> must be >= 0, got ${startFrom}`, {
      hint: 'startFrom is a frame inside the enclosing Sequence',
    });
  }
  if (store.audio !== null) {
    const start = scope.offset + startFrom;
    const end = durationInFrames === undefined ? scope.end : Math.min(scope.end, start + durationInFrames);
    store.audio.set(id, { key: id, src, startFrame: start, endFrame: end, volume });
  }
  return null;
}
