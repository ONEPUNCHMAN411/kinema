import { describe, expect, test } from 'bun:test';
import {
  generateTerrain,
  thermalErode,
  addMoonCraters,
  slopeMask,
  scatterRocks,
  terrainMesh,
  gerstnerSample,
  catenaryPoints,
  solarPosition,
  sharedWind,
} from '../src/three/index.ts';

describe('world building (Step 9: Workstream K, M4, P17, P21, S34)', () => {
  test('terrain generation, thermal erosion and Moon craters are deterministic', () => {
    const hf = generateTerrain({ cols: 32, rows: 32, sizeM: 100, heightM: 20, seed: 3 });
    const eroded = thermalErode(hf, 8, 0.5, 0.35);
    const moon = addMoonCraters(eroded, { count: 12, minRadiusM: 3, maxRadiusM: 15, seed: 7 });
    expect(moon.data.length).toBe(32 * 32);
    const moon2 = addMoonCraters(eroded, { count: 12, minRadiusM: 3, maxRadiusM: 15, seed: 7 });
    expect(moon.data[100]).toBe(moon2.data[100]);
    const mesh = terrainMesh(moon);
    expect(mesh.name).toBe('kinema-terrain');
  });

  test('slopeMask and scatterRocks filter steep slopes and follow power-law sizes', () => {
    const hf = generateTerrain({ cols: 32, rows: 32, sizeM: 80, heightM: 10, seed: 5 });
    const mask = slopeMask(hf);
    expect(mask.length).toBe(hf.data.length);
    const rocks = scatterRocks(hf, { count: 40, minSizeM: 0.2, maxSizeM: 3.0, maxSlope: 0.6, seed: 9 });
    expect(rocks.length).toBeGreaterThan(20);
    const smallCount = rocks.filter((r) => r.radius < 0.8).length;
    expect(smallCount).toBeGreaterThan(rocks.length / 2);
  });

  test('Gerstner waves, catenary cables, solar position and shared wind are physically sound', () => {
    const w = gerstnerSample(1, 2, 0.5, [{ dirX: 1, dirZ: 0.2, amplitude: 0.6, wavelength: 8, steepness: 0.6 }]);
    expect(Math.abs(w.dy)).toBeLessThanOrEqual(0.61);

    const cable = catenaryPoints([0, 10, 0], [10, 10, 0], 2.0, 16);
    expect(cable[0]!.y).toBeCloseTo(10, 5);
    expect(cable[16]!.y).toBeCloseTo(10, 5);
    expect(cable[8]!.y).toBeCloseTo(8, 5);

    // Equator at solar noon on equinox (~day 80, UTC 12 at lon 0): sun nearly overhead
    const noon = solarPosition(0, 0, 80, 12);
    expect(noon.elevationDeg).toBeGreaterThan(80);
    expect(noon.direction.y).toBeGreaterThan(0.95);

    const w1 = sharedWind([10, 2, 5], 1.5, [4, 0, 1], 2.0, 1);
    const w2 = sharedWind([10, 2, 5], 1.5, [4, 0, 1], 2.0, 1);
    expect(w1.equals(w2)).toBe(true);
  });
});
