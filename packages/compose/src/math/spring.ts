/**
 * `spring` — a closed-form damped harmonic oscillator, written from the physics:
 *
 *     m x'' + c x' + k x = 0,  x(0) = 0,  x'(0) = 0   (unit step response)
 *
 * With w0 = sqrt(k/m) and the damping ratio z = c / (2 sqrt(k m)) the analytic solutions
 * are the three classic cases: underdamped (z < 1), critically damped (z = 1) and
 * overdamped (z > 1). No numeric integration, no table lookup, no third-party source.
 */

import { KinemaComposeError } from '../errors.ts';

export interface SpringConfig {
  /** Viscous damping coefficient c. Default 10. */
  damping?: number;
  /** Spring constant k. Default 100. */
  stiffness?: number;
  /** Mass m. Default 1. */
  mass?: number;
}

export interface SpringOptions {
  /** Frame number, relative to the start of the spring. */
  frame: number;
  /** Frames per second; the spring is evaluated in real seconds. */
  fps: number;
  config?: SpringConfig;
  from?: number;
  to?: number;
  /** Rescale the oscillator so it settles at this many frames. */
  durationInFrames?: number;
  /** Never go past `to`. */
  overshootClamping?: boolean;
}

export interface ResolvedSpringConfig {
  damping: number;
  stiffness: number;
  mass: number;
  omega0: number;
  zeta: number;
  /** Seconds until the envelope stays within `epsilon` of the target. */
  settleSeconds: number;
}

const DEFAULT_CONFIG = { damping: 10, stiffness: 100, mass: 1 } as const;
/** Envelope bound considered "settled", in units of the total displacement. */
export const SETTLE_EPSILON = 1e-3;

export function resolveSpringConfig(config: SpringConfig = {}): ResolvedSpringConfig {
  const damping = config.damping ?? DEFAULT_CONFIG.damping;
  const stiffness = config.stiffness ?? DEFAULT_CONFIG.stiffness;
  const mass = config.mass ?? DEFAULT_CONFIG.mass;

  for (const [name, value] of [
    ['damping', damping],
    ['stiffness', stiffness],
    ['mass', mass],
  ] as const) {
    if (!Number.isFinite(value)) {
      throw new KinemaComposeError('BAD_ARGS', `spring ${name} must be a finite number`, {
        hint: 'check the config object passed to spring()',
      });
    }
  }
  if (mass <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `spring mass must be > 0, got ${mass}`, {
      hint: 'mass is kilograms; use a positive number',
    });
  }
  if (stiffness <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `spring stiffness must be > 0, got ${stiffness}`, {
      hint: 'stiffness is newtons per metre; use a positive number',
    });
  }
  if (damping < 0) {
    throw new KinemaComposeError('BAD_ARGS', `spring damping must be >= 0, got ${damping}`, {
      hint: 'damping 0 oscillates forever; raise it to settle',
    });
  }

  const omega0 = Math.sqrt(stiffness / mass);
  const zeta = damping / (2 * Math.sqrt(stiffness * mass));
  return {
    damping,
    stiffness,
    mass,
    omega0,
    zeta,
    settleSeconds: settleSeconds(omega0, zeta),
  };
}

