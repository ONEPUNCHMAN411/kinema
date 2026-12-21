/**
 * Edit-list model shared by the EDL and OTIO readers and writers. All times are whole frames at the
 * timeline's rate.
 */
import type { Rate } from './timecode.ts';

export interface Clip { type: 'clip'; name: string; source: string | null; reel?: string; in: number; length: number; speed?: number; markers?: Marker[]; meta?: Record<string, unknown> } // in = first source frame, timecode based
export interface Gap { type: 'gap'; length: number }
export interface Transition { type: 'transition'; kind: 'dissolve' | 'wipe'; before: number; after: number; name?: string } // sits between two items; before/after = frames it reaches into each side
export interface Marker { at: number; length: number; name: string; color?: string } // at: source frame, like Clip.in
export interface Track { kind: 'video' | 'audio'; name: string; items: Array<Clip | Gap | Transition> }
export interface Timeline { name: string; rate: Rate; drop: boolean; start: number; tracks: Track[] } // start: timecode of the first frame

// Transitions take no time on the track: the items on either side keep their lengths.
export function trackLength(t: Track): number {
  return t.items.reduce((sum, i) => sum + (i.type === 'transition' ? 0 : i.length), 0);
}
