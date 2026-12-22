/** The moves of an editor, and frames out of video files. */
import { describe, expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { cutting as c, trackLength, type Clip, type Timeline } from '../src/edit/index.ts';
import { VideoFrames } from '../src/render/video.ts';

const clip = (name: string, inn: number, length: number, more: Partial<Clip> = {}): Clip => ({ type: 'clip', name, source: `${name}.mp4`, in: inn, length, ...more });
const line = (): Timeline => ({ name: 'cut', rate: { num: 24, den: 1 }, drop: false, start: 0, tracks: [{ kind: 'video', name: 'V1', items: [clip('a', 10, 50), clip('b', 100, 40), clip('c', 0, 60)] }, { kind: 'audio', name: 'A1', items: [clip('a', 10, 50), clip('b', 100, 40), clip('c', 0, 60)] }] });
/** Which source frame shows at each frame of a track. */
const shown = (t: Timeline, k = 'V1'): string[] => { const out: string[] = []; for (const i of c.trackOf(t, k).items) if (i.type !== 'transition') for (let f = 0; f < i.length; f++) out.push(i.type === 'gap' ? '-' : `${i.name}${i.in + Math.round(f * (i.speed ?? 1))}`); return out; };

describe('cutting', () => {
  test('a split changes nothing that is seen', () => { const t = line(); expect(shown(c.split(t, 70))).toEqual(shown(t)); expect(c.split(t, 70).tracks[0]!.items.length).toBe(4); expect(shown(c.split(t, 50))).toEqual(shown(t)); });
  test('insert moves the rest, overwrite does not', () => { const t = line(); const s = shown(t); const i = shown(c.insert(t, 'V1', 60, clip('x', 5, 10))); expect(i.length).toBe(160); expect(i.slice(60, 70)).toEqual(Array.from({ length: 10 }, (_, k) => `x${5 + k}`)); expect(i.slice(70)).toEqual(s.slice(60)); const o = shown(c.overwrite(t, 'V1', 60, clip('x', 5, 10))); expect(o.length).toBe(150); expect(o.slice(70)).toEqual(s.slice(70)); expect(o.slice(0, 60)).toEqual(s.slice(0, 60)); });
  test('lift leaves a gap, extract closes it, both on every track', () => { const t = line(); const s = shown(t); const l = c.lift(t, undefined, 40, 70); expect(shown(l).slice(40, 70).every((v) => v === '-')).toBe(true); expect(shown(l, 'A1').slice(70)).toEqual(s.slice(70)); const x = c.lift(t, undefined, 40, 70, true); expect(shown(x)).toEqual([...s.slice(0, 40), ...s.slice(70)]); expect(shown(x, 'A1')).toEqual(shown(x)); });
  test('trim, slip, roll and slide do what editors expect', () => {
    const t = line(); const s = shown(t); expect(shown(c.trim(t, 'V1', 1, { head: 5, tail: -3 })).slice(50, 82)).toEqual(s.slice(55, 87)); const p = shown(c.slip(t, 'V1', 1, 7)); expect(p.slice(50, 52)).toEqual(['b107', 'b108']); expect(p.length).toBe(150); expect(p.slice(90)).toEqual(s.slice(90));
    const r = shown(c.roll(t, 'V1', 1, -6)); expect(r.length).toBe(150); expect(r[43]).toBe('a53'); expect(r[44]).toBe('b94'); expect(r.slice(50)).toEqual(s.slice(50)); const d = shown(c.slide(t, 'V1', 1, 4)); expect(d.slice(54, 94)).toEqual(s.slice(50, 90)); expect(d[53]).toBe('a63'); expect(d[94]).toBe('c4'); expect(() => c.trim(t, 'V1', 0, { head: -11 })).toThrow('before its source'); expect(() => c.roll(t, 'V1', 1, 40)).toThrow('use up');
  });
  test('a J cut brings the next voice in early, an L cut lets the last one run on', () => { const t = line(); const j = c.splitEdit(t, 50, 12); expect(shown(j)).toEqual(shown(t)); expect(shown(j, 'A1')[38]).toBe('b88'); expect(shown(j, 'A1')[37]).toBe('a47'); const l = c.splitEdit(t, 50, -8); expect(shown(l, 'A1')[57]).toBe('a67'); expect(shown(l, 'A1')[58]).toBe('b108'); expect(shown(l, 'A1').length).toBe(150); });
  test('a nested stretch opens up to the same pictures', () => { const t = line(); const { outer, inner } = c.nest(t, 'middle', 30, 110); expect(trackLength(outer.tracks[0]!)).toBe(150); expect(outer.tracks[0]!.items.length).toBe(3); expect(shown(c.flatten(outer, { middle: inner }))).toEqual(shown(t)); expect(shown(c.flatten(outer, { middle: inner }), 'A1')).toEqual(shown(t, 'A1')); });
  test('a multicam edit keeps every angle in time', () => { const m = c.multicam('talk', { num: 25, den: 1 }, { wide: { source: 'w.mp4', in: 40 }, close: { source: 'c.mp4', in: 112 } }, [{ at: 0, angle: 'wide' }, { at: 60, angle: 'close' }, { at: 90, angle: 'wide' }], 200, 'close'); const v = shown(m); expect([v[59], v[60], v[90], v.length]).toEqual(['wide99', 'close172', 'wide130', 200]); expect(shown(m, 'A1')[60]).toBe('close172'); });
  test('it says what cannot be played', () => { const t = c.transition(line(), 'V1', 1, 20); expect(c.check(t)).toEqual([]); const bad = c.check(t, { 'a.mp4': 62, 'b.mp4': 130, 'c.mp4': 60 }); console.log(bad.map((b) => `${b.track} ${b.at}: ${b.clip} ${b.what}`).join('; ')); expect(bad.some((b) => b.what.includes('10 frames past the end'))).toBe(true); expect(bad.some((b) => b.what.includes('a has too few'))).toBe(true); });
});

describe('frames of video files', () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'kv-')); const file = path.join(dir, 'count.mkv'); const has = spawnSync('ffmpeg', ['-version']).status === 0;
  // Every frame is a grey of its own: 16 + 2 for each frame.
  if (has) spawnSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', 'nullsrc=s=64x36:r=30:d=3.4,format=gray,geq=lum=16+2*N', '-c:v', 'ffv1', '-g', '20', file]);
  const grey = (f: string) => { const r = spawnSync('ffmpeg', ['-v', 'error', '-i', f, '-f', 'rawvideo', '-pix_fmt', 'gray', '-']); return r.stdout[36 * 32 + 20]!; };
  test.skipIf(!has)('the right one comes at every time, forwards and backwards', async () => { const v = new VideoFrames(path.join(dir, 'cache')); expect((await v.probe(file)).fps).toBe(30); for (const n of [0, 1, 46, 47, 48, 49, 95, 96, 101, 20]) { const g = grey(await v.at(file, n / 30)); expect(Math.abs(g - (16 + 2 * n))).toBeLessThanOrEqual(1); } expect(Math.abs(grey(await v.at(file, 99)) - (16 + 2 * 101))).toBeLessThanOrEqual(1); expect(readFileSync(await v.at(file, 1)).length).toBeGreaterThan(50); }, 60_000);
  test.skipIf(!has)('a preview reads from a light copy', async () => { const big = path.join(dir, 'big.mp4'); spawnSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=s=1920x1080:r=25:d=2', '-pix_fmt', 'yuv420p', '-c:v', 'libx264', '-preset', 'ultrafast', big]); const v = new VideoFrames(path.join(dir, 'cache')); const f = await v.at(big, 1, true); expect(f).toContain('-s'); const p = await v.probe(await v.proxy(big)); expect(p.height).toBe(540); expect(Math.round(p.seconds * p.fps)).toBe(50); rmSync(dir, { recursive: true, force: true }); }, 60_000);
});
