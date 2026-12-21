import { describe, expect, test } from 'bun:test';
import { formatTimecode, parseTimecode, readEdl, readOtio, trackLength, writeEdl, writeOtio, type Clip, type Rate, type Timeline } from '../src/edit/index.ts';

const NTSC: Rate = { num: 30000, den: 1001 }; const FILM: Rate = { num: 24, den: 1 }; const PAL: Rate = { num: 25, den: 1 };
const EDL = `TITLE:  MY CUT v3
FCM: NON-DROP FRAME

001  A001C002 V     C        01:00:10:00 01:00:14:00 10:00:00:00 10:00:04:00
* FROM CLIP NAME: OPENING.MOV
* SOURCE FILE: /media/A001C002.mov
002  A001C003 V     C        02:00:00:12 02:00:02:12 10:00:05:00 10:00:07:00
* FROM CLIP NAME:  WALK
003  A001C003 V     C        02:00:02:12 02:00:02:12 10:00:07:00 10:00:07:00
003  B002     V     D    012 05:00:00:00 05:00:03:00 10:00:07:00 10:00:10:00
* FROM CLIP NAME: WALK
* TO CLIP NAME: RUN
004  B003     B     C        00:00:01:00 00:00:03:00 10:00:10:00 10:00:14:00
M2   B003       012.0                00:00:01:00
`;
const clips = (t: Timeline, k = 0) => t.tracks[k]!.items.filter((i): i is Clip => i.type === 'clip');

