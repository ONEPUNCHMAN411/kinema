import { describe, expect, test } from 'bun:test';
import { mergeCameraSamples } from '../src/render/motionManifest.ts';
import { dampedTrack } from '../src/three/damp.ts';

/** Peak |jerk| (third difference / dt^3) of a scalar path sampled at hz, ignoring the ends. */
function peakJerk(f: (t: number) => number, duration: number, hz: number, from = 0, to = Infinity): { peak: number; at: number } {
  const dt = 1 / hz;
  const p: number[] = [];
  for (let t = 0; t <= duration + 1e-9; t += dt) p.push(f(t));
  let peak = 0;
  let at = 0;
  for (let i = 3; i < p.length - 3; i++) {
    const j = Math.abs(p[i] - 3 * p[i - 1] + 3 * p[i - 2] - p[i - 3]) / dt ** 3;
    if (i * dt < from || i * dt > to) continue;
    if (j > peak) {
      peak = j;
      at = i * dt;
    }
  }
  return { peak, at };
}

// A path with an acceleration step at t = 1 (constant acceleration, then constant velocity):
// what a spline through camera keys leaves at every key.
const kinked = (t: number) => (t < 1 ? 0.5 * t * t : 0.5 + (t - 1));

describe('dampedTrack', () => {
  test('removes the jerk spike an acceleration step leaves at a key', () => {
    const before = peakJerk(kinked, 2, 60);
    const damped = dampedTrack((t) => [kinked(t)], 2, { sigma: () => 0.3 });
    // Around the key only: point reflection keeps the end velocities but mirrors the starting
    // acceleration, so the very first frames carry their own (smoothed) step.
    const after = peakJerk((t) => damped(t)[0], 2, 60, 0.6, 1.4);
    expect(before.at).toBeCloseTo(1, 1);
    // A Gaussian of sigma 0.3 s turns the unit step into a peak jerk of 1/(sigma*sqrt(2*pi)) = 1.33.
    expect(after.peak).toBeLessThan(before.peak / 15);
    expect(after.peak).toBeCloseTo(1 / (0.3 * Math.sqrt(2 * Math.PI)), 1);
  });

  test('keeps the shape: a smooth path is returned almost unchanged', () => {
    const wave = (t: number) => Math.sin(t);
    const damped = dampedTrack((t) => [wave(t)], 6, { sigma: () => 0.1 });
    for (const t of [1, 2.5, 4]) expect(Math.abs(damped(t)[0] - wave(t))).toBeLessThan(0.01);
  });

  test('keeps the velocity at the ends instead of easing in', () => {
    const line = (t: number) => [2 * t];
    const damped = dampedTrack(line, 3, { sigma: () => 0.5 });
    const v0 = (damped(0.05)[0] - damped(0)[0]) / 0.05;
    expect(v0).toBeCloseTo(2, 2);
    expect(damped(0)[0]).toBeCloseTo(0, 6);
    expect(damped(3)[0]).toBeCloseTo(6, 6);
  });

  test('is deterministic', () => {
    const a = dampedTrack((t) => [kinked(t), t], 2);
    const b = dampedTrack((t) => [kinked(t), t], 2);
    expect(a(1.234)).toEqual(b(1.234));
  });
});

describe('mergeCameraSamples', () => {
  test('omits the track when no frame reported a camera', () => {
    expect(mergeCameraSamples([{ frame: 0, camera: null }, { frame: 3, camera: null }])).toBeUndefined();
  });

  test('keeps the frames that reported one, in order', () => {
    const track = mergeCameraSamples([
      { frame: 0, camera: { eye: [0, 1, 2], look: [0, 1, -1], fov: 30 } },
      { frame: 3, camera: null },
      { frame: 6, camera: { eye: [0.1, 1, 2], look: [0.1, 1, -1], fov: 31 } },
    ]);
    expect(track).toEqual({ frames: [0, 6], eye: [[0, 1, 2], [0.1, 1, 2]], look: [[0, 1, -1], [0.1, 1, -1]], fov: [30, 31] });
  });
});
