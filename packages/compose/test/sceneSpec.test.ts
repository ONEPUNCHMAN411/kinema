/**
 * The three.js side of `assets/scenes/<name>.json`.
 *
 * The fixture is the file the Rust test in `crates/kinema-checks/src/light.rs` reads, so this suite
 * and the `LIGHT-*` gate grade the same JSON: if the two readers ever disagree about what a lit
 * scene is, one of these tests fails.
 */

import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import * as THREE from 'three';
import { KinemaComposeError } from '../src/errors.ts';
import {
  applySceneSpec,
  EXPOSURE_RANGE,
  parseSceneSpec,
  sceneSpecProblems,
  skyColor,
  sunPosition,
  type SceneSpec,
} from '../src/three/sceneSpec.ts';

const FIXTURE = new URL('../../../crates/kinema-checks/assets/scenes/avenue.json', import.meta.url);

function fixture(): SceneSpec {
  return JSON.parse(readFileSync(FIXTURE, 'utf8')) as SceneSpec;
}

/** A renderer is only read for these four fields; a real one would need a GPU. */
function stubRenderer() {
  return {
    toneMapping: THREE.NoToneMapping as THREE.ToneMapping,
    toneMappingExposure: 1,
    outputColorSpace: '',
    shadowMap: { enabled: false, type: THREE.PCFShadowMap as THREE.ShadowMapType },
  };
}

describe('scene spec', () => {
  test('the shared fixture passes the same rules the LIGHT-* gate applies', () => {
    const spec = fixture();
    expect(sceneSpecProblems(spec)).toEqual([]);
    expect(parseSceneSpec(spec)).toBe(spec);
  });

  test('the sun is placed from its elevation and azimuth, and casts a real shadow', () => {
    const spec = fixture();
    const scene = new THREE.Scene();
    const renderer = stubRenderer();
    const applied = applySceneSpec(scene, renderer as unknown as THREE.WebGLRenderer, spec, {
      shadowExtent: 6,
    });

    expect(applied.key.castShadow).toBe(true);
    expect(applied.key.intensity).toBe(3.2);
    expect(applied.key.shadow.mapSize.x).toBe(2048);
    expect(applied.key.shadow.camera.right).toBe(6);
    expect(applied.key.shadow.camera.left).toBe(-6);

    const want = sunPosition(spec);
    expect(applied.key.position.toArray().map((n) => Number(n.toFixed(6)))).toEqual(
      want.map((n) => Number(n.toFixed(6))),
    );
    // 24 degrees above the horizon: the light is up, not level with the model.
    expect(applied.key.position.y).toBeGreaterThan(4);
    expect(scene.children).toContain(applied.key);

    applied.dispose();
    expect(scene.children).not.toContain(applied.key);
  });

  test('tone mapping and exposure come from the spec', () => {
    const spec = { ...fixture(), exposure: -0.5, tone_mapping: 'AgX' };
    const renderer = stubRenderer();
    applySceneSpec(new THREE.Scene(), renderer as unknown as THREE.WebGLRenderer, spec);
    expect(renderer.toneMapping).toBe(THREE.AgXToneMapping);
    // Stops in the spec, a linear multiplier in three: -0.5 stops is 1/sqrt(2).
    expect(renderer.toneMappingExposure).toBeCloseTo(2 ** -0.5, 9);
    expect(renderer.shadowMap.enabled).toBe(true);
    expect(renderer.outputColorSpace).toBe(THREE.SRGBColorSpace);
  });

  test('a bounce fill is added when the spec asks for one', () => {
    const spec = fixture();
    const scene = new THREE.Scene();
    const applied = applySceneSpec(scene, stubRenderer() as unknown as THREE.WebGLRenderer, spec);
    expect(applied.fill).not.toBeNull();
    // A fraction of the key: 0.35 of a 3.2 sun, so the bounce scales with the daylight.
    expect(applied.fill!.intensity).toBeCloseTo(0.35 * 3.2, 9);
    expect(scene.children).toContain(applied.fill!);
  });

  test('the sky colour matches the Cycles fallback for the same elevation', () => {
    const colour = skyColor(fixture());
    const t = 24 / 90;
    expect(colour.r).toBeCloseTo(0.52 - 0.18 * t, 6);
    expect(colour.g).toBeCloseTo(0.66 - 0.16 * t, 6);
    expect(colour.b).toBeCloseTo(0.88 - 0.14 * t, 6);
  });
});

describe('scene spec validation', () => {
  function withSun(patch: Partial<SceneSpec['sun']>): SceneSpec {
    const spec = fixture();
    spec.sun = { ...spec.sun!, ...patch } as SceneSpec['sun'];
    return spec;
  }

  test('a sun at or below the horizon is refused, by the pair of the Rust rule', () => {
    const spec = withSun({ elevation_deg: -4 });
    expect(sceneSpecProblems(spec).join(' ')).toContain('at or below the horizon');
    expect(() => parseSceneSpec(spec)).toThrow(KinemaComposeError);
    try {
      parseSceneSpec(spec);
    } catch (error) {
      const e = error as KinemaComposeError;
      expect(e.code).toBe('SCENE_SPEC_INVALID');
      expect(e.details.problems).toEqual(expect.arrayContaining([expect.stringContaining('shadow')]));
    }
  });

  test('a key with no shadow is refused', () => {
    expect(sceneSpecProblems(withSun({ cast_shadow: false })).join(' ')).toContain(
      'does not cast a shadow',
    );
  });

  test('a scene with neither a sky nor an HDR is refused', () => {
    const spec = fixture();
    delete spec.sky;
    expect(sceneSpecProblems(spec).join(' ')).toContain('no sky model and no HDR');
  });

  test('an exposure outside a camera is refused, at the same range the Rust check uses', () => {
    const spec = { ...fixture(), exposure: EXPOSURE_RANGE[1] + 3 };
    expect(sceneSpecProblems(spec).join(' ')).toContain('outside');
    expect(() => parseSceneSpec(spec)).toThrow(KinemaComposeError);
  });

  test('a non-object is refused with the typed error', () => {
    expect(() => parseSceneSpec([])).toThrow(KinemaComposeError);
  });
});
