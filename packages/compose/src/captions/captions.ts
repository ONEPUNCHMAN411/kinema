/**
 * Captions: parse and write SRT, VTT and ASS karaoke, lay out and split text, check timing, and
 * say which cue and word are on screen at a time. Pure functions, no DOM, no clock.
 */

export interface Word { text: string; start: number; end: number }
export interface Cue { start: number; end: number; text: string; words?: Word[]; speaker?: string }
export type CaptionWord = Word & { state: 'done' | 'now' | 'next' };
export interface CaptionProblem { index: number; code: 'TOO_FAST' | 'TOO_SHORT' | 'TOO_LONG' | 'OVERLAP' | 'GAP_TOO_SMALL' | 'LINE_TOO_WIDE' | 'TOO_MANY_LINES' | 'EMPTY'; message: string }

// Both SRT and VTT times; hours are optional in VTT.
const TIME = /((?:\d+:)?\d+:\d+[.,]\d+)\s*-->\s*((?:\d+:)?\d+:\d+[.,]\d+)/;
// An inline VTT word time, <00:00:01.500>.
const TS = /<((?:\d+:)?\d+:\d+[.,]\d+)>/;
const ENT: Record<string, string> = { amp: '&', lt: '<', gt: '>', nbsp: ' ' };
const decode = (s: string) => s.replace(/&(amp|lt|gt|nbsp);/g, (_, e: string) => ENT[e]!);
const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
// Only real tags: "a < b" is text.
const stripTags = (s: string) => s.replace(/<\/?[a-zA-Z][^<>]*>|<\d[\d:.]*>/g, '');

const blocks = (s: string) => s.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').split(/\n\s*\n/).map((b) => b.split('\n'));

const secs = (t: string) => {
  const p = t.replace(',', '.').split(':').map(Number);
  while (p.length < 3) p.unshift(0);
  return Math.round((p[0]! * 3600 + p[1]! * 60 + p[2]!) * 1000) / 1000;
};

// Rounded to the millisecond; the epsilon keeps x.0015 from rounding down on float error.
function stamp(t: number, sep: string): string {
  const ms = Math.round(t * 1000 + 1e-6);
  const p = (n: number, w = 2) => String(n).padStart(w, '0');
  return `${p(Math.floor(ms / 3600000))}:${p(Math.floor((ms % 3600000) / 60000))}:${p(Math.floor((ms % 60000) / 1000))}${sep}${p(ms % 1000, 3)}`;
}

export function parseSrt(s: string): Cue[] {
  return blocks(s).flatMap((lines) => {
    const i = lines.findIndex((l) => TIME.test(l));
    if (i < 0) return [];
    const [, a, b] = lines[i]!.match(TIME)!;
    const text = lines.slice(i + 1).map((l) => stripTags(l.replace(/\{\\an\d\}/g, '')).trim()).filter(Boolean).join('\n');
    return [{ start: secs(a!), end: secs(b!), text }];
  });
}

export function toSrt(c: Cue[]): string {
  return c.map((x, i) => `${i + 1}\n${stamp(x.start, ',')} --> ${stamp(x.end, ',')}\n${x.text}\n`).join('\n');
}

export function parseVtt(s: string): Cue[] {
  return blocks(s).flatMap((lines) => {
    const i = lines.findIndex((l) => TIME.test(l));
    if (i < 0) return [];
    const [, a, b] = lines[i]!.match(TIME)!;
    const start = secs(a!), end = secs(b!);
    const raw = lines.slice(i + 1).join('\n');
    const speaker = /<v(?:\.[^\s>]+)?\s+([^>]+)>/.exec(raw)?.[1]?.trim();
    const body = raw.replace(/<\/?v[^>]*>/g, '');
    // Odd parts are inline timestamps, even parts are text between them.
    const parts = body.split(TS);
    const words: Word[] = [];
    let at: number | undefined;
    parts.forEach((p, k) => {
      if (k % 2) { at = Math.min(end, Math.max(start, secs(p))); return; }
      for (const m of stripTags(p).matchAll(/\S+/g)) {
        const s0 = at ?? words.at(-1)?.start ?? start;
        if (words.length) words[words.length - 1]!.end = s0;
        words.push({ text: decode(m[0]), start: s0, end });
        at = undefined;
      }
    });
    const plain = parts.filter((_, k) => k % 2 === 0).join('');
    const text = stripTags(plain).split('\n').map((l) => decode(l).trim()).filter(Boolean).join('\n');
    const cue: Cue = { start, end, text };
    if (speaker) cue.speaker = speaker;
    if (parts.length > 1) cue.words = words;
    return [cue];
  });
}

