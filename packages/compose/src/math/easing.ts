/**
 * Original easing implementations. Every function maps [0,1] -> [0,1] with f(0)=0, f(1)=1.
 *
 * Nothing here is copied from another animation library: the polynomials, the
 * Newton+bisection Bezier solver and the elastic/bounce constructions are written from
 * the maths below.
 */

import { KinemaComposeError } from '../errors.ts';

export type EasingFunction = (t: number) => number;

const PI = Math.PI;
const HALF_PI = PI / 2;

export const linear: EasingFunction = (t) => t;

/* ---------------------------------------------------------------- polynomials */

export const easeInQuad: EasingFunction = (t) => t * t;
export const easeOutQuad: EasingFunction = (t) => t * (2 - t);
export const easeInOutQuad: EasingFunction = (t) =>
  t < 0.5 ? 2 * t * t : -1 + (4 - 2 * t) * t;

export const easeInCubic: EasingFunction = (t) => t * t * t;
export const easeOutCubic: EasingFunction = (t) => {
  const u = t - 1;
  return u * u * u + 1;
};
export const easeInOutCubic: EasingFunction = (t) =>
  t < 0.5 ? 4 * t * t * t : (t - 1) * (2 * t - 2) * (2 * t - 2) + 1;

export const easeInQuart: EasingFunction = (t) => t * t * t * t;
export const easeOutQuart: EasingFunction = (t) => {
  const u = t - 1;
  return 1 - u * u * u * u;
};
export const easeInOutQuart: EasingFunction = (t) =>
  t < 0.5 ? 8 * t * t * t * t : 1 - 8 * (t - 1) * (t - 1) * (t - 1) * (t - 1);

export const easeInQuint: EasingFunction = (t) => t ** 5;
export const easeOutQuint: EasingFunction = (t) => 1 - (1 - t) ** 5;
export const easeInOutQuint: EasingFunction = (t) =>
  t < 0.5 ? 16 * t ** 5 : 1 - 16 * (1 - t) ** 5;

/* ------------------------------------------------------------------- circular */

export const easeInSine: EasingFunction = (t) => 1 - Math.cos(t * HALF_PI);
export const easeOutSine: EasingFunction = (t) => Math.sin(t * HALF_PI);
export const easeInOutSine: EasingFunction = (t) => -(Math.cos(PI * t) - 1) / 2;

export const easeInCirc: EasingFunction = (t) => 1 - Math.sqrt(Math.max(0, 1 - t * t));
export const easeOutCirc: EasingFunction = (t) => {
  const u = t - 1;
  return Math.sqrt(Math.max(0, 1 - u * u));
};
export const easeInOutCirc: EasingFunction = (t) => {
  if (t < 0.5) {
    return (1 - Math.sqrt(Math.max(0, 1 - 4 * t * t))) / 2;
  }
  const u = 2 * t - 2;
  return (Math.sqrt(Math.max(0, 1 - u * u)) + 1) / 2;
};

export const easeInExpo: EasingFunction = (t) => (t === 0 ? 0 : 2 ** (10 * t - 10));
export const easeOutExpo: EasingFunction = (t) => (t === 1 ? 1 : 1 - 2 ** (-10 * t));
export const easeInOutExpo: EasingFunction = (t) => {
  if (t === 0 || t === 1) {
    return t;
  }
  return t < 0.5 ? 2 ** (20 * t - 10) / 2 : (2 - 2 ** (-20 * t + 10)) / 2;
};

/* ------------------------------------------------------------------- overshoot */

function easeInBack(t: number, s = 1.70158): number {
  return (s + 1) * t * t * t - s * t * t;
}
function easeOutBack(t: number, s = 1.70158): number {
  const u = t - 1;
  return 1 + (s + 1) * u * u * u + s * u * u;
}

