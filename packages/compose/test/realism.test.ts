import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import {
  candelaFromLumens,
  spotCandelaFromLumens,
  physicalPointLight,
  physicalSpotLight,
  physicalDirectionalLight,
  emissiveNits,
  blenderLight,
  transmissionGlass,
  applySpecularAA,
  causticSample,
  causticsTexture,
  contactShadowPlane,
  countFireflies,
  applyLookSuggestion,
} from '../src/three/index.ts';

describe('physical light units (S2)', () => {
  test('point light converts lumens to candela (lm / 4pi) and round-trips to Blender', () => {
    const cd = candelaFromLumens(1000);
    expect(cd).toBeCloseTo(1000 / (4 * Math.PI), 6);
    const pt = physicalPointLight(1000, { kelvin: 3200 });
    expect(pt.intensity).toBeCloseTo(cd, 6);
    expect(pt.decay).toBe(2);
    expect(pt.color.r).toBeGreaterThan(pt.color.b);
    const bl = blenderLight(pt, 683);
    expect(bl.kind).toBe('POINT');
    expect(bl.energy).toBeCloseTo(1000 / 683, 6);
  });

  test('narrower spotlight cone concentrates candela intensity', () => {
    const wide = spotCandelaFromLumens(1000, Math.PI / 3);
    const narrow = spotCandelaFromLumens(1000, Math.PI / 8);
    expect(narrow).toBeGreaterThan(wide * 4);
    const sp = physicalSpotLight(1000, { angle: Math.PI / 4, penumbra: 0.25 });
    const bl = blenderLight(sp, 683);
    expect(bl.kind).toBe('SPOT');
    expect(bl.energy).toBeCloseTo(1000 / 683, 5);
  });

  test('directional lux and emissive nits preserve physical scale', () => {
    const sun = physicalDirectionalLight(100000, { kelvin: 5600 });
    expect(sun.intensity).toBe(100000);
    expect(blenderLight(sun, 683).kind).toBe('SUN');
    const em = emissiveNits(500, 4500);
    expect(em.emissiveIntensity).toBe(500);
    expect(em.emissive.r).toBeGreaterThan(0.5);
  });
});

describe('raster realism & tier matching (P6, P8, S5, S8, N1)', () => {
  test('transmissionGlass sets physical refraction, thickness and dispersion', () => {
    const g = transmissionGlass({ ior: 1.52, thickness: 0.4, dispersion: 0.05 });
    expect(g.ior).toBe(1.52);
    expect(g.thickness).toBe(0.4);
    expect(g.transmission).toBeGreaterThan(0.9);
  });

  test('applySpecularAA attaches normal-derivative shader hook and cache key', () => {
    const m = applySpecularAA(new THREE.MeshStandardMaterial({ roughness: 0.1 }), { variance: 0.3, threshold: 0.2 });
    expect(m.userData.specularAA).toEqual({ variance: 0.3, threshold: 0.2 });
    expect(m.customProgramCacheKey()).toContain('kinema-specaa');
  });

  test('caustics are deterministic and vary across space and time', () => {
    const a = causticSample(0.25, 0.4, 1.0);
    const b = causticSample(0.25, 0.4, 1.0);
    const c = causticSample(0.25, 0.4, 2.5);
    expect(a).toBe(b);
    expect(a).not.toBeCloseTo(c, 4);
    const tex = causticsTexture(0.5, 32);
    expect(tex.image.width).toBe(32);
  });

  test('contactShadowPlane has opaque centre and transparent edge', () => {
    const plane = contactShadowPlane(2, 0.6, 0.8);
    const mat = plane.material as THREE.MeshBasicMaterial;
    const data = (mat.map as THREE.DataTexture).image.data as Uint8Array;
    const cornerAlpha = data[3]!;
    const midIdx = (64 * 128 + 64) * 4 + 3;
    const centerAlpha = data[midIdx]!;
    expect(cornerAlpha).toBe(0);
    expect(centerAlpha).toBeGreaterThan(120);
  });

  test('countFireflies flags isolated spikes and ignores smooth bright patches', () => {
    const w = 16, h = 16;
    const buf = new Uint8Array(w * h * 4);
    // Smooth dark grey background (30/255)
    for (let i = 0; i < w * h; i++) {
      buf[i * 4] = 30; buf[i * 4 + 1] = 30; buf[i * 4 + 2] = 30; buf[i * 4 + 3] = 255;
    }
    expect(countFireflies(buf, w, h).count).toBe(0);
    // Inject two isolated white fireflies
    for (const [x, y] of [[4, 4], [10, 9]] as const) {
      const i = (y * w + x) * 4;
      buf[i] = 255; buf[i + 1] = 255; buf[i + 2] = 255;
    }
    const rep = countFireflies(buf, w, h);
    expect(rep.count).toBe(2);
    expect(rep.maxSpike).toBeGreaterThan(5);
  });

  test('applyLookSuggestion converts EV delta and grade settings into FinishSettings', () => {
    const f = applyLookSuggestion({ ev: 1.0, contrast: 1.12, lift: -0.02, saturation: 1.05, whiteBalance: 7200, tint: 0.1 }, { exposure: 1.0 });
    expect(f.exposure).toBeCloseTo(2.0, 6);
    expect(f.contrast).toBe(1.12);
    expect(f.whiteBalance).toBe(7200);
    expect(f.tint).toBe(0.1);
  });
});
