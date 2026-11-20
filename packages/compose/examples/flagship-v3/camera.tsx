/**
 * The film's camera: a continuous push-in with a small lateral drift, running the whole length of
 * a beat.
 *
 * Why it exists: `kin ref motion` measures the picture, not the document, and a typographic beat
 * that holds its layout for two seconds is a dead stretch however well the type is set. `Stage`
 * already pushes 2% over a comp, which is about 0.18 px per sampled frame — under the gate's
 * threshold. This is the same move, in the same direction, at a size that a viewer can feel: 9%
 * over the beat, 36 px across and 13 px up, at constant speed so the picture is never at rest.
 *
 * It is a camera move, not decoration: the content grows toward the viewer, which is what the
 * film's joins do between beats, and it means a hold is a held *frame* rather than a frozen render.
 * The push scales up from 1.0, so a full-bleed plate stays full-bleed; the drift stays inside the
 * margin the push opens.
 */

import type { ReactNode } from 'react';
import { useFrame } from '../../src/index.ts';
import { HEIGHT, WIDTH } from '../flagship-v2/tokens.ts';

/** How much the camera pushes in over a whole beat. */
export const ZOOM = 0.09;
/** How far it drifts over a whole beat, in px. Inside the margin ZOOM opens (43 px at 1080p). */
export const PAN = { x: 36, y: -13 } as const;

/** The camera's transform at a frame of a beat that runs `frames` long. Constant speed. */
export function cameraAt(
  frame: number,
  frames: number,
  zoom: number = ZOOM,
  pan: { x: number; y: number } = PAN,
): { x: number; y: number; scale: number } {
  const t = Math.min(1, Math.max(0, frame / Math.max(1, frames - 1)));
  return { x: pan.x * t, y: pan.y * t, scale: 1 + zoom * t };
}

/**
 * `zoom` and `pan` are per-beat: a beat whose picture is a wordmark on a flat field needs a larger
 * move than one full of type, because edge length is what a measured energy sees.
 */
export function Camera({
  children,
  frames,
  zoom = ZOOM,
  pan = PAN,
}: {
  children: ReactNode;
  frames: number;
  zoom?: number;
  pan?: { x: number; y: number };
}) {
  const frame = useFrame();
  const c = cameraAt(frame, frames, zoom, pan);
  return (
    <div
      style={{
        position: 'absolute',
        left: 0,
        top: 0,
        width: WIDTH,
        height: HEIGHT,
        transform: `translate(${c.x.toFixed(3)}px, ${c.y.toFixed(3)}px) scale(${c.scale.toFixed(5)})`,
        transformOrigin: '50% 50%',
      }}
    >
      {children}
    </div>
  );
}

/** Shared shape for a layer that keeps travelling while the beat holds: px per second, linear. */
export function creep(frame: number, from: number, pxPerSec: number, fps = 60): number {
  return Math.max(0, frame - from) * (pxPerSec / fps);
}
