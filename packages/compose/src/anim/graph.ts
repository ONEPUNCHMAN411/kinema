/**
 * O11: see the curves. Sample any track or curve as value, speed and acceleration, print it as a
 * table an agent can read, and draw it as an SVG graph with the keys marked (the graph-editor view
 * animators judge ease by). `kc curves <keys.json>` draws a key file; `showCurves` registers a
 * curve so `kin preview` shows it in its graph panel (key V).
 */

import type { Curve } from './modifiers.ts';
import { Track, type Key, type TrackOptions } from './track.ts';
import { feelKeys, type Feel } from './feel.ts';

export interface CurveSamples {
  name: string;
  fps: number;
  t: number[];
  value: number[];
  speed: number[];
  accel: number[];
  /** Key times, when the curve is a Track. */
  keys: number[];
}

function asCurve(c: Curve | Track): Curve {
  return c instanceof Track ? (t: number) => c.value(t) : c;
}

/** Value per frame from `from` to `to` seconds, and its first and second differences per second. */
export function sampleCurve(name: string, c: Curve | Track, from: number, to: number, fps: number): CurveSamples {
  const f = asCurve(c);
  const n = Math.max(2, Math.round((to - from) * fps) + 1);
  const t: number[] = [];
  const value: number[] = [];
  for (let i = 0; i < n; i++) {
    const ti = from + i / fps;
    t.push(ti);
    value.push(f(ti));
  }
  // Central differences in the interior, one-sided at the ends.
  const d = (a: number[], i: number) => (i === 0 ? (a[1]! - a[0]!) * fps : i === a.length - 1 ? (a[i]! - a[i - 1]!) * fps : ((a[i + 1]! - a[i - 1]!) * fps) / 2);
  const speed = value.map((_, i) => d(value, i));
  const accel = speed.map((_, i) => d(speed, i));
  return { name, fps, t, value, speed, accel, keys: c instanceof Track ? c.keys.map((k) => k.t) : [] };
}

const r3 = (x: number) => Math.round(x * 1000) / 1000;

/** Summary numbers: range, peak speed and acceleration with their times. */
export function curveSummary(s: CurveSamples) {
  const peak = (a: number[]) => {
    let i = 0;
    for (let k = 1; k < a.length; k++) if (Math.abs(a[k]!) > Math.abs(a[i]!)) i = k;
    return { value: r3(a[i]!), at: r3(s.t[i]!) };
  };
  return {
    name: s.name,
    from: r3(s.t[0]!),
    to: r3(s.t[s.t.length - 1]!),
    min: r3(Math.min(...s.value)),
    max: r3(Math.max(...s.value)),
    peak_speed: peak(s.speed),
    peak_accel: peak(s.accel),
    keys: s.keys.map(r3),
  };
}

/** A fixed-width table, one row every `every` frames (and every key frame), for agents to read. */
export function curveTable(s: CurveSamples, every = 5): string {
  const keyFrames = new Set(s.keys.map((k) => Math.round((k - s.t[0]!) * s.fps)));
  const rows = ['  frame        t     value     speed     accel  key'];
  for (let i = 0; i < s.t.length; i++) {
    if (i % every !== 0 && !keyFrames.has(i) && i !== s.t.length - 1) continue;
    const c = (x: number) => x.toFixed(3).padStart(9);
    rows.push(`${String(i).padStart(7)} ${c(s.t[i]!)} ${c(s.value[i]!)} ${c(s.speed[i]!)} ${c(s.accel[i]!)}  ${keyFrames.has(i) ? '◆' : ''}`);
  }
  return rows.join('\n');
}

export interface GraphOptions {
  width?: number;
  /** Height of each of the three panels. */
  panel?: number;
  /** Panels to draw. Default value, speed and acceleration. */
  show?: Array<'value' | 'speed' | 'accel'>;
}

const PALETTE = ['#2f6fdf', '#d9622b', '#2a9d6a', '#8a4fd1', '#c23d5e', '#5f7a8a'];

/**
 * An SVG graph: one panel per measure, every curve in its own colour, keys as diamonds on the value
 * panel and as thin vertical lines across all panels (so a speed jump at a key is easy to see).
 */
