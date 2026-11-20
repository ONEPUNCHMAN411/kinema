/**
 * Space assets for v5: the NASA Deep Star Maps 2020 sky (EXR, linear) and the LRO Moon colour map.
 * Both are loaded once per page, from the entry folder, and hold the frame until they arrive.
 */

import { useLayoutEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { EXRLoader } from 'three/examples/jsm/loaders/EXRLoader.js';
import { continueRender, delayRender, failRender, type DelayHandle } from '../../src/async/delay.ts';
import { KinemaComposeError } from '../../src/errors.ts';
import { assetUrl } from '../../src/three/index.ts';

export interface SpaceAssets {
  stars: THREE.DataTexture;
  moon: THREE.Texture;
}

let loading: Promise<SpaceAssets> | undefined;
let loaded: SpaceAssets | undefined;

function load(): Promise<SpaceAssets> {
  if (loading !== undefined) return loading;
  loading = (async () => {
    const stars = await new EXRLoader().setDataType(THREE.HalfFloatType).loadAsync(assetUrl('assets/space/starmap_2020_4k_gal.exr'));
    stars.mapping = THREE.EquirectangularReflectionMapping;
    stars.colorSpace = THREE.LinearSRGBColorSpace;
    const moon = await new THREE.TextureLoader().loadAsync(assetUrl('assets/space/moon_color_4k.jpg'));
    moon.colorSpace = THREE.SRGBColorSpace;
    moon.anisotropy = 16;
    loaded = { stars, moon };
    return loaded;
  })();
  return loading;
}

/** The space assets once loaded; holds the frame (delayRender) until then. */
export function useSpace(): SpaceAssets | undefined {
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
    const held = delayRender('v5 space assets');
    handle.current = held;
    load().then(
      () => setReady(true),
      (error) =>
        failRender(held, new KinemaComposeError('ASSET_NOT_FOUND', `space assets failed to load: ${String(error)}`, { hint: 'run examples/flagship-v5/fetch_assets.sh' })),
    );
  }, [ready]);
  return ready ? loaded : undefined;
}
