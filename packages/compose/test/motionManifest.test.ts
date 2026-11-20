import { describe, expect, test } from 'bun:test';
import { mergeMotionSamples } from '../src/render/motionManifest.ts';
import type { MotionSample } from '../src/runtime/motion.ts';

function sample(id: string, x: number, opacity = 1): MotionSample {
  return {
    id,
    named: 'path',
    matrix: [1, 0, 0, 1, x, 0],
    opacity,
    box: { x: 0, y: 0, w: 100, h: 100 },
  };
}

describe('mergeMotionSamples', () => {
  test('keeps a track that moves and drops one that never does', () => {
    // `centre` is a wrapper pinned by translate(-50%, -50%): the page reports a transform every
    // frame, but it is the same transform, so it is not motion.
    const perFrame = [0, 3, 6].map((frame, i) => ({
      frame,
      samples: [sample('centre', 40), sample('push', 100 + i * 30)],
    }));

    const tracks = mergeMotionSamples(perFrame);

    expect(tracks.map((t) => t.id)).toEqual(['push']);
    expect(tracks[0].matrices.map((m) => m[4])).toEqual([100, 130, 160]);
  });

  test('keeps a track that only fades, and one that moves then holds', () => {
    const perFrame = [0, 3, 6].map((frame, i) => ({
      frame,
      samples: [
        sample('fade', 40, 0.2 * (i + 1)),
        sample('arrive', i < 2 ? i * 20 : 20),
      ],
    }));

    const ids = mergeMotionSamples(perFrame).map((t) => t.id);

    expect(ids).toEqual(['fade', 'arrive']);
  });
});
