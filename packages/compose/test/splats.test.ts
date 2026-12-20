import { describe, expect, test } from 'bun:test';
import {
  SPLAT_EXTENSIONS,
  isSplatPath,
  checkSplatLicence,
  SparkRenderer,
  SplatMesh,
} from '../src/three/index.ts';

describe('Gaussian splats (Step 16: P1 @sparkjsdev/spark MIT)', () => {
  test('recognises all supported splat formats and rejects non-splat files', () => {
    for (const ext of SPLAT_EXTENSIONS) {
      expect(isSplatPath(`assets/temple${ext}`)).toBe(true);
      expect(isSplatPath(`https://example.com/scan${ext}?v=1`)).toBe(true);
    }
    expect(isSplatPath('assets/ship.glb')).toBe(false);
    expect(typeof SparkRenderer).toBe('function');
    expect(typeof SplatMesh).toBe('function');
  });

  test('checkSplatLicence blocks personal-scope splats in demo projects (Rule 4)', () => {
    const personal = { url: 'temple.spz', licence: 'CC-BY-NC', trainer: 'gsplat', scope: 'personal' as const };
    const pub = { url: 'street.spz', licence: 'CC0', trainer: 'gsplat', scope: 'public' as const };
    const blocked = checkSplatLicence(personal, 'demo');
    expect(blocked.ok).toBe(false);
    expect(blocked.code).toBe('LICENCE-SCOPE');
    expect(checkSplatLicence(personal, 'personal').ok).toBe(true);
    expect(checkSplatLicence(pub, 'demo').ok).toBe(true);
  });
});
