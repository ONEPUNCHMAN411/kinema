import { describe, expect, test } from 'bun:test';
import { glLaunchArgs, glModeFromEnv, isSoftwareRenderer } from '../src/render/renderer.ts';
import { KinemaComposeError } from '../src/errors.ts';

describe('glModeFromEnv', () => {
  test('unset, empty and auto all mean auto: probe for a GPU', () => {
    expect(glModeFromEnv({})).toBe('auto');
    expect(glModeFromEnv({ KINEMA_GL: '' })).toBe('auto');
    expect(glModeFromEnv({ KINEMA_GL: 'auto' })).toBe('auto');
  });

  test('reads software and gpu', () => {
    expect(glModeFromEnv({ KINEMA_GL: 'software' })).toBe('software');
    expect(glModeFromEnv({ KINEMA_GL: 'gpu' })).toBe('gpu');
  });

  test('rejects any other value', () => {
    expect(() => glModeFromEnv({ KINEMA_GL: 'metal' })).toThrow(KinemaComposeError);
  });
});

describe('isSoftwareRenderer', () => {
  test('names the CPU rasterisers a GPU launch falls back to', () => {
    expect(isSoftwareRenderer('ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero)), SwiftShader driver)')).toBe(true);
    expect(isSoftwareRenderer('llvmpipe (LLVM 15.0.7, 256 bits)')).toBe(true);
    expect(isSoftwareRenderer('Microsoft Basic Render Driver')).toBe(true);
  });

  test('treats no WebGL at all as no GPU', () => {
    expect(isSoftwareRenderer('')).toBe(true);
    expect(isSoftwareRenderer('   ')).toBe(true);
  });

  test('a hardware renderer string is not software', () => {
    expect(isSoftwareRenderer('ANGLE (NVIDIA, NVIDIA GeForce RTX 4060 Direct3D11 vs_5_0 ps_5_0, D3D11)')).toBe(false);
    expect(isSoftwareRenderer('ANGLE (Intel, Intel(R) Iris(R) Xe Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)')).toBe(false);
  });
});

describe('glLaunchArgs', () => {
  test('software keeps SwiftShader, as the golden tests expect', () => {
    const args = glLaunchArgs('software');
    expect(args).toContain('--use-angle=swiftshader');
    expect(args).not.toContain('--use-angle=d3d11');
  });

  test('gpu asks for ANGLE on D3D11 and drops SwiftShader', () => {
    const args = glLaunchArgs('gpu');
    expect(args).toContain('--use-angle=d3d11');
    expect(args).not.toContain('--use-angle=swiftshader');
  });
});
