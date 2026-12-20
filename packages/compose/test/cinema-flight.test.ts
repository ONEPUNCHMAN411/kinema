import { describe, expect, test } from 'bun:test';
import {
  focusPull,
  checkScreenDirection,
  checkColorScript,
  computeScopes,
  bakeFlightPath,
  formationMember,
  checkFlightToy,
} from '../src/three/index.ts';

describe('finishing & editorial (Step 12: N3, N4, M6, S46)', () => {
  test('focusPull eases focus distance and applies subtle breathing', () => {
    const start = focusPull(0, { fromM: 10, toM: 2, startSec: 0, durationSec: 2 });
    const mid = focusPull(1, { fromM: 10, toM: 2, startSec: 0, durationSec: 2 });
    const end = focusPull(2, { fromM: 10, toM: 2, startSec: 0, durationSec: 2 });
    expect(start.focusM).toBeCloseTo(10, 5);
    expect(mid.focusM).toBeCloseTo(6, 5);
    expect(end.focusM).toBeCloseTo(2, 5);
    expect(end.fovScale).toBeLessThan(start.fovScale);
  });

  test('checkScreenDirection flags undeclared reversals and allows declaredCross', () => {
    const bad = checkScreenDirection([
      { id: 'sh01', direction: 1 },
      { id: 'sh02', direction: -1 },
    ]);
    expect(bad.length).toBe(1);
    expect(bad[0]!.code).toBe('SCREEN-DIRECTION');
    const ok = checkScreenDirection([
      { id: 'sh01', direction: 1 },
      { id: 'sh02', direction: -1, declaredCross: true },
    ]);
    expect(ok.length).toBe(0);
  });

  test('checkColorScript flags flat sequence transitions and undeclared mid-sequence breaks', () => {
    const f = checkColorScript([
      { id: 's1', sequence: 'A', meanLuma: 0.2, hueDeg: 210 },
      { id: 's2', sequence: 'A', meanLuma: 0.22, hueDeg: 35 },
      { id: 's3', sequence: 'B', meanLuma: 0.23, hueDeg: 40 },
    ]);
    expect(f.length).toBe(2);
  });

  test('computeScopes reports histogram and exposure zones accurately', () => {
    const buf = new Uint8Array(4 * 4 * 4);
    for (let i = 0; i < 16; i++) {
      buf[i * 4] = 128; buf[i * 4 + 1] = 128; buf[i * 4 + 2] = 128; buf[i * 4 + 3] = 255;
    }
    const sc = computeScopes(buf, 4, 4);
    expect(sc.midtoneShare).toBeCloseTo(1.0, 5);
    expect(sc.clippedShare).toBe(0);
    expect(sc.meanLuma).toBeCloseTo(128 / 255, 3);
  });
});

describe('vehicle flight dynamics (Step 17: N2 + FLIGHT-TOY)', () => {
  test('fighter banks harder than capital ship on the same S-curve and passes FLIGHT-TOY', () => {
    const waypoints: [number, number, number][] = [
      [0, 0, 0],
      [0, 0, -40],
      [25, 2, -80],
      [-15, 0, -120],
      [0, 0, -160],
    ];
    const fighter = bakeFlightPath({ waypoints, durationSec: 6, fps: 30, shipClass: 'fighter' });
    const capital = bakeFlightPath({ waypoints, durationSec: 6, fps: 30, shipClass: 'capital' });
    const maxBank = (ps: typeof fighter) => Math.max(...ps.map((p) => Math.abs(p.bankRad)));
    expect(maxBank(fighter)).toBeGreaterThan(maxBank(capital) * 2);
    expect(checkFlightToy(fighter).length).toBe(0);
    expect(checkFlightToy(capital).length).toBe(0);

    const wingman = formationMember(fighter, [6, 0, 8], 6);
    expect(wingman.length).toBe(fighter.length);
    expect(wingman[20]!.position.distanceTo(fighter[20]!.position)).toBeGreaterThan(4);
  });
});
