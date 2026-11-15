/**
 * The text manifest: every piece of type a bake drew, merged across the sampled frames.
 *
 * `kin compose bake` writes it next to manifest.json as text-manifest.json. `kin check` reads it
 * for the type detectors (TYPE-MIXED-RUN, TYPE-ITALIC-EMPHASIS, TYPE-FAKE, TYPE-SCALE), because a
 * baked composition is a video layer and its text is otherwise invisible to the document.
 *
 * Sampling: frame 0, the last frame, and every TEXT_SAMPLE_STRIDE-th frame. Text that appears
 * only between samples is missed; that is the price of not reading the DOM on every frame.
 */

import type { TextSample } from '../runtime/text.ts';

export const TEXT_MANIFEST_SCHEMA = 'kinema.compose.text/1';
export const TEXT_MANIFEST_FILE = 'text-manifest.json';
/** Every this many frames the DOM is read (plus the first and last frame). */
export const TEXT_SAMPLE_STRIDE = 6;

export interface TextRun {
  block: string;
  text: string;
  family: string;
  weight: number;
  /** Computed font-style: normal, italic or oblique. */
  style: string;
  /** Font size in CSS px at the composition's own size. */
  size: number;
  colour: string;
  bbox: { x: number; y: number; w: number; h: number };
  first_frame: number;
  last_frame: number;
  small: boolean;
  /** The reason a block gave with data-allow-mixed; absent when the block did not opt out. */
  allow_mixed?: string;
}

export interface TextManifest {
  schema: typeof TEXT_MANIFEST_SCHEMA;
  tool: { name: string; version: string };
  composition: string;
  width: number;
  height: number;
  stride: number;
  sampled_frames: number[];
  runs: TextRun[];
}

/** The frames of a composition the DOM is read on, in order. */
export function textSampleFrames(durationInFrames: number): number[] {
  const out: number[] = [];
  for (let f = 0; f < durationInFrames; f++) {
    if (isTextSampleFrame(f, durationInFrames)) out.push(f);
  }
  return out;
}

export function isTextSampleFrame(frame: number, durationInFrames: number): boolean {
  return frame === 0 || frame === durationInFrames - 1 || frame % TEXT_SAMPLE_STRIDE === 0;
}

/**
 * Merge per-frame samples into runs. A run is one block's text with one style: the same words in
 * the same family, weight, slant, size and colour. Its first and last frame bound where it was seen,
 * and its bbox is the one from the first frame it appeared on.
 */
export function mergeTextSamples(perFrame: ReadonlyArray<{ frame: number; samples: readonly TextSample[] }>): TextRun[] {
  const runs = new Map<string, TextRun>();
  for (const { frame, samples } of perFrame) {
    for (const s of samples) {
      const key = [s.block, s.text, s.family, s.weight, s.style, s.size, s.colour].join('\u0001');
      const seen = runs.get(key);
      if (seen !== undefined) {
        seen.last_frame = Math.max(seen.last_frame, frame);
        seen.small = seen.small || s.small;
        continue;
      }
      runs.set(key, {
        block: s.block,
        text: s.text,
        family: s.family,
        weight: s.weight,
        style: s.style,
        size: s.size,
        colour: s.colour,
        bbox: s.bbox,
        first_frame: frame,
        last_frame: frame,
        small: s.small,
        ...(s.allowMixed !== undefined ? { allow_mixed: s.allowMixed } : {}),
      });
    }
  }
  return [...runs.values()];
}

/** Serialised the same way on every bake: sorted-key free, fixed two-space indent, trailing newline. */
export function textManifestJSON(manifest: TextManifest): string {
  return `${JSON.stringify(manifest, null, 2)}\n`;
}