/** Seconds for the displacement envelope to fall below {@link SETTLE_EPSILON}. */
function settleSeconds(omega0: number, zeta: number): number {
  const eps = SETTLE_EPSILON;
  if (zeta < 1) {
    // envelope(t) = e^(-z w0 t) / sqrt(1 - z^2)
    const amplitude = 1 / Math.sqrt(1 - zeta * zeta);
    return Math.log(amplitude / eps) / (zeta * omega0);
  }
  if (zeta === 1) {
    // envelope(t) = e^(-w0 t) (1 + w0 t): monotone decreasing, bisect it.
    let lo = 0;
    let hi = 10 / omega0 + 1;
    const envelope = (t: number) => Math.exp(-omega0 * t) * (1 + omega0 * t);
    while (envelope(hi) > eps) {
      hi *= 2;
      if (hi > 1e6) break;
    }
    for (let i = 0; i < 100; i++) {
      const mid = (lo + hi) / 2;
      if (envelope(mid) > eps) {
        lo = mid;
      } else {
        hi = mid;
      }
    }
    return (lo + hi) / 2;
  }
  // Overdamped: |x(t)| <= (r2 + |r1|) e^(r1 t) / (r2 - r1), dominated by the slow root.
  const root = Math.sqrt(zeta * zeta - 1);
  const r1 = -omega0 * (zeta - root);
  const r2 = -omega0 * (zeta + root);
  const bound = (r2 + Math.abs(r1)) / (r2 - r1);
  const t = Math.log(bound / eps) / Math.abs(r1);
  return Math.max(0, t);
}

/** The unit step response s(t): 0 at t=0, 1 as t -> infinity. */
function stepResponse(t: number, omega0: number, zeta: number): number {
  if (t <= 0) {
    return 0;
  }
  if (zeta < 1) {
    const omegaD = omega0 * Math.sqrt(1 - zeta * zeta);
    const decay = Math.exp(-zeta * omega0 * t);
    return 1 - decay * (Math.cos(omegaD * t) + ((zeta * omega0) / omegaD) * Math.sin(omegaD * t));
  }
  if (zeta === 1) {
    return 1 - Math.exp(-omega0 * t) * (1 + omega0 * t);
  }
  const root = Math.sqrt(zeta * zeta - 1);
  const r1 = -omega0 * (zeta - root);
  const r2 = -omega0 * (zeta + root);
  return 1 - (r2 * Math.exp(r1 * t) - r1 * Math.exp(r2 * t)) / (r2 - r1);
}

/**
 * Animate from `from` to `to` with a damped spring. Deterministic: the returned value
 * depends only on the arguments.
 */
export function spring(options: SpringOptions): number {
  const {
    frame,
    fps,
    config,
    from = 0,
    to = 1,
    durationInFrames,
    overshootClamping = false,
  } = options;

  if (!Number.isFinite(fps) || fps <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `spring fps must be > 0, got ${fps}`, {
      hint: 'read fps from useVideoConfig() instead of hard-coding it',
    });
  }
  if (!Number.isFinite(frame)) {
    throw new KinemaComposeError('BAD_ARGS', `spring frame must be finite, got ${frame}`, {
      hint: 'pass the frame from useFrame()',
    });
  }
  if (durationInFrames !== undefined && (!Number.isFinite(durationInFrames) || durationInFrames <= 0)) {
    throw new KinemaComposeError(
      'BAD_ARGS',
      `spring durationInFrames must be > 0, got ${durationInFrames}`,
      { hint: "omit durationInFrames to use the spring's natural settle time" },
    );
  }

  const resolved = resolveSpringConfig(config);
  if (frame <= 0) {
    return from;
  }
  if (durationInFrames !== undefined && frame >= durationInFrames) {
    // The requested duration is a contract: the spring lands exactly on the target.
    return to;
  }

  // Seconds of physical time. With durationInFrames the whole settle time is squeezed
  // into the requested frame count, so the shape is preserved and the end is exact.
  const seconds = durationInFrames === undefined
    ? frame / fps
    : (frame / durationInFrames) * resolved.settleSeconds;

  let s = stepResponse(seconds, resolved.omega0, resolved.zeta);
  if (overshootClamping) {
    s = to >= from ? Math.min(s, 1) : Math.max(s, 1);
  }
  return from + (to - from) * s;
}

/** How many frames this spring needs to settle at the given fps. */
export function measureSpring(config: SpringConfig = {}, fps = 30): number {
  if (!Number.isFinite(fps) || fps <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `measureSpring fps must be > 0, got ${fps}`, {
      hint: 'pass the composition fps',
    });
  }
  return Math.ceil(resolveSpringConfig(config).settleSeconds * fps);
}
