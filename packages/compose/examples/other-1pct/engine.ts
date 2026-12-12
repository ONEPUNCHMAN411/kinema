/**
 * The CTFKit window as a pure function of time.
 *
 * A Part's demonstration is a list of timed actions built once (Builder). stateAt(t) replays every
 * action whose time has come, in order, into a fresh UIState; continuous things (typing, reveals, the
 * cursor, the camera, scrolling) carry their own start and duration and are evaluated at t. The same
 * build also yields the sound cues (clicks, keystroke runs), so picture and sound come from one list.
 *
 * Everything shown comes from real data: the tool catalogue (ctfkit-cli list / show) and the demo
 * outputs captured from ctfkit-cli run (data/demos/*.json). Nothing here invents tool text.
 */

import { bell, clamp01, glide, prog } from './look.ts';

export interface ToolInput { key: string; label: string; kind: string; help?: string; placeholder?: string; choices?: string[] }
export interface Tool {
  id: string; title: string; category: string; tier: number;
  what?: string; when?: string; reads?: string; hint?: string; example?: string | null; inputs: ToolInput[];
}
export interface Demo {
  tool_id: string; text: string; remarks: string[]; fields: { label: string; value: string; meaning: string }[];
  cli: string; ok?: boolean; ms?: number; flags?: string[]; inputs?: Record<string, string>; exit?: number;
}

export type ScrollTarget = number | { sel: string; offset?: number };
export interface Tween<T> { from: T; to: T; t0: number; d: number }
export interface CamTarget { sel: string | null; scale: number; dx?: number; dy?: number }
export interface CaseEntry { time: string; title: string; ok: boolean; note: string; manual?: boolean; typed?: number }

export interface UIState {
  cat: string;
  search: string;
  searchFocus: boolean;
  toolId: string | null;
  file: string | null;
  fields: Record<string, string>;
  focus: string | null;
  output: { text: string; lines: number; err: boolean } | null;
  status: string;
  result: { remarks: string[]; fields: Demo['fields']; alpha: number } | null;
  cli: string;
  drawer: null | 'guide' | 'caselog' | 'help';
  caselog: CaseEntry[];
  caseInput: string;
  caseFocus: number | null;
  wallet: string[];
  folder: { on: boolean; path: string; rec: boolean };
  chain: { open: number; hover: string | null; scrollTo: string | null };
  dragging: boolean;
  dragFile: string | null;
  appstatus: string;
  hover: string | null;
  pressed: string | null;
  scroll: Record<string, Tween<ScrollTarget>>;
  hl: { sel?: string; lines?: [number, number]; alpha: number }[];
  cursor: { from: string | null; to: string | null; p: number; click: number; visible: number };
  cam: Tween<CamTarget>;
  chapter: { text: string; sub: string; alpha: number; rise: number } | null;
  overlay: { kind: string; alpha: number; t: number; src?: string; title?: string; sub?: string; k?: number } | null;
}

export interface Cue { t: number; kind: 'click' | 'keys' | 'whoosh' | 'swell'; d?: number }

type Apply = (s: UIState, now: number) => void;
interface Act { t: number; seq: number; apply: Apply }

export const FULL: CamTarget = { sel: null, scale: 1 };

function fresh(): UIState {
  return {
    cat: 'all', search: '', searchFocus: false, toolId: null, fields: {}, focus: null, output: null, status: '',
    file: null, result: null, cli: '— (shows after a run)', drawer: null, caselog: [], caseInput: '', caseFocus: null, wallet: [],
    folder: { on: false, path: '', rec: false }, chain: { open: 0, hover: null, scrollTo: null }, dragging: false,
    dragFile: null, appstatus: 'ready · 263 tools · offline', hover: null, pressed: null, scroll: {}, hl: [],
    cursor: { from: null, to: null, p: 1, click: 0, visible: 0 },
    cam: { from: FULL, to: FULL, t0: 0, d: 0 }, chapter: null, overlay: null,
  };
}

