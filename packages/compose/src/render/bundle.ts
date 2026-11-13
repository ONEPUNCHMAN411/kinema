/**
 * Bundles an entry module together with the page runtime into one classic script, using
 * Bun's bundler. The generated boot file is virtual: it lives only in memory.
 */

import * as path from 'node:path';
import { KinemaComposeError } from '../errors.ts';

const BOOT_SPECIFIER = 'kinema-boot:entry';

export async function bundleRuntime(entryAbsolute: string): Promise<string> {
  const packageDir = path.resolve(import.meta.dir, '..', '..');
  const runtimeFile = path.join(packageDir, 'src', 'runtime', 'browser.tsx');
  const boot = [
    `import Root from ${JSON.stringify(entryAbsolute)};`,
    `import { mountRuntime } from ${JSON.stringify(runtimeFile)};`,
    'mountRuntime(Root);',
    '',
  ].join('\n');

  const result = await Bun.build({
    entrypoints: [BOOT_SPECIFIER],
    target: 'browser',
    format: 'iife',
    minify: false,
    sourcemap: 'none',
    define: {
      'process.env.NODE_ENV': '"production"',
    },
    plugins: [
      {
        name: 'kinema-boot',
        setup(build) {
          build.onResolve({ filter: /^kinema-boot:entry$/ }, (args) => ({
            path: args.path,
            namespace: 'kinema-boot',
          }));
          build.onLoad({ filter: /.*/, namespace: 'kinema-boot' }, () => ({
            contents: boot,
            loader: 'tsx',
            resolveDir: packageDir,
          }));
        },
      },
    ],
  });

  if (!result.success) {
    const messages = result.logs.map((log) => log.message).join('\n');
    throw new KinemaComposeError('ENTRY_BUNDLE_FAILED', `could not bundle ${entryAbsolute}: ${messages}`, {
      details: { entry: entryAbsolute },
    });
  }
  const output = result.outputs[0];
  if (output === undefined) {
    throw new KinemaComposeError('ENTRY_BUNDLE_FAILED', 'the bundler produced no output');
  }
  return output.text();
}
