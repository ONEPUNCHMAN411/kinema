/**
 * Motion blur helpers for <ThreeCanvas>: a shutter of `degrees` is sampled at `samples` times
 * across the frame, and the sub-frames are averaged. Pure functions, no clock, no randomness.
 */

/**
 * Sub-frame times for a frame. A 180 degree shutter spans half a frame, centred on the frame:
 * sample i sits at the midpoint of its slice, so the samples are symmetric about `frame`.
 */
export function subframeTimes(frame: number, degrees: number, samples: number): number[] {
  const n = Math.max(1, Math.floor(samples));
  const span = degrees / 360;
  const out: number[] = [];
  for (let i = 0; i < n; i += 1) out.push(frame + ((i + 0.5) / n - 0.5) * span);
  return out;
}

/** Adds one sub-frame's bytes into a float accumulator. */
export function accumulateSubframe(acc: Float32Array, src: Uint8Array): void {
  for (let i = 0; i < acc.length; i += 1) acc[i] = acc[i]! + src[i]!;
}

/** Writes the mean of `count` accumulated sub-frames into 8-bit output, rounding half up. */
export function resolveAverage(acc: Float32Array, count: number, out: Uint8Array): void {
  const inv = 1 / Math.max(1, count);
  for (let i = 0; i < acc.length; i += 1) {
    out[i] = Math.min(255, Math.floor(acc[i]! * inv + 0.5));
  }
}

const GOLDEN_ANGLE = Math.PI * (3 - Math.sqrt(5));

/**
 * Lens offsets for depth of field: `samples` points on a disc of radius `aperture` (world units),
 * in the camera plane. A golden-angle spiral (Vogel) gives an even spread with no randomness. The
 * points come in opposite pairs, so the set is centrally symmetric and its mean is exactly zero;
 * an odd count adds the centre. Aperture 0 gives every sample at the centre.
 */
export function apertureOffsets(samples: number, aperture: number): Array<[number, number]> {
  const n = Math.max(1, Math.floor(samples));
  if (!(aperture > 0)) return Array.from({ length: n }, () => [0, 0] as [number, number]);
  const pairs = Math.floor(n / 2);
  const out: Array<[number, number]> = [];
  for (let k = 0; k < pairs; k += 1) {
    const r = aperture * Math.sqrt((k + 0.5) / pairs);
    const t = k * GOLDEN_ANGLE;
    const x = r * Math.cos(t);
    const y = r * Math.sin(t);
    out.push([x, y], [-x, -y]);
  }
  if (n % 2 === 1) out.push([0, 0]);
  return out;
}
