/**
 * Brand fonts for flagship v2. The OFL fonts live in the repo's assets/fonts folder and are
 * loaded with the FontFace API from a path relative to the entry file, never from the system.
 *
 * Why the family names carry a "Kinema " prefix: if a face fails to load, the text falls back to
 * a generic sans or serif, never to a system copy of Lato. A missing font therefore shows up as
 * a failed frame, not as a silently different typeface.
 *
 * Gate: `<BrandFonts />` holds a delayRender handle until every face has loaded and
 * `document.fonts.check` confirms it. A face that fails to load fails the frame with
 * ASSET_NOT_FOUND. Render it once at the root of every beat, before any text is drawn.
 */

import { useLayoutEffect } from 'react';
import { continueRender, delayRender, failRender, type DelayHandle } from '../../src/async/delay.ts';
import { KinemaComposeError } from '../../src/errors.ts';
import { resolveAssetUrl } from '../../src/components/media.tsx';
import { store } from '../../src/runtime/store.ts';

/** From an entry in examples/flagship-v2/ up to the repo root, then into assets/fonts. */
const FONT_DIR = '../../../../assets/fonts/';

interface Face {
  family: string;
  file: string;
  weight: string;
  style: 'normal' | 'italic';
}

export const FACES: readonly Face[] = [
  { family: 'Kinema Lato', file: 'Lato-Regular.ttf', weight: '400', style: 'normal' },
  { family: 'Kinema Lato', file: 'Lato-Bold.ttf', weight: '700', style: 'normal' },
  { family: 'Kinema Lato', file: 'Lato-Italic.ttf', weight: '400', style: 'italic' },
  { family: 'Kinema Space Mono', file: 'SpaceMono-Regular.ttf', weight: '400', style: 'normal' },
  { family: 'Kinema Space Mono', file: 'SpaceMono-Bold.ttf', weight: '700', style: 'normal' },
  { family: 'Kinema PT Serif', file: 'PTSerif-Regular.ttf', weight: '400', style: 'normal' },
  { family: 'Kinema PT Serif', file: 'PTSerif-Italic.ttf', weight: '400', style: 'italic' },
];

/** One load for the whole page: every frame after the first reuses the same promise. */
let loading: Promise<void> | undefined;

function loadAll(): Promise<void> {
  if (loading !== undefined) return loading;
  const base = store.assetBase;
  loading = (async () => {
    for (const face of FACES) {
      const url = resolveAssetUrl(FONT_DIR + face.file, base);
      const font = new FontFace(face.family, `url("${url}") format("truetype")`, {
        weight: face.weight,
        style: face.style,
      });
      await font.load();
      document.fonts.add(font);
    }
    for (const face of FACES) {
      const probe = `${face.style} ${face.weight} 40px "${face.family}"`;
      if (!document.fonts.check(probe)) {
        throw new KinemaComposeError('ASSET_NOT_FOUND', `font face not active: ${probe}`, {
          hint: 'check assets/fonts holds the bundled OFL files named in examples/flagship-v2/fonts.ts',
        });
      }
    }
  })();
  return loading;
}

/**
 * Holds the frame until the brand fonts are loaded. Renders nothing. Place it once at the root
 * of each beat; it is a no-op after the first load.
 */
export function BrandFonts() {
  useLayoutEffect(() => {
    const handle: DelayHandle = delayRender('brand fonts');
    loadAll().then(
      () => continueRender(handle),
      (error: unknown) => {
        const cause = error instanceof KinemaComposeError
          ? error
          : new KinemaComposeError('ASSET_NOT_FOUND', `brand font failed to load: ${String(error)}`, { cause: error });
        failRender(handle, cause);
      },
    );
  });
  return null;
}
