/**
 * v7's image assets: NASA's Earth maps and the 2D pieces' first and last frames (rendered from the
 * native comps by build.sh before the bake, so a plane-lock panel can show them pixel for pixel).
 * Loaded once per page from the entry folder; the frame holds until they arrive.
 */

import { useLayoutEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { continueRender, delayRender, failRender, type DelayHandle } from '../../src/async/delay.ts';
import { KinemaComposeError } from '../../src/errors.ts';
import { assetUrl } from '../../src/three/index.ts';
import { prepareStill } from './lockpanel.ts';

export interface Stills {
  day: THREE.Texture;
  clouds: THREE.Texture;
  night: THREE.Texture;
  checkIn: THREE.Texture;
  checkOut: THREE.Texture;
  makeIn: THREE.Texture;
  makeOut: THREE.Texture;
}

let loading: Promise<Stills> | undefined;
let loaded: Stills | undefined;

function load(): Promise<Stills> {
  if (loading !== undefined) return loading;
  loading = (async () => {
    const l = new THREE.TextureLoader();
    const tex = async (p: string, srgb: boolean) => {
      const t = await l.loadAsync(assetUrl(p));
      t.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace;
      t.anisotropy = 16;
      return t;
    };
    const day = await tex('assets/earth/day_5400.jpg', true);
    const clouds = await tex('assets/earth/clouds_2048.jpg', false);
    const night = await tex('assets/earth/night_lights_5760.png', false);
    const still = async (p: string) => prepareStill(await l.loadAsync(assetUrl(p)));
    loaded = {
      day,
      clouds,
      night,
      checkIn: await still('assets/2d/check_in.png'),
      checkOut: await still('assets/2d/check_out.png'),
      makeIn: await still('assets/2d/make_in.png'),
      makeOut: await still('assets/2d/make_out.png'),
    };
    return loaded;
  })();
  return loading;
}

export function useStills(): Stills | undefined {
  const [ready, setReady] = useState(loaded !== undefined);
  const handle = useRef<DelayHandle | null>(null);
  useLayoutEffect(() => {
    if (ready) {
      if (handle.current !== null) {
        continueRender(handle.current);
        handle.current = null;
      }
      return;
    }
    const held = delayRender('v7 stills');
    handle.current = held;
    load().then(
      () => setReady(true),
      (error) =>
        failRender(held, new KinemaComposeError('ASSET_NOT_FOUND', `v7 images failed to load: ${String(error)}`, { hint: 'run examples/flagship-v7/fetch_assets.sh, then build.sh renders the 2D stills' })),
    );
  }, [ready]);
  return ready ? loaded : undefined;
}
