/**
 * The live preview player (browser side of `kc preview`). It drives the same runtime a bake drives
 * (`window.__kinema.seek`) from a clock: the audio clock while playing forward at 1x, a
 * performance clock for shuttle speeds. Like an editor it drops frames rather than slowing down, so
 * timing and sound stay true. Frames rendered for the current source (bake or preview render) are
 * shown from disk instead of drawn live.
 */

import type { KinemaPageApi } from '../runtime/browser.tsx';
import { phoneCamera } from './phoneCamera.ts';
import { createStage } from './stage.ts';

interface PreviewConfig {
  comp: { id: string; fps: number; durationInFrames: number; width: number; height: number };
  audio: boolean;
  project: boolean;
  phone?: boolean;
  tune?: import('../three/tune.ts').Tune;
}

interface NoteBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Request {
  id: string;
  status: string;
  note: string;
  frame: number | null;
  range: { from: number; to: number } | null;
  box: NoteBox | null;
}

declare global {
  interface Window {
    __KC_PREVIEW__: PreviewConfig;
  }
}

const QUALITY: Record<string, { samples: number; scale: number }> = {
  fast: { samples: 1, scale: 0.33 },
  draft: { samples: 1, scale: 0.5 },
  preview: { samples: 4, scale: 0.75 },
  full: { samples: 16, scale: 1 },
};

const cfg = window.__KC_PREVIEW__;
const { id: compId, fps, durationInFrames: total, width: W, height: H } = cfg.comp;
const params = new URLSearchParams(location.search);
const quality = QUALITY[params.get('q') ?? 'draft'] ? (params.get('q') ?? 'draft') : 'draft';

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const stage = $<HTMLDivElement>('stage');
const frameEl = $<HTMLDivElement>('frame');
const root = $<HTMLDivElement>('kc-root');
const cachedCanvas = $<HTMLCanvasElement>('cached');
const overlay = $<HTMLCanvasElement>('overlay');
const hud = $<HTMLDivElement>('hud');
const banner = $<HTMLDivElement>('banner');
const tc = $<HTMLSpanElement>('tc');
const playBtn = $<HTMLButtonElement>('play');
const loopBtn = $<HTMLButtonElement>('loop');
const noteBtn = $<HTMLButtonElement>('note');
const renderBtn = $<HTMLButtonElement>('render');
const qualitySel = $<HTMLSelectElement>('quality');
const timeline = $<HTMLCanvasElement>('timeline');
const compareCanvas = $<HTMLCanvasElement>('compare');
const scopes = $<HTMLCanvasElement>('scopes');
const scopeLabel = $<HTMLDivElement>('scopelabel');
const notebox = $<HTMLDivElement>('notebox');

frameEl.style.width = `${W}px`;
frameEl.style.height = `${H}px`;
for (const c of [cachedCanvas, overlay]) {
  c.width = W;
  c.height = H;
  c.style.width = `${W}px`;
  c.style.height = `${H}px`;
}
qualitySel.value = quality;

// ---------------------------------------------------------------- state
let api: KinemaPageApi;
let shown = -1;
let busy = false;
let playing = false;
let rate = 1;
let anchorT = Math.min(Math.max(0, Number(params.get('t') ?? 0)), (total - 1) / fps);
let anchorPerf = 0;
let anchorCtx = 0;
let inF: number | null = params.has('in') ? Number(params.get('in')) : null;
let outF: number | null = params.has('out') ? Number(params.get('out')) : null;
let loop = params.get('loop') === '1';
let noteMode = false;
let dragStart: { x: number; y: number } | null = null;
let dragBox: NoteBox | null = null;
let pendingBox: NoteBox | null = null;
const cost = new Float32Array(total); // ms per live frame; 0 = unmeasured
let cached = new Set<number>();
let notes: Request[] = [];
let dropped = 0;
let played = 0;
let lastFpsT = performance.now();
let framesSince = 0;
let liveFps = 0;
let showingCached = false;
/** True while the load-time warm-up pass runs; Space (or any play) ends it early. */
let warming = false;
let warmCancel = false;

/** The hands-on editor (key E), made once the film is loaded. */
let hands: ReturnType<typeof createStage> | null = null;

// ---------------------------------------------------------------- audio
let ctx: AudioContext | null = null;
let buffer: AudioBuffer | null = null;
let source: AudioBufferSourceNode | null = null;

async function loadAudio(): Promise<void> {
  if (!cfg.audio) return;
  ctx = new AudioContext();
  const data = await (await fetch('/audio')).arrayBuffer();
  buffer = await ctx.decodeAudioData(data);
}

function stopSource(): void {
  if (source) {
    try {
      source.stop();
    } catch {
      /* already stopped */
    }
    source.disconnect();
    source = null;
  }
}

// ---------------------------------------------------------------- clock
function now(): number {
  if (!playing) return anchorT;
  if (rate === 1 && ctx && source) return anchorT + (ctx.currentTime - anchorCtx);
  return anchorT + (rate * (performance.now() - anchorPerf)) / 1000;
}