const TYPE_CPS = 28;
let clock0 = 0;

/** Case-log timestamps: a fixed, plausible event clock (the GUI prints toLocaleTimeString()). */
function clockAt(t: number): string {
  const s = Math.floor(clock0 + t);
  const h = Math.floor(s / 3600) % 24, m = Math.floor(s / 60) % 60, sec = s % 60;
  const h12 = ((h + 11) % 12) + 1;
  return `${h12}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')} ${h < 12 ? 'AM' : 'PM'}`;
}

export class Builder {
  t = 0;
  acts: Act[] = [];
  cues: Cue[] = [];
  private seq = 0;
  private lastSel: string | null = null;
  private camNow: CamTarget = FULL;
  private scrollNow: Record<string, ScrollTarget> = {};
  constructor(public tools: Map<string, Tool>, public demos: Record<string, Demo>, public duration: number, clockStart = 14 * 3600 + 7 * 60) {
    clock0 = clockStart;
  }

  private add(t: number, apply: Apply) {
    this.acts.push({ t, seq: this.seq++, apply });
  }
  at(t: number) { this.t = t; return this; }
  wait(d: number) { this.t += d; return this; }

  /** The starting state for the Part (applied at t = -inf). */
  init(fn: (s: UIState) => void) { this.add(-1e9, (s) => fn(s)); return this; }

  cursorShow(sel: string) {
    const t = this.t;
    this.lastSel = sel;
    this.add(t, (s, now) => {
      s.cursor = { from: sel, to: sel, p: 1, click: 0, visible: glide(prog(now, t, 0.35)) };
    });
    return this;
  }
  /** Move the cursor to an element (bell, 0.55 s by default). */
  move(sel: string, d = 0.55) {
    const t = this.t, from = this.lastSel;
    this.lastSel = sel;
    this.add(t, (s, now) => {
      s.cursor = { ...s.cursor, from: from ?? sel, to: sel, p: bell(prog(now, t, d)), click: 0, visible: Math.max(s.cursor.visible, 1) };
      if (now >= t + d * 0.6) s.hover = sel;
    });
    this.t += d;
    return this;
  }
  /** Move, press, and apply an effect on the click frame. */
  click(sel: string, effect?: (s: UIState, now: number, tc: number) => void, d = 0.55) {
    this.move(sel, d);
    const tc = this.t + 0.06;
    this.add(tc, (s, now) => {
      const k = prog(now, tc, 0.22);
      s.cursor.click = k < 1 ? Math.sin(k * Math.PI) : 0;
      s.pressed = now < tc + 0.12 ? sel : null;
      effect?.(s, now, tc);
    });
    this.cues.push({ t: tc, kind: 'click' });
    this.t = tc + 0.45;
    return this;
  }
  hideCursor(d = 0.3) {
    const t = this.t;
    this.add(t, (s, now) => { s.cursor.visible = 1 - prog(now, t, d); });
    return this;
  }

  /** Type into a field (or the search box, or the case-log input) at 28 characters a second. */
  type(target: { field?: string; search?: boolean; caseInput?: boolean; caseNote?: number; folderPath?: boolean }, text: string, cps = TYPE_CPS) {
    const t = this.t, d = text.length / cps;
    this.add(t, (s, now) => {
      const n = Math.min(text.length, Math.floor((now - t) * cps + 1e-6) + 1);
      const v = text.slice(0, Math.max(0, n));
      if (target.field) { s.fields[target.field] = v; s.focus = target.field; if (target.field === 'file') s.file = v || null; }
      if (target.search) { s.search = v; s.searchFocus = true; }
      if (target.caseInput) { s.caseInput = v; }
      if (target.caseNote !== undefined) { const e = s.caselog[target.caseNote]; if (e) { e.note = v; s.caseFocus = target.caseNote; } }
      if (target.folderPath) { s.folder.path = v; }
    });
    this.cues.push({ t, kind: 'keys', d });
    this.t += d + 0.4;
    return this;
  }
  /** Paste: the whole value lands at once (long hex, a JWT, a key=value block). */
  paste(field: string, text: string) {
    const t = this.t;
    this.add(t, (s) => { s.fields[field] = text; s.focus = field; if (field === 'file') s.file = text; });
    this.cues.push({ t, kind: 'click' });
    this.t += 0.5;
    return this;
  }
  set(fn: (s: UIState, now: number) => void) { this.add(this.t, fn); return this; }

