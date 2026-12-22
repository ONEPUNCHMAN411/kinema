/**
 * Text that animates by letter, word or line, driven by range selectors as in a motion design program.
 *
 *   <AnimatedText text="Hello world" style={{ fontSize: 120 }} by="letter"
 *     animators={[{ range: { start: 0, end: 1, offset: interpolate(frame, [0, 40], [-1, 1]), shape: 'ramp-up' },
 *                   y: 80, opacity: 0, blur: 12 }]} />
 *
 * An animator says how a fully chosen letter differs from its resting place; its ranges say how much each
 * letter is chosen. Several animators add up. Letters keep their kerning and the text wraps as usual.
 */
import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { random } from '../math/random.ts';

export interface TextRange {
  /** Part of the text that is chosen, 0 to 1, and a shift of both. */
  start?: number; end?: number; offset?: number;
  /** How it falls off: `square` (all or nothing, softened by `smooth`), ramps, a triangle, a dome, a soft bell. */
  shape?: 'square' | 'ramp-up' | 'ramp-down' | 'triangle' | 'round' | 'smooth';
  /** Soft edge of a square range, in units (letters). Default 1. */
  smooth?: number;
  /** Pull the ramp to one side: -1 to 1 at the chosen end and at the free end. */
  easeHigh?: number; easeLow?: number;
  /** 0 to 1: how much of the effect at full choice. Default 1. */
  amount?: number;
  /** Count in another unit than the text's: whole words while letters move. */
  by?: TextUnit;
  /** A fixed shuffle of the order. */
  shuffle?: number;
  /** Restless choice: how much, times a second, and how alike neighbours are (0 to 1). Needs `time`. */
  wiggle?: { amount: number; speed: number; alike?: number; time: number; seed?: number };
  /** How this range joins the ones before it. Default add. */
  mode?: 'add' | 'subtract' | 'multiply' | 'min' | 'max';
}
export type TextUnit = 'letter' | 'word' | 'line';
export interface TextAnimator {
  range?: TextRange | TextRange[];
  x?: number; y?: number; z?: number; scale?: number | [number, number]; rotate?: number; rotateX?: number; rotateY?: number; skew?: number; opacity?: number; blur?: number;
  /** Extra room between letters, em. */
  tracking?: number;
  color?: string;
  /** Axes of a variable font, moved towards these values: { wght: 900, wdth: 75 }. */
  axes?: Record<string, number>;
  /** Letters replaced by the letter this many places on: 0 at rest. */
  roll?: number;
}

