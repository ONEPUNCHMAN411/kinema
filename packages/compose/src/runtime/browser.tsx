/**
 * The page side of the renderer. The CLI bundles an entry together with this file and loads
 * it in headless Chrome; `window.__kinema` is the only surface the CLI drives.
 *
 * `seek` sets the active composition and frame, renders synchronously with React, then waits
 * for every delayRender handle. Nothing here runs on a timer except those handle deadlines.
 */

import { createElement, type ComponentType } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { flushSync } from 'react-dom';
import type { VideoConfig } from '../context.ts';
import { clearDelays, waitForDelays } from '../async/delay.ts';
import { KinemaComposeError, toErrorJSON, type KinemaErrorJSON } from '../errors.ts';
import { store, type AudioPlacement, type PreviewQuality } from './store.ts';
import { readText, type TextSample } from './text.ts';
import { readCamera, readCoverage, readDeclaredCuts, readInk3D, readMotion, type CameraSample, type CoverageSample, type DeclaredCut, type Ink3DSample, type MotionSample } from './motion.ts';
import { readCurves, type CurveSamples } from '../anim/graph.ts';

export interface SeekRequest {
  compositionId: string;
  frame: number;
  props?: Record<string, unknown>;
  timeoutMs?: number;
}

export type SeekResult = { ok: true } | { ok: false; error: KinemaErrorJSON };

export interface AudioSamples {
  src: string;
  startFrame: number;
  endFrame: number;
  /** Gain for each frame in [startFrame, endFrame), rounded to 6 decimals. */
  samples: number[];
}

export type CollectResult = { ok: true; audio: AudioSamples[] } | { ok: false; error: KinemaErrorJSON };

export interface KinemaPageApi {
  /** `preview` is set only by the live preview player (`kc preview`); bakes never pass it. */
  configure(options: { assetBase?: string; assetServer?: string; preview?: PreviewQuality | null; aovs?: string[]; exr?: string[]; film?: 'pack' | 'traced'; take?: string; tune?: import('../three/tune.ts').Tune }): void;
  /** What is in the scene of the current frame, heaviest first (kc tune). */
  sceneCost?(): import('../three/tune.ts').SceneCost | null;
  /** The 3D canvases of the current frame, and the keys set by hand: read them, or put others in their place (drawn at the next seek). */
  stages?(): import('./store.ts').Stage[];
  keys?(compositionId: string, take?: string): import('../edit/hands.ts').KeysFile | null;
  setKeys?(compositionId: string, take: string, file: import('../edit/hands.ts').KeysFile | null): void;
  /** The current frame's float passes (`kc render --exr`), or null when nothing drew them. */
  readExr?(): import('../three/passes.ts').FloatFrame | null;
  /** The current frame's render passes (`kc render --aovs`) as PNG data URLs; call after seek. */
  readAovs?(): Record<string, string>;
  seek(request: SeekRequest): Promise<SeekResult>;
  /** Walk every frame to collect <Audio>; `props` must be the render's props so canvases mount the same way. */
  collectAudio(compositionId: string, props?: Record<string, unknown>): Promise<CollectResult>;
  /** The text visible on the current frame; call after seek. */
  readText(): TextSample[];
  /** The elements moving on the current frame; call after seek. */
  readMotion(): MotionSample[];
  /** The 3D camera pose a canvas reported for the current frame, if any; call after seek. */
  readCamera(): CameraSample | null;
  /** Ink visibility of the 3D type on the current frame (bakes, motion-sample frames); call after seek. */
  readInk3D(): Ink3DSample | null;
  /** Screen share of tier-tagged objects on the current frame (bakes, motion-sample frames). */
  readCoverage?(): CoverageSample | null;
  /** Curves registered with showCurves, sampled per frame (the preview graph panel, O11). */
  readCurves?(fps: number, frames: number): CurveSamples[];
  /** The cuts the film declared with declareCuts (HARD-CUT). */
  readDeclaredCuts(): DeclaredCut[];
  compositions(): VideoConfig[];
}

declare global {
  interface Window {
    __kinema?: KinemaPageApi;
  }
}

