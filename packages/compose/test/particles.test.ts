import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { curlNoise, formGrid, particlePoints, ParticleSystem, pointsFromImage, volumeLight } from '../src/three/particles.ts';

describe('particles (P9, P2)', () => {
  test('emission follows the rate, and the dead are removed', () => {
    const s = new ParticleSystem({ seed: 1, emitter: { kind: 'point', at: [0, 0, 0] }, rate: 100, life: 0.5, lifeJitter: 0 });
    expect(s.at(0.25).count).toBe(25);
    // At 2 s only the last 0.5 s of births are alive.
    const n = s.at(2).count;
    expect(n).toBeGreaterThanOrEqual(49);
    expect(n).toBeLessThanOrEqual(51);
  });

  test('scrubbing back gives exactly the same state as playing forward', () => {
    const spec = { seed: 'x', emitter: { kind: 'sphere' as const, at: [0, 0, 0] as [number, number, number], radius: 1 }, rate: 200, speed: 2, turbulence: { strength: 3, scale: 0.5 } };
    const a = new ParticleSystem(spec);
    a.at(1.5);
    const later = Array.from(a.at(0.7).pos.slice(0, 30));
    const b = new ParticleSystem(spec);
    expect(Array.from(b.at(0.7).pos.slice(0, 30))).toEqual(later);
  });

  test('gravity and drag: free fall matches the formula; drag reaches a terminal speed', () => {
    const fall = new ParticleSystem({ emitter: { kind: 'point', at: [0, 0, 0] }, burst: 1, speed: 0, gravity: [0, -9.81, 0], life: 10, step: 1 / 1000 });
    expect(fall.at(1).pos[1]!).toBeCloseTo(-9.81 / 2, 1);
    const dragged = new ParticleSystem({ emitter: { kind: 'point', at: [0, 0, 0] }, burst: 1, speed: 0, gravity: [0, -10, 0], drag: 2, life: 20 });
    const v1 = dragged.at(5).vel[1]!;
    const v2 = dragged.at(6).vel[1]!;
    expect(Math.abs(v2 - v1)).toBeLessThan(0.05);
    expect(Math.abs(v2)).toBeLessThan(6);
  });

  test('an attractor pulls particles in; a path makes them flow along it', () => {
    const pulled = new ParticleSystem({ seed: 2, emitter: { kind: 'box', min: [-5, -5, -5], max: [5, 5, 5] }, burst: 200, speed: 0, life: 10, attractors: [{ at: [0, 0, 0], strength: 4 }], drag: 1 });
    const dist = (st: ReturnType<ParticleSystem['at']>) => {
      let d = 0;
      for (let i = 0; i < st.count; i++) d += Math.hypot(st.pos[i * 3]!, st.pos[i * 3 + 1]!, st.pos[i * 3 + 2]!);
      return d / st.count;
    };
    const before = dist(pulled.at(0));
    expect(dist(pulled.at(2))).toBeLessThan(before * 0.6);
    const along = new ParticleSystem({ emitter: { kind: 'point', at: [0, 0, 0] }, burst: 1, speed: 0, life: 10, follow: { path: (u) => [u * 10, 0, 0], strength: 2, flow: 3 } });
    expect(along.at(1).pos[0]!).toBeGreaterThan(0.5);
  });

  test('curl noise swirls without a source or sink (divergence about zero)', () => {
    const e = 1e-3;
    let worst = 0;
    for (const [x, y, z] of [[0.3, 1.2, -0.7], [2.1, 0.4, 0.9], [-1.3, -0.2, 3.3]] as const) {
      const div = (curlNoise(x + e, y, z)[0] - curlNoise(x - e, y, z)[0] + curlNoise(x, y + e, z)[1] - curlNoise(x, y - e, z)[1] + curlNoise(x, y, z + e)[2] - curlNoise(x, y, z - e)[2]) / (2 * e);
      worst = Math.max(worst, Math.abs(div));
    }
    expect(worst).toBeLessThan(0.5);
  });

  test('a Form grid holds still; image points follow the bright pixels; trails remember positions', () => {
    const grid = formGrid(4, 3, 2, [3, 2, 1]);
    expect(grid.length).toBe(24);
    const still = new ParticleSystem({ emitter: { kind: 'points', points: grid }, still: true });
    expect(still.at(1).count).toBe(24);
    expect(Array.from(still.at(1).pos.slice(0, 3))).toEqual(grid[0]!.map((v) => Math.fround(v)));
    const img = new Uint8Array(8 * 8 * 4);
    for (let i = 0; i < 16; i++) img.set([255, 255, 255, 255], i * 4);
    expect(pointsFromImage(img, 8, 8, { step: 1 }).length).toBe(16);
    const t = new ParticleSystem({ emitter: { kind: 'point', at: [0, 0, 0] }, burst: 1, speed: 1, direction: [1, 0, 0], spread: 0, speedJitter: 0, trail: 4, life: 5 });
    const st = t.at(0.5);
    expect(st.trails![0]!).toBeGreaterThan(st.trails![3 * 3]!);
  });

  test('self-shadowing: the far side of a cloud from the light is darker', () => {
    const cloud = new ParticleSystem({ seed: 3, emitter: { kind: 'sphere', at: [0, 0, 0], radius: 1 }, burst: 4000, speed: 0, life: 10 });
    const st = cloud.at(0);
    const light = volumeLight(st, { lightDir: [1, 0, 0] });
    let near = 0, far = 0, nn = 0, nf = 0;
    for (let i = 0; i < st.count; i++) {
      if (st.pos[i * 3]! < -0.6) ((near += light[i]!), nn++);
      if (st.pos[i * 3]! > 0.6) ((far += light[i]!), nf++);
    }
    expect(near / nn).toBeGreaterThan((far / nf) * 2);
  });

  test('points update each frame with fades and light', () => {
    const s = new ParticleSystem({ emitter: { kind: 'sphere', at: [0, 0, 0], radius: 1 }, rate: 500, life: 1 });
    const p = particlePoints(s, { color: [0xffaa55, 0x332211], light: { lightDir: [0, -1, 0] } });
    const st = p.update(0.5);
    expect(p.points.geometry.drawRange.count).toBe(st.count);
    expect(p.points).toBeInstanceOf(THREE.Points);
  });
});