describe('timecode', () => {
  test('drop frame', () => { expect(parseTimecode('00:01:00;02', NTSC)).toBe(1800); expect(parseTimecode('00:10:00;00', NTSC)).toBe(17982); expect(parseTimecode('01:00:00;00', NTSC)).toBe(107892); expect(formatTimecode(1799, NTSC, true)).toBe('00:00:59;29'); expect(formatTimecode(1800, NTSC, true)).toBe('00:01:00;02'); expect(formatTimecode(17982, NTSC, true)).toBe('00:10:00;00'); for (let f = 0; f < 200000; f += 373) expect(parseTimecode(formatTimecode(f, NTSC, true), NTSC)).toBe(f); expect(formatTimecode(3600, { num: 60000, den: 1001 }, true)).toBe('00:01:00;04'); });
  test('non-drop and wrong ones', () => { expect(parseTimecode('01:00:00:00', FILM)).toBe(86400); expect(formatTimecode(86400 + 25, FILM)).toBe('01:00:01:01'); expect(parseTimecode('00:01:00:00', NTSC)).toBe(1800); for (const bad of ['00:00:00:24', '00:61:00:00', 'hello', '00:00:00']) expect(() => parseTimecode(bad, FILM)).toThrow(); expect(() => parseTimecode('00:01:00;00', NTSC)).toThrow(); });
});
describe('EDL', () => {
  test('reads cuts, gaps, dissolves, names, speed and sound', () => {
    const t = readEdl(EDL, FILM); expect(t.name).toBe('MY CUT v3'); expect(t.start).toBe(864000); expect(t.tracks[0]!.items.map((i) => i.type)).toEqual(['clip', 'gap', 'clip', 'transition', 'clip', 'clip']); const [a, b, c, d] = clips(t);
    expect(a).toMatchObject({ name: 'OPENING.MOV', source: '/media/A001C002.mov', reel: 'A001C002', in: 86640, length: 96 }); expect(b).toMatchObject({ name: 'WALK', in: 172812, length: 48 }); expect(c).toMatchObject({ name: 'RUN', reel: 'B002', length: 72 }); expect(t.tracks[0]!.items[3]).toMatchObject({ kind: 'dissolve', before: 0, after: 12 }); expect(d).toMatchObject({ reel: 'B003', in: 24, length: 96, speed: 0.5 }); expect(trackLength(t.tracks[0]!)).toBe(336); const audio = t.tracks.find((x) => x.kind === 'audio')!; expect(trackLength(audio)).toBe(336); expect(audio.items[0]).toEqual({ type: 'gap', length: 240 });
  });
  test('writes what it read', () => { const t = readEdl(EDL, FILM); const again = readEdl(writeEdl(t), FILM); expect(again.start).toBe(t.start); expect(again.tracks[0]!.items).toEqual(t.tracks[0]!.items); const text = writeEdl(t); expect(text).toContain('TITLE: MY CUT v3'); expect(text).toMatch(/001 +A001C002 +V +C +01:00:10:00 01:00:14:00 10:00:00:00 10:00:04:00/); expect(text).toMatch(/B002 +V +D +012 +05:00:00:00 05:00:03:00 10:00:07:00 10:00:10:00/); });
  test('drop frame lists', () => { const t = readEdl('TITLE: D\nFCM: DROP FRAME\n1 R V C 00:00:59;28 00:01:00;04 01:00:00;00 01:00:00;04\n', NTSC); expect(t.drop).toBe(true); expect(clips(t)[0]!.length).toBe(4); expect(writeEdl(t)).toContain('FCM: DROP FRAME'); expect(writeEdl(t)).toContain('00:00:59;28 00:01:00;04 01:00:00;00 01:00:00;04'); });
});
describe('OTIO', () => {
  const rt = (value: number, rate = 25) => ({ OTIO_SCHEMA: 'RationalTime.1', rate, value }); const range = (s: number, d: number, r = 25) => ({ OTIO_SCHEMA: 'TimeRange.1', start_time: rt(s, r), duration: rt(d, r) });
  const media = (url: string, s: number, d: number) => ({ OTIO_SCHEMA: 'ExternalReference.1', metadata: {}, name: '', available_range: range(s, d), target_url: url }); const doc = (children: unknown[], extra: object = {}) => JSON.stringify({ OTIO_SCHEMA: 'Timeline.1', metadata: {}, name: 'cut', global_start_time: rt(90000), tracks: { OTIO_SCHEMA: 'Stack.1', children: [{ OTIO_SCHEMA: 'Track.1', kind: 'Video', name: 'V1', children, effects: [], markers: [], metadata: {}, source_range: null }], effects: [], markers: [], metadata: {}, name: 'tracks', source_range: null }, ...extra });
  const old = { OTIO_SCHEMA: 'Clip.1', name: 'a', effects: [], markers: [], metadata: {}, media_reference: media('file:///a.mov', 1000, 500), source_range: range(1100, 50) };
  const now = { OTIO_SCHEMA: 'Clip.2', name: 'b', effects: [{ OTIO_SCHEMA: 'LinearTimeWarp.1', effect_name: 'LinearTimeWarp', name: '', metadata: {}, time_scalar: 2 }], markers: [{ OTIO_SCHEMA: 'Marker.2', name: 'here', color: 'RED', comment: '', metadata: {}, marked_range: range(20, 0) }], metadata: { x: 1 }, active_media_reference_key: 'DEFAULT_MEDIA', media_references: { DEFAULT_MEDIA: media('b.mov', 10, 80) }, source_range: null };
  const gap = { OTIO_SCHEMA: 'Gap.1', name: '', effects: [], markers: [], metadata: {}, source_range: range(0, 25) }; const mix = { OTIO_SCHEMA: 'Transition.1', name: 'x', metadata: {}, transition_type: 'SMPTE_Dissolve', in_offset: rt(5), out_offset: rt(7) };
  test('reads clips of both ages, gaps, transitions, speed and markers', () => { const t = readOtio(doc([old, gap, mix, now])); expect(t.rate).toEqual(PAL); expect(t.start).toBe(90000); expect(t.tracks[0]!.items[0]).toMatchObject({ type: 'clip', name: 'a', source: 'file:///a.mov', in: 1100, length: 50 }); expect(t.tracks[0]!.items[1]).toEqual({ type: 'gap', length: 25 }); expect(t.tracks[0]!.items[2]).toMatchObject({ kind: 'dissolve', before: 5, after: 7 }); expect(t.tracks[0]!.items[3]).toMatchObject({ name: 'b', in: 10, length: 80, speed: 2, markers: [{ at: 20, length: 0, name: 'here', color: 'RED' }] }); });
  test('converts other rates', () => { const t = readOtio(doc([{ ...old, source_range: range(50, 100, 50) }])); expect(clips(t)[0]).toMatchObject({ in: 25, length: 50 }); });
  test('writes what it read, and an EDL survives the trip', () => { const t = readOtio(doc([old, gap, mix, now])); expect(readOtio(writeOtio(t))).toEqual(t); const j = JSON.parse(writeOtio(t)); expect(j.OTIO_SCHEMA).toBe('Timeline.1'); expect(j.tracks.children[0].children[0].OTIO_SCHEMA).toBe('Clip.2'); const e = readEdl(EDL, FILM); expect(readOtio(writeOtio(e)).tracks).toEqual(e.tracks); });
  test('says what it cannot do', () => { expect(() => readOtio(doc([{ OTIO_SCHEMA: 'Stack.1', name: 'inner', children: [] }]))).toThrow(/inner/); expect(() => readOtio(doc([{ OTIO_SCHEMA: 'Thing.9', name: 'q' }]))).toThrow(/Thing\.9/); expect(() => readOtio('{}')).toThrow(); });
});
