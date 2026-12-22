/**
 * Bundles an entry module together with the page runtime into one classic script, using
 * Bun's bundler. The generated boot file is virtual: it lives only in memory.
 */

import * as path from 'node:path';
import { readKeys } from './keys.ts';
import { KinemaComposeError } from '../errors.ts';

const BOOT_SPECIFIER = 'kinema-boot:entry';
/** How many bundler messages an error carries. The rest are counted, not listed. */
const MAX_MESSAGES = 8;

/** One bundler log as Bun reports it: a message, and a position when it has one. */
interface BundlerLog {
  message?: unknown;
  position?: { file?: unknown; line?: unknown } | null;
}

/** `file:line: message`, or the bare message when the bundler gave no position. */
function describeLog(log: unknown): string {
  const entry = (log ?? {}) as BundlerLog;
  const text = typeof entry.message === 'string' ? entry.message : String(log);
  const position = entry.position;
  if (position && typeof position.file === 'string') {
    const line = typeof position.line === 'number' ? position.line : 0;
    return `${position.file}:${line}: ${text}`;
  }
  return text;
}

/**
 * A bundle that did not produce a script. Bun rejects with an AggregateError whose own message
 * is only "Bundle failed", so the real messages are read from its `errors` and surfaced here.
 */
function bundleFailure(entry: string, logs: readonly unknown[]): KinemaComposeError {
  const all = logs.map(describeLog);
  const shown = all.slice(0, MAX_MESSAGES);
  const summary = shown.length > 0 ? shown.join('; ') : 'the bundler reported no message';
  const more = all.length > shown.length ? ` (and ${all.length - shown.length} more)` : '';
  return new KinemaComposeError('ENTRY_BUNDLE_FAILED', `could not bundle ${entry}: ${summary}${more}`, {
    hint: 'the first entry in details.messages names the file and line; fix that import or syntax error',
    details: { entry, messages: shown, count: all.length },
  });
}

/**
 * A bare specifier (react, three, @kinema/compose) is resolved from the package that ships the
 * runtime. Bun would otherwise resolve it from the entry's directory, which has no node_modules
 * when the entry lives outside the package. Relative and absolute specifiers are left alone.
 */
function isBareSpecifier(spec: string): boolean {
  if (spec.startsWith('.') || spec.startsWith('/') || spec.startsWith('kinema-boot:')) return false;
  if (path.isAbsolute(spec) || /^[a-zA-Z]:[\\/]/.test(spec)) return false;
  return true;
}

export async function bundleRuntime(entryAbsolute: string): Promise<string> {
  const packageDir = path.resolve(import.meta.dir, '..', '..');
  const runtimeFile = path.join(packageDir, 'src', 'runtime', 'browser.tsx');
  const boot = [
    `globalThis.__KINEMA_KEYS__ = ${JSON.stringify(readKeys(entryAbsolute))};`,
    `import Root from ${JSON.stringify(entryAbsolute)};`,
    `import { mountRuntime } from ${JSON.stringify(runtimeFile)};`,
    'mountRuntime(Root);',
    '',
  ].join('\n');

  let result: Awaited<ReturnType<typeof Bun.build>>;
  try {
    result = await Bun.build({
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
            build.onResolve({ filter: /.*/ }, (args) => {
              if (!isBareSpecifier(args.path)) return undefined;
              try {
                return { path: Bun.resolveSync(args.path, packageDir) };
              } catch {
                // Not installed with the package: let the bundler report it with its own message.
                return undefined;
              }
            });
            build.onLoad({ filter: /.*/, namespace: 'kinema-boot' }, () => ({
              contents: boot,
              loader: 'tsx',
              resolveDir: packageDir,
            }));
          },
        },
      ],
    });
  } catch (err) {
    const logs = err instanceof AggregateError ? err.errors : [err];
    throw bundleFailure(entryAbsolute, logs);
  }

  if (!result.success) {
    throw bundleFailure(entryAbsolute, result.logs);
  }
  const output = result.outputs[0];
  if (output === undefined) {
    throw new KinemaComposeError('ENTRY_BUNDLE_FAILED', 'the bundler produced no output');
  }
  return output.text();
}
