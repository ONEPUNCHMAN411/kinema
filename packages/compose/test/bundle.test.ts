import { describe, expect, test } from 'bun:test';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import * as os from 'node:os';
import * as path from 'node:path';
import { bundleRuntime } from '../src/render/bundle.ts';
import { KinemaComposeError } from '../src/errors.ts';

// Entries live in a temp directory outside the package, so their bare imports cannot be
// resolved from the entry's own directory. The bundler must resolve them from the package.
async function entryIn(dir: string, name: string, source: string): Promise<string> {
  const file = path.join(dir, name);
  await writeFile(file, source);
  return file;
}

describe('bundling an entry outside the package', () => {
  test('bare imports of react and @kinema/compose resolve from the package', async () => {
    const dir = await mkdtemp(path.join(os.tmpdir(), 'kc-bundle-ok-'));
    try {
      const entry = await entryIn(
        dir,
        'root.tsx',
        [
          "import * as React from 'react';",
          "import { Composition } from '@kinema/compose';",

          'export default function Root() {',
          '  return React.createElement("div", null, Composition ? "bundled-from-outside" : "no");',
          '}',
          '',
        ].join('\n'),
      );
      const script = await bundleRuntime(entry);
      expect(script).toContain('bundled-from-outside');
      expect(script.length).toBeGreaterThan(10_000);
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  });
});

describe('a bundle failure names the bundler messages', () => {
  test('a broken import reports the module it could not find, not just "Bundle failed"', async () => {
    const dir = await mkdtemp(path.join(os.tmpdir(), 'kc-bundle-bad-import-'));
    try {
      const entry = await entryIn(
        dir,
        'root.tsx',
        [
          "import Missing from 'kinema-no-such-package-xyz';",
          'export default function Root() { return Missing; }',
          '',
        ].join('\n'),
      );
      const error = await bundleRuntime(entry).then(
        () => null,
        (e: unknown) => e,
      );
      expect(error).toBeInstanceOf(KinemaComposeError);
      const json = (error as KinemaComposeError).toJSON();
      expect(json.code).toBe('ENTRY_BUNDLE_FAILED');
      expect(json.message).not.toBe('Bundle failed');
      expect(json.message).toContain('kinema-no-such-package-xyz');
      const messages = (json.details?.messages ?? []) as string[];
      expect(messages.length).toBeGreaterThan(0);
      expect(messages.join('\n')).toContain('kinema-no-such-package-xyz');
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  });

  test('a syntax error reports its file and line in the details', async () => {
    const dir = await mkdtemp(path.join(os.tmpdir(), 'kc-bundle-bad-syntax-'));
    try {
      const entry = await entryIn(
        dir,
        'root.tsx',
        ['export default function Root() {', '  return <div ;', '}', ''].join('\n'),
      );
      const error = await bundleRuntime(entry).then(
        () => null,
        (e: unknown) => e,
      );
      expect(error).toBeInstanceOf(KinemaComposeError);
      const json = (error as KinemaComposeError).toJSON();
      expect(json.code).toBe('ENTRY_BUNDLE_FAILED');
      expect(json.message).not.toBe('Bundle failed');
      const messages = (json.details?.messages ?? []) as string[];
      expect(messages.length).toBeGreaterThan(0);
      // The first message names the entry file and a line number.
      expect(messages[0]).toMatch(/root\.tsx:\d+/);
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  });
});
