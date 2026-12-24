import { describe, expect, test } from 'bun:test';
import { parseArgs, parseFrames } from '../src/cli/main.ts';
import { KinemaComposeError } from '../src/errors.ts';

describe('frame specs', () => {
  test('a-b is inclusive on both ends', () => {
    expect(parseFrames('3-6', 60)).toEqual([3, 4, 5, 6]);
  });
  test('a single number is one frame', () => {
    expect(parseFrames('7', 60)).toEqual([7]);
  });
  test('all covers the whole composition', () => {
    expect(parseFrames('all', 4)).toEqual([0, 1, 2, 3]);
  });
  test('/n keeps every nth frame', () => {
    expect(parseFrames('all/2', 5)).toEqual([0, 2, 4]);
    expect(parseFrames('3-9/3', 60)).toEqual([3, 6, 9]);
    expect(() => parseFrames('all/0', 60)).toThrow(KinemaComposeError);
  });
  test('an end past the length is FRAME_OUT_OF_RANGE', () => {
    try {
      parseFrames('0-60', 60);
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('FRAME_OUT_OF_RANGE');
    }
  });
  test('a reversed range is BAD_ARGS', () => {
    expect(() => parseFrames('9-2', 60)).toThrow(KinemaComposeError);
  });
  test('garbage is BAD_ARGS', () => {
    expect(() => parseFrames('1..3', 60)).toThrow(KinemaComposeError);
  });
});

describe('argument parsing', () => {
  test('positionals and --flag value pairs', () => {
    const { positional, flags } = parseArgs(['render', 'entry.tsx', '--comp', 'a', '--frames', '0-3']);
    expect(positional).toEqual(['render', 'entry.tsx']);
    expect(flags.get('comp')).toBe('a');
    expect(flags.get('frames')).toBe('0-3');
  });
  test('a flag without a value is BAD_ARGS', () => {
    expect(() => parseArgs(['render', '--comp'])).toThrow(KinemaComposeError);
  });
});
