/**
 * Content digests for a composition: what the source is and what props it was given. They are
 * recorded in every render manifest and by `kc info`, so a caller can tell when a baked
 * sequence no longer matches the code that produced it.
 *
 * The source digest walks the import graph with Bun's bundler (metafile). Packages are left
 * external, so only local files count: the entry plus every local file it imports, directly
 * or through other local files. Files are hashed in sorted relative-path order, so the digest
 * does not depend on import order or the machine it was computed on.
 */

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import * as path from 'node:path';
import { keyFiles } from './keys.ts';
import { KinemaComposeError } from '../errors.ts';

/** Sorted-key JSON, so the same props always produce the same bytes. */
export function canonicalJSON(value: unknown): string {
  if (value === null || typeof value !== 'object') return JSON.stringify(value) ?? 'null';
  if (Array.isArray(value)) return `[${value.map((v) => canonicalJSON(v)).join(',')}]`;
  const entries = Object.keys(value as Record<string, unknown>)
    .sort()
    .map((k) => `${JSON.stringify(k)}:${canonicalJSON((value as Record<string, unknown>)[k])}`);
  return `{${entries.join(',')}}`;
}

export function propsDigest(props: Record<string, unknown>): string {
  return createHash('sha256').update(canonicalJSON(props)).digest('hex');
}

/** The local files the entry depends on, absolute, entry first, the rest sorted. */
export async function localImportGraph(entryAbsolute: string): Promise<string[]> {
  const result = await Bun.build({
    entrypoints: [entryAbsolute],
    target: 'browser',
    format: 'esm',
    packages: 'external',
    metafile: true,
    minify: false,
  });
  if (!result.success) {
    const messages = result.logs.map((log) => log.message).join('\n');
    throw new KinemaComposeError('ENTRY_BUNDLE_FAILED', `could not read the imports of ${entryAbsolute}: ${messages}`, {
      details: { entry: entryAbsolute },
    });
  }
  const inputs = Object.keys(result.metafile?.inputs ?? {});
  const files = new Set<string>([path.resolve(entryAbsolute)]);
  for (const input of inputs) {
    const absolute = path.resolve(input);
    if (absolute.split(path.sep).includes('node_modules')) continue;
    files.add(absolute);
  }
  const entry = path.resolve(entryAbsolute);
  for (const k of keyFiles(entry)) files.add(k.file);
  const rest = [...files].filter((f) => f !== entry).sort();
  return [entry, ...rest];
}

/** sha256 over the entry and its local imports, each as relative path, NUL, content hash. */
export async function sourceDigest(entryAbsolute: string): Promise<string> {
  const files = await localImportGraph(entryAbsolute);
  const base = path.dirname(path.resolve(entryAbsolute));
  const hash = createHash('sha256');
  for (const file of files) {
    const rel = path.relative(base, file).split(path.sep).join('/');
    const content = createHash('sha256').update(readFileSync(file)).digest('hex');
    hash.update(`${rel}\0${content}\n`);
  }
  return hash.digest('hex');
}