  /** Drag a file in from outside the window and drop it (app.js: opens File type identification if no tool is open). */
  drop(name: string, path: string, overSel = '#content', d = 1.2) {
    const t = this.t;
    this.add(t, (s, now) => { s.dragFile = name; s.dragging = now >= t + 0.35; });
    this.lastSel = null;
    this.move(overSel, d);
    const tc = this.t + 0.1;
    this.add(tc, (s) => {
      s.dragFile = null; s.dragging = false; s.file = path;
      if (!s.toolId) selectTool(s, 'for.magic');
      s.appstatus = 'file loaded: ' + path.split(/[\\/]/).pop();
    });
    this.cues.push({ t: tc, kind: 'click' });
    this.t = tc + 0.5;
    return this;
  }
  rail(cat: string) {
    return this.click(`[data-cat="${cat}"]`, (s) => {
      s.cat = cat; s.search = ''; s.searchFocus = false;
      s.scroll['#tools'] = { from: 0, to: 0, t0: 0, d: 0 };
    });
  }
  /** Scroll the tool list so a tool is in view (bell). */
  listTo(id: string, d = 0.5) {
    return this.scrollEl('#tools', { sel: `[data-tool="${id}"]`, offset: -150 }, d);
  }
  scrollEl(el: string, to: ScrollTarget, d = 0.6) {
    const t = this.t, from = this.scrollNow[el] ?? 0;
    this.scrollNow[el] = to;
    this.add(t, (s) => { s.scroll[el] = { from, to, t0: t, d }; });
    this.t += d;
    return this;
  }
  resetScroll(el: string) {
    this.scrollNow[el] = 0;
    this.add(this.t, (s) => { s.scroll[el] = { from: 0, to: 0, t0: 0, d: 0 }; });
    return this;
  }
  /** Select a tool: list click, the pane fills with the tool's real text. */
  tool(id: string) {
    this.resetScroll('#content');
    this.resetScroll('#t-output');
    return this.click(`[data-tool="${id}"]`, (s) => selectTool(s, id));
  }
  /** Open a tool from a Guide chip (the drawer closes, as in app.js). */
  guideChip(id: string) {
    this.resetScroll('#content');
    this.resetScroll('#t-output');
    return this.click(`[data-chip="${id}"]`, (s) => { selectTool(s, id); s.drawer = null; });
  }
  /** Click Run: "running…", then the real output, revealed line by line; the run lands in the Case log. */
  run(demoKey: string, opts: { reveal?: number; latency?: number; sel?: string; folder?: string } = {}) {
    const demo = this.demos[demoKey];
    if (!demo) throw new Error(`no demo ${demoKey}`);
    const tool = this.tools.get(demo.tool_id)!;
    const lines = demo.text.split('\n').length;
    const reveal = opts.reveal ?? Math.min(1.6, Math.max(0.45, lines * 0.04));
    const latency = opts.latency ?? 0.3;
    this.click(opts.sel ?? '#btn-run', (s) => {
      s.status = opts.folder ? 'running on folder…' : 'running…';
      s.output = { text: '…', lines: 1, err: false };
      s.result = null;
    });
    const t1 = this.t - 0.45 + 0.06 + latency;
    this.add(t1, (s, now) => {
      const k = glide(prog(now, t1, reveal));
      s.output = { text: demo.text, lines: Math.max(1, Math.ceil(k * lines)), err: demo.ok === false };
      s.status = `${demo.ms ?? 40} ms · ${demo.ok === false ? (opts.folder ? 'check the folder path' : 'check the input') : 'ok'}`;
      s.cli = opts.folder ? `— (folder mode: ctfkit-cli.exe run ${tool.id} --dir "${opts.folder}"${s.folder.rec ? ' --recursive' : ''})` : demo.cli || '—';
      if (!opts.folder) s.result = { remarks: demo.remarks, fields: demo.fields, alpha: glide(prog(now, t1 + reveal * 0.6, 0.5)) };
      if (now >= t1 + 0.01 && !s.caselog.some((e) => e.time === clockAt(t1) && e.title.startsWith(tool.title))) {
        s.caselog.unshift({ time: clockAt(t1), title: opts.folder ? `${tool.title} (folder: ${opts.folder})` : tool.title, ok: demo.ok !== false, note: '' });
      }
      for (const f of demo.flags ?? []) if (!s.wallet.includes(f)) s.wallet.unshift(f);
    });
    this.t = Math.max(this.t, t1 + reveal);
    return this;
  }
  /** Camera: push to an element (bell, 1.0 s), or back to the full window. */
  cam(sel: string | null, scale = 1.6, d = 1.0, dx = 0, dy = 0) {
    const t = this.t, from = this.camNow, to: CamTarget = sel === null ? FULL : { sel, scale, dx, dy };
    this.camNow = to;
    this.add(t, (s) => { s.cam = { from, to, t0: t, d }; });
    return this;
  }
  /** Highlight lines of the console (gold box, glides in, holds, glides out). */
  hlLines(first: number, count: number, hold: number) {
    const t = this.t;
    this.add(t, (s, now) => {
      const a = glide(prog(now, t, 0.35)) * (1 - glide(prog(now, t + hold, 0.35)));
      if (a > 0.001) s.hl.push({ lines: [first, count], alpha: a });
    });
    return this;
  }
  hlSel(sel: string, hold: number) {
    const t = this.t;
    this.add(t, (s, now) => {
      const a = glide(prog(now, t, 0.35)) * (1 - glide(prog(now, t + hold, 0.35)));
      if (a > 0.001) s.hl.push({ sel, alpha: a });
    });
    return this;
  }
  drawer(which: UIState['drawer']) {
    const sel = which === 'guide' ? '#guide' : which === 'caselog' ? '#caselog' : which === 'help' ? '#btn-help' : '#drawer-close';
    this.resetScroll('#drawer-body');
    return this.click(sel, (s) => { s.drawer = which; });
  }
  chapter(text: string, sub: string, hold = 3.2) {
    const t = this.t;
    this.add(t, (s, now) => {
      const a = glide(prog(now, t, 0.6)) * (1 - bell(prog(now, t + hold, 0.5)));
      if (a > 0.001) s.chapter = { text, sub, alpha: a, rise: 1 - glide(prog(now, t, 0.6)) };
    });
    return this;
  }
  cue(kind: Cue['kind'], d?: number) { this.cues.push({ t: this.t, kind, d }); return this; }

  stateAt(now: number): UIState {
    const s = fresh();
    const acts = this.sorted ?? (this.sorted = [...this.acts].sort((a, b) => a.t - b.t || a.seq - b.seq));
    for (const a of acts) {
      if (a.t > now) break;
      a.apply(s, now);
    }
    return s;
  }
  private sorted?: Act[];
}

let TOOLS_REF: Map<string, Tool> = new Map();
export function setTools(m: Map<string, Tool>) { TOOLS_REF = m; }

export function selectTool(s: UIState, id: string) {
  const tool = TOOLS_REF.get(id);
  if (!tool) throw new Error(`unknown tool ${id}`);
  s.toolId = id; s.fields = {}; s.focus = null; s.output = null; s.status = ''; s.result = null;
  s.cli = '— (shows after a run)'; s.folder = { on: false, path: '', rec: false }; s.hover = null;
  s.searchFocus = false;
}

export function tierLabel(t: number) {
  return t === 1 ? 'T1 native' : t === 2 ? 'T2 working' : 'T3 guided';
}

export { clamp01 };