export const easeInBackImpl: EasingFunction = (t) => easeInBack(t);
export const easeOutBackImpl: EasingFunction = (t) => easeOutBack(t);
export const easeInOutBack: EasingFunction = (t) => {
  const s = 1.70158 * 1.525;
  if (t < 0.5) {
    const u = 2 * t;
    return (u * u * ((s + 1) * u - s)) / 2;
  }
  const u = 2 * t - 2;
  return (u * u * ((s + 1) * u + s) + 2) / 2;
};

export const easeInElastic: EasingFunction = (t) => {
  if (t === 0 || t === 1) return t;
  const p = 0.3;
  return -(2 ** (10 * t - 10)) * Math.sin(((t * 10 - 10.75) * (2 * PI)) / p);
};

export const easeOutElastic: EasingFunction = (t) => {
  if (t === 0 || t === 1) return t;
  const p = 0.3;
  return 2 ** (-10 * t) * Math.sin(((t * 10 - 0.75) * (2 * PI)) / p) + 1;
};

export const easeInOutElastic: EasingFunction = (t) => {
  if (t === 0 || t === 1) return t;
  const p = 0.45;
  return t < 0.5
    ? -(2 ** (20 * t - 10) * Math.sin(((20 * t - 11.125) * (2 * PI)) / p)) / 2
    : (2 ** (-20 * t + 10) * Math.sin(((20 * t - 11.125) * (2 * PI)) / p)) / 2 + 1;
};

/* ---------------------------------------------------------------------- bounce */

const BOUNCE_N = 7.5625;
const BOUNCE_D = 2.75;

export const easeOutBounce: EasingFunction = (t) => {
  if (t < 1 / BOUNCE_D) {
    return BOUNCE_N * t * t;
  }
  if (t < 2 / BOUNCE_D) {
    const u = t - 1.5 / BOUNCE_D;
    return BOUNCE_N * u * u + 0.75;
  }
  if (t < 2.5 / BOUNCE_D) {
    const u = t - 2.25 / BOUNCE_D;
    return BOUNCE_N * u * u + 0.9375;
  }
  const u = t - 2.625 / BOUNCE_D;
  return BOUNCE_N * u * u + 0.984375;
};
export const easeInBounce: EasingFunction = (t) => 1 - easeOutBounce(1 - t);
export const easeInOutBounce: EasingFunction = (t) =>
  t < 0.5 ? (1 - easeOutBounce(1 - 2 * t)) / 2 : (1 + easeOutBounce(2 * t - 1)) / 2;

/* ----------------------------------------------------------------- cubic bezier */

/**
 * The cubic Bezier basis in power form: B(t) = ((a t + b) t + c) t
 * where c = 3 p1, b = 3 p2 - 6 p1, a = 1 - 3 p2 + 3 p1.
 */
function bezierAxis(t: number, p1: number, p2: number): number {
  const c = 3 * p1;
  const b = 3 * p2 - 6 * p1;
  const a = 1 - 3 * p2 + 3 * p1;
  return ((a * t + b) * t + c) * t;
}

/** Derivative of {@link bezierAxis}: 3a t^2 + 2b t + c. */
function bezierAxisSlope(t: number, p1: number, p2: number): number {
  const c = 3 * p1;
  const b = 3 * p2 - 6 * p1;
  const a = 1 - 3 * p2 + 3 * p1;
  return (3 * a * t + 2 * b) * t + c;
}

const NEWTON_ITERATIONS = 8;
const NEWTON_MIN_SLOPE = 1e-3;
const SUBDIVISION_PRECISION = 1e-9;
const SUBDIVISION_MAX_ITERATIONS = 64;

