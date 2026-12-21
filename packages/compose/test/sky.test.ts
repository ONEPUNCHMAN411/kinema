import { describe, expect, test } from 'bun:test';
import { airTransmittance, cloudNoise, skyLight, skyTables, sunDirection } from '../src/three/sky.ts';

describe('sky', () => {
  test('sunlight through a clear zenith matches the standard atmosphere', () => {
    const [r, g, b] = airTransmittance(6360, 1, 0, 0);
    // Rayleigh optical depth is scattering x 8 km: 0.046, 0.108, 0.265.
    expect(r).toBeCloseTo(Math.exp(-5.802e-3 * 8), 2); expect(g).toBeCloseTo(Math.exp(-13.558e-3 * 8), 2); expect(b).toBeCloseTo(Math.exp(-33.1e-3 * 8), 2);
    expect(airTransmittance(6360.001, -0.2)).toEqual([0, 0, 0]);
  });
  test('the lookup table agrees with direct integration', () => {
    const { transmittance } = skyTables(1, 1, [0.1, 0.1, 0.1]);
    airTransmittance(6360, 1).forEach((v, c) => expect(transmittance[c]!).toBeCloseTo(v, 3));
  });
  test('light is white at noon, red at sunset, blue after it', () => {
    const at = (elevation: number) => skyLight({ sun: { elevation } });
    const [noon, low, dusk] = [at(60), at(2), at(-4)];
    expect(noon.sun.b).toBeGreaterThan(0.75); expect(low.sun.b).toBeLessThan(0.15); expect(noon.sunIntensity).toBeGreaterThan(low.sunIntensity * 2);
    expect(noon.sky.b).toBeGreaterThan(noon.sky.r * 1.5); expect(dusk.sky.b).toBeGreaterThan(dusk.sky.g);
    expect(dusk.sunIntensity).toBeLessThan(1e-3); expect(noon.exposure).toBeLessThan(low.exposure); expect(low.exposure).toBeLessThan(dusk.exposure);
    // Sky light is roughly a tenth to a third of all light on a clear noon.
    const share = noon.skyIntensity / (noon.sunIntensity * Math.sin(Math.PI / 3)); expect(share).toBeGreaterThan(0.08); expect(share).toBeLessThan(0.35);
  });
  test('azimuth runs clockwise from north', () => {
    const e = sunDirection({ elevation: 0, azimuth: 90 }); expect(e.x).toBeCloseTo(1, 6); expect(sunDirection({ elevation: 0, azimuth: 0 }).z).toBeCloseTo(-1, 6);
  });
  test('cloud noise tiles and has contrast', () => {
    const { size, data } = cloudNoise(); let edge = 0; let inside = 0; let lo = 255; let hi = 0;
    const at = (x: number, y: number, z: number) => data[((z * size + y) * size + x) * 4]!;
    for (let y = 0; y < size; y++) for (let z = 0; z < size; z++) { edge += Math.abs(at(0, y, z) - at(size - 1, y, z)); inside += Math.abs(at(30, y, z) - at(31, y, z)); lo = Math.min(lo, at(9, y, z)); hi = Math.max(hi, at(9, y, z)); }
    expect(edge / inside).toBeLessThan(1.4); expect(hi - lo).toBeGreaterThan(80);
  });
});
