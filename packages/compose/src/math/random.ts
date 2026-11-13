/**
 * `random(seed)` — the only sanctioned randomness in a composition.
 *
 * `Math.random()` is banned by the purity lint because it makes frames irreproducible.
 * This module derives a number from a seed with a 64-bit FNV-1a hash followed by one
 * splitmix64 finaliser, both implemented here with BigInt so the result is identical on
 * every machine and every run of the same build.
 */

import { KinemaComposeError } from '../errors.ts';

const FNV_OFFSET_BASIS = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;
const MASK64 = 0xffffffffffffffffn;
const TWO_POW_53 = 9007199254740992; // 2^53, the float mantissa range

function hashSeed(seed: string): bigint {
  const bytes = new TextEncoder().encode(seed);
  let hash = FNV_OFFSET_BASIS;
  for (const byte of bytes) {
    hash = (hash ^ BigInt(byte)) & MASK64;
    hash = (hash * FNV_PRIME) & MASK64;
  }
  return hash;
}

function splitmix64(state: bigint): bigint {
  let z = (state + 0x9e3779b97f4a7c15n) & MASK64;
  z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & MASK64;
  z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & MASK64;
  return (z ^ (z >> 31n)) & MASK64;
}

function normaliseSeed(seed: string | number): string {
  if (typeof seed === 'number') {
    if (!Number.isFinite(seed)) {
      throw new KinemaComposeError('BAD_ARGS', `random seed must be finite, got ${seed}`, {
        hint: 'seeds are strings or finite numbers, for example "bubble-3" or 42',
      });
    }
    return `n:${seed}`;
  }
  if (typeof seed !== 'string') {
    throw new KinemaComposeError('BAD_ARGS', `random seed must be a string or number, got ${typeof seed}`, {
      hint: 'seeds are strings or finite numbers, for example "bubble-3" or 42',
    });
  }
  return `s:${seed}`;
}

/** A deterministic value in [0, 1) for the given seed. Same seed, same value, forever. */
export function random(seed: string | number): number {
  const hashed = splitmix64(hashSeed(normaliseSeed(seed)));
  // Keep the top 53 bits: the largest integer range a double represents exactly.
  return Number(hashed >> 11n) / TWO_POW_53;
}

/** A deterministic value in [min, max). */
export function randomBetween(seed: string | number, min: number, max: number): number {
  if (!Number.isFinite(min) || !Number.isFinite(max)) {
    throw new KinemaComposeError('BAD_ARGS', 'randomBetween bounds must be finite', {
      hint: 'pass numeric bounds, min first',
    });
  }
  return min + random(seed) * (max - min);
}

/** A deterministic integer in [min, max] (inclusive). */
export function randomInt(seed: string | number, min: number, max: number): number {
  if (!Number.isInteger(min) || !Number.isInteger(max) || max < min) {
    throw new KinemaComposeError(
      'BAD_ARGS',
      `randomInt needs integer bounds with min <= max, got ${min}..${max}`,
      { hint: 'pass integers, for example randomInt("i", 0, 5)' },
    );
  }
  return min + Math.floor(random(seed) * (max - min + 1));
}

/**
 * A stream of independent draws: `const r = createRandom("clouds"); r(); r();`.
 * Positional, so draw order is part of the seed.
 */
export function createRandom(seed: string | number): () => number {
  let state = hashSeed(normaliseSeed(seed));
  return () => {
    state = splitmix64(state);
    return Number(state >> 11n) / TWO_POW_53;
  };
}

/** Pick one entry from a list, deterministically. */
export function randomPick<T>(seed: string | number, items: readonly T[]): T {
  if (items.length === 0) {
    throw new KinemaComposeError('BAD_ARGS', 'randomPick needs a non-empty list', {
      hint: 'guard against empty arrays before picking',
    });
  }
  return items[randomInt(seed, 0, items.length - 1)]!;
}
