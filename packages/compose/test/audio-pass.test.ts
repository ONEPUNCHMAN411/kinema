import { describe, expect, test } from 'bun:test';
import { isAudioPass, store } from '../src/runtime/store.ts';

// Canvases draw nothing while the runtime walks every frame for <Audio> placements; a heavy 3D film
// otherwise renders its whole length inside one page call before the first frame is captured.
describe('isAudioPass', () => {
  test('is true only while placements are being collected', () => {
    // The store is shared across test files: start from a known state and put it back after.
    const before = store.audio;
    try {
      store.audio = null;
      expect(isAudioPass()).toBe(false);
      store.audio = new Map();
      expect(isAudioPass()).toBe(true);
      store.audio = null;
      expect(isAudioPass()).toBe(false);
    } finally {
      store.audio = before;
    }
  });
});