function play(r = 1): void {
  if (warming) warmCancel = true;
  anchorT = now();
  if (anchorT >= (total - 1) / fps && r > 0) anchorT = (inF ?? 0) / fps;
  stopSource();
  rate = r;
  playing = true;
  anchorPerf = performance.now();
  if (ctx && buffer && r === 1) {
    void ctx.resume();
    source = ctx.createBufferSource();
    source.buffer = buffer;
    source.connect(ctx.destination);
    anchorCtx = ctx.currentTime;
    if (anchorT < buffer.duration) source.start(0, anchorT);
  }
  dropped = 0;
  played = 0;
  updateButtons();
}

function pause(): void {
  anchorT = now();
  playing = false;
  rate = 1;
  stopSource();
  updateButtons();
}

function seekTime(t: number): void {
  const was = playing;
  const r = rate;
  if (was) pause();
  anchorT = Math.min(Math.max(0, t), (total - 1) / fps);
  if (was) play(r);
  draw();
}

function seekFrame(f: number): void {
  seekTime(Math.min(Math.max(0, f), total - 1) / fps + 1e-6);
}

// ---------------------------------------------------------------- frames
const bitmaps = new Map<number, ImageBitmap>();
const loading = new Set<number>();

async function fetchBitmap(f: number): Promise<void> {
  if (bitmaps.has(f) || loading.has(f)) return;
  loading.add(f);
  try {
    const res = await fetch(`/cache/${f}.png`);
    if (res.ok) bitmaps.set(f, await createImageBitmap(await res.blob()));
  } catch {
    /* ignore */
  } finally {
    loading.delete(f);
  }
}

function prefetch(from: number): void {
  const ahead = playing ? Math.ceil(fps * 2) : 2;
  for (let f = from; f < Math.min(total, from + ahead); f++) if (cached.has(f)) void fetchBitmap(f);
  for (const k of bitmaps.keys()) {
    if (k < from - 2 || k > from + ahead + fps) {
      bitmaps.get(k)!.close();
      bitmaps.delete(k);
    }
  }
}

async function show(f: number): Promise<void> {
  busy = true;
  if (playing && shown >= 0 && f > shown + 1) dropped += f - shown - 1;
  played++;
  const bmp = bitmaps.get(f);
  if (cached.has(f) && bmp && !hands?.on) {
    const g = cachedCanvas.getContext('2d')!;
    g.drawImage(bmp, 0, 0, W, H);
    cachedCanvas.style.display = 'block';
    showingCached = true;
  } else {
    cachedCanvas.style.display = 'none';
    showingCached = false;
    const t0 = performance.now();
    const r = await api.seek({ compositionId: compId, frame: f });
    if (!r.ok) showBanner(`frame ${f}: ${r.error.message}`);
    cost[f] = performance.now() - t0;
  }
  shown = f;
  framesSince++;
  busy = false;
  prefetch(f + 1);
  drawOverlay();
  hands?.paint();
  parent !== window && parent.postMessage({ kinema: 'at', frame: f }, location.origin);
}

