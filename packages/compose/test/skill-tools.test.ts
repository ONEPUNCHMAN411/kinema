import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { applyIes, goboTexture, iesAt, parseIes, polygonArea, ringAlpha, ringMaskCss, shatter, voronoiCells } from '../src/three/skillTools.ts';
import { shakeEnvelope } from '../src/three/cameraShake.ts';

const IES = `IESNA:LM-63-2002
[TEST] kinema test fixture
TILT=NONE
1 1000 1 5 1 1 2 0 0 0
1 1 50
0 15 30 45 60
0
1000 900 500 100 0
`;

describe('skill tools', () => {
  test('ring matte: on in the ring, off in the hole and outside; inverted swaps them', () => {
    const o = { cx: 0.5, cy: 0.5, inner: 0.2, outer: 0.3, feather: 0.01 };
    expect(ringAlpha(100, 50, 200, 100, o)).toBe(0);
    expect(ringAlpha(100 + 25, 50, 200, 100, o)).toBe(1);
    expect(ringAlpha(195, 50, 200, 100, o)).toBe(0);
    expect(ringAlpha(100, 50, 200, 100, { ...o, invert: true })).toBe(1);
    expect(ringMaskCss(200, 100, o)).toContain('radial-gradient(circle at 50% 50%');
  });

  test('voronoi shards tile the plane exactly, and the same seed gives the same shards', () => {
    const cells = voronoiCells(4, 3, 40, 7);
    const area = cells.reduce((s, c) => s + polygonArea(c), 0);
    expect(area).toBeCloseTo(12, 6);
    expect(voronoiCells(4, 3, 40, 7)).toEqual(cells);
  });

  test('shatter: shards hold still before the impact and fly apart after it', () => {
    const tex = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1);
    const s = shatter({ map: tex, width: 4, height: 3, shards: 30, start: 1, seed: 2 });
    s.update(0.5);
    const before = s.group.children.map((m) => m.position.clone());
    s.update(1.6);
    const moved = s.group.children.filter((m, i) => m.position.distanceTo(before[i]!) > 0.2).length;
    expect(moved).toBeGreaterThan(s.cells * 0.8);
  });

  test('gobo and IES cookies shape a spot light', () => {
    const g = goboTexture('blinds');
    expect(g.image.width).toBe(256);
    const p = parseIes(IES);
    expect(p.angles).toEqual([0, 15, 30, 45, 60]);
    expect(p.maxCandela).toBe(1000);
    expect(iesAt(p, 22.5)).toBeCloseTo(700, 6);
    const light = applyIes(new THREE.SpotLight(0xffffff, 1, 10, Math.PI / 4), p, 0.01);
    expect(light.map).not.toBeNull();
    expect(light.intensity).toBeCloseTo(10, 6);
  });

  test('shake decay: full before the start, settles to zero', () => {
    const d = { start: 1, duration: 0.5 };
    expect(shakeEnvelope(0.5, d)).toBe(1);
    expect(shakeEnvelope(1.25, d)).toBeCloseTo(0.25, 9);
    expect(shakeEnvelope(2, d)).toBe(0);
  });
});