/** Solve x(u) = x for u, by Newton's method with a bisection fallback. */
function solveForU(x: number, x1: number, x2: number): number {
  // Seed with the straight line through the endpoints, then refine with Newton.
  let u = x;
  for (let i = 0; i < NEWTON_ITERATIONS; i++) {
    const slope = bezierAxisSlope(u, x1, x2);
    if (Math.abs(slope) < NEWTON_MIN_SLOPE) {
      break;
    }
    const current = bezierAxis(u, x1, x2) - x;
    u -= current / slope;
    if (u < 0 || u > 1) {
      break;
    }
    if (Math.abs(current) < SUBDIVISION_PRECISION) {
      return u;
    }
  }

  // Bisection on the monotone-in-x interval [lo, hi].
  let lo = 0;
  let hi = 1;
  u = x;
  let mid = u;
  for (let i = 0; i < SUBDIVISION_MAX_ITERATIONS; i++) {
    mid = (lo + hi) / 2;
    const value = bezierAxis(mid, x1, x2);
    if (Math.abs(value - x) < SUBDIVISION_PRECISION) {
      return mid;
    }
    if (value < x) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  return mid;
}

/**
 * A CSS-style cubic-bezier easing: control points (x1,y1) and (x2,y2) with the
 * endpoints pinned at (0,0) and (1,1). x is the input, y the eased output; x1/x2 must be
 * inside [0,1] for the curve to be a function of time.
 */
export function cubicBezier(x1: number, y1: number, x2: number, y2: number): EasingFunction {
  for (const [name, value] of [
    ['x1', x1],
    ['x2', x2],
  ] as const) {
    if (!Number.isFinite(value) || value < 0 || value > 1) {
      throw new KinemaComposeError(
        'BAD_ARGS',
        `cubicBezier ${name} must be a finite number in [0,1], got ${String(value)}`,
        { hint: 'CSS-style cubic-bezier curves need x control points inside [0,1]' },
      );
    }
  }
  if (!Number.isFinite(y1) || !Number.isFinite(y2)) {
    throw new KinemaComposeError('BAD_ARGS', 'cubicBezier y control points must be finite', {
      hint: 'y control points may leave [0,1] (that is how overshoot is expressed) but cannot be NaN',
    });
  }
  if (x1 === y1 && x2 === y2) {
    return linear;
  }
  return (t) => {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    return bezierAxis(solveForU(t, x1, x2), y1, y2);
  };
}

/** CSS named curves, same numbers browsers use. */
export const bezier = {
  ease: cubicBezier(0.25, 0.1, 0.25, 1),
  easeIn: cubicBezier(0.42, 0, 1, 1),
  easeOut: cubicBezier(0, 0, 0.58, 1),
  easeInOut: cubicBezier(0.42, 0, 0.58, 1),
};

export const Easing = {
  linear,
  easeInQuad,
  easeOutQuad,
  easeInOutQuad,
  easeInCubic,
  easeOutCubic,
  easeInOutCubic,
  easeInQuart,
  easeOutQuart,
  easeInOutQuart,
  easeInQuint,
  easeOutQuint,
  easeInOutQuint,
  easeInSine,
  easeOutSine,
  easeInOutSine,
  easeInCirc,
  easeOutCirc,
  easeInOutCirc,
  easeInExpo,
  easeOutExpo,
  easeInOutExpo,
  easeInBack: easeInBackImpl,
  easeOutBack: easeOutBackImpl,
  easeInOutBack,
  easeInElastic,
  easeOutElastic,
  easeInOutElastic,
  easeInBounce,
  easeOutBounce,
  easeInOutBounce,
  cubicBezier,
  bezier,
} as const;

export type EasingName = keyof typeof Easing;

/** Resolve `Easing.easeInOutCubic`, `"easeInOutCubic"`, or a custom function. */
export function resolveEasing(easing: EasingFunction | EasingName | undefined): EasingFunction {
  if (easing === undefined) {
    return linear;
  }
  if (typeof easing === 'function') {
    return easing;
  }
  const found = Easing[easing];
  if (typeof found !== 'function') {
    throw new KinemaComposeError('BAD_ARGS', `unknown easing "${String(easing)}"`, {
      hint: `use one of: ${Object.keys(Easing).join(', ')}`,
    });
  }
  return found as EasingFunction;
}
