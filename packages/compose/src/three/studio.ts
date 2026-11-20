/**
 * Studio helpers for <ThreeCanvas>: load a glTF model and an HDR environment, light the scene from
 * the HDR with ACES tone mapping and one soft key light, catch a soft shadow on a flat ground, and
 * normalise a model to world units. Everything here is deterministic: no clock, no randomness.
 *
 * Loading: `useGltf` and `useHdr` hold the frame with delayRender until the file has loaded, then
 * release it after React has committed the loaded value. Files are fetched from the entry folder
 * over the render session's read-only asset server (src/render/assetServer.ts), so src paths are
 * relative to the entry file and must stay inside its folder. Loads are cached per URL, so a React
 * remount does not fetch again. A failed load raises KinemaComposeError (ASSET_NOT_FOUND) with the URL.
 *
 * Background: the HDR lights the scene and nothing else. `scene.background` is never set here, so
 * the composition keeps its flat ink or paper background colour.
 */

import type { TypefaceData } from './text3d.ts';
import { useLayoutEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { GLTFLoader, type GLTF } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { RGBELoader } from 'three/examples/jsm/loaders/RGBELoader.js';
import { continueRender, delayRender, failRender, type DelayHandle } from '../async/delay.ts';
import { KinemaComposeError } from '../errors.ts';
import { store } from '../runtime/store.ts';

// ---------------------------------------------------------------------------------------------
// Cache and loaders

/** A per-URL cache of one kind of asset. The module keeps one for glTF and one for HDR. */
export interface AssetCache<T> {
  /** The loaded value for `url`, or undefined while it is loading or was never requested. */
  peek(url: string): T | undefined;
  /** Load `url` once. Concurrent and later calls share one promise. A failure is not cached. */
  request(url: string): Promise<T>;
}

export function createAssetCache<T>(load: (url: string) => Promise<T>): AssetCache<T> {
  const done = new Map<string, T>();
  const pending = new Map<string, Promise<T>>();
  return {
    peek: (url) => done.get(url),
    request(url) {
      const cached = done.get(url);
      if (cached !== undefined) return Promise.resolve(cached);
      const inFlight = pending.get(url);
      if (inFlight !== undefined) return inFlight;
      const promise = load(url).then(
        (value) => {
          done.set(url, value);
          pending.delete(url);
          return value;
        },
        (cause: unknown) => {
          pending.delete(url);
          throw assetError(url, cause);
        },
      );
      pending.set(url, promise);
      return promise;
    },
  };
}

function assetError(url: string, cause: unknown): KinemaComposeError {
  if (cause instanceof KinemaComposeError) {
    return new KinemaComposeError(cause.code, `could not load "${url}": ${cause.message}`, { details: { url }, cause });
  }
  const reason = cause instanceof Error ? cause.message : String(cause);
  return new KinemaComposeError('ASSET_NOT_FOUND', `could not load "${url}": ${reason}`, {
    hint: 'check the file exists under the entry folder and the path is relative to the entry file',
    details: { url },
    cause,
  });
}

const gltfCache = createAssetCache<GLTF>((url) => new GLTFLoader().loadAsync(url));
const hdrCache = createAssetCache<THREE.DataTexture>((url) => new RGBELoader().loadAsync(url));
const typefaceCache = createAssetCache<TypefaceData>(async (url) => {
  const res = await fetch(url);
  if (!res.ok) {
    throw new KinemaComposeError('ASSET_NOT_FOUND', `typeface ${url} answered ${res.status}`, {
      hint: 'write it with tools/typeface.py <font.ttf> <out.json> into the entry folder',
      details: { url },
    });
  }
  return (await res.json()) as TypefaceData;
});

/** Load a three.js typeface JSON (tools/typeface.py) by URL. Cached per URL. */
export function loadTypeface(url: string): Promise<TypefaceData> {
  return typefaceCache.request(url);
}

/** Load a glTF or .glb by URL. Cached per URL. */
export function loadGltf(url: string): Promise<GLTF> {
  return gltfCache.request(url);
}

/** Load a Radiance .hdr by URL as an equirectangular texture. Cached per URL. */
export function loadHdr(url: string): Promise<THREE.DataTexture> {
  return hdrCache.request(url);
}

/**
 * Turn a path relative to the entry file into a URL on the render session's asset server. Absolute
 * paths and remote URLs are refused: frames must not depend on the file system or the network.
 */
export function assetUrl(src: string): string {
  if (/^(https?|ftp|ws|wss|file|data|blob):/i.test(src) || /^[A-Za-z]:[\\/]/.test(src) || src.startsWith('/')) {
    throw new KinemaComposeError('ASSET_NOT_FOUND', `asset "${src}" must be a path relative to the entry file`, {
      hint: 'put the file in the entry folder and refer to it with a relative path',
      details: { src },
    });
  }
  if (store.assetServer === undefined) {
    throw new KinemaComposeError('ASSET_NOT_FOUND', `asset "${src}" cannot be served outside a render session`, {
      hint: 'run through `kc render` or `kin compose bake`',
      details: { src },
    });
  }
  return new URL(src, store.assetServer).href;
}

// ---------------------------------------------------------------------------------------------
// React gates

/** Shared gate: returns the value once loaded, holding the frame with delayRender until then. */
function useLoaded<T>(cache: AssetCache<T>, src: string, label: string): T | undefined {
  // Server renders (no asset server) draw nothing here; the browser effect below resolves and checks the path.
  const url = store.assetServer === undefined ? '' : assetUrl(src);
  const cached = cache.peek(url);
  const [arrived, setArrived] = useState<{ url: string; value: T } | undefined>(undefined);
  const value = cached ?? (arrived?.url === url ? arrived.value : undefined);
  const handle = useRef<DelayHandle | null>(null);
  const ready = value !== undefined;

  useLayoutEffect(() => {
    if (ready) {
      // Continue only after the commit that shows the loaded value.
      if (handle.current !== null) {
        continueRender(handle.current);
        handle.current = null;
      }
      return;
    }
    const resolved = url === '' ? assetUrl(src) : url;
    const held = delayRender(`${label} ${src}`);
    handle.current = held;
    cache.request(resolved).then(
      (loaded) => setArrived({ url: resolved, value: loaded }),
      (error) => failRender(held, error as KinemaComposeError),
    );
    // The cache and url identify the load; `ready` changes exactly when the value arrives.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url, ready]);

  return value;
}

/** A glTF model, or undefined while it loads. The frame holds until it arrives. */
export function useGltf(src: string): GLTF | undefined {
  return useLoaded(gltfCache, src, 'gltf');
}

/** An HDR environment texture, or undefined while it loads. The frame holds until it arrives. */
export function useHdr(src: string): THREE.DataTexture | undefined {
  return useLoaded(hdrCache, src, 'hdr');
}

/** A typeface for `extrudedText` (tools/typeface.py output), or undefined while it loads. The frame holds until it arrives. */
export function useTypeface(src: string): TypefaceData | undefined {
  return useLoaded(typefaceCache, src, 'typeface');
}

// ---------------------------------------------------------------------------------------------
// Lighting

export interface StudioLightingOptions {
  /** Scale on the HDR environment light. Default 1. */
  envIntensity?: number;
  /** ACES filmic exposure. Default 1. */
  exposure?: number;
  /** Key light intensity. Default 2.2. */
  keyIntensity?: number;
  /** Key light colour. Default white. */
  keyColor?: number | string;
  /** Key light position in world units; it points at the origin. Default [3, 6, 4]. */
  keyPosition?: [number, number, number];
  /** Shadow map side length in texels. Default 2048. */
  shadowMapSize?: number;
  /** Half the width of the orthographic shadow box, in world units. Default 2.5. */
  shadowExtent?: number;
  /** Shadow depth bias. Default -0.0005. */
  shadowBias?: number;
  /** Shadow normal bias, in world units. Default 0.01. */
  shadowNormalBias?: number;
}

export interface StudioLighting {
  readonly key: THREE.DirectionalLight;
  readonly environment: THREE.Texture;
  dispose(): void;
}

/**
 * Light a scene from an HDR: PMREM environment (scene.environment only, not the background), ACES
 * filmic tone mapping with sRGB output, PCF soft shadows, and one soft key light that casts them.
 * Call it once, from <ThreeCanvas setup>. The scene's background is left alone.
 */
export function studioLighting(
  scene: THREE.Scene,
  renderer: THREE.WebGLRenderer,
  hdr: THREE.Texture,
  options: StudioLightingOptions = {},
): StudioLighting {
  const o = {
    envIntensity: options.envIntensity ?? 1,
    exposure: options.exposure ?? 1,
    keyIntensity: options.keyIntensity ?? 2.2,
    keyColor: options.keyColor ?? 0xffffff,
    keyPosition: options.keyPosition ?? ([3, 6, 4] as [number, number, number]),
    shadowMapSize: options.shadowMapSize ?? 2048,
    shadowExtent: options.shadowExtent ?? 2.5,
    shadowBias: options.shadowBias ?? -0.0005,
    shadowNormalBias: options.shadowNormalBias ?? 0.01,
  };

  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = o.exposure;
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;

  const pmrem = new THREE.PMREMGenerator(renderer);
  const target = pmrem.fromEquirectangular(hdr as THREE.Texture);
  pmrem.dispose();
  scene.environment = target.texture;
  scene.environmentIntensity = o.envIntensity;

  const key = new THREE.DirectionalLight(o.keyColor, o.keyIntensity);
  key.position.set(...o.keyPosition);
  key.target.position.set(0, 0, 0);
  key.castShadow = true;
  key.shadow.mapSize.set(o.shadowMapSize, o.shadowMapSize);
  const cam = key.shadow.camera;
  cam.left = -o.shadowExtent;
  cam.right = o.shadowExtent;
  cam.top = o.shadowExtent;
  cam.bottom = -o.shadowExtent;
  cam.near = 0.5;
  cam.far = 40;
  cam.updateProjectionMatrix();
  key.shadow.bias = o.shadowBias;
  key.shadow.normalBias = o.shadowNormalBias;
  scene.add(key);
  scene.add(key.target);

  return {
    key,
    environment: target.texture,
    dispose() {
      target.dispose();
      key.shadow.map?.dispose();
    },
  };
}

/**
 * A flat ground at height `y` that receives shadows and shows nothing else. Over a flat background
 * colour it reads as one soft contact shadow. `opacity` is the darkest the shadow gets (0 to 1).
 */
export function shadowCatcher(scene: THREE.Scene, y: number, size: number, opacity = 0.35): THREE.Mesh {
  const material = new THREE.ShadowMaterial({ opacity, depthWrite: false });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(size, size), material);
  mesh.rotation.x = -Math.PI / 2;
  mesh.position.y = y;
  mesh.receiveShadow = true;
  mesh.renderOrder = -1;
  scene.add(mesh);
  return mesh;
}

// ---------------------------------------------------------------------------------------------
// Model

/**
 * Wrap a loaded glTF in a group, scale it so its largest dimension is `targetSize` world units,
 * and move it so the middle of its base sits at the origin (y = 0 at the bottom of the bounding
 * box). Every mesh casts and receives shadows. Returns the group; add that to the scene.
 */
export function normaliseModel(gltf: { scene: THREE.Object3D }, targetSize: number): THREE.Group {
  if (!(targetSize > 0)) {
    throw new KinemaComposeError('BAD_ARGS', `normaliseModel targetSize must be > 0, got ${targetSize}`);
  }
  const root = new THREE.Group();
  root.add(gltf.scene);
  root.updateMatrixWorld(true);
  const first = new THREE.Box3().setFromObject(root);
  const size = first.getSize(new THREE.Vector3());
  const largest = Math.max(size.x, size.y, size.z);
  if (!(largest > 0)) {
    throw new KinemaComposeError('BAD_ARGS', 'normaliseModel: the model has no extent');
  }
  root.scale.setScalar(targetSize / largest);
  root.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(root);
  const centre = box.getCenter(new THREE.Vector3());
  root.position.set(-centre.x, -box.min.y, -centre.z);
  root.updateMatrixWorld(true);
  root.traverse((node) => {
    if (node instanceof THREE.Mesh) {
      node.castShadow = true;
      node.receiveShadow = true;
    }
  });
  return root;
}