const clamp = (v: number) => Math.min(1, Math.max(0, v));
/** How much unit `i` of `n` is chosen by a range. */
export function chosen(r: TextRange, i: number, n: number): number {
  let k = i; if (r.shuffle !== undefined) { const order = Array.from({ length: n }, (_, j) => j).sort((a, b) => random(`${r.shuffle}:${a}`) - random(`${r.shuffle}:${b}`)); k = order.indexOf(i); }
  const s = ((r.start ?? 0) + (r.offset ?? 0)) * n; const e = ((r.end ?? 1) + (r.offset ?? 0)) * n; const [a, b] = s <= e ? [s, e] : [e, s]; const c = k + 0.5; let v: number; const u = b > a ? clamp((c - a) / (b - a)) : c >= a ? 1 : 0; switch (r.shape ?? 'square') {
    case 'square': { const f = Math.max(1e-6, r.smooth ?? 1); v = clamp((c - a) / f + 0.5) * clamp((b - c) / f + 0.5); break; } case 'ramp-up': v = u; break; case 'ramp-down': v = 1 - u; break; case 'triangle': v = c < a || c > b ? 0 : 1 - Math.abs(2 * u - 1); break; case 'round': v = c < a || c > b ? 0 : Math.sqrt(Math.max(0, 1 - (2 * u - 1) ** 2)); break; default: v = c < a || c > b ? 0 : 0.5 - 0.5 * Math.cos(2 * Math.PI * u); }
  const pull = (x: number, h: number, l: number) => { const p = 1 + 2 * Math.abs(h); const q = 1 + 2 * Math.abs(l); const hi = h >= 0 ? 1 - (1 - x) ** p : x ** p; const lo = l >= 0 ? x ** q : 1 - (1 - x) ** q; return hi * x + lo * (1 - x); }; if (r.easeHigh || r.easeLow) v = pull(v, r.easeHigh ?? 0, r.easeLow ?? 0);
  if (r.wiggle) { const w = r.wiggle; const g = (x: number) => { const f = Math.floor(x); const t = x - f; const q = t * t * (3 - 2 * t); const own = (m: number) => random(`${w.seed ?? 0}:${i}:${m}`) * (1 - (w.alike ?? 0)) + random(`${w.seed ?? 0}:all:${m}`) * (w.alike ?? 0); return own(f) + (own(f + 1) - own(f)) * q; }; v *= 1 - w.amount + w.amount * g(w.time * w.speed) * 2; }
  return v * (r.amount ?? 1);
}
const hex = (c: string): [number, number, number] | null => { const m = /^#([\da-f]{3}|[\da-f]{6})$/i.exec(c); if (!m) return null; const h = m[1]!.length === 3 ? [...m[1]!].map((x) => x + x).join('') : m[1]!; return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number]; };

export interface AnimatedTextProps { text: string; by?: TextUnit; animators?: TextAnimator[]; style?: CSSProperties; className?: string; /** Values the font's axes rest at. */ axes?: Record<string, number>; /** Depth for turns towards the viewer. Default 900. */ perspective?: number; /** Point each unit turns and grows around, in its box: [0.5, 0.5] middle, [0.5, 0.75] near the baseline. */ anchor?: [number, number] }

export function AnimatedText({ text, by = 'letter', animators = [], style, className, axes, perspective = 900, anchor = [0.5, 0.7] }: AnimatedTextProps) {
  const root = useRef<HTMLDivElement>(null); const words = useMemo(() => text.split(/(\s+)/).filter((w) => w !== ''), [text]); const [lines, setLines] = useState<number[]>([]); const [kern, setKern] = useState<number[]>([]);
  // Lines are where the browser broke the text; kerning is what the letters lose by standing alone.
  useLayoutEffect(() => { const el = root.current; if (!el) return; const w = [...el.querySelectorAll<HTMLElement>('[data-word]')]; const l: number[] = []; let top = -Infinity; let n = -1; for (const e of w) { if (e.offsetTop > top + 2) { top = e.offsetTop; n++; } l.push(n); } if (l.join() !== lines.join()) setLines(l); const c = document.createElement('canvas').getContext('2d')!; const s = getComputedStyle(el); c.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`; c.fontKerning = 'normal'; const k: number[] = []; for (const word of words) { if (/^\s/.test(word)) continue; const ch = [...word]; ch.forEach((a, i) => { const b = ch[i + 1]; k.push(b ? c.measureText(a + b).width - c.measureText(a).width - c.measureText(b).width : 0); }); } if (k.some((v, i) => Math.abs(v - (kern[i] ?? 0)) > 0.01) || k.length !== kern.length) setKern(k); });
  const letters = words.filter((w) => !/^\s/.test(w)).reduce((s, w) => s + [...w].length, 0); const count = { letter: letters, word: words.filter((w) => !/^\s/.test(w)).length, line: (lines[lines.length - 1] ?? 0) + 1 };
  const look = (at: Record<TextUnit, number>): CSSProperties & { roll: number } => {
    let [x, y, z, sx, sy, r, rx, ry, sk, op, bl, tr, roll] = [0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 0, 0, 0]; let col: [number, number, number] | null = null; const ax: Record<string, number> = { ...axes }; let axed = false; const base = hex(String(style?.color ?? '#000000'));
    for (const a of animators) { const list = a.range === undefined ? [{}] : Array.isArray(a.range) ? a.range : [a.range]; let k = 0; list.forEach((q: TextRange, i) => { const u = q.by ?? by; const v = chosen(q, at[u], count[u]); k = i === 0 ? v : q.mode === 'multiply' ? k * v : q.mode === 'subtract' ? k - v : q.mode === 'min' ? Math.min(k, v) : q.mode === 'max' ? Math.max(k, v) : k + v; }); if (k === 0) continue; const m = Math.max(0, Math.min(1, k)); x += (a.x ?? 0) * k; y += (a.y ?? 0) * k; z += (a.z ?? 0) * k; const s = a.scale === undefined ? [1, 1] : Array.isArray(a.scale) ? a.scale : [a.scale, a.scale]; sx *= 1 + (s[0]! - 1) * k; sy *= 1 + (s[1]! - 1) * k; r += (a.rotate ?? 0) * k; rx += (a.rotateX ?? 0) * k; ry += (a.rotateY ?? 0) * k; sk += (a.skew ?? 0) * k; if (a.opacity !== undefined) op *= 1 + (a.opacity - 1) * m; bl += Math.max(0, (a.blur ?? 0) * k); tr += (a.tracking ?? 0) * k; roll += (a.roll ?? 0) * k; const to = a.color ? hex(a.color) : null; if (to && base) { const from: [number, number, number] = col ?? base; col = from.map((v, i) => v + (to[i]! - v) * m) as [number, number, number]; } if (a.axes) for (const [n, v] of Object.entries(a.axes)) { ax[n] = (ax[n] ?? 0) + (v - (ax[n] ?? 0)) * m; axed = true; } }
    const t = [x || y || z ? `translate3d(${x}px, ${y}px, ${z}px)` : '', r ? `rotate(${r}deg)` : '', rx ? `rotateX(${rx}deg)` : '', ry ? `rotateY(${ry}deg)` : '', sk ? `skewX(${-sk}deg)` : '', sx !== 1 || sy !== 1 ? `scale(${sx}, ${sy})` : ''].filter(Boolean).join(' ');
    return { roll: Math.round(roll), transform: t || undefined, opacity: op === 1 ? undefined : op, filter: bl > 0.01 ? `blur(${bl}px)` : undefined, letterSpacing: tr ? `${tr}em` : undefined, color: col ? `rgb(${col.map(Math.round).join(',')})` : undefined, fontVariationSettings: axed || axes ? Object.entries(ax).map(([n, v]) => `"${n}" ${v}`).join(', ') : undefined };
  };
  let [li, wi] = [0, 0];
  return <div ref={root} className={className} style={{ position: 'relative', whiteSpace: 'pre-wrap', perspective, fontKerning: 'normal', ...style }}>{words.map((w, i) => {
    if (/^\s/.test(w)) return <span key={i}>{w}</span>; const word = wi++; const line = lines[word] ?? 0; const chars = [...w]; const first = li; li += chars.length;
    return <span key={i} data-word style={{ display: 'inline-block', whiteSpace: 'pre', transformStyle: 'preserve-3d' }}>{chars.map((c, j) => { const { roll, ...s } = look({ letter: first + j, word, line }); const code = c.codePointAt(0)!; const shown = roll ? (/[A-Z]/.test(c) ? String.fromCharCode(65 + (((code - 65 + roll) % 26) + 26) % 26) : /[a-z]/.test(c) ? String.fromCharCode(97 + (((code - 97 + roll) % 26) + 26) % 26) : /\d/.test(c) ? String.fromCharCode(48 + (((code - 48 + roll) % 10) + 10) % 10) : c) : c; return <span key={j} style={{ display: 'inline-block', transformOrigin: `${anchor[0] * 100}% ${anchor[1] * 100}%`, marginRight: kern[first + j] ? kern[first + j] : undefined, ...s }}>{shown}</span>; })}</span>;
  })}</div>;
}
