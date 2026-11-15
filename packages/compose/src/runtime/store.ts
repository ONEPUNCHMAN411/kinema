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
}

export const store: RuntimeStore = {
  compositions: new Map(),
  activeId: null,
  frame: 0,
  props: {},
  assetBase: undefined,
  assetServer: undefined,
  audio: null,
};

/** Reset the render-time parts of the store, keeping registered compositions. */
export function resetActive(): void {
  store.activeId = null;
  store.frame = 0;
  store.props = {};
}
