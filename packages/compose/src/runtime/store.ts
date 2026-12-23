/**
 * Module-level state shared by the composition components and the browser runtime.
 *
 * Components READ this store during render; only the runtime (the renderer's page hook)
 * WRITES the active composition, frame and props. Nothing here is a clock.
 */

import type { VideoConfig } from '../context.ts';

/** A collected `<Audio>` placement, produced during the audio pass. */
export interface AudioPlacement {
  key: string;
  src: string;
  /** Absolute composition frame where playback starts. */
  startFrame: number;
  /** Absolute composition frame where playback ends (exclusive). */
  endFrame: number;
  volume: number | ((localFrame: number) => number);
}

export interface Stage { scene: import('three').Scene; camera: import('three').PerspectiveCamera; canvas: HTMLCanvasElement; /** The frame of the canvas's own time. */ frame: number; fps: number; /** Drawn by following light; samples a frame has. */ film?: boolean; samples?: number; cost?(): import('../three/tune.ts').SceneCost }

export interface RuntimeStore {
  /** Compositions seen during the most recent render of the entry root. */
  compositions: Map<string, VideoConfig>;
  /** The composition whose content is being rendered; null means only register. */
  activeId: string | null;
  frame: number;
  props: Record<string, unknown>;
  /** Base URL that relative `<Img src>` values resolve against. */
  assetBase: string | undefined;
  /** Base URL of the entry folder served over HTTP (for XHR/fetch loaders). Undefined outside a bake. */
  assetServer: string | undefined;
  /** When non-null, `<Audio>` appends its placements here. */
  audio: Map<string, AudioPlacement> | null;
  /**
   * Live-preview quality, set only by the preview player (`kc preview`); null in every bake. A
   * canvas that honours it draws fewer accumulation samples and a smaller backing buffer. The
   * look (grade, bloom, lens, tone map) is unchanged; only smoothness and sharpness drop.
   */
  preview: PreviewQuality | null;
  /** Render passes a bake asked for (`kc render --aovs`); empty otherwise. */
  aovs: string[];
  /** Float passes a bake asked for (`kc render --exr`); empty otherwise. */
  exr: string[];
  /** Film pictures traced elsewhere: `pack` writes scenes for `kin film trace`, `traced` finishes what it made. */
  film?: 'pack' | 'traced';
  /** Keys set by hand (edit/hands.ts), for each composition and take; the take in use, '' for the plain one. */
  keys?: Record<string, Record<string, import('../edit/hands.ts').KeysFile>>;
  take?: string;
  /** Savings a scene is drawn with (three/tune.ts). */
  tune?: import('../three/tune.ts').Tune;
  /** 3D canvases on the page, for tools that work on the scene itself. */
  stages: Set<Stage>;
  /** This frame's float passes, when a 3D canvas drew them. */
  exrFrame: import('../three/passes.ts').FloatFrame | null;
  /** The current frame's passes as PNG data URLs, filled by the canvas after it draws. */
  aovFrame: Record<string, string>;
}

export interface PreviewQuality {
  /** Accumulation samples per frame (bakes use the canvas's own count, 16 by default). */
  samples: number;
  /** Backing-buffer scale in (0, 1]; the canvas is still displayed at full size. */
  scale: number;
}

export const store: RuntimeStore = {
  compositions: new Map(),
  activeId: null,
  frame: 0,
  props: {},
  assetBase: undefined,
  assetServer: undefined,
  audio: null,
  preview: null,
  aovs: [],
  exr: [],
  exrFrame: null,
  stages: new Set(),
  aovFrame: {},
};

/**
 * True while the runtime walks every frame to collect `<Audio>` placements. Nothing is captured in
 * that pass, so canvases skip drawing: a 3D film that draws 20 lens samples a frame would otherwise
 * render its whole length inside one page call before the first real frame (the v6 launch film's
 * 3600 frames ran past the 120 s protocol timeout there).
 */
export function isAudioPass(): boolean {
  return store.audio !== null;
}

/** Reset the render-time parts of the store, keeping registered compositions. */
export function resetActive(): void {
  store.activeId = null;
  store.frame = 0;
  store.props = {};
}