export function toVtt(c: Cue[], o: { words?: boolean } = {}): string {
  const body = (x: Cue) => {
    const voice = x.speaker ? `<v ${x.speaker}>` : '';
    if (o.words && x.words) return voice + x.words.map((w) => `<${stamp(w.start, '.')}>${esc(w.text)}`).join(' ');
    return voice + esc(x.text);
  };
  return 'WEBVTT\n\n' + c.map((x) => `${stamp(x.start, '.')} --> ${stamp(x.end, '.')}\n${body(x)}\n`).join('\n');
}

export function toAss(c: Cue[], o: { width?: number; height?: number; font?: string; size?: number; karaoke?: boolean } = {}): string {
  const { width = 1920, height = 1080, font = 'Arial', size = Math.round(height * 0.046), karaoke = false } = o;
  const mx = Math.round(width * 0.05), my = Math.round(height * 0.05);
  // ASS time is h:mm:ss.cc.
  const ts = (t: number) => {
    const cs = Math.round(t * 100 + 1e-6), p = (n: number) => String(n).padStart(2, '0');
    return `${Math.floor(cs / 360000)}:${p(Math.floor((cs % 360000) / 6000))}:${p(Math.floor((cs % 6000) / 100))}.${p(cs % 100)}`;
  };
  // Braces start override blocks in ASS, so they are dropped from text.
  const ass = (s: string) => s.replace(/[{}]/g, '');
  const events = c.map((x) => {
    let text: string;
    if (karaoke) {
      const ws = x.words ?? timeWords(x);
      // Each word lasts until the next word starts; the first starts at the cue, so the sum is exact.
      const starts = ws.map((w, i) => (i ? w.start : x.start));
      let k = 0;
      text = x.text.split('\n').map((line) => line.split(/\s+/).filter(Boolean).map(() => {
        const cs = Math.round((starts[k + 1] ?? x.end) * 100) - Math.round(starts[k]! * 100);
        return `{\\k${cs}}${ass(ws[k++]!.text)}`;
      }).join(' ')).join('\\N');
    } else {
      text = x.text.split('\n').map(ass).join('\\N');
    }
    return `Dialogue: 0,${ts(x.start)},${ts(x.end)},Default,,0,0,0,,${text}`;
  });
  return [
    '[Script Info]', 'ScriptType: v4.00+', `PlayResX: ${width}`, `PlayResY: ${height}`, '',
    '[V4+ Styles]',
    'Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding',
    `Style: Default,${font},${size},&H00FFFFFF,&H0000FFFF,&H00000000,&H64000000,-1,0,0,0,100,100,0,0,1,4,1,2,${mx},${mx},${my},1`,
    '',
    '[Events]',
    'Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text',
    ...events,
  ].join('\n') + '\n';
}

// Spreads words over [start, end] in proportion to weight, so the last word ends exactly at end.
function fill(texts: string[], start: number, end: number, weight: (t: string) => number): Word[] {
  const w = texts.map(weight), total = w.reduce((s, x) => s + x, 0);
  const at = [start];
  let acc = 0;
  for (const x of w.slice(0, -1)) { acc += x; at.push(start + ((end - start) * acc) / total); }
  at.push(end);
  return texts.map((text, i) => ({ text, start: at[i]!, end: at[i + 1]! }));
}

