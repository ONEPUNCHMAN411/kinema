import { describe, expect, test } from 'bun:test';
import { Plexus } from '../src/three/plexus.ts';
import { glitchBurst } from '../src/three/finish.ts';

describe('plexus', () => {
  test('lines join only close points, the level widens the web, and it repeats exactly', () => {
    const quiet = new Plexus({ count: 120, reach: 0.5, seed: 3 });
    const loud = new Plexus({ count: 120, reach: 0.5, seed: 3, level: () => 1 });
    expect(quiet.lastLines).toBeGreaterThan(0);
    expect(loud.lastLines).toBeGreaterThan(quiet.lastLines);
    const again = new Plexus({ count: 120, reach: 0.5, seed: 3 });
    again.update(1.7);
    quiet.update(1.7);
    expect(again.lastLines).toBe(quiet.lastLines);
    expect(Array.from(again.pointsAt(1.7))).toEqual(Array.from(quiet.pointsAt(1.7)));
  });
});

describe('glitch burst', () => {
  test('a burst is short and off outside its window', () => {
    expect(glitchBurst(0.99, 1)).toBe(0);
    expect(glitchBurst(1.36, 1)).toBe(0);
    const on = [1.01, 1.05, 1.1, 1.2].map((t) => glitchBurst(t, 1));
    expect(on.some((v) => v > 0.3)).toBe(true);
    expect(on.every((v) => v >= 0 && v <= 0.8)).toBe(true);
  });
});