/** Mount the entry root and expose `window.__kinema`. Called once by the bundle entry. */
export function mountRuntime(Root: ComponentType, container?: HTMLElement): KinemaPageApi {
  const host = container ?? ensureHost();
  store.keys = (globalThis as { __KINEMA_KEYS__?: typeof store.keys }).__KINEMA_KEYS__ ?? {};
  let captured: unknown;
  const reactRoot: Root = createRoot(host, {
    onUncaughtError: (error) => {
      captured ??= error;
    },
    onCaughtError: (error) => {
      captured ??= error;
    },
  });
  const render = (): void => {
    captured = undefined;
    flushSync(() => reactRoot.render(createElement(Root)));
    if (captured !== undefined) throw captured;
  };
  // Errors from effects (a canvas's setup and update run there) arrive after render() returns; seek
  // checks for them once the frame has settled, so they fail the render instead of leaving a blank page.
  const late = (): void => {
    if (captured !== undefined) {
      const e = captured;
      captured = undefined;
      throw e;
    }
  };

  // First render with no active composition only registers every <Composition>.
  store.activeId = null;
  render();

  const api: KinemaPageApi = {
    configure(options) {
      if (options.assetBase !== undefined) store.assetBase = options.assetBase;
      if (options.assetServer !== undefined) store.assetServer = options.assetServer;
      if (options.preview !== undefined) store.preview = options.preview;
      if (options.aovs !== undefined) store.aovs = options.aovs;
      if (options.exr !== undefined) store.exr = options.exr;
      if (options.film !== undefined) store.film = options.film;
      if (options.take !== undefined) store.take = options.take;
      if (options.tune !== undefined) store.tune = Object.keys(options.tune).length ? options.tune : undefined;
    },
    sceneCost() {
      return [...store.stages][0]?.cost?.() ?? null;
    },
    stages() {
      return [...store.stages];
    },
    keys(id, take) {
      return store.keys?.[id]?.[take ?? store.take ?? ''] ?? null;
    },
    setKeys(id, take, file) {
      const all = ((store.keys ??= {})[id] ??= {});
      if (file) all[take] = file; else delete all[take];
    },
    readExr() {
      return store.exrFrame;
    },
    readAovs() {
      return store.aovFrame;
    },
    compositions() {
      return [...store.compositions.values()];
    },
    readText() {
      return readText();
    },
    readMotion() {
      return readMotion();
    },
    readCamera() {
      return readCamera();
    },
    readInk3D() {
      return readInk3D();
    },
    readCoverage() {
      return readCoverage();
    },
    readCurves(fps: number, frames: number) {
      return readCurves(fps, frames);
    },
    readDeclaredCuts() {
      return readDeclaredCuts();
    },
    async seek(request) {
      try {
        await seekInternal(request, render);
        late();
        return { ok: true };
      } catch (error) {
        return { ok: false, error: toErrorJSON(error) };
      }
    },
    async collectAudio(compositionId, props) {
      try {
        return { ok: true, audio: await collectInternal(compositionId, render, props) };
      } catch (error) {
        return { ok: false, error: toErrorJSON(error) };
      }
    },
  };
  window.__kinema = api;
  return api;
}

async function seekInternal(request: SeekRequest, render: () => void): Promise<void> {
  const config = store.compositions.get(request.compositionId);
  if (config === undefined) {
    throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition with id "${request.compositionId}"`, {
      details: { available: [...store.compositions.keys()] },
    });
  }
  if (!Number.isInteger(request.frame) || request.frame < 0 || request.frame >= config.durationInFrames) {
    throw new KinemaComposeError(
      'FRAME_OUT_OF_RANGE',
      `frame ${request.frame} is outside [0, ${config.durationInFrames}) for "${config.id}"`,
      { details: { frame: request.frame, durationInFrames: config.durationInFrames } },
    );
  }
  clearDelays();
  store.aovFrame = {};
  store.exrFrame = null;
  const host = ensureHost();
  host.style.width = `${config.width}px`;
  host.style.height = `${config.height}px`;
  store.activeId = config.id;
  store.frame = request.frame;
  store.props = request.props ?? {};
  render();
  await waitForDelays(request.timeoutMs);
}

async function collectInternal(compositionId: string, render: () => void, props?: Record<string, unknown>): Promise<AudioSamples[]> {
  const config = store.compositions.get(compositionId);
  if (config === undefined) {
    throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition with id "${compositionId}"`);
  }
  const placements = new Map<string, AudioPlacement>();
  store.audio = placements;
  try {
    for (let frame = 0; frame < config.durationInFrames; frame++) {
      // The same props as the render: a canvas mounted here keeps its setup for the real frames, so a
      // props-dependent setup (a variant, a look) must see the render's props, not the defaults.
      await seekInternal({ compositionId, frame, ...(props !== undefined ? { props } : {}) }, render);
    }
  } finally {
    store.audio = null;
  }
  const ordered = [...placements.values()].sort(
    (a, b) => a.startFrame - b.startFrame || a.src.localeCompare(b.src) || a.key.localeCompare(b.key),
  );
  return ordered.map((placement) => {
    const samples: number[] = [];
    for (let frame = placement.startFrame; frame < placement.endFrame; frame++) {
      const local = frame - placement.startFrame;
      const value = typeof placement.volume === 'function' ? placement.volume(local) : placement.volume;
      if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) {
        throw new KinemaComposeError('BAD_ARGS', `audio "${placement.src}" volume must be a finite number >= 0, got ${String(value)}`, {
          hint: 'volume is a gain: 0 is silent, 1 is unity',
        });
      }
      samples.push(Math.round(value * 1e6) / 1e6);
    }
    return { src: placement.src, startFrame: placement.startFrame, endFrame: placement.endFrame, samples };
  });
}

function ensureHost(): HTMLElement {
  let host = document.getElementById('kc-root');
  if (host === null) {
    host = document.createElement('div');
    host.id = 'kc-root';
    host.style.position = 'relative';
    host.style.overflow = 'hidden';
    document.body.appendChild(host);
  }
  return host;
}