/** Word times when none are given: by length of word, a little pause after punctuation, exactly filling the cue. */
export function timeWords(c: Cue): Word[] {
  return fill(c.text.split(/\s+/).filter(Boolean), c.start, c.end, (t) => t.length + (/[,.;:!?]$/.test(t) ? 3 : 0));
}

// Best split of words into exactly k lines: balanced lines, breaks after punctuation, no lone short last word.
function split(w: string[], max: number, k: number): string[] | null {
  const n = w.length;
  const P = [0];
  for (const x of w) P.push(P[P.length - 1]! + x.length + 1);
  const dp = Array.from({ length: k + 1 }, () => new Array<number>(n + 1).fill(Infinity));
  const from = Array.from({ length: k + 1 }, () => new Array<number>(n + 1).fill(0));
  dp[0]![0] = 0;
  for (let j = 1; j <= k; j++)
    for (let i = j; i <= n; i++)
      for (let a = j - 1; a < i; a++) {
        const L = P[i]! - P[a]! - 1;
        if (L > max || dp[j - 1]![a] === Infinity) continue;
        const c = dp[j - 1]![a]! + L * L
          - (/[,.;:?!]$/.test(w[i - 1]!) ? 60 : 0)
          + (j === k && i === n && i - a === 1 && k > 1 ? 300 : 0);
        if (c < dp[j]![i]!) { dp[j]![i] = c; from[j]![i] = a; }
      }
  if (dp[k]![n] === Infinity) return null;
  const out: string[] = [];
  for (let j = k, i = n; j > 0; j--) { const a = from[j]![i]!; out.unshift(w.slice(a, i).join(' ')); i = a; }
  return out;
}

const letters = (s: string): string[] => [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(s)].map((x) => x.segment);
/** Lines cut between letters, evenly, never before closing punctuation. */
function breakInside(words: string[], max: number, maxLines: number): string[] {
  const all = letters(words.join(' ')); const size = Math.min(max, Math.max(Math.ceil(all.length / maxLines), Math.ceil(all.length / Math.ceil(all.length / max)))); const out: string[] = []; let line = '';
  for (const g of all) { if (line.length + g.length > size && !(/^[、。，．！？）」』】,.;:!?)]$/.test(g) && line.length + g.length <= max)) { out.push(line.trim()); line = ''; } line += g; }
  if (line.trim()) out.push(line.trim()); return out;
}

/** Break into at most maxLines lines of at most maxChars, as even as possible, never leaving one short word alone on the last line when it can be avoided, and preferring breaks after , . ; : ? ! */
export function wrapCaption(text: string, o: { maxChars?: number; maxLines?: number } = {}): string[] {
  const { maxChars = 42, maxLines = 2 } = o;
  let w = text.split(/\s+/).filter(Boolean);
  if (!w.length) return [];
  // Chinese, Japanese, Thai and the like have no spaces, and some words are longer than a line: break inside them.
  if (w.some((x) => x.length > maxChars)) return breakInside(w, maxChars, maxLines);
  for (let k = 1; k <= maxLines; k++) {
    const r = split(w, maxChars, k);
    if (r) return r;
  }
  // A word longer than maxChars cannot fit anywhere; keep going so checkCaptions can flag it.
  return w.reduce<string[]>((out, x) => {
    const last = out.at(-1);
    if (last !== undefined && last.length + 1 + x.length <= maxChars) out[out.length - 1] = `${last} ${x}`;
    else out.push(x);
    return out;
  }, []);
}

