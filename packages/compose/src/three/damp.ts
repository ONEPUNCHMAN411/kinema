/**
 * A damped camera rig for keyed paths.
 *
 * A spline through camera keys (Catmull-Rom or Barry-Goldman) has continuous velocity but a step in
 * acceleration at every key, and at a camera move's scale that step reads on screen as the camera
 * "hitting" each keyframe. `dampedTrack` samples any keyed path at `hz`, smooths it with a Gaussian
 * whose width may vary over time (narrow where a move must land on a beat), and point-reflects the
 * ends so the path keeps its velocity at the first and last frame instead of easing in.
 *
 * The result is a pure function of t, deterministic, and evaluated by linear interpolation between
 * samples; at 240 Hz the interpolation is invisible at 60 fps. CAMERA-JERK in `kin check` measures
 * the defect this removes (a jerk spike against its own neighbourhood).
 */

export interface DampOptions {
  /** Sample rate of the table. Default 240. */
  hz?: number;
  /** Gaussian sigma in seconds, as a function of time. Default 0.5 s everywhere. */
  sigma?: (t: number) => number;
}

export function dampedTrack(path: (t: number) => number[], duration: number, options: DampOptions = {}): (t: number) => number[] {
  const hz = options.hz ?? 240;
  const sigmaAt = options.sigma ?? (() => 0.5);
  const n = Math.max(2, Math.round(duration * hz) + 1);
  const raw = Array.from({ length: n }, (_, i) => path(i / hz));
  const width = raw[0].length;
  const at = (i: number): number[] => {
    if (i < 0) return raw[0].map((v, j) => 2 * v - raw[Math.min(-i, n - 1)][j]);
    if (i >= n) return raw[n - 1].map((v, j) => 2 * v - raw[Math.max(2 * (n - 1) - i, 0)][j]);
    return raw[i];
  };
  const table = raw.map((_, i) => {
    const s = Math.max(sigmaAt(i / hz), 1e-6) * hz;
    const r = Math.ceil(3 * s);
    const acc = new Array<number>(width).fill(0);
    let wsum = 0;
    for (let k = -r; k <= r; k++) {
      const w = Math.exp(-(k * k) / (2 * s * s));
      const v = at(i + k);
      for (let j = 0; j < width; j++) acc[j] += v[j] * w;
      wsum += w;
    }
    return acc.map((v) => v / wsum);
  });
  return (t: number) => {
    const x = Math.min(Math.max(t * hz, 0), n - 1);
    const i = Math.min(Math.floor(x), n - 2);
    const f = x - i;
    return table[i].map((a, j) => a + (table[i + 1][j] - a) * f);
  };
}
