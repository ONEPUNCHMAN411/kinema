/**
 * `interpolate` — piecewise mapping from an input number to an output number, with
 * per-side extrapolation. Pure: the same input always gives the same output.
 */

import { KinemaComposeError } from '../errors.ts';
import { resolveEasing, type EasingFunction, type EasingName } from './easing.ts';

export type ExtrapolateType = 'extend' | 'clamp' | 'identity' | 'wrap';

export interface InterpolateOptions {
  /** Applied to the normalised position inside the active segment. */
  easing?: EasingFunction | EasingName;
  extrapolateLeft?: ExtrapolateType;
  extrapolateRight?: ExtrapolateType;
}

function extrapolate(
  type: ExtrapolateType,
  input: number,
  inputRange: number[],
  outputRange: number[],
): number {
  const first = inputRange[0]!;
  const last = inputRange[inputRange.length - 1]!;
  const firstOut = outputRange[0]!;
  const lastOut = outputRange[outputRange.length - 1]!;

  switch (type) {
    case 'extend':
      break;
    case 'clamp':
      return input < first ? firstOut : lastOut;
    case 'identity':
      return input;
    case 'wrap': {
      const span = last - first;
      if (span <= 0) {
        return firstOut;
      }
      const wrapped = first + ((((input - first) % span) + span) % span);
      return interpolate(wrapped, inputRange, outputRange, { extrapolateLeft: 'clamp' });
    }
    default:
      throw new KinemaComposeError('BAD_ARGS', `unknown extrapolate mode "${String(type)}"`, {
        hint: 'use one of: extend, clamp, identity, wrap',
      });
  }

  // 'extend': continue the slope of the edge segment.
  if (input < first) {
    const inputSpan = inputRange[1]! - first;
    const outputSpan = outputRange[1]! - firstOut;
    if (inputSpan === 0) {
      return firstOut;
    }
    return firstOut + ((input - first) * outputSpan) / inputSpan;
  }
  const inputSpan = last - inputRange[inputRange.length - 2]!;
  const outputSpan = lastOut - outputRange[outputRange.length - 2]!;
  if (inputSpan === 0) {
    return lastOut;
  }
  return lastOut + ((input - last) * outputSpan) / inputSpan;
}

/**
 * Map `input` through the piecewise-linear curve described by `inputRange` and
 * `outputRange`. Both arrays must be the same length (>= 2) and `inputRange` must be
 * non-decreasing.
 */
export function interpolate(
  input: number,
  inputRange: number[],
  outputRange: number[],
  options: InterpolateOptions = {},
): number {
  if (inputRange.length !== outputRange.length) {
    throw new KinemaComposeError(
      'BAD_ARGS',
      `interpolate ranges must have equal length, got ${inputRange.length} input and ${outputRange.length} output`,
      { hint: 'pad both ranges to the same length, or split the mapping into two calls' },
    );
  }
  if (inputRange.length < 2) {
    throw new KinemaComposeError('BAD_ARGS', 'interpolate needs at least two points', {
      hint: 'pass inRange and outRange arrays of length >= 2',
    });
  }
  if (!Number.isFinite(input)) {
    throw new KinemaComposeError('BAD_ARGS', `interpolate input must be finite, got ${input}`, {
      hint: 'guard against NaN before interpolating; NaN would poison the whole style',
    });
  }

  const easing = resolveEasing(options.easing);
  const left = options.extrapolateLeft ?? 'extend';
  const right = options.extrapolateRight ?? 'extend';

  const first = inputRange[0]!;
  const last = inputRange[inputRange.length - 1]!;
  if (input < first) {
    return extrapolate(left, input, inputRange, outputRange);
  }
  if (input > last) {
    return extrapolate(right, input, inputRange, outputRange);
  }

  let segment = inputRange.length - 2;
  for (let i = 0; i < inputRange.length - 1; i++) {
    if (input <= inputRange[i + 1]!) {
      segment = i;
      break;
    }
  }

  const inStart = inputRange[segment];
  const inEnd = inputRange[segment + 1];
  const outStart = outputRange[segment];
  const outEnd = outputRange[segment + 1];
  const span = inEnd! - inStart!;
  const progress = span === 0 ? 1 : (input - inStart!) / span;
  return outStart! + (outEnd! - outStart!) * easing(progress);
}

/** Convenience: interpolate and round to the nearest integer (pixels, frame counts). */
export function interpolateRound(
  input: number,
  inputRange: number[],
  outputRange: number[],
  options: InterpolateOptions = {},
): number {
  return Math.round(interpolate(input, inputRange, outputRange, options));
}

/**
 * Normalised 0..1 progress of `frame` inside `[start, start + duration)`, clamped.
 * Shorthand for the most common single-segment interpolation.
 */
export function progress(
  frame: number,
  start: number,
  duration: number,
  easing?: EasingFunction | EasingName,
): number {
  if (duration <= 0) {
    return frame >= start ? 1 : 0;
  }
  return interpolate(frame, [start, start + duration], [0, 1], {
    easing,
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
}
