/** `stagger` — frame offsets for a list of items that should start one after another. */

import { KinemaComposeError } from '../errors.ts';

export type StaggerFrom = 'start' | 'end' | 'center' | number;

export interface StaggerOptions {
  /** Frames between consecutive items. Default 1. */
  each?: number;
  /** Which item starts at offset 0. A number is an item index. Default 'start'. */
  from?: StaggerFrom;
}

/**
 * Returns `count` frame offsets. Feed each one into `interpolate(frame - offset, ...)`
 * or `spring({frame: frame - offset, ...})`.
 */
export function stagger(count: number, options: StaggerOptions = {}): number[] {
  if (!Number.isInteger(count) || count < 0) {
    throw new KinemaComposeError('BAD_ARGS', `stagger count must be a non-negative integer, got ${count}`, {
      hint: 'pass the number of items you are staggering',
    });
  }
  const { each = 1, from = 'start' } = options;
  if (!Number.isFinite(each)) {
    throw new KinemaComposeError('BAD_ARGS', `stagger each must be finite, got ${each}`, {
      hint: 'each is a frame count between items; negative values reverse the order',
    });
  }

  const anchor = resolveAnchor(count, from);
  const offsets: number[] = [];
  for (let i = 0; i < count; i++) {
    const distance = from === 'center' ? Math.round(i - anchor) : i - anchor;
    offsets.push(distance * each);
  }
  return offsets;
}

function resolveAnchor(count: number, from: StaggerFrom): number {
  if (typeof from === 'number') {
    if (!Number.isInteger(from) || from < 0 || from >= count) {
      throw new KinemaComposeError(
        'BAD_ARGS',
        `stagger from index ${from} is outside [0, ${count})`,
        { hint: 'anchor on an existing item index, or use start/end/center' },
      );
    }
    return from;
  }
  if (from === 'start') return 0;
  if (from === 'end') return Math.max(0, count - 1);
  if (from === 'center') return (count - 1) / 2;
  throw new KinemaComposeError('BAD_ARGS', `unknown stagger from "${String(from)}"`, {
    hint: 'use start, end, center, or an item index',
  });
}
