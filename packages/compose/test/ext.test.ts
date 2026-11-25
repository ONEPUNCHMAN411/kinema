import { afterEach, describe, expect, test } from 'bun:test';
import {
  EXT_API_VERSION,
  clearExtensions,
  defineExtension,
  getExtension,
  hashRandom,
  listExtensions,
  registerExtension,
} from '../src/ext/index.ts';
import twist from '../examples/ext-twist/index.ts';

afterEach(() => clearExtensions());

const wobble = () =>
  defineExtension({
    id: 'test.wobble',
    version: '0.1.0',
    api: EXT_API_VERSION,
    kind: 'animator',
    name: 'Wobble',
    params: { amount: { type: 'number', default: 1, min: 0, max: 2 } },
    run: (base, p, ctx) => base + (p.amount as number) * Math.sin(ctx.t * 2 * Math.PI),
  });

describe('extensions (R1)', () => {
  test('a valid definition resolves params with defaults and clamps', () => {
    const ext = wobble();
    expect(ext.resolve()).toEqual({ amount: 1 });
    expect(ext.resolve({ amount: 5 })).toEqual({ amount: 2 });
  });

  test('unknown params and bad ids are refused', () => {
    expect(() => wobble().resolve({ amplitude: 1 })).toThrow(/no param/);
    expect(() => defineExtension({ ...wobbleDef(), id: 'Wobble' })).toThrow(/reverse-domain/);
    expect(() => defineExtension({ ...wobbleDef(), version: '1' })).toThrow(/semver/);
    expect(() => defineExtension({ ...wobbleDef(), api: 2 as 1 })).toThrow(/API/);
  });

  test('the registry finds extensions by id and kind', () => {
    registerExtension(wobble());
    expect(getExtension('test.wobble', 'animator').name).toBe('Wobble');
    expect(() => getExtension('test.wobble', 'deformer')).toThrow(/is a animator/);
    expect(() => getExtension('test.none', 'animator')).toThrow(/no extension/);
    expect(listExtensions()).toEqual([{ id: 'test.wobble', version: '0.1.0', kind: 'animator', name: 'Wobble' }]);
  });

  test('two versions of one extension cannot both load', () => {
    registerExtension(wobble());
    expect(() => registerExtension({ ...wobble(), version: '0.2.0' })).toThrow(/already registered/);
  });

  test('hashRandom is deterministic and spread over [0, 1)', () => {
    expect(hashRandom(7, 3)).toBe(hashRandom(7, 3));
    expect(hashRandom(7, 3)).not.toBe(hashRandom(7, 4));
    let sum = 0;
    for (let i = 0; i < 10000; i++) {
      const v = hashRandom(1, i);
      expect(v >= 0 && v < 1).toBe(true);
      sum += v;
    }
    expect(Math.abs(sum / 10000 - 0.5)).toBeLessThan(0.02);
  });

  test('the sample twist deformer is pure and twists by angle per unit height', () => {
    const ext = registerExtension(twist);
    const p = ext.resolve({ degreesPerUnit: 90 });
    const pos = new Float32Array([1, 0, 0, 1, 1, 0]);
    const ctx = { t: 0, frame: 0, fps: 30, seed: 1 };
    ext.run(pos, p, ctx);
    expect(pos[0]).toBeCloseTo(1); // y = 0: untouched
    expect(pos[3]).toBeCloseTo(0, 5); // y = 1: rotated 90 degrees about Y
    expect(pos[5]).toBeCloseTo(-1, 5);
    const again = new Float32Array([1, 0, 0, 1, 1, 0]);
    ext.run(again, p, ctx);
    expect(Array.from(again)).toEqual(Array.from(pos));
  });
});

function wobbleDef() {
  return {
    id: 'test.wobble',
    version: '0.1.0',
    api: EXT_API_VERSION as typeof EXT_API_VERSION,
    kind: 'animator' as const,
    name: 'Wobble',
    params: {},
    run: (base: number) => base,
  };
}
