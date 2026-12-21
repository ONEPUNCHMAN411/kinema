/**
 * OpenTimelineIO JSON reader and writer. Times are converted to the timeline's rate on read.
 */
import type { Rate } from './timecode.ts';
import type { Clip, Gap, Marker, Timeline, Track, Transition } from './timeline.ts';

interface RT { value: number; rate: number }
interface TRange { start_time: RT; duration: RT }
// Only the OTIO fields this module uses.
interface J {
  OTIO_SCHEMA: string; name?: string; metadata?: Record<string, unknown>; kind?: string;
  source_range?: TRange | null; available_range?: TRange; marked_range?: TRange;
  children?: J[]; effects?: J[]; markers?: J[]; tracks?: J; global_start_time?: RT;
  media_reference?: J; media_references?: Record<string, J>; active_media_reference_key?: string;
  target_url?: string; time_scalar?: number; color?: string;
  in_offset?: RT; out_offset?: RT; transition_type?: string;
}

// OTIO rates are floats: 23.976 -> 24000/1001, 29.97 -> 30000/1001, 25 -> 25/1.
const rateOf = (r: number): Rate => (Math.abs(r - Math.round(r)) > 0.01 ? { num: Math.round(r * 1001), den: 1001 } : { num: Math.round(r), den: 1 });

export function readOtio(json: string): Timeline {
  const j = JSON.parse(json) as J;
  if (j.OTIO_SCHEMA !== 'Timeline.1') throw new Error(`not an OTIO timeline: ${j.OTIO_SCHEMA}`);
  const rate = rateOf(j.global_start_time?.rate ?? 24);
  const fps = rate.num / rate.den;
  const conv = (r: RT) => Math.round((r.value * fps) / r.rate);

  const clip = (c: J): Clip => {
    // a null source_range means the media's whole available range
    const ref = c.media_reference ?? (c.active_media_reference_key ? c.media_references?.[c.active_media_reference_key] : undefined);
    const sr = c.source_range ?? ref?.available_range;
    const md = c.metadata;
    return {
      type: 'clip', name: c.name ?? '', source: ref && ref.OTIO_SCHEMA.startsWith('ExternalReference') ? (ref.target_url ?? null) : null,
      reel: ref?.name || undefined, in: sr ? conv(sr.start_time) : 0, length: sr ? conv(sr.duration) : 0,
      speed: c.effects?.find((e) => e.OTIO_SCHEMA.startsWith('LinearTimeWarp'))?.time_scalar,
      markers: c.markers?.length ? c.markers.map((m): Marker => ({ at: conv(m.marked_range!.start_time), length: conv(m.marked_range!.duration), name: m.name ?? '', color: m.color || undefined })) : undefined,
      meta: md && Object.keys(md).length ? md : undefined,
    };
  };

  const item = (c: J): Clip | Gap | Transition => {
    const base = c.OTIO_SCHEMA.split('.')[0];
    if (base === 'Clip') return clip(c);
    if (base === 'Gap') return { type: 'gap', length: c.source_range ? conv(c.source_range.duration) : 0 };
    if (base === 'Transition') return { type: 'transition', kind: /wipe/i.test(c.transition_type ?? '') ? 'wipe' : 'dissolve', before: conv(c.in_offset!), after: conv(c.out_offset!), name: c.name || undefined };
    if (base === 'Stack') throw new Error(`nested sequences are not supported: ${c.name}`);
    throw new Error(`unsupported OTIO schema ${c.OTIO_SCHEMA}`);
  };

  return {
    name: j.name ?? '', rate, drop: !!j.metadata?.drop, start: j.global_start_time ? conv(j.global_start_time) : 0,
    tracks: (j.tracks?.children ?? []).map((tr): Track => ({ kind: tr.kind === 'Audio' ? 'audio' : 'video', name: tr.name ?? '', items: (tr.children ?? []).map(item) })),
  };
}

export function writeOtio(t: Timeline): string {
  const fps = t.rate.num / t.rate.den;
  const rt = (value: number) => ({ OTIO_SCHEMA: 'RationalTime.1', rate: fps, value });
  const range = (start: number, dur: number) => ({ OTIO_SCHEMA: 'TimeRange.1', start_time: rt(start), duration: rt(dur) });
  const itemJ = (it: Clip | Gap | Transition) => {
    if (it.type === 'gap') return { OTIO_SCHEMA: 'Gap.1', name: '', effects: [], markers: [], metadata: {}, source_range: range(0, it.length) };
    if (it.type === 'transition') return { OTIO_SCHEMA: 'Transition.1', name: it.name ?? '', metadata: {}, transition_type: it.kind === 'wipe' ? 'SMPTE_Wipe' : 'SMPTE_Dissolve', in_offset: rt(it.before), out_offset: rt(it.after) };
    // the reel rides on the media reference name; a clip with no source gets a MissingReference
    const ref = it.source
      ? { OTIO_SCHEMA: 'ExternalReference.1', name: it.reel ?? '', metadata: {}, target_url: it.source }
      : { OTIO_SCHEMA: 'MissingReference.1', name: it.reel ?? '', metadata: {} };
    return {
      OTIO_SCHEMA: 'Clip.2', name: it.name, metadata: it.meta ?? {},
      effects: it.speed === undefined ? [] : [{ OTIO_SCHEMA: 'LinearTimeWarp.1', effect_name: 'LinearTimeWarp', name: '', metadata: {}, time_scalar: it.speed }],
      markers: (it.markers ?? []).map((m) => ({ OTIO_SCHEMA: 'Marker.2', name: m.name, color: m.color ?? '', comment: '', metadata: {}, marked_range: range(m.at, m.length) })),
      active_media_reference_key: 'DEFAULT_MEDIA', media_references: { DEFAULT_MEDIA: ref }, source_range: range(it.in, it.length),
    };
  };
  return JSON.stringify({
    OTIO_SCHEMA: 'Timeline.1', name: t.name, metadata: { drop: t.drop }, global_start_time: rt(t.start),
    tracks: {
      OTIO_SCHEMA: 'Stack.1', name: 'tracks', effects: [], markers: [], metadata: {}, source_range: null,
      children: t.tracks.map((tk) => ({ OTIO_SCHEMA: 'Track.1', kind: tk.kind === 'audio' ? 'Audio' : 'Video', name: tk.name, children: tk.items.map(itemJ), effects: [], markers: [], metadata: {}, source_range: null })),
    },
  }, null, 1);
}
