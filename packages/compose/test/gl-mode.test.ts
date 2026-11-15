import { describe, expect, test } from 'bun:test';
import { glLaunchArgs, glModeFromEnv } from '../src/render/renderer.ts';
import { KinemaComposeError } from '../src/errors.ts';

describe('glModeFromEnv', () => {
  test('unset, empty and auto all resolve to software until a GPU bake is verified', () => {
    expect(glModeFromEnv({})).toBe('software');
    expect(glModeFromEnv({ KINEMA_GL: '' })).toBe('software');
    expect(glModeFromEnv({ KINEMA_GL: 'auto' })).toBe('software');
  });

  test('reads software and gpu', () => {
    expect(glModeFromEnv({ KINEMA_GL: 'software' })).toBe('software');
    expect(glModeFromEnv({ KINEMA_GL: 'gpu' })).toBe('gpu');
  });

  test('rejects any other value', () => {
    expect(() => glModeFromEnv({ KINEMA_GL: 'metal' })).toThrow(KinemaComposeError);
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
