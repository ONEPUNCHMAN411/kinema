import { describe, expect, test } from 'bun:test';
import { protocolTimeoutMs } from '../src/render/renderer.ts';
import { KinemaComposeError } from '../src/errors.ts';

describe('protocolTimeoutMs', () => {
  test('defaults to 30 minutes when the variable is unset or empty', () => {
    expect(protocolTimeoutMs({})).toBe(1_800_000);
    expect(protocolTimeoutMs({ KINEMA_PROTOCOL_TIMEOUT_MS: '' })).toBe(1_800_000);
  });

  test('reads a positive integer of milliseconds', () => {
    expect(protocolTimeoutMs({ KINEMA_PROTOCOL_TIMEOUT_MS: '900000' })).toBe(900_000);
  });

  test('rejects anything that is not a positive integer', () => {
    for (const raw of ['0', '-5', '1.5', 'soon']) {
      expect(() => protocolTimeoutMs({ KINEMA_PROTOCOL_TIMEOUT_MS: raw })).toThrow(KinemaComposeError);
    }
  });
});
