import { describe, expect, test } from 'bun:test';
import { remapTime, speedAt } from '../src/components/TimeRemap.tsx';
import {
  FINISH_DEFAULTS,
  beatEnvelope,
  beatShake,
  beatsFromHear,
  breathFactor,
  gateWeaveOffset,
  identityLut,
  kelvinToRgb,
  parseCubeLut,
  resolveFinish,
  sampleLut,
  whiteBalanceGains,
} from '../src/three/finish.ts';

describe('finish helpers (B)', () => {
  test('neutral white balance is exactly 1, warm light is cooled and cool light warmed', () => {
    expect(whiteBalanceGains(6500, 0)).toEqual([1, 1, 1]);
    const tungsten = whiteBalanceGains(3200);
    expect(tungsten[2]).toBeGreaterThan(tungsten[0]); // a 3200 K scene gets more blue
    const shade = whiteBalanceGains(9000);
    expect(shade[0]).toBeGreaterThan(shade[2]);
    const lum = (g: number[]) => 0.2126 * g[0]! + 0.7152 * g[1]! + 0.0722 * g[2]!;
    expect(lum(tungsten)).toBeCloseTo(1, 6);
    expect(kelvinToRgb(1900)[0]).toBe(1); // candle light is red-dominant
  });

  test('defaults keep every new effect off', () => {
    const d = resolveFinish();
    expect(d).toEqual(FINISH_DEFAULTS);
    expect([d.halation, d.godRays, d.flares, d.localExposure, d.gateWeave, d.breath, d.ev]).toEqual([0, 0, 0, 0, 0, 0, 0]);
    expect(resolveFinish({ halation: 0.1 }, undefined, { grain: 0 }).halation).toBe(0.1);
  });

  test('weave and breath are deterministic and off at zero', () => {
    expect(gateWeaveOffset(10, 0)).toEqual([0, 0]);
    expect(gateWeaveOffset(10, 1, 3)).toEqual(gateWeaveOffset(10, 1, 3));
    const w = gateWeaveOffset(10, 1);
    expect(Math.abs(w[1])).toBeLessThanOrEqual(1);
    expect(breathFactor(5, 0)).toBe(1);
    const b = breathFactor(5, 0.02);
    expect(Math.abs(b - 1)).toBeLessThanOrEqual(0.02);
  });

  test('beats: read from kin audio hear, envelope jumps and decays, shake follows', () => {
    expect(beatsFromHear({ onsets: [1.5, { t: 0.5 }, { time: 1 }] })).toEqual([0.5, 1, 1.5]);
    const beats = [1, 2];
    expect(beatEnvelope(1, beats)).toBeCloseTo(1, 5);
    expect(beatEnvelope(1.5, beats)).toBeLessThan(0.2);
    expect(beatEnvelope(0.5, beats)).toBe(0);
    expect(beatShake(0.5, beats, 3)).toEqual([0, 0]);
    const s = beatShake(1.0, beats, 3);
    expect(Math.hypot(s[0], s[1])).toBeCloseTo(3, 5);
  });

  test('a .cube LUT parses and the identity LUT is the identity', () => {
    const cube = ['TITLE "id"', 'LUT_3D_SIZE 2', '0 0 0', '1 0 0', '0 1 0', '1 1 0', '0 0 1', '1 0 1', '0 1 1', '1 1 1'].join('\n');
    const lut = parseCubeLut(cube);
    expect(lut.size).toBe(2);
    const c: [number, number, number] = [0.25, 0.5, 0.75];
    sampleLut(lut, c).forEach((v, i) => expect(v).toBeCloseTo(c[i]!, 6));
    sampleLut(identityLut(17), c).forEach((v, i) => expect(v).toBeCloseTo(c[i]!, 6));
    expect(() => parseCubeLut('LUT_3D_SIZE 2\n0 0 0')).toThrow(/expected 8/);
    expect(() => parseCubeLut('LUT_1D_SIZE 4')).toThrow(/1D/);
  });
});

describe('speed ramps (B7)', () => {
  test('no keys plays at speed 1', () => {
    expect(remapTime(30, [])).toBe(30);
  });

  test('a cut to quarter speed at frame 30', () => {
    const keys = [{ at: 30, speed: 0.25 }];
    expect(speedAt(10, keys)).toBe(1);
    expect(speedAt(40, keys)).toBe(0.25);
    expect(remapTime(30, keys)).toBeCloseTo(30, 1);
    expect(remapTime(70, keys)).toBeCloseTo(40, 1); // 30 + 40 * 0.25
  });

  test('an eased ramp blends smoothly and back to normal', () => {
    const keys = [
      { at: 30, speed: 0.25, ease: 10 },
      { at: 60, speed: 1, ease: 10 },
    ];
    expect(speedAt(20, keys)).toBe(1);
    expect(speedAt(25, keys)).toBeCloseTo(0.625, 6); // halfway through the ease
    expect(speedAt(40, keys)).toBe(0.25);
    expect(speedAt(70, keys)).toBe(1);
    // Monotone: the source frame never goes backwards.
    let prev = -1;
    for (let f = 0; f <= 90; f++) {
      const t = remapTime(f, keys);
      expect(t).toBeGreaterThan(prev);
      prev = t;
    }
  });

  test('zero or negative speeds are refused', () => {
    expect(() => speedAt(1, [{ at: 0, speed: 0 }])).toThrow(/> 0/);
  });
});

import { ev100, focalFromFov, fovFromFocal, lensFromPhysical, usedSensorHeight } from '../src/three/physicalCamera.ts';

describe('physical camera (S1)', () => {
  test('a 50 mm lens on full frame has the textbook field of view', () => {
    expect(fovFromFocal(50, 24)).toBeCloseTo(26.99, 1); // vertical, 24 mm tall gate
    expect(fovFromFocal(50, 36)).toBeCloseTo(39.6, 1); // horizontal
    expect(focalFromFov(fovFromFocal(35))).toBeCloseTo(35, 9);
    expect(usedSensorHeight({ focalMm: 35 }, 16 / 9)).toBeCloseTo(20.25, 9);
  });
  test('the lens aperture follows the f-number', () => {
    expect(lensFromPhysical({ focalMm: 50, fStop: 2 }).aperture).toBeCloseTo(0.0125, 9);
    expect(lensFromPhysical({ focalMm: 50, fStop: 2, unitsPerMetre: 100, focusM: 3 })).toEqual({ aperture: 1.25, focus: 300 });
  });
  test('EV100: f/1, 1 s, ISO 100 is 0; doubling ISO lowers it one stop', () => {
    expect(ev100(1, 1, 100)).toBeCloseTo(0, 9);
    expect(ev100(16, 1 / 100, 100)).toBeCloseTo(Math.log2(25600), 9);
    expect(ev100(8, 1 / 50, 200)).toBeCloseTo(ev100(8, 1 / 50, 100) - 1, 9);
  });
});

import { recordedShake, shakeNames } from '../src/three/cameraShake.ts';

describe('recorded camera shake (P3)', () => {
  test('nine CC0 recordings, small zero-mean motion, deterministic', () => {
    expect(shakeNames().length).toBe(9);
    const a = recordedShake('handycam_run', 1.234);
    expect(recordedShake('handycam_run', 1.234)).toEqual(a);
    for (const v of [...a.position, ...a.rotation]) expect(Math.abs(v)).toBeLessThan(1);
    expect(() => recordedShake('nope', 0)).toThrow(/unknown shake/);
    const half = recordedShake('handycam_run', 1.234, { amount: 0.5 });
    expect(half.rotation[0]).toBeCloseTo(a.rotation[0] * 0.5, 9);
  });
});
