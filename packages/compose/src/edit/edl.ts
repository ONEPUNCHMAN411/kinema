/**
 * CMX 3600 EDL reader and writer.
 */
import { formatTimecode, parseTimecode, type Rate } from './timecode.ts';
import type { Clip, Gap, Timeline, Track, Transition } from './timeline.ts';

interface Note { from?: string; to?: string; source?: string; speed?: number }
interface Row { reel: string; ch: string; v: boolean; a: boolean; wipe: boolean; dur?: number; srcIn: number; srcOut: number; recIn: number; recOut: number; num: string }

// Comment and M2 lines belong to the event above them.
function parseNotes(lines: string[], rate: Rate): Note {
  const n: Note = {};
  for (const l of lines) {
    const m = /^\*\s*(FROM CLIP NAME|TO CLIP NAME|SOURCE FILE):\s*(.*)$/i.exec(l);
    if (m) {
      const k = m[1].toUpperCase(), v = m[2].trim();
      if (k === 'SOURCE FILE') n.source = v;
      else if (k === 'TO CLIP NAME') n.to = v;
      else n.from = v;
    } else if (/^M2\s/i.test(l)) n.speed = Number(l.split(/\s+/)[2]) / (rate.num / rate.den); // fps / timeline fps
  }
  return n;
}

export function readEdl(text: string, rate: Rate): Timeline {
  let name = '', drop = false;
  const evs: { num: string; toks: string[][]; notes: string[] }[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) continue;
    if (line.startsWith('*') || /^M2\s/i.test(line)) evs.at(-1)?.notes.push(line);
    else if (/^\d+\s/.test(line)) {
      const t = line.split(/\s+/), last = evs.at(-1);
      // consecutive lines with one event number are one event (a dissolve is two lines)
      if (last && last.num === t[0]) last.toks.push(t);
      else evs.push({ num: t[0], toks: [t], notes: [] });
    } else if (/^TITLE:/i.test(line)) name = line.slice(6).trim();
    else if (/^FCM:/i.test(line)) drop = /^FCM:\s*DROP/i.test(line);
  }

  const events = evs.map((e) => ({
    notes: parseNotes(e.notes, rate),
    rows: e.toks.map((t): Row => {
      const [srcIn, srcOut, recIn, recOut] = t.slice(-4).map((x) => parseTimecode(x, rate, drop));
      const ch = t[2].toUpperCase(), edit = t[3].toUpperCase();
      return { num: e.num, reel: t[1], ch, v: ch === 'B' || ch.includes('V'), a: ch === 'B' || ch.startsWith('A'), wipe: edit.startsWith('W'), dur: /^[DW]/.test(edit) ? Number(t[4]) : undefined, srcIn, srcOut, recIn, recOut };
    }),
  }));

  // The timeline starts at the first record frame; each track then fills holes with gaps.
  const all = events.flatMap((e) => e.rows);
  const start = all.reduce((m, r) => Math.min(m, r.recIn), all[0]?.recIn ?? 0);
  const tracks = new Map<string, Track>([['V', { kind: 'video', name: 'V', items: [] }]]);
  const at = new Map<string, number>([['V', start]]);
  const put = (key: string, kind: Track['kind'], recIn: number, item: Clip | Gap | Transition) => {
    if (!tracks.has(key)) { tracks.set(key, { kind, name: key, items: [] }); at.set(key, start); }
    const t = tracks.get(key)!, c = at.get(key)!;
    if (recIn > c) t.items.push({ type: 'gap', length: recIn - c });
    t.items.push(item);
    if (item.type !== 'transition') at.set(key, recIn + item.length);
  };

  for (const e of events) for (const r of e.rows) {
    // a dissolve's incoming line carries the duration; its outgoing line is a zero-length cut
    if (r.dur !== undefined && r.v) put('V', 'video', r.recIn, { type: 'transition', kind: r.wipe ? 'wipe' : 'dissolve', before: 0, after: r.dur });
    const len = r.recOut - r.recIn;
    if (len <= 0) continue;
    const n = e.notes;
    const item: Clip | Gap = r.reel.toUpperCase() === 'BL'
      ? { type: 'gap', length: len }
      : { type: 'clip', name: n.to || n.from || r.reel, source: n.source ?? null, reel: r.reel, in: r.srcIn, length: len, ...(n.speed === undefined ? {} : { speed: n.speed }) };
    if (r.v) put('V', 'video', r.recIn, { ...item });
    // a B line's audio gets its own track, laid out from the timeline start
    if (r.a) put(r.ch === 'B' ? `B${r.num}` : r.ch.split('/')[0], 'audio', r.recIn, { ...item });
  }
  return { name, rate, drop, start, tracks: [...tracks.values()] };
}

export function writeEdl(t: Timeline, o: { track?: number } = {}): string {
  const tc = (f: number) => formatTimecode(f, t.rate, t.drop);
  const fps = t.rate.num / t.rate.den;
  const srcEnd = (c: Clip) => c.in + Math.round(c.length * Math.abs(c.speed ?? 1));
  const out = [`TITLE: ${t.name}`, `FCM: ${t.drop ? 'DROP' : 'NON-DROP'} FRAME`];
  let n = 0;
  const row = (num: number, reel: string, ch: string, edit: string, src: number[], rec: number[]) =>
    `${String(num).padStart(3, '0')} ${reel.slice(0, 8).padEnd(8)} ${ch.padEnd(5)} ${edit} ${[...src, ...rec].map(tc).join(' ')}`;

  const write = (tr: Track, ch: string) => {
    let at = t.start, prev: Clip | undefined, pending: Transition | undefined;
    for (const it of tr.items) {
      if (it.type === 'gap') { at += it.length; prev = undefined; continue; }
      if (it.type === 'transition') { pending = it; continue; }
      const num = ++n, reel = it.reel ?? 'AX';
      // a dissolve: the outgoing clip as a zero-length cut, then the incoming clip with the overlap
      if (pending && prev) out.push(row(num, prev.reel ?? 'AX', ch, 'C', [srcEnd(prev), srcEnd(prev)], [at, at]));
      const edit = pending ? `${pending.kind === 'wipe' ? 'W001' : 'D'} ${String(pending.before + pending.after).padStart(3, '0')}` : 'C';
      out.push(row(num, reel, ch, edit, [it.in, srcEnd(it)], [at, at + it.length]));
      // On a dissolve the two names say what goes out and what comes in.
      if (pending && prev) out.push(`* FROM CLIP NAME: ${prev.name}`, `* TO CLIP NAME: ${it.name}`); else out.push(`* FROM CLIP NAME: ${it.name}`);
      if (it.source) out.push(`* SOURCE FILE: ${it.source}`);
      if (it.speed !== undefined) {
        const f = it.speed * fps; // M2 carries fps = speed * timeline fps
        out.push(`M2 ${reel.padEnd(8)} ${(f < 0 ? '-' : '') + Math.abs(f).toFixed(Number.isInteger(fps) ? 1 : 3).padStart(5, '0')} ${tc(it.in)}`);
      }
      at += it.length; prev = it; pending = undefined;
    }
  };
  const v = t.tracks.filter((x) => x.kind === 'video')[o.track ?? 0];
  if (v) write(v, 'V');
  t.tracks.filter((x) => x.kind === 'audio').forEach((tr, i) => write(tr, i ? `A${i + 1}` : 'A'));
  return out.join('\n') + '\n';
}