export function curveGraphSvg(curves: CurveSamples[], opts: GraphOptions = {}): string {
  const W = opts.width ?? 900;
  const P = opts.panel ?? 160;
  const show = opts.show ?? ['value', 'speed', 'accel'];
  const L = 64;
  const R = 16;
  const gap = 28;
  const H = show.length * (P + gap) + 24;
  const t0 = Math.min(...curves.map((c) => c.t[0]!));
  const t1 = Math.max(...curves.map((c) => c.t[c.t.length - 1]!));
  const x = (t: number) => L + ((t - t0) / Math.max(1e-9, t1 - t0)) * (W - L - R);
  const parts: string[] = [];
  parts.push(`<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" font-family="system-ui, sans-serif" font-size="11">`);
  parts.push(`<rect width="${W}" height="${H}" fill="#fbfaf7"/>`);
  show.forEach((measure, pi) => {
    const top = 16 + pi * (P + gap);
    const all = curves.flatMap((c) => c[measure]);
    let lo = Math.min(...all);
    let hi = Math.max(...all);
    if (hi - lo < 1e-9) {
      lo -= 1;
      hi += 1;
    }
    const pad = (hi - lo) * 0.08;
    lo -= pad;
    hi += pad;
    const y = (v: number) => top + P - ((v - lo) / (hi - lo)) * P;
    parts.push(`<text x="8" y="${top + 12}" fill="#444">${measure === 'accel' ? 'acceleration' : measure}</text>`);
    parts.push(`<rect x="${L}" y="${top}" width="${W - L - R}" height="${P}" fill="none" stroke="#d8d4cc"/>`);
    if (lo < 0 && hi > 0) parts.push(`<line x1="${L}" x2="${W - R}" y1="${y(0)}" y2="${y(0)}" stroke="#d8d4cc" stroke-dasharray="3 3"/>`);
    parts.push(`<text x="${L - 6}" y="${top + 10}" text-anchor="end" fill="#888">${hi.toPrecision(3)}</text>`);
    parts.push(`<text x="${L - 6}" y="${top + P}" text-anchor="end" fill="#888">${lo.toPrecision(3)}</text>`);
    curves.forEach((c, ci) => {
      const col = PALETTE[ci % PALETTE.length]!;
      for (const k of c.keys) parts.push(`<line x1="${x(k)}" x2="${x(k)}" y1="${top}" y2="${top + P}" stroke="${col}" stroke-opacity="0.25"/>`);
      const pts = c.t.map((t, i) => `${x(t).toFixed(1)},${y(c[measure][i]!).toFixed(1)}`).join(' ');
      parts.push(`<polyline points="${pts}" fill="none" stroke="${col}" stroke-width="1.6"/>`);
      if (measure === 'value') {
        for (const k of c.keys) {
          const i = Math.max(0, Math.min(c.t.length - 1, Math.round((k - c.t[0]!) * c.fps)));
          const cx = x(k);
          const cy = y(c.value[i]!);
          parts.push(`<path d="M${cx} ${cy - 5}L${cx + 5} ${cy}L${cx} ${cy + 5}L${cx - 5} ${cy}Z" fill="${col}"/>`);
        }
      }
    });
  });
  const legendY = H - 8;
  curves.forEach((c, ci) => {
    parts.push(`<text x="${L + ci * 160}" y="${legendY}" fill="${PALETTE[ci % PALETTE.length]}">■ ${escapeXml(c.name)}</text>`);
  });
  parts.push(`<text x="${W - R}" y="${legendY}" text-anchor="end" fill="#888">${t0.toFixed(2)}–${t1.toFixed(2)} s</text>`);
  parts.push('</svg>');
  return parts.join('\n');
}

function escapeXml(s: string): string {
  return s.replace(/[<>&"]/g, (c) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;' })[c]!);
}

/** A key file: tracks as plain data, the form agents edit. */
/** A track spec: explicit `keys`, or `feel` + `pairs` (built with feelKeys, see feel.ts). */
export type TrackSpec = ({ keys: Key[] } | { feel: Feel | Feel[]; pairs: Array<[number, number]> }) & TrackOptions;

export interface KeyFile {
  fps?: number;
  tracks: Record<string, TrackSpec>;
}

export function tracksFromKeyFile(file: KeyFile): Array<[string, Track]> {
  return Object.entries(file.tracks).map(([name, spec]) => {
    const opts = { pre: spec.pre, post: spec.post };
    if ('feel' in spec) return [name, new Track(feelKeys(spec.pairs, spec.feel), opts)];
    if (!('keys' in spec)) throw new Error(`track '${name}' needs "keys" or "feel" with "pairs"`);
    return [name, new Track(spec.keys, opts)];
  });
}

// ---------------------------------------------------------------------------------- preview registry

interface Registered {
  name: string;
  curve: Curve;
  keys: number[];
}

const registry = new Map<string, Registered>();

/**
 * Show a curve in `kin preview`'s graph panel (key V). Call it at module or setup time; the
 * renders ignore it. Re-registering a name replaces the curve (hot reload).
 */
export function showCurves(curves: Record<string, Curve | Track>): void {
  for (const [name, c] of Object.entries(curves)) {
    registry.set(name, { name, curve: asCurve(c), keys: c instanceof Track ? c.keys.map((k) => k.t) : [] });
  }
}

/** For the preview bridge: every registered curve sampled over the composition. */
export function readCurves(fps: number, frames: number): CurveSamples[] {
  return [...registry.values()].map((r) => {
    const s = sampleCurve(r.name, r.curve, 0, Math.max(1, frames - 1) / fps, fps);
    return { ...s, keys: r.keys };
  });
}
