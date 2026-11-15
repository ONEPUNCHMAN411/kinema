import { describe, expect, test } from 'bun:test';
import { compositionFrameFor } from '../src/render/renderer.ts';

const shown = (duration: number, handles: number) =>
  Array.from({ length: duration + 2 * handles }, (_, file) => compositionFrameFor(file, handles, duration));

describe('handles: which composition frame each file shows', () => {
  test('with no handles every file is its own composition frame', () => {
    expect(shown(5, 0)).toEqual([0, 1, 2, 3, 4]);
  });

  test('pre-roll holds the first frame, the body is one to one, post-roll holds the last frame', () => {
    expect(shown(10, 3)).toEqual([0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9, 9]);
  });

  test('a clip shorter than its handles still clamps into range', () => {
    expect(shown(2, 4)).toEqual([0, 0, 0, 0, 0, 1, 1, 1, 1, 1]);
  });

  test('the file range is exactly duration plus two handles, and each file maps inside the composition', () => {
    for (const [duration, handles] of [
      [1, 0],
      [6, 2],
      [60, 12],
    ] as const) {
      const files = shown(duration, handles);
      expect(files.length).toBe(duration + 2 * handles);
      for (const frame of files) {
        expect(frame).toBeGreaterThanOrEqual(0);
        expect(frame).toBeLessThanOrEqual(duration - 1);
      }
    }
  });
});
