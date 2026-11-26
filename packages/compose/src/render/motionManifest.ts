/**
 * The motion manifest: what moved on the sampled frames, as tracks.
 *
 * `kin compose bake` writes it next to manifest.json as motion-manifest.json. `kin check` reads it
 * for CAMERA-LINEAR, CAMERA-ACCEL, CAMERA-ROLL and CAMERA-FROZEN: a baked composition is a video
 * layer, so the document cannot see the motion inside it, and before this file existed every
 * motion detector reported a clean film no matter what the beat did.
 *
 * Sampling is every MOTION_SAMPLE_STRIDE-th frame plus the first and last, the same shape as the
 * text manifest. A move shorter than the stride can fall between samples; the stride is 3 frames,
 * which is short enough for an impulse and long enough not to slow a bake.
 */

import type { CameraSample, CoverageSample, Ink3DSample, MotionSample } from '../runtime/motion.ts';

export const MOTION_MANIFEST_SCHEMA = 'kinema.compose.motion/1';
export const MOTION_MANIFEST_FILE = 'motion-manifest.json';
/** Every this many frames the DOM is read, plus the first and last frame. */
export const MOTION_SAMPLE_STRIDE = 3;

/** One element's motion across the sampled frames of a bake. */
export interface MotionTrack {
  id: string;
  /** How the element was named: data-motion, data-layer, or a structural path. */
  named: string;
  /** Composition frame of each sample, ascending. */
  frames: number[];
  /** One [a,b,c,d,e,f] matrix per sample. */
  matrices: number[][];
  /** One opacity per sample. */
  opacities: number[];
  /** The box of the first sample, in composition pixels. */
  box: { x: number; y: number; w: number; h: number };
}

/** The 3D camera a canvas drew, one entry per sampled frame that reported one. */
export interface CameraTrack {
  frames: number[];
  eye: number[][];
  look: number[][];
  fov: number[];
}

export interface MotionManifest {
  schema: typeof MOTION_MANIFEST_SCHEMA;
  tool: { name: string; version: string };
  composition: string;
  width: number;
  height: number;
  stride: number;
  sampled_frames: number[];
  tracks: MotionTrack[];
  /** Present only when a canvas reported a camera; older manifests have no such key. */
  camera?: CameraTrack;
  /**
   * Present only when a canvas probed 3D type: per sampled frame, each word's glyphs with the pixels
   * they would cover alone (expected) and still show in the full scene (visible). Read by TYPE-INK-HIDDEN.
   */
  ink3d?: Array<{ frame: number; words: Ink3DSample['words'] }>;
  /** Present only when a canvas tagged objects with setTier: per sampled frame, each one's screen share. Read by ASSET-TIER. */
  coverage?: Array<{ frame: number; objects: CoverageSample['objects']; vfx?: CoverageSample['vfx'] }>;
  /** Cuts the film declared on purpose (declareCuts), as composition frames; read by HARD-CUT. */
  declared_cuts?: Array<{ frame: number; reason: string }>;
}

/** True on a frame the motion is read on: the first, the last, and every stride. */
export function isMotionSampleFrame(frame: number, durationInFrames: number): boolean {
  return frame === 0 || frame === durationInFrames - 1 || frame % MOTION_SAMPLE_STRIDE === 0;
}

/** The frames of a composition the DOM is read on, in order. */
export function motionSampleFrames(durationInFrames: number): number[] {
  const out: number[] = [];
  for (let f = 0; f < durationInFrames; f++) {
    if (isMotionSampleFrame(f, durationInFrames)) out.push(f);
  }
  return out;
}

/**
 * Merge per-frame samples into one track per element, in first-seen order.
 *
 * A track is kept only when it moves somewhere in the bake: two different matrices, or two different
 * opacities. The page reports every element with a non-identity transform, which includes anything
 * centred with `translate(-50%, -50%)` or pinned by a constant offset; those elements look like
 * motion to a per-frame read but never move, and a constant track makes CAMERA-FROZEN fire once per
 * sample — a film with eleven such wrappers reported seventy-nine frozen runs in one beat. A track
 * that moves and then holds still is still kept: the stall is what CAMERA-FROZEN is for.
 */
export function mergeMotionSamples(
  perFrame: ReadonlyArray<{ frame: number; samples: readonly MotionSample[] }>,
): MotionTrack[] {
  const tracks = new Map<string, MotionTrack>();
  for (const { frame, samples } of perFrame) {
    for (const s of samples) {
      let track = tracks.get(s.id);
      if (track === undefined) {
        track = {
          id: s.id,
          named: s.named,
          frames: [],
          matrices: [],
          opacities: [],
          box: s.box,
        };
        tracks.set(s.id, track);
      }
      track.frames.push(frame);
      track.matrices.push([...s.matrix]);
      track.opacities.push(s.opacity);
    }
  }
  return [...tracks.values()].filter(moves);
}

/** True when the track changes transform or opacity at least once across its samples. */
function moves(track: MotionTrack): boolean {
  const first = track.matrices[0];
  const firstOpacity = track.opacities[0];
  for (let i = 1; i < track.matrices.length; i++) {
    const m = track.matrices[i];
    if (m.some((v, k) => Math.abs(v - (first[k] ?? 0)) > 1e-6)) return true;
    if (Math.abs(track.opacities[i] - firstOpacity) > 1e-6) return true;
  }
  return false;
}

/** Serialised the same way on every bake: two-space indent, trailing newline. */
/** Merge per-frame camera reports into one track, or undefined when no frame reported a camera. */
export function mergeCameraSamples(perFrame: ReadonlyArray<{ frame: number; camera: CameraSample | null }>): CameraTrack | undefined {
  const track: CameraTrack = { frames: [], eye: [], look: [], fov: [] };
  for (const { frame, camera } of perFrame) {
    if (camera === null) continue;
    track.frames.push(frame);
    track.eye.push([...camera.eye]);
    track.look.push([...camera.look]);
    track.fov.push(camera.fov);
  }
  return track.frames.length > 0 ? track : undefined;
}

export function motionManifestJSON(manifest: MotionManifest): string {
  return `${JSON.stringify(manifest, null, 2)}\n`;
}
