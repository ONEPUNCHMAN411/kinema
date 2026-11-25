/**
 * v6 fonts: Inter (display and body, variable weight) and JetBrains Mono (the CLI and the document,
 * which are data, so a utility face is right for them). Both SIL OFL 1.1, fetched by
 * fetch_assets.sh into ./assets/fonts and loaded with the FontFace API from the entry folder.
 *
 * Family names carry a "K6 " prefix so a failed load falls back visibly instead of to a system copy.
 */

import { useLayoutEffect, useRef, useState } from 'react';
import { continueRender, delayRender, failRender, type DelayHandle } from '../../src/async/delay.ts';
import { resolveAssetUrl } from '../../src/components/media.tsx';
import { KinemaComposeError } from '../../src/errors.ts';
import { store } from '../../src/runtime/store.ts';

export const SANS = '"K6 Inter", sans-serif';
export const MONO = '"K6 Mono", monospace';

const FACES = [
  { family: 'K5 Inter', file: 'assets/fonts/Inter.ttf', weight: '100 900' },
  { family: 'K5 Mono', file: 'assets/fonts/JetBrainsMono.ttf', weight: '100 800' },
];

let loading: Promise<void> | undefined;

export function loadFonts(): Promise<void> {
  if (loading !== undefined) return loading;
  const base = store.assetBase;
  loading = (async () => {
    for (const face of FACES) {
      const url = resolveAssetUrl(face.file, base);
      const font = new FontFace(face.family, `url("${url}") format("truetype")`, { weight: face.weight });
      await font.load();
      document.fonts.add(font);
    }
    for (const probe of ['600 40px "K6 Inter"', '400 40px "K6 Mono"']) {
      if (!document.fonts.check(probe)) {
        throw new KinemaComposeError('ASSET_NOT_FOUND', `font face not active: ${probe}`, {
          hint: 'run examples/flagship-v6/fetch_assets.sh',
        });
      }
    }
  })();
  return loading;
}

/** True once the fonts are active; holds the frame (delayRender) until then. */
export function useFonts(): boolean {
  const [ready, setReady] = useState(false);
  const handle = useRef<DelayHandle | null>(null);
  useLayoutEffect(() => {
    if (ready) {
      if (handle.current !== null) {
        continueRender(handle.current);
        handle.current = null;
      }
      return;
    }
    const held = delayRender('v6 fonts');
    handle.current = held;
    loadFonts().then(
      () => setReady(true),
      (error) => failRender(held, error as KinemaComposeError),
    );
  }, [ready]);
  return ready;
}