/** Split cues that do not fit, at sentence ends, then commas, then between words; share time by number of characters (or use word times when there are any). Nothing is lost: the words in order are the same. */
export function splitCues(c: Cue[], o: { maxChars?: number; maxLines?: number; maxSeconds?: number } = {}): Cue[] {
  const { maxChars = 42, maxLines = 2, maxSeconds = 7 } = o;
  return c.flatMap((cue) => {
    const units = cue.words ?? fill(cue.text.split(/\s+/).filter(Boolean), cue.start, cue.end, (t) => t.length);
    const n = units.length;
    const text = (a: number, b: number) => units.slice(a, b).map((u) => u.text).join(' ');
    const fits = (a: number, b: number) => {
      const lines = wrapCaption(text(a, b), { maxChars, maxLines });
      return lines.length <= maxLines && lines.every((l) => l.length <= maxChars) && units[b - 1]!.end - units[a]!.start <= maxSeconds + 1e-9;
    };
    // Fits as it is: only break a line that is too long, and keep breaks somebody chose.
    if (n === 0 || fits(0, n)) return [cue.text.split('\n').some((l) => l.length > maxChars) ? { ...cue, text: wrapCaption(cue.text, { maxChars, maxLines }).join('\n') } : cue];
    // Grow [a, b) word by word; when it overflows, cut at the latest sentence end, else comma, else before the newest word.
    const groups: Array<[number, number]> = [];
    let a = 0;
    for (let b = 1; b <= n; b++) {
      const brk = (re: RegExp) => { for (let p = b - 1; p > a; p--) if (re.test(units[p - 1]!.text)) return p; return 0; };
      while (b - a > 1 && !fits(a, b)) {
        const p = brk(/[.!?]["')\]]?$/) || brk(/[,;:]$/) || b - 1;
        groups.push([a, p]);
        a = p;
      }
    }
    groups.push([a, n]);
    return groups.map(([x, y]) => {
      const ws = units.slice(x, y);
      const q: Cue = { start: ws[0]!.start, end: ws.at(-1)!.end, text: wrapCaption(ws.map((u) => u.text).join(' '), { maxChars, maxLines }).join('\n') };
      if (cue.speaker !== undefined) q.speaker = cue.speaker;
      if (cue.words) q.words = ws;
      return q;
    });
  });
}

export function checkCaptions(c: Cue[], o: { maxCps?: number; minSeconds?: number; maxSeconds?: number; minGapFrames?: number; fps?: number; maxChars?: number; maxLines?: number } = {}): CaptionProblem[] {
  const { maxCps = 17, minSeconds = 0.833, maxSeconds = 7, minGapFrames = 2, fps = 24, maxChars = 42, maxLines = 2 } = o;
  const out: CaptionProblem[] = [];
  c.forEach((x, i) => {
    const add = (code: CaptionProblem['code'], message: string) => out.push({ index: i, code, message });
    if (!x.text.trim()) return add('EMPTY', 'cue has no text');
    const d = x.end - x.start, chars = x.text.replace(/\s/g, '').length, ls = x.text.split('\n');
    if (d < minSeconds) add('TOO_SHORT', `${d.toFixed(2)} s, under ${minSeconds} s`);
    if (d > maxSeconds) add('TOO_LONG', `${d.toFixed(2)} s, over ${maxSeconds} s`);
    if (chars / d > maxCps) add('TOO_FAST', `${(chars / d).toFixed(1)} characters per second, over ${maxCps}`);
    if (ls.some((l) => l.length > maxChars)) add('LINE_TOO_WIDE', `a line is over ${maxChars} characters`);
    if (ls.length > maxLines) add('TOO_MANY_LINES', `${ls.length} lines, over ${maxLines}`);
    const p = c[i - 1];
    if (p) {
      const gap = x.start - p.end;
      if (gap < 0) add('OVERLAP', `starts ${-gap} s before the previous cue ends`);
      else if (gap > 0 && gap < minGapFrames / fps) add('GAP_TOO_SMALL', `gap ${gap.toFixed(3)} s, under ${minGapFrames} frames`);
    }
  });
  return out;
}

/** What to draw at time t. A cue shows from start up to, not including, end. */
export function captionAt(c: Cue[], t: number): { cue: Cue; index: number; words: CaptionWord[] } | null {
  const index = c.findIndex((x) => t >= x.start && t < x.end);
  if (index < 0) return null;
  const cue = c[index]!;
  const words = (cue.words ?? timeWords(cue)).map((w): CaptionWord => ({ ...w, state: t >= w.end ? 'done' : t >= w.start ? 'now' : 'next' }));
  return { cue, index, words };
}
