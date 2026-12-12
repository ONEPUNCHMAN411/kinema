/**
 * "The Other 1%" look: a near-black, low-chroma ground with one accent, gold, taken from the vault's
 * own light. The gold is CTFKit's own --warn (#D9A441), so the film's accent and the app's tier-2 dot
 * are the same hue. CTFKit's interface keeps its real colours (style.css) inside the window: the mint
 * --accent of tier-1 dots, buttons and focus rings is the app's, shown because it is true.
 *
 * Type: Inter (display and the app's UI face, standing in for Segoe UI) and JetBrains Mono (data, and
 * the app's mono face, standing in for Cascadia Mono). Both SIL OFL 1.1, bundled in assets/fonts.
 *
 * Motion: the bell for moves, the glide for arrivals, the flat start for hard landings. No overshoot.
 */

import { useLayoutEffect, useRef, useState } from 'react';
import { cubicBezier } from '../../src/index.ts';
import { continueRender, delayRender, failRender, type DelayHandle } from '../../src/async/delay.ts';
import { resolveAssetUrl } from '../../src/components/media.tsx';
import { KinemaComposeError } from '../../src/errors.ts';
import { store } from '../../src/runtime/store.ts';

export const FPS = 30;
export const W = 1920;
export const H = 1080;

export const GOLD = '#D9A441';
export const INK = '#E9E6E0';
export const MUTED = '#9A968F';
export const GROUND = '#0A0A0B';

export const SANS = '"O1 Inter", sans-serif';
export const MONO = '"O1 Mono", monospace';

export const bell = cubicBezier(0.333, 0, 0.667, 1);
export const glide = cubicBezier(0.22, 0.61, 0.36, 1);
export const flatStart = cubicBezier(0.167, 0, 0.833, 1);
export const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;
export const prog = (t: number, a: number, d: number) => (d <= 0 ? (t >= a ? 1 : 0) : clamp01((t - a) / d));
/** C2 blend for locks (smootherstep). */
export const smoother = (x: number) => {
  const t = clamp01(x);
  return t * t * t * (t * (t * 6 - 15) + 10);
};

const FACES = [
  { family: 'O1 Inter', file: 'assets/fonts/Inter-Regular.ttf', weight: '400' },
  { family: 'O1 Inter', file: 'assets/fonts/Inter-SemiBold.ttf', weight: '600' },
  { family: 'O1 Mono', file: 'assets/fonts/JetBrainsMono-Regular.ttf', weight: '400' },
  { family: 'O1 Mono', file: 'assets/fonts/JetBrainsMono-Medium.ttf', weight: '500' },
];

let loading: Promise<void> | undefined;
function loadFonts(): Promise<void> {
  if (loading !== undefined) return loading;
  const base = store.assetBase;
  loading = (async () => {
    for (const f of FACES) {
      const font = new FontFace(f.family, `url("${resolveAssetUrl(f.file, base)}") format("truetype")`, { weight: f.weight });
      await font.load();
      document.fonts.add(font);
    }
    for (const probe of ['400 20px "O1 Inter"', '600 20px "O1 Inter"', '400 20px "O1 Mono"']) {
      if (!document.fonts.check(probe)) throw new KinemaComposeError('ASSET_NOT_FOUND', `font not active: ${probe}`, { hint: 'assets/fonts' });
    }
  })();
  return loading;
}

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
    const held = delayRender('other-1pct fonts');
    handle.current = held;
    loadFonts().then(
      () => setReady(true),
      (e) => failRender(held, e as KinemaComposeError),
    );
  }, [ready]);
  return ready;
}