// ---------------------------------------------------------------- UI
function fmt(f: number): string {
  const s = Math.floor(f / fps);
  const ff = f % fps;
  const p = (n: number) => String(n).padStart(2, '0');
  return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}:${p(ff)}`;
}

function updateButtons(): void {
  playBtn.textContent = playing ? (rate === 1 ? 'Pause' : `${rate > 0 ? '▶' : '◀'} ${Math.abs(rate)}x`) : 'Play';
  loopBtn.classList.toggle('on', loop);
  noteBtn.classList.toggle('on', noteMode);
  overlay.style.cursor = noteMode ? 'crosshair' : 'default';
}

function showBanner(text: string | null): void {
  banner.style.display = text ? 'block' : 'none';
  banner.textContent = text ?? '';
}

function fit(): void {
  const free = stage.clientWidth - (hands?.side() ?? 0);
  const s = Math.min(free / W, stage.clientHeight / H);
  const x = (free - W * s) / 2;
  const y = (stage.clientHeight - H * s) / 2;
  frameEl.style.transform = `translate(${x}px,${y}px) scale(${s})`;
  timeline.width = timeline.clientWidth * devicePixelRatio;
  timeline.height = timeline.clientHeight * devicePixelRatio;
  draw();
}

function noteFrames(n: Request): [number, number] | null {
  if (n.range) return [Math.round(n.range.from * fps), Math.round(n.range.to * fps)];
  if (n.frame !== null && n.frame !== undefined) return [n.frame, n.frame];
  return null;
}

const STATUS_COLOUR: Record<string, string> = {
  open: '#e8a33d',
  claimed: '#4aa3df',
  proposed: '#9b7fe6',
  resolved: '#5fb36a',
  rejected: '#8a8f96',
};

function draw(): void {
  const f = shown < 0 ? 0 : shown;
  tc.textContent = `${fmt(f)}  ·  ${f}/${total - 1}`;
  const g = timeline.getContext('2d')!;
  const w = timeline.width;
  const h = timeline.height;
  const d = devicePixelRatio;
  g.clearRect(0, 0, w, h);
  g.fillStyle = '#0d0e10';
  g.fillRect(0, 0, w, h);
  const budget = 1000 / fps;
  // Render bar: green = rendered for this source, yellow = plays live in real time,
  // red = live but slower than real time, grey = not yet measured.
  const barH = 6 * d;
  for (let px = 0; px < w; px++) {
    const a = Math.floor((px / w) * total);
    const b = Math.max(a + 1, Math.floor(((px + 1) / w) * total));
    let allCached = true;
    let worst = 0;
    for (let k = a; k < b; k++) {
      if (!cached.has(k)) allCached = false;
      worst = Math.max(worst, cost[k]!);
    }
    g.fillStyle = allCached ? '#5fb36a' : worst === 0 ? '#3a3d42' : worst <= budget ? '#d8c34a' : '#c9503f';
    g.fillRect(px, 0, 1, barH);
  }
  // In/out range.
  if (inF !== null || outF !== null) {
    const a = ((inF ?? 0) / total) * w;
    const b = (((outF ?? total - 1) + 1) / total) * w;
    g.fillStyle = 'rgba(232,163,61,0.16)';
    g.fillRect(a, barH, b - a, h - barH);
  }
  // Seconds ruler.
  g.fillStyle = '#5a5f66';
  g.font = `${10 * d}px ui-monospace,monospace`;
  const secs = total / fps;
  const step = secs > 240 ? 30 : secs > 60 ? 10 : 5;
  for (let s = 0; s <= secs; s += step) {
    const x = (s / secs) * w;
    g.fillRect(x, barH, 1, 6 * d);
    g.fillText(`${s}s`, x + 3 * d, barH + 16 * d);
  }
  // Notes.
  for (const n of notes) {
    const r = noteFrames(n);
    if (!r) continue;
    const a = (r[0] / total) * w;
    const b = Math.max(a + 3 * d, ((r[1] + 1) / total) * w);
    g.fillStyle = STATUS_COLOUR[n.status] ?? '#e8a33d';
    g.fillRect(a, h - 10 * d, b - a, 6 * d);
  }
  // Playhead.
  const x = ((f + 0.5) / total) * w;
  g.fillStyle = '#ffffff';
  g.fillRect(x - d, 0, 2 * d, h);

  const mode = showingCached ? 'RENDERED' : `LIVE ${quality}`;
  const drop = played > 0 ? Math.round((100 * dropped) / (played + dropped)) : 0;
  const ms = cost[f] ? `${cost[f]!.toFixed(0)} ms` : '';
  if (!warming) hud.textContent = `${mode}  ${playing ? `${liveFps.toFixed(0)} fps  dropped ${drop}%` : ms}`;
}

// ---------------------------------------------------------------- scopes and compare (L5, S46, S47)
const SCOPE_MODES = ['off', 'waveform', 'vectorscope', 'histogram', 'false colour'] as const;
let scopeMode = 0;
let scopeTick = 0;
let refs: Array<{ name: string; url: string }> = [];
let refIndex = -1;
let refImage: HTMLImageElement | null = null;
let wipe = 0.5;
const probe = document.createElement('canvas');
probe.width = 320;
probe.height = Math.max(1, Math.round((320 * H) / W));

function currentSource(): HTMLCanvasElement | null {
  return showingCached ? cachedCanvas : root.querySelector('canvas');
}

/** Luma 0-255 (Rec. 709) of an sRGB pixel. */
function luma(r: number, g: number, b: number): number {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function drawScopes(): void {
  const mode = SCOPE_MODES[scopeMode]!;
  scopes.style.display = mode === 'off' || mode === 'false colour' ? 'none' : 'block';
  scopeLabel.style.display = mode === 'off' ? 'none' : 'block';
  scopeLabel.textContent = mode === 'false colour' ? 'false colour: purple <2% · blue <10% · green 38-48% (mid grey) · yellow >90% · red >98% (clipped)' : mode;
  if (mode === 'off') return;
  // While playing, the measured scopes refresh every 6th frame (they cost a few ms); false colour every frame.
  if (playing && mode !== 'false colour' && ++scopeTick % 6 !== 0) return;
  const src = currentSource();
  if (!src) return;
  const pg = probe.getContext('2d', { willReadFrequently: true })!;
  pg.drawImage(src, 0, 0, probe.width, probe.height);
  const px = pg.getImageData(0, 0, probe.width, probe.height).data;
  if (mode === 'false colour') {
    const og = overlay.getContext('2d')!;
    const img = pg.createImageData(probe.width, probe.height);
    for (let i = 0; i < px.length; i += 4) {
      const l = luma(px[i]!, px[i + 1]!, px[i + 2]!) / 255;
      const c = l < 0.02 ? [120, 40, 160] : l < 0.1 ? [40, 70, 200] : l >= 0.38 && l <= 0.48 ? [60, 190, 90] : l > 0.98 ? [230, 40, 40] : l > 0.9 ? [235, 205, 50] : [l * 255, l * 255, l * 255];
      img.data[i] = c[0]!;
      img.data[i + 1] = c[1]!;
      img.data[i + 2] = c[2]!;
      img.data[i + 3] = 255;
    }
    pg.putImageData(img, 0, 0);
    og.imageSmoothingEnabled = false;
    og.drawImage(probe, 0, 0, W, H);
    return;
  }
  const g = scopes.getContext('2d')!;
  const sw = scopes.width;
  const sh = scopes.height;
  g.fillStyle = '#000';
  g.fillRect(0, 0, sw, sh);
  g.strokeStyle = '#333';
  g.lineWidth = 1;
  if (mode === 'waveform') {
    for (const v of [0, 0.25, 0.5, 0.75, 1]) {
      g.beginPath();
      g.moveTo(0, sh - v * sh);
      g.lineTo(sw, sh - v * sh);
      g.stroke();
    }
    g.fillStyle = 'rgba(120,255,140,0.18)';
    for (let y = 0; y < probe.height; y++)
      for (let x = 0; x < probe.width; x++) {
        const i = (y * probe.width + x) * 4;
        const l = luma(px[i]!, px[i + 1]!, px[i + 2]!) / 255;
        g.fillRect((x / probe.width) * sw, sh - l * (sh - 1) - 1, 1.2, 1.2);
      }
  } else if (mode === 'vectorscope') {
    const cx = sw / 2;
    const cy = sh / 2;
    const r = sh / 2 - 6;
    g.beginPath();
    g.arc(cx, cy, r, 0, Math.PI * 2);
    g.stroke();
    // Skin-tone line (I axis, about 123 degrees).
    g.beginPath();
    g.moveTo(cx, cy);
    g.lineTo(cx + Math.cos((-123 * Math.PI) / 180) * r, cy + Math.sin((-123 * Math.PI) / 180) * r);
    g.stroke();
    g.fillStyle = 'rgba(255,255,255,0.15)';
    for (let i = 0; i < px.length; i += 8) {
      const R = px[i]! / 255;
      const G = px[i + 1]! / 255;
      const B = px[i + 2]! / 255;
      const Y = 0.2126 * R + 0.7152 * G + 0.0722 * B;
      const cb = (B - Y) / 1.8556;
      const cr = (R - Y) / 1.5748;
      g.fillRect(cx + cb * 2 * r, cy - cr * 2 * r, 1.4, 1.4);
    }
  } else {
    const bins = [new Uint32Array(64), new Uint32Array(64), new Uint32Array(64), new Uint32Array(64)];
    for (let i = 0; i < px.length; i += 4) {
      bins[0]![px[i]! >> 2]!++;
      bins[1]![px[i + 1]! >> 2]!++;
      bins[2]![px[i + 2]! >> 2]!++;
      bins[3]![Math.min(63, Math.round(luma(px[i]!, px[i + 1]!, px[i + 2]!)) >> 2)]!++;
    }
    const max = Math.max(...bins.map((b) => Math.max(...b)), 1);
    const colours = ['rgba(255,80,80,0.6)', 'rgba(80,255,80,0.6)', 'rgba(90,140,255,0.6)', 'rgba(255,255,255,0.8)'];
    bins.forEach((b, k) => {
      g.strokeStyle = colours[k]!;
      g.beginPath();
      for (let i = 0; i < 64; i++) {
        const x = (i / 63) * sw;
        const y = sh - (Math.sqrt(b[i]! / max) * (sh - 4));
        if (i === 0) g.moveTo(x, y);
        else g.lineTo(x, y);
      }
      g.stroke();
    });
  }
}

function drawCompare(): void {
  if (refImage === null) {
    compareCanvas.style.display = 'none';
    return;
  }
  compareCanvas.style.display = 'block';
  if (compareCanvas.width !== W) {
    compareCanvas.width = W;
    compareCanvas.height = H;
  }
  const g = compareCanvas.getContext('2d')!;
  g.clearRect(0, 0, W, H);
  g.save();
  g.beginPath();
  g.rect(0, 0, W * wipe, H);
  g.clip();
  // Cover the frame, keeping the reference's aspect.
  const k = Math.max(W / refImage.naturalWidth, H / refImage.naturalHeight);
  const dw = refImage.naturalWidth * k;
  const dh = refImage.naturalHeight * k;
  g.drawImage(refImage, (W - dw) / 2, (H - dh) / 2, dw, dh);
  g.restore();
  g.fillStyle = '#e8a33d';
  g.fillRect(W * wipe - 2, 0, 4, H);
  g.font = '600 26px system-ui,sans-serif';
  g.fillText(`REF ${refs[refIndex]?.name ?? ''}`, 16, 38);
}

async function cycleCompare(): Promise<void> {
  const res = (await (await fetch('/refs')).json()) as { refs: Array<{ name: string; url: string }> };
  refs = res.refs;
  refIndex = refIndex + 1 >= refs.length ? -1 : refIndex + 1;
  if (refIndex < 0) {
    refImage = null;
    hud.textContent = refs.length === 0 ? 'no references yet: press G to grab this frame, or put images in the refs folder' : 'compare off';
  } else {
    const img = new Image();
    img.src = refs[refIndex]!.url;
    await img.decode();
    refImage = img;
  }
  drawCompare();
}

async function grabReference(): Promise<void> {
  const src = currentSource();
  if (!src) return;
  const out = document.createElement('canvas');
  out.width = W;
  out.height = H;
  out.getContext('2d')!.drawImage(src, 0, 0, W, H);
  const name = `frame-${shown}-${new Date().toISOString().replace(/[:.]/g, '-')}`;
  const res = (await (await fetch('/refs', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name, png: out.toDataURL('image/png') }) })).json()) as { ok: boolean; name?: string };
  hud.textContent = res.ok ? `saved reference ${res.name}` : 'could not save the reference';
}

overlay.addEventListener('mousemove', (e) => {
  if (refImage === null) return;
  const r = overlay.getBoundingClientRect();
  wipe = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  drawCompare();
});

// ---------------------------------------------------------------- graph panel (O11)

let curvesOn = false;
let curveData: Array<{ name: string; t: number[]; value: number[]; speed: number[]; keys: number[] }> | null = null;
const CURVE_COLOURS = ['#6ea8ff', '#ff9a5c', '#5fd39a', '#c69bff', '#ff7a9c', '#9fb7c4'];

/** Value (top half) and speed (bottom half) of every registered curve, keys as ticks, the playhead. */
function drawCurvesPanel(g: CanvasRenderingContext2D): void {
  if (!curveData || curveData.length === 0) return;
  const ph = Math.round(H * 0.32);
  const top = H - ph;
  const pad = 24;
  g.save();
  g.fillStyle = 'rgba(10,12,16,0.78)';
  g.fillRect(0, top, W, ph);
  const x = (frame: number) => pad + (frame / Math.max(1, total - 1)) * (W - 2 * pad);
  const half = (ph - 3 * pad) / 2;
  const rows: Array<['value' | 'speed', number]> = [['value', top + pad], ['speed', top + 2 * pad + half]];
  g.font = '500 18px system-ui,sans-serif';
  for (const [measure, y0] of rows) {
    g.fillStyle = 'rgba(255,255,255,0.55)';
    g.fillText(measure, pad, y0 - 6);
    curveData.forEach((c, ci) => {
      const arr = c[measure];
      let lo = Math.min(...arr);
      let hi = Math.max(...arr);
      if (hi - lo < 1e-9) {
        lo -= 1;
        hi += 1;
      }
      const y = (v: number) => y0 + half - ((v - lo) / (hi - lo)) * half;
      g.strokeStyle = CURVE_COLOURS[ci % CURVE_COLOURS.length]!;
      g.lineWidth = 2;
      g.beginPath();
      arr.forEach((v, i) => (i === 0 ? g.moveTo(x(i), y(v)) : g.lineTo(x(i), y(v))));
      g.stroke();
      g.globalAlpha = 0.35;
      for (const k of c.keys) {
        const kx = x(k * fps);
        g.beginPath();
        g.moveTo(kx, y0);
        g.lineTo(kx, y0 + half);
        g.stroke();
      }
      g.globalAlpha = 1;
    });
  }
  curveData.forEach((c, ci) => {
    g.fillStyle = CURVE_COLOURS[ci % CURVE_COLOURS.length]!;
    g.fillText(`■ ${c.name}`, pad + 120 + ci * 220, top + pad - 6);
  });
  const f = shown < 0 ? 0 : shown;
  g.strokeStyle = '#fff';
  g.lineWidth = 2;
  g.beginPath();
  g.moveTo(x(f), top + 8);
  g.lineTo(x(f), H - 8);
  g.stroke();
  g.restore();
}

function drawOverlay(): void {
  const g = overlay.getContext('2d')!;
  g.clearRect(0, 0, W, H);
  drawScopes();
  if (curvesOn) drawCurvesPanel(g);
  g.lineWidth = 4;
  g.font = '600 26px system-ui,sans-serif';
  for (const n of notes) {
    const r = noteFrames(n);
    if (!r || !n.box || shown < r[0] || shown > r[1]) continue;
    const c = STATUS_COLOUR[n.status] ?? '#e8a33d';
    g.strokeStyle = c;
    g.strokeRect(n.box.x, n.box.y, n.box.w, n.box.h);
    const label = `${n.id} · ${n.status} · ${n.note.slice(0, 60)}`;
    const tw = g.measureText(label).width + 16;
    g.fillStyle = 'rgba(13,14,16,0.85)';
    g.fillRect(n.box.x, Math.max(0, n.box.y - 38), tw, 34);
    g.fillStyle = c;
    g.fillText(label, n.box.x + 8, Math.max(26, n.box.y - 12));
  }
  const b = dragBox ?? pendingBox;
  if (b) {
    g.setLineDash([14, 8]);
    g.strokeStyle = '#e8a33d';
    g.strokeRect(b.x, b.y, b.w, b.h);
    g.setLineDash([]);
  }
}

// ---------------------------------------------------------------- notes
function toFilm(e: PointerEvent): { x: number; y: number } {
  const r = overlay.getBoundingClientRect();
  return {
    x: Math.min(Math.max(0, ((e.clientX - r.left) / r.width) * W), W),
    y: Math.min(Math.max(0, ((e.clientY - r.top) / r.height) * H), H),
  };
}

overlay.addEventListener('pointerdown', (e) => {
  if (!noteMode) return;
  if (playing) pause();
  dragStart = toFilm(e);
  dragBox = { x: dragStart.x, y: dragStart.y, w: 0, h: 0 };
  overlay.setPointerCapture(e.pointerId);
});
overlay.addEventListener('pointermove', (e) => {
  if (!dragStart) return;
  const p = toFilm(e);
  dragBox = {
    x: Math.min(dragStart.x, p.x),
    y: Math.min(dragStart.y, p.y),
    w: Math.abs(p.x - dragStart.x),
    h: Math.abs(p.y - dragStart.y),
  };
  drawOverlay();
});
overlay.addEventListener('pointerup', (e) => {
  if (!dragStart || !dragBox) return;
  const box = dragBox;
  dragStart = null;
  dragBox = null;
  if (box.w < 8 || box.h < 8) {
    drawOverlay();
    return;
  }
  pendingBox = box;
  drawOverlay();
  openNoteBox(e.clientX, e.clientY);
});

function scopeText(): string {
  if (inF !== null && outF !== null && outF > inF) return `Range ${fmt(inF)} – ${fmt(outF)}`;
  return `Frame ${shown} (${fmt(shown)})`;
}

function openNoteBox(cx: number, cy: number): void {
  const r = stage.getBoundingClientRect();
  notebox.style.left = `${Math.min(cx - r.left + 12, r.width - 320)}px`;
  notebox.style.top = `${Math.min(cy - r.top + 12, r.height - 160)}px`;
  notebox.querySelector<HTMLDivElement>('.scope')!.textContent = scopeText();
  notebox.style.display = 'block';
  const ta = notebox.querySelector('textarea')!;
  ta.value = '';
  ta.focus();
}

function closeNoteBox(): void {
  notebox.style.display = 'none';
  pendingBox = null;
  drawOverlay();
}

function crop(box: NoteBox): string {
  const src: HTMLCanvasElement | null = showingCached ? cachedCanvas : root.querySelector('canvas');
  if (!src) return '';
  const sx = src.width / W;
  const sy = src.height / H;
  const out = document.createElement('canvas');
  out.width = Math.max(1, Math.round(box.w));
  out.height = Math.max(1, Math.round(box.h));
  out.getContext('2d')!.drawImage(src, box.x * sx, box.y * sy, box.w * sx, box.h * sy, 0, 0, out.width, out.height);
  return out.toDataURL('image/png');
}

async function saveNote(): Promise<void> {
  const text = notebox.querySelector('textarea')!.value.trim();
  if (!text || !pendingBox) return;
  const body: Record<string, unknown> = { note: text, box: pendingBox, crop: crop(pendingBox) };
  if (inF !== null && outF !== null && outF > inF) {
    body.from = inF / fps;
    body.to = (outF + 1) / fps;
  } else body.frame = shown;
  const res = await fetch('/notes', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  const out = (await res.json()) as { ok?: boolean; id?: string; error?: { message?: string } | string };
  if (!res.ok || out.ok === false) {
    const msg = typeof out.error === 'string' ? out.error : out.error?.message ?? 'could not save the note';
    showBanner(`note not saved: ${msg}`);
    return;
  }
  closeNoteBox();
  await loadNotes();
}

notebox.addEventListener('click', (e) => {
  const act = (e.target as HTMLElement).dataset.act;
  if (act === 'cancel') closeNoteBox();
  if (act === 'save') void saveNote();
});
notebox.addEventListener('keydown', (e) => {
  e.stopPropagation();
  if (e.key === 'Escape') closeNoteBox();
  if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) void saveNote();
});

async function loadNotes(): Promise<void> {
  if (!cfg.project) return;
  try {
    const out = (await (await fetch('/notes')).json()) as { requests?: Request[] };
    notes = (out.requests ?? []).filter((n) => n && typeof n.id === 'string');
  } catch {
    notes = [];
  }
  drawOverlay();
  draw();
}

// ---------------------------------------------------------------- render bar
async function loadCache(): Promise<void> {
  if (!cfg.project) return;
  try {
    const out = (await (await fetch('/cache')).json()) as { frames: number[]; job: { from: number; to: number; done: number } | null };
    cached = new Set(out.frames);
    renderBtn.textContent = out.job ? `Rendering ${out.job.done}/${out.job.to - out.job.from + 1}` : 'Render in-out';
  } catch {
    /* ignore */
  }
  draw();
}

async function renderRange(): Promise<void> {
  if (!cfg.project) {
    showBanner('start the preview with --project <dir> to render and keep frames');
    return;
  }
  const res = await fetch('/cache/render', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ from: inF ?? 0, to: outF ?? total - 1 }),
  });
  const out = (await res.json()) as { ok: boolean; error?: string; reason?: string };
  showBanner(out.ok ? null : out.error ?? 'render failed');
  if (out.reason) hud.textContent = out.reason;
  void loadCache();
}

// ---------------------------------------------------------------- input
function setQuality(q: string): void {
  const u = new URL(location.href);
  u.searchParams.set('q', q);
  u.searchParams.set('t', String(shown < 0 ? anchorT : shown / fps));
  if (inF !== null) u.searchParams.set('in', String(inF));
  if (outF !== null) u.searchParams.set('out', String(outF));
  u.searchParams.set('loop', loop ? '1' : '0');
  location.replace(u.toString());
}

qualitySel.addEventListener('change', () => setQuality(qualitySel.value));
playBtn.addEventListener('click', () => (playing ? pause() : play(1)));
loopBtn.addEventListener('click', () => {
  loop = !loop;
  updateButtons();
});
noteBtn.addEventListener('click', () => {
  noteMode = !noteMode;
  updateButtons();
});
renderBtn.addEventListener('click', () => void renderRange());

let scrubbing = false;
const scrubTo = (e: PointerEvent): void => {
  const r = timeline.getBoundingClientRect();
  seekFrame(Math.floor(((e.clientX - r.left) / r.width) * total));
};
timeline.addEventListener('pointerdown', (e) => {
  scrubbing = true;
  timeline.setPointerCapture(e.pointerId);
  scrubTo(e);
});
timeline.addEventListener('pointermove', (e) => scrubbing && scrubTo(e));
timeline.addEventListener('pointerup', () => (scrubbing = false));

window.addEventListener('keydown', (e) => {
  if ((e.target as HTMLElement).tagName === 'TEXTAREA' || (e.target as HTMLElement).tagName === 'SELECT') return;
  const f = shown < 0 ? 0 : shown;
  switch (e.key) {
    case ' ':
      e.preventDefault();
      playing ? pause() : play(1);
      break;
    case 'k':
    case 'K':
      pause();
      break;
    case 'l':
    case 'L':
      play(playing && rate > 0 ? Math.min(rate * 2, 8) : 1);
      break;
    case 'j':
    case 'J':
      play(playing && rate < 0 ? Math.max(rate * 2, -8) : -1);
      break;
    case 'ArrowRight':
      pause();
      seekFrame(f + (e.shiftKey ? fps : 1));
      break;
    case 'ArrowLeft':
      pause();
      seekFrame(f - (e.shiftKey ? fps : 1));
      break;
    case 'Home':
      seekFrame(inF ?? 0);
      break;
    case 'End':
      seekFrame(outF ?? total - 1);
      break;
    case 'i':
    case 'I':
      inF = f;
      if (outF !== null && outF < inF) outF = null;
      draw();
      break;
    case 'o':
    case 'O':
      outF = f;
      if (inF !== null && inF > outF) inF = null;
      draw();
      break;
    case 'x':
    case 'X':
      inF = outF = null;
      draw();
      break;
    case 'p':
    case 'P':
      loop = !loop;
      updateButtons();
      break;
    case 'n':
    case 'N':
      noteMode = !noteMode;
      updateButtons();
      break;
    case 'Escape':
      noteMode = false;
      closeNoteBox();
      updateButtons();
      break;
    case 'Enter':
      void renderRange();
      break;
    case 'f':
    case 'F':
      if (document.fullscreenElement) void document.exitFullscreen();
      else void stage.requestFullscreen();
      break;
    case 's':
    case 'S':
      scopeMode = (scopeMode + 1) % SCOPE_MODES.length;
      drawOverlay();
      break;
    case 'c':
    case 'C':
      void cycleCompare();
      break;
    case 'v':
    case 'V':
      // O11: the graph panel. Curves come from showCurves() in the composition.
      curvesOn = !curvesOn;
      curveData = curvesOn ? (api.readCurves?.(fps, total) ?? []) : null;
      if (curvesOn && curveData!.length === 0) showBanner('no curves to show: call showCurves({ name: track }) in the composition');
      drawOverlay();
      break;
    case 'g':
    case 'G':
      void grabReference();
      break;
    case '1':
      setQuality('draft');
      break;
    case '2':
      setQuality('preview');
      break;
    case '3':
      setQuality('full');
      break;
  }
});

// ---------------------------------------------------------------- loop
function tick(): void {
  requestAnimationFrame(tick);
  if (playing) {
    let t = now();
    const endF = outF ?? total - 1;
    const startF = inF ?? 0;
    if (rate > 0 && t * fps >= endF + 1) {
      if (loop) {
        seekFrame(startF);
        t = now();
      } else {
        pause();
        anchorT = endF / fps;
        t = anchorT;
      }
    } else if (rate < 0 && t * fps <= startF) {
      pause();
      anchorT = startF / fps;
      t = anchorT;
    }
  }
  const target = Math.min(total - 1, Math.max(0, Math.floor(now() * fps + 1e-6)));
  if (target !== shown && !busy && !warming) void show(target).then(draw);
  const nowMs = performance.now();
  if (nowMs - lastFpsT >= 500) {
    liveFps = (framesSince * 1000) / (nowMs - lastFpsT);
    framesSince = 0;
    lastFpsT = nowMs;
    draw();
  }
}

function listen(): void {
  const es = new EventSource('/events');
  es.onmessage = (m) => {
    const ev = JSON.parse(m.data) as { type: string; message?: string };
    if (ev.type === 'reload') setQuality(quality);
    else if (ev.type === 'keys') void hands?.changed();
    else if (ev.type === 'error') showBanner(`build failed, still showing the last good version:\n${ev.message}`);
    else if (ev.type === 'render-done') void loadCache();
    else if (ev.type === 'render-error') showBanner(`render failed: ${ev.message}`);
    else if (ev.type === 'hello') showBanner(null);
  };
}

/**
 * First use of a shader or texture stalls the GPU for 0.1-0.7 s (measured on v7), which plays as a
 * hitch. Touching the whole film once at load, four frames a second, compiles and uploads
 * everything a frame will need before play starts. Pressing play ends it early.
 */
async function warmUp(): Promise<void> {
  warming = true;
  // One frame per second is enough to compile every scene's shaders and upload its textures (the
  // first-visit cost); four per second took over 10 minutes on the 90 s v7 film and never finished
  // in the profiler. ?warmStep=<frames> overrides it.
  const step = Math.max(1, Number(params.get('warmStep')) || Math.round(fps));
  const t0 = performance.now();
  for (let f = 0; f < total && !warmCancel; f += step) {
    await api.seek({ compositionId: compId, frame: f });
    (window as unknown as { __kcWarm?: unknown }).__kcWarm = { done: false, frame: f, total };
    if ((f / step) % 8 === 0) {
      hud.textContent = `warming up ${Math.round((100 * f) / total)}%  (Space skips)`;
      await new Promise((r) => setTimeout(r, 0));
    }
  }
  warming = false;
  shown = -1;
  const seconds = (performance.now() - t0) / 1000;
  hud.textContent = warmCancel ? 'warm-up skipped' : `warmed up in ${seconds.toFixed(1)} s`;
  // The HUD text is overwritten by the next drawn frame; tools read this flag instead.
  (window as unknown as { __kcWarm?: unknown }).__kcWarm = { done: true, skipped: warmCancel, seconds };
}

/**
 * Test hook for tools/preview-drift.ts (check PREVIEW-DRIFT): draw `frame` live, exactly as the
 * player would, and return it as a PNG data URL at the composition's own size. Never used by the UI.
 */
(window as unknown as { __kcGrab?: (frame: number) => Promise<string> }).__kcGrab = async (frame: number) => {
  const res = await api.seek({ compositionId: compId, frame });
  if (!res.ok) throw new Error(`seek ${frame} failed: ${JSON.stringify(res.error)}`);
  const src = root.querySelector('canvas');
  if (!src) throw new Error(`no live canvas to grab after seeking frame ${frame}`);
  const out = document.createElement('canvas');
  out.width = W;
  out.height = H;
  out.getContext('2d')!.drawImage(src, 0, 0, W, H);
  return out.toDataURL('image/png');
};

async function boot(): Promise<void> {
  const k = window.__kinema;
  if (!k) {
    showBanner('the film bundle did not load; see the terminal running kc preview');
    return;
  }
  api = k;
  api.configure({ assetBase: `${location.origin}/assets/`, assetServer: `${location.origin}/assets/`, preview: quality === 'full' ? null : QUALITY[quality]!, take: params.get('take') ?? '', ...(cfg.tune && quality !== 'full' ? { tune: cfg.tune } : {}) });
  hands = createStage({ api, comp: compId, fps, total, W, H, take: params.get('take') ?? '', stageEl: stage, frameEl, frame: () => Math.max(0, shown), seek: (f) => { if (playing) pause(); seekFrame(f); }, pause: () => { if (playing) pause(); }, say: (t) => { hud.textContent = t; }, fit, redraw: async () => { while (busy) await new Promise((r) => setTimeout(r, 2)); await show(Math.max(0, shown)); draw(); } });
  document.getElementById('edit')!.addEventListener('click', () => void hands!.toggle());
  if (cfg.phone) {
    const file = ((await (await fetch(`/keys?take=${encodeURIComponent(params.get('take') ?? '')}`)).json()) as { file: import('../edit/hands.ts').KeysFile | null }).file ?? { schema: 'kinema.keys/1' as const, tracks: {} };
    phoneCamera({ api, comp: compId, fps, total, take: params.get('take') ?? '', canvas: () => currentSource(), frame: () => Math.max(0, shown), redraw: async () => { while (busy) await new Promise((r) => setTimeout(r, 1)); await show(Math.max(0, shown)); }, play: (f) => { seekFrame(f); play(1); }, pause: () => { if (playing) pause(); }, playing: () => playing, say: (t) => { hud.textContent = t; }, file: () => file });
    const code = document.getElementById('code')!; document.getElementById('phone')!.addEventListener('click', async () => { if (code.style.display === 'block') { code.style.display = 'none'; return; } const j = (await (await fetch('/phone')).json()) as { url: string; svg: string }; code.innerHTML = j.svg; const p = document.createElement('p'); p.textContent = `Scan this with the phone, on the same network. The phone warns about the certificate, because this computer made it itself: go on anyway. ${j.url}`; code.append(p); code.style.display = 'block'; });
  }
  if (params.get('bare') === '1') document.body.classList.add('bare');
  window.addEventListener('message', (e) => { if (e.origin !== location.origin || !e.data || e.data.kinema !== 'go') return; if (typeof e.data.frame === 'number') { if (playing) pause(); seekFrame(e.data.frame); } if (e.data.play === true) play(1); if (e.data.play === false && playing) pause(); });
  window.addEventListener('resize', fit);
  fit();
  updateButtons();
  listen();
  await Promise.all([loadAudio().catch((e) => showBanner(`audio: ${(e as Error).message}`)), loadCache(), loadNotes()]);
  setInterval(() => void loadCache(), 3000);
  requestAnimationFrame(tick);
  // On by default since 2026-11-25 (A3): v7 warms in about 7 s, after which no frame of the first
  // 20 s went over the 16.7 ms budget (worst 11.6 ms, draft quality). ?warm=0 turns it off.
  if (params.get('warm') !== '0' && params.get('edit') !== '1') await warmUp();
  if (params.get('edit') === '1') { await show(Math.floor(anchorT * fps + 1e-6)); await hands.toggle(true); }
}

void boot();
