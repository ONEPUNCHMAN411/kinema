/**
 * Loads an entry module in the CLI process and lists its compositions. The root is rendered
 * to a string on the server: <Composition> registers itself and renders nothing while no
 * composition is active, so no browser is needed to list.
 */

import { existsSync } from 'node:fs';
import * as path from 'node:path';
import { pathToFileURL } from 'node:url';
import { createElement, type ComponentType } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { VideoConfig } from '../context.ts';
import { KinemaComposeError } from '../errors.ts';
import { store } from '../runtime/store.ts';

export interface LoadedEntry {
  absolutePath: string;
  Root: ComponentType;
  compositions: VideoConfig[];
}

export async function loadEntry(entry: string): Promise<LoadedEntry> {
  const absolutePath = path.resolve(entry);
  if (!existsSync(absolutePath)) {
    throw new KinemaComposeError('BAD_ARGS', `entry not found: ${entry}`, {
      hint: 'pass the path to a .tsx file that default-exports a root component',
    });
  }
  let mod: Record<string, unknown>;
  try {
    mod = (await import(pathToFileURL(absolutePath).href)) as Record<string, unknown>;
  } catch (cause) {
    throw new KinemaComposeError('ENTRY_BUNDLE_FAILED', `could not load ${entry}: ${(cause as Error).message}`, {
      hint: 'fix the import or syntax error; the entry must import @kinema/compose and default-export a root',
      cause,
    });
  }
  const Root = mod.default;
  if (typeof Root !== 'function') {
    throw new KinemaComposeError('BAD_ARGS', `${entry} must default-export a root component`, {
      hint: 'export default function Root() { return <><Composition ... /></>; }',
    });
  }

  store.compositions.clear();
  store.activeId = null;
  store.frame = 0;
  store.props = {};
  try {
    renderToStaticMarkup(createElement(Root as ComponentType));
  } catch (cause) {
    throw new KinemaComposeError('RUNTIME_BOOT_FAILED', `the root of ${entry} threw while listing compositions: ${(cause as Error).message}`, {
      hint: 'the root may only render <Composition> elements at its top level; move side effects out of render',
      cause,
    });
  }
  return {
    absolutePath,
    Root: Root as ComponentType,
    compositions: [...store.compositions.values()],
  };
}
