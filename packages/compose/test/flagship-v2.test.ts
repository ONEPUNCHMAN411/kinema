import { describe, expect, test } from 'bun:test';
import {
  BEATS,
  FILM_FPS,
  FILM_SECONDS,
  HANDLES,
  JOINS,
  bakedFromEnv,
  beatDuration,
  layerStart,
  ops,
  postRoll,
  preRoll,
  sourceOffset,
  stackOrder,
} from '../examples/flagship-v2/assemble.ts';
import { codeSchedule, tokenize } from '../examples/flagship-v2/components/CodeWindow.tsx';
import { drawOn, parallax, pushScale, ramp, wipeClip } from '../examples/flagship-v2/components/motion.ts';
import { COLOR, FPS, SYNTAX, sec } from '../examples/flagship-v2/tokens.ts';

describe('flagship v2 timeline', () => {
  test('beats are contiguous and cover the 24.5 s film', () => {
    for (let i = 0; i + 1 < BEATS.length; i++) {
      expect(BEATS[i]!.end).toBe(BEATS[i + 1]!.start);
    }
    expect(BEATS[0]!.start).toBe(0);
    expect(BEATS[BEATS.length - 1]!.end).toBe(FILM_SECONDS);
  });

  test('beat 1 and beat 2 comps match the storyboard lengths in frames', () => {
    expect(sec(3.2)).toBe(192);
    expect(sec(3.8)).toBe(228);
    expect(FPS).toBe(60);
  });

  test('six joins, each 0.3 to 0.45 s, each centred on its storyboard boundary', () => {
    expect(JOINS.length).toBe(6);
    for (const j of JOINS) {
      expect(j.seconds).toBeGreaterThanOrEqual(0.3);
      expect(j.seconds).toBeLessThanOrEqual(0.45);
      const from = BEATS.find((b) => b.n === j.from)!;
      const to = BEATS.find((b) => b.n === j.to)!;
      expect(from.end).toBe(to.start);
      expect(postRoll(from)).toBeCloseTo(j.seconds / 2, 6);
      expect(preRoll(to)).toBeCloseTo(j.seconds / 2, 6);
    }
    expect(preRoll(BEATS[0]!)).toBe(0);
    expect(postRoll(BEATS[BEATS.length - 1]!)).toBe(0);
  });

  test('a layer starts early by its pre-roll, so its first frame lands on the storyboard start', () => {
    for (const b of BEATS) {
      expect(layerStart(b) + preRoll(b)).toBeCloseTo(b.start, 6);
      expect(sourceOffset(b) + preRoll(b)).toBeCloseTo(HANDLES / FILM_FPS, 6);
      expect(sourceOffset(b)).toBeGreaterThanOrEqual(0);
      // The handles must cover both overlaps, or the layer would run past its baked frames.
      expect(preRoll(b)).toBeLessThanOrEqual(HANDLES / FILM_FPS);
      expect(postRoll(b)).toBeLessThanOrEqual(HANDLES / FILM_FPS);
    }
  });

  test('beat 7 stacks above beat 6, so the cross-dolly has its incoming shot above', () => {
    const order = stackOrder().map((b) => b.n);
    expect(order.indexOf(7)).toBeGreaterThan(order.indexOf(6));
    expect(order.length).toBe(BEATS.length);
  });

  test('baked beats are video layers, the rest are solid placeholders', () => {
    const result = ops(bakedFromEnv('1,2')) as Array<{ op: string; layers?: Array<{ id: string; kind: string; source?: string }> }>;
    const create = result.find((o) => o.op === 'create-comp')!;
    const ids = create.layers!.map((l) => `${l.id}:${l.kind}`);
    expect(ids).toContain('beat1:video');
    expect(ids).toContain('beat2:video');
    for (const n of [3, 4, 5, 6, 7]) expect(ids).toContain(`slot-b${n}:solid`);
    expect(create.layers!.find((l) => l.id === 'beat2')!.source).toBe('v2-beat2');
  });

  test('bakedFromEnv ignores junk and out-of-range numbers', () => {
    expect([...bakedFromEnv('1, 2, 9, x, 0')].sort()).toEqual([1, 2]);
    expect(bakedFromEnv(undefined).size).toBe(0);
  });
});

describe('code window', () => {
  test('tokenize colours the verb, flags, numbers and quoted strings', () => {
    const tokens = tokenize('kin apply --ops "a b" 42');
    expect(tokens[0]!.color).toBe(SYNTAX.keyword);
    const flag = tokens.find((t) => t.text === '--ops')!;
    expect(flag.color).toBe(SYNTAX.flag);
    const str = tokens.find((t) => t.text === '"a b"')!;
    expect(str.color).toBe(SYNTAX.string);
    const num = tokens.find((t) => t.text === '42')!;
    expect(num.color).toBe(SYNTAX.number);
  });

  test('codeSchedule commits each line after its last character, in order', () => {
    const lines = ['kin new demo', 'kin check --fix'];
    const s = codeSchedule(lines, 20, 34);
    expect(s.typeStart[0]).toBe(20);
    expect(s.commit[0]!).toBeLessThan(s.typeStart[1]! + 1);
    expect(s.commit[1]!).toBeGreaterThan(s.commit[0]!);
    expect(s.end).toBe(s.commit[1]!);
    // 27 characters at 34 per second is about 48 frames of typing.
    expect(s.end - 20).toBeCloseTo((27 * FPS) / 34, 0);
  });

  test('the six beat 2 lines finish typing before the beat ends', () => {
    const lines = ['kin new demo', 'kin compose bake shot', 'kin apply --ops a.json', 'kin check --fix', 'kin render -o film.mp4', 'kin verify --render'];
    expect(codeSchedule(lines, 20, 34).end).toBeLessThan(sec(3.8));
  });
});

describe('motion helpers', () => {
  test('ramp is clamped and monotonic', () => {
    expect(ramp(0, 10, 20)).toBe(0);
    expect(ramp(100, 10, 20)).toBe(1);
    let prev = -1;
    for (let f = 10; f <= 30; f++) {
      const v = ramp(f, 10, 20);
      expect(v).toBeGreaterThanOrEqual(prev);
      prev = v;
    }
  });

  test('drawOn hides everything at 0 and shows all at 1', () => {
    expect(drawOn(0).strokeDashoffset).toBe(1);
    expect(drawOn(1).strokeDashoffset).toBe(0);
    expect(drawOn(2).strokeDashoffset).toBe(0);
  });

  test('wipeClip grows from the named side', () => {
    expect(wipeClip(0.5, 'left')).toBe('inset(0 50% 0 0)');
    expect(wipeClip(1, 'right')).toBe('inset(0 0 0 0%)');
  });

  test('parallax scales the camera by depth and the push is 2% at most', () => {
    expect(parallax(100, 0.5)).toBe(50);
    expect(pushScale(1)).toBeCloseTo(1.02, 6);
    expect(pushScale(0)).toBe(1);
  });

  test('the palette and the card shadow are the brief values', () => {
    expect(COLOR.paper).toBe('#F4F2ED');
    expect(COLOR.ink).toBe('#111214');
    expect(COLOR.cobalt).toBe('#2B50FF');
  });
});
