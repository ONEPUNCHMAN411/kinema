/** Plays a `Timeline`: pictures with their dissolves and wipes, lower tracks under higher ones, sound with its fades. */
import type { CSSProperties, ReactNode } from 'react';
import { Audio } from '../components/Audio.tsx';
import { Video } from '../components/media.tsx';
import { Sequence } from '../components/Sequence.tsx';
import { useFrame, useVideoConfig } from '../context.ts';
import { NEST, starts } from './ops.ts';
import { trackLength, type Clip, type Timeline, type Track } from './timeline.ts';

export interface CutProps {
  timeline: Timeline;
  /** Timelines that clips with the source `timeline:name` stand for. */
  library?: Record<string, Timeline>;
  /** Path of a source, relative to the entry file. Default: the source itself. */
  media?: (source: string) => string;
  /** First timecode frame of a source, when its `in` points count from a tape's clock (EDL, OTIO). */
  first?: Record<string, number>;
  fit?: 'cover' | 'contain';
  /** Look of one clip, or something around it: titles, a grade, a move. */
  dress?: (clip: Clip, picture: ReactNode) => ReactNode;
  /** 'video' or 'audio' plays only that. */
  only?: 'video' | 'audio';
}
interface Part { clip: Clip; from: number; length: number; /** Frames that it starts before its cut and runs on after. */ early: number; late: number; kind: 'dissolve' | 'wipe' }
/** Every clip of a track with the frames its transitions borrow. */
export function parts(k: Track): Part[] { const s = starts(k); const out: Part[] = []; k.items.forEach((c, i) => { if (c.type !== 'clip') return; const a = k.items[i - 1]; const b = k.items[i + 1]; const early = a?.type === 'transition' ? a.before : 0; const late = b?.type === 'transition' ? b.after : 0; out.push({ clip: c, from: s[i]! - early, length: c.length + early + late, early, late, kind: a?.type === 'transition' ? a.kind : 'dissolve' }); }); return out; }
/** How much of a transition into a clip has passed, 0 to 1. `f` counts from the clip's first shown frame. */
export const passed = (f: number, long: number): number => (long <= 0 ? 1 : Math.min(1, Math.max(0, (f + 0.5) / long)));

function Fading({ long, kind, children }: { long: number; kind: 'dissolve' | 'wipe'; children: ReactNode }) { const f = useFrame(); const p = passed(f, long); const style: CSSProperties = { position: 'absolute', inset: 0, ...(p >= 1 ? {} : kind === 'wipe' ? { clipPath: `inset(0 ${(100 * (1 - p)).toFixed(3)}% 0 0)` } : { opacity: p }) }; return <div style={style}>{children}</div>; }
export function Cut(props: CutProps) {
  const { timeline: t, library = {}, media = (s) => s, first = {}, fit = 'cover', dress, only } = props; const { fps } = useVideoConfig(); const rate = t.rate.num / t.rate.den; if (Math.abs(rate - fps) > 0.01) throw new Error(`the timeline "${t.name}" runs at ${rate.toFixed(3)} frames a second and the composition at ${fps}: they must be the same`);
  const video = t.tracks.filter((k) => k.kind === 'video'); const audio = t.tracks.filter((k) => k.kind === 'audio');
  return <div style={{ position: 'absolute', inset: 0, overflow: 'hidden' }}>
    {only !== 'audio' && video.map((k, n) => <div key={`v${n}`} style={{ position: 'absolute', inset: 0 }}>{parts(k).map((p, i, all) => { const c = p.clip; const inn = c.in - (first[c.source ?? ''] ?? 0) - p.early * (c.speed ?? 1); const into = p.early + (i > 0 && all[i - 1]!.late ? all[i - 1]!.late : 0); if (!c.source) return null; const inner = c.source.startsWith(NEST) ? library[c.source.slice(NEST.length)] : undefined; if (c.source.startsWith(NEST) && !inner) throw new Error(`no timeline called ${c.source.slice(NEST.length)} in the library`);
      const picture = inner ? <Sequence from={-Math.round(inn)}><Cut {...props} timeline={inner} only="video" /></Sequence> : <Video src={media(c.source)} startFrom={inn} speed={c.speed ?? 1} style={{ width: '100%', height: '100%', objectFit: fit }} />; return <Sequence key={i} from={p.from} durationInFrames={p.length}><Fading long={p.early ? into : 0} kind={p.kind}>{dress ? dress(c, picture) : picture}</Fading></Sequence>; })}</div>)}
    {only !== 'video' && audio.map((k, n) => parts(k).map((p, i, all) => { const c = p.clip; if (!c.source) return null; const inn = Math.round(c.in - (first[c.source] ?? 0) - p.early); const gain = typeof c.meta?.gain === 'number' ? 10 ** (c.meta.gain / 20) : 1; const [a, b] = [p.early ? p.early + (all[i - 1]?.late ?? 0) : 0, p.late ? p.late + (all[i + 1]?.early ?? 0) : 0]; const inner = c.source.startsWith(NEST) ? library[c.source.slice(NEST.length)] : undefined; if (c.source.startsWith(NEST)) return inner ? <Sequence key={`a${n}-${i}`} from={p.from} durationInFrames={p.length}><Sequence from={-inn}><Cut {...props} timeline={inner} only="audio" /></Sequence></Sequence> : null;
      // Equal power, so the middle of a crossfade is no quieter.
      return <Sequence key={`a${n}-${i}`} from={p.from} durationInFrames={p.length}><Audio src={media(c.source)} startFrom={inn} durationInFrames={p.length} volume={(f) => gain * Math.sin((Math.PI / 2) * passed(f, a)) * (b ? Math.sin((Math.PI / 2) * passed(p.length - 1 - f, b)) : 1)} /></Sequence>; }))}
  </div>;
}
/** Frames a timeline lasts. */
export const cutLength = (t: Timeline): number => Math.max(1, ...t.tracks.map(trackLength));
