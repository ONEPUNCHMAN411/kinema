/**
 * `kc preview`: plays a composition live in a browser, the way an editor plays a timeline before
 * export. The page is the same bundle a bake runs (same runtime, same entry), so what plays is the
 * film itself, not an approximation; only the accumulation samples and buffer size are lowered
 * (store.preview). Frames a bake or a preview render already produced for the CURRENT source are
 * served from disk and play as the finished picture (the "render bar").
 *
 * Routes: / (player shell), /bundle.js, /player.js, /assets/* (the entry folder), /audio,
 * /events (server-sent reload/progress events), /cache (+ /cache/<n>.png, POST /cache/render),
 * /notes (GET list, POST new; written through `kin requests`).
 *
 * The server binds 127.0.0.1 only. It never opens a browser: it prints the URL.
 */

import { videoFrame } from '../render/assetServer.ts';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, unlinkSync, watch, writeFileSync, type FSWatcher } from 'node:fs';
import * as path from 'node:path';
import { bundleRuntime } from '../render/bundle.ts';
import { keyFile, keyFiles, readKeys } from '../render/keys.ts';
import { loadEntry } from '../render/entry.ts';
import { propsDigest, sourceDigest } from '../render/digest.ts';
import { tuneFile } from '../cli/tune.ts';
import { openPhone } from './phone.ts';
import { KinemaComposeError } from '../errors.ts';

export interface PreviewOptions {
  entry: string;
  comp: string;
  /** Mastered audio played in sync (wav/mp3/m4a). */
  audio?: string;
  /** The Kinema project the film belongs to: enables the render bar and notes. */
  project?: string;
  /** The compose asset id inside the project (`kin compose add --as <id>`); defaults to the comp id. */
  asset?: string;
  port?: number;
  props?: Record<string, unknown>;
  /** Also open a page on the local network that makes a phone the camera (phone.ts). */
  phone?: boolean;
  /** Path to the `kin` binary used for notes. */
  kin?: string;
}

export interface PreviewServer {
  url: string;
  /** The phone's address and its code for a terminal, when asked for. */
  phone?: { url: string; text: string };
  stop(): void;
}

const PACKAGE_DIR = path.resolve(import.meta.dir, '..', '..');
const REPO_DIR = path.resolve(PACKAGE_DIR, '..', '..');

const MIME: Record<string, string> = {
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
  '.gltf': 'model/gltf+json',
  '.glb': 'model/gltf-binary',
  '.bin': 'application/octet-stream',
  '.hdr': 'application/octet-stream',
  '.exr': 'application/octet-stream',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.wav': 'audio/wav',
  '.mp3': 'audio/mpeg',
  '.m4a': 'audio/mp4',
};

function short(digest: string): string {
  return digest.slice(0, 16);
}

function safeId(id: string): string {
  return id.replace(/[^A-Za-z0-9_-]/g, '_');
}

/** A path under `root`, or null when `rel` would escape it. */
function inside(root: string, rel: string): string | null {
  const resolved = path.resolve(root, '.' + path.sep + decodeURIComponent(rel));
  const base = path.resolve(root) + path.sep;
  return resolved.startsWith(base) ? resolved : null;
}

function defaultKin(): string {
  const exe = process.platform === 'win32' ? 'kin.exe' : 'kin';
  return path.join(REPO_DIR, 'target', 'release', exe);
}

/** Frame indices present as frame-NNNNNN.png in a directory. */
function framesIn(dir: string | null): number[] {
  if (dir === null || !existsSync(dir)) return [];
  const out: number[] = [];
  for (const name of readdirSync(dir)) {
    const m = /^frame-(\d{6})\.png$/.exec(name);
    if (m) out.push(Number(m[1]));
  }
  return out.sort((a, b) => a - b);
}

async function bundlePlayer(): Promise<string> {
  const result = await Bun.build({
    entrypoints: [path.join(PACKAGE_DIR, 'src', 'preview', 'player.ts')],
    target: 'browser',
    format: 'iife',
    minify: false,
  });
  if (!result.success) {
    throw new KinemaComposeError('ENTRY_BUNDLE_FAILED', `could not bundle the preview player: ${result.logs.map((l) => l.message).join('; ')}`);
  }
  return await result.outputs[0]!.text();
}

function shell(config: unknown): string {
  return `<!doctype html><html><head><meta charset="utf-8"><title>Kinema preview</title><link rel="icon" href="data:,">
<style>
:root{--bg:#0d0e10;--panel:#16181b;--line:#2a2d32;--text:#d9dbde;--dim:#8a8f96;--accent:#e8a33d}
*{box-sizing:border-box}html,body{margin:0;height:100%;background:var(--bg);color:var(--text);font:13px/1.4 system-ui,sans-serif;overflow:hidden}
#app{display:grid;grid-template-rows:1fr auto;height:100%}
#stage{position:relative;overflow:hidden;display:flex;align-items:center;justify-content:center}
#frame{position:absolute;left:0;top:0;transform-origin:0 0;background:#000}
#kc-root{position:absolute;left:0;top:0;overflow:hidden}
#cached{position:absolute;left:0;top:0;display:none}
#overlay{position:absolute;left:0;top:0}
#hud{position:absolute;right:10px;top:8px;font:12px ui-monospace,monospace;color:var(--dim);background:#0009;padding:3px 7px;border-radius:4px;pointer-events:none}
#banner{position:absolute;left:10px;top:8px;right:220px;display:none;font:12px ui-monospace,monospace;background:#5a1d1d;color:#fff;padding:6px 8px;border-radius:4px;white-space:pre-wrap}
#bar{background:var(--panel);border-top:1px solid var(--line);padding:8px 12px 10px}
#row{display:flex;gap:8px;align-items:center;margin-bottom:6px}
#row button,#row select{background:#22252a;color:var(--text);border:1px solid var(--line);border-radius:4px;padding:3px 9px;font:inherit;cursor:pointer}
#row button.on{border-color:var(--accent);color:var(--accent)}
#tc{font:13px ui-monospace,monospace;min-width:190px}
#help{color:var(--dim);margin-left:auto;font-size:12px}
#timeline{width:100%;height:46px;display:block;cursor:pointer}
#notebox{position:absolute;display:none;background:var(--panel);border:1px solid var(--accent);border-radius:6px;padding:8px;width:300px;z-index:5}
#notebox textarea{width:100%;height:80px;background:#0d0e10;color:var(--text);border:1px solid var(--line);border-radius:4px;font:inherit;padding:6px}
#notebox .r{display:flex;gap:6px;justify-content:flex-end;margin-top:6px}
#notebox button{background:#22252a;color:var(--text);border:1px solid var(--line);border-radius:4px;padding:3px 10px;cursor:pointer}
#notebox .scope{color:var(--dim);font-size:12px;margin-bottom:4px}
#compare{position:absolute;left:0;top:0;display:none;pointer-events:none}
#scopes{position:absolute;left:10px;bottom:10px;display:none;background:#000c;border:1px solid var(--line);border-radius:4px}
body.bare #bar{display:none}
#code{position:fixed;left:50%;top:50%;transform:translate(-50%,-50%);display:none;background:var(--panel);border:1px solid var(--accent);border-radius:10px;padding:16px;width:320px;text-align:center;z-index:9;overflow-wrap:anywhere}#code svg{width:100%;border-radius:6px}
#scopelabel{position:absolute;left:16px;bottom:216px;display:none;font:11px ui-monospace,monospace;color:var(--dim)}
</style></head><body>
<div id="app">
  <div id="stage">
    <div id="frame"><div id="kc-root"></div><canvas id="cached"></canvas><canvas id="compare"></canvas><canvas id="overlay"></canvas></div>
    <canvas id="scopes" width="360" height="200"></canvas><div id="scopelabel"></div>
    <div id="hud"></div><div id="banner"></div>
    <div id="notebox"><div class="scope"></div><textarea placeholder="What should change here?"></textarea>
      <div class="r"><button data-act="cancel">Cancel</button><button data-act="save">Save note</button></div></div>
  </div>
  <div id="bar">
    <div id="row">
      <button id="play" title="Space">Play</button>
      <span id="tc">00:00:00:00</span>
      <select id="quality" title="1 / 2 / 3">
        <option value="draft">Draft (1 sample, half size)</option>
        <option value="preview">Preview (4 samples, 3/4 size)</option>
        <option value="full">Full (final quality)</option>
      </select>
      <button id="loop" title="P">Loop</button>
      <button id="edit" title="E">Edit</button>
      ${(config as { phone?: boolean }).phone ? '<button id="phone" title="Use a phone as the camera">Phone</button>' : ''}
      <button id="note" title="N">Note</button>
      <button id="render" title="Enter">Render in-out</button>
      <span id="help">E edit by hand · Space play · J K L shuttle · ←/→ frame · Shift ±1 s · I/O in-out · X clear · N note · Enter render · F full screen · S scopes · C compare · G grab reference · V curves</span>
    </div>
    <canvas id="timeline"></canvas>
  </div>
</div>
<div id="code"></div>
<script>window.__KC_PREVIEW__=${JSON.stringify(config)};</script>
<script src="/bundle.js"></script>
<script src="/player.js"></script>
</body></html>`;
}

/** One key to a line, so people and version control can read the changes. */
export function keysText(file: unknown): string {
  const f = file as { tracks: Record<string, { keys?: unknown[] }> }; const { tracks, ...rest } = f; const body = Object.entries(tracks).map(([n, t]) => { const { keys, ...o } = t; return `    ${JSON.stringify(n)}: {${Object.entries(o).map(([k, v]) => ` ${JSON.stringify(k)}: ${JSON.stringify(v)},`).join('')}${keys ? ` "keys": [\n${keys.map((k) => `      ${JSON.stringify(k)}`).join(',\n')}\n    ]` : ''} }`; });
  return `{\n${Object.entries(rest).map(([k, v]) => `  ${JSON.stringify(k)}: ${JSON.stringify(v)},\n`).join('')}  "tracks": {\n${body.join(',\n')}\n  }\n}`;
}

/** Two takes of the keys next to each other, one clock for both. */
function comparePage(config: { comp: { fps: number; durationInFrames: number } }, takes: string[], q: URLSearchParams): string {
  const all = [...new Set(['', ...takes])]; const [a, b] = [q.get('a') ?? '', q.get('b') ?? all.find((t) => t !== (q.get('a') ?? '')) ?? '']; const esc = (s: string) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`); const pick = (id: string, now: string) => `<select id="${id}">${all.map((t) => `<option value="${esc(t)}"${t === now ? ' selected' : ''}>${esc(t || 'first take')}</option>`).join('')}</select>`; const src = (t: string) => `/?bare=1&warm=0&take=${encodeURIComponent(t)}`;
  return `<!doctype html><html><head><meta charset="utf-8"><title>Two takes</title><link rel="icon" href="data:,"><style>body{margin:0;background:#0d0e10;color:#d9dbde;font:13px system-ui,sans-serif;height:100vh;display:grid;grid-template-rows:1fr auto}main{display:grid;grid-template-columns:1fr 1fr;gap:2px;min-height:0}iframe{border:0;width:100%;height:100%}footer{display:flex;gap:10px;align-items:center;padding:8px 12px;background:#16181b;border-top:1px solid #2a2d32}footer input{flex:1;accent-color:#e8a33d}select,button{background:#22252a;color:#d9dbde;border:1px solid #2a2d32;border-radius:4px;padding:4px 10px;font:inherit}output{font:12px ui-monospace,monospace;min-width:80px}</style></head><body><main><iframe id="l" src="${src(a)}"></iframe><iframe id="r" src="${src(b)}"></iframe></main><footer>${pick('a', a)}<button id="p">Play</button><input id="t" type="range" min="0" max="${config.comp.durationInFrames - 1}" value="0"><output id="o">0</output>${pick('b', b)}</footer><script>
const [l,r]=[document.getElementById('l'),document.getElementById('r')],t=document.getElementById('t'),o=document.getElementById('o'),p=document.getElementById('p');const FPS=${config.comp.fps},N=${config.comp.durationInFrames};let on=false,at=0,from=0,clock=0;const say=(m)=>[l,r].forEach((f)=>f.contentWindow.postMessage({kinema:'go',...m},location.origin));const show=(f)=>{at=f;t.value=f;o.textContent=(f/FPS).toFixed(2)+' s';say({frame:f})};t.oninput=()=>{on=false;p.textContent='Play';show(Number(t.value))};
const tick=()=>{if(!on)return;const f=Math.floor(from+(performance.now()-clock)/1000*FPS);if(f>=N){from=0;clock=performance.now()}else if(f!==at)show(f);requestAnimationFrame(tick)};p.onclick=()=>{on=!on;p.textContent=on?'Pause':'Play';from=at;clock=performance.now();tick()};for(const i of ['a','b'])document.getElementById(i).onchange=()=>{location.search='?a='+encodeURIComponent(document.getElementById('a').value)+'&b='+encodeURIComponent(document.getElementById('b').value)};window.addEventListener('keydown',(e)=>{if(e.key===' '){e.preventDefault();p.click()}if(e.key==='ArrowRight')show(Math.min(N-1,at+1));if(e.key==='ArrowLeft')show(Math.max(0,at-1))});
</script></body></html>`;
}

export async function startPreview(options: PreviewOptions): Promise<PreviewServer> {
  const entry = path.resolve(options.entry);
  const entryDir = path.dirname(entry);
  const loaded = await loadEntry(entry);
  const comp = loaded.compositions.find((c) => c.id === options.comp);
  if (comp === undefined) {
    throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition "${options.comp}" in ${options.entry}`, {
      details: { available: loaded.compositions.map((c) => c.id) },
    });
  }
  const props = options.props ?? {};
  const project = options.project ? path.resolve(options.project) : null;
  const refsDir = () => (project !== null ? path.join(project, '.kinema', 'refs') : path.join(entryDir, 'refs'));
  const asset = safeId(options.asset ?? options.comp);
  const audio = options.audio ? path.resolve(options.audio) : null;
  if (audio !== null && !existsSync(audio)) {
    throw new KinemaComposeError('BAD_ARGS', `audio not found: ${options.audio}`);
  }
  const kin = options.kin ?? defaultKin();

  let bundle = await bundleRuntime(entry);
  const player = await bundlePlayer();
  let buildError: string | null = null;
  let digest = short(await sourceDigest(entry)) + '-' + short(propsDigest(props));

  /** The bake's own frame folder for the current digests, and the preview's render folder. */
  const bakeDir = (): string | null =>
    project === null ? null : path.join(project, '.kinema', 'cache', 'compose', asset, digest);
  const previewDir = (): string | null =>
    project === null ? null : path.join(project, '.kinema', 'cache', 'preview', asset, digest);

  const clients = new Set<ReadableStreamDefaultController<string>>();
  const send = (event: Record<string, unknown>): void => {
    const line = `data: ${JSON.stringify(event)}\n\n`;
    for (const c of clients) {
      try {
        c.enqueue(line);
      } catch {
        clients.delete(c);
      }
    }
  };

  // Hot reload: any change in the entry folder (sources, not assets/) rebuilds the bundle.
  let timer: ReturnType<typeof setTimeout> | null = null;
  const rebuild = async (): Promise<void> => {
    try {
      bundle = await bundleRuntime(entry);
      digest = short(await sourceDigest(entry)) + '-' + short(propsDigest(props));
      buildError = null;
      send({ type: 'reload' });
    } catch (error) {
      buildError = (error as Error).message;
      send({ type: 'error', message: buildError });
    }
  };
  let lastKeys = JSON.stringify(readKeys(entry)[comp.id] ?? {});
  const watchers: FSWatcher[] = [];
  try {
    watchers.push(
      watch(entryDir, { recursive: true }, (_event, file) => {
        const name = String(file ?? '');
        if (name.endsWith('.keys.json')) {
          // Keys changed by an agent or an editor go into the open page; what the page wrote itself is known.
          setTimeout(() => { try { const now = JSON.stringify(readKeys(entry)[comp.id] ?? {}); if (now !== lastKeys) { lastKeys = now; void bundleRuntime(entry).then((b) => { bundle = b; }); send({ type: 'keys' }); } } catch (e) { send({ type: 'error', message: (e as Error).message }); } }, 60);
          return;
        }
        if (!/\.(tsx?|jsx?|json)$/.test(name) || name.split(/[\\/]/).includes('assets')) return;
        if (timer !== null) clearTimeout(timer);
        timer = setTimeout(() => void rebuild(), 250);
      }),
    );
  } catch {
    // Hot reload is a convenience; without a watcher the page still plays.
  }
  if (audio !== null) {
    // Windows reports reads as changes too, so only a new modification time counts.
    let mtime = statSync(audio).mtimeMs;
    try {
      watchers.push(
        watch(audio, () => {
          const next = existsSync(audio) ? statSync(audio).mtimeMs : mtime;
          if (next !== mtime) {
            mtime = next;
            send({ type: 'reload' });
          }
        }),
      );
    } catch {
      /* ignore */
    }
  }

  let job: { from: number; to: number; proc: ReturnType<typeof Bun.spawn> } | null = null;

  const json = (value: unknown, status = 200): Response =>
    new Response(JSON.stringify(value), { status, headers: { 'content-type': 'application/json' } });

  const file = (p: string): Response => {
    if (!existsSync(p) || !statSync(p).isFile()) return new Response('not found', { status: 404 });
    return new Response(Bun.file(p), {
      headers: { 'content-type': MIME[path.extname(p).toLowerCase()] ?? 'application/octet-stream', 'cache-control': 'no-store' },
    });
  };

  const runKin = async (args: string[]): Promise<{ ok: boolean; out: unknown }> => {
    if (!existsSync(kin)) return { ok: false, out: { error: `kin not found at ${kin}; build it with cargo build --release` } };
    const proc = Bun.spawn([kin, ...args], { stdout: 'pipe', stderr: 'pipe' });
    const [stdout, stderr] = await Promise.all([new Response(proc.stdout).text(), new Response(proc.stderr).text()]);
    await proc.exited;
    try {
      return { ok: proc.exitCode === 0, out: JSON.parse(stdout || stderr) };
    } catch {
      return { ok: false, out: { error: (stderr || stdout).trim() } };
    }
  };

  const phone = options.phone ? await openPhone() : null;
  const tune = existsSync(tuneFile(entry, options.comp)) ? (JSON.parse(readFileSync(tuneFile(entry, options.comp), 'utf8')) as object) : undefined;
  const config = {
    tune,
    phone: phone !== null,
    comp: { id: comp.id, fps: comp.fps, durationInFrames: comp.durationInFrames, width: comp.width, height: comp.height },
    audio: audio !== null,
    project: project !== null,
  };

  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: options.port ?? 0,
    idleTimeout: 0,
    websocket: { open(w) { phone?.host.open(w); }, message(_w, m) { phone?.host.message(m); }, close() { phone?.host.close(); } },
    async fetch(req, self) {
      const url = new URL(req.url);
      const p = url.pathname;
      if (p === '/' || p === '/index.html') {
        return new Response(shell(config), { headers: { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' } });
      }
      if (p === '/bundle.js') return new Response(bundle, { headers: { 'content-type': MIME['.js']!, 'cache-control': 'no-store' } });
      if (p === '/player.js') return new Response(player, { headers: { 'content-type': MIME['.js']!, 'cache-control': 'no-store' } });
      if (p === '/assets/__frame') {
        const r = await videoFrame(entryDir, url.searchParams);
        return 'message' in r ? new Response(r.message, { status: r.status }) : file(r.file);
      }
      if (p.startsWith('/assets/')) {
        const target = inside(entryDir, p.slice('/assets/'.length));
        return target === null ? new Response('forbidden', { status: 403 }) : file(target);
      }
      if (p === '/audio') return audio === null ? new Response('no audio', { status: 404 }) : file(audio);
      if (p === '/events') {
        let mine: ReadableStreamDefaultController<string> | null = null;
        const stream = new ReadableStream<string>({
          start(c) {
            mine = c;
            clients.add(c);
            c.enqueue(`data: ${JSON.stringify(buildError ? { type: 'error', message: buildError } : { type: 'hello' })}\n\n`);
          },
          cancel() {
            if (mine) clients.delete(mine);
          },
        });
        return new Response(stream, { headers: { 'content-type': 'text/event-stream', 'cache-control': 'no-store' } });
      }
      if (p === '/cache' && req.method === 'GET') {
        const bake = framesIn(bakeDir());
        const prev = framesIn(previewDir());
        return json({
          digest,
          frames: [...new Set([...bake, ...prev])].sort((a, b) => a - b),
          job: job ? { from: job.from, to: job.to, done: framesIn(previewDir()).filter((f) => f >= job!.from && f <= job!.to).length } : null,
        });
      }
      const cached = /^\/cache\/(\d+)\.png$/.exec(p);
      if (cached) {
        const name = `frame-${cached[1]!.padStart(6, '0')}.png`;
        for (const dir of [bakeDir(), previewDir()]) {
          if (dir !== null && existsSync(path.join(dir, name))) return file(path.join(dir, name));
        }
        return new Response('not cached', { status: 404 });
      }
      if (p === '/cache/render' && req.method === 'POST') {
        if (project === null) return json({ ok: false, error: 'start the preview with --project to keep rendered frames' }, 400);
        if (job !== null) return json({ ok: false, error: `already rendering ${job.from}-${job.to}` }, 409);
        const body = (await req.json()) as { from?: number; to?: number };
        const from = Math.max(0, Math.floor(body.from ?? 0));
        const to = Math.min(comp.durationInFrames - 1, Math.floor(body.to ?? comp.durationInFrames - 1));
        const out = previewDir()!;
        mkdirSync(out, { recursive: true });
        // Skip frames already rendered for this exact source: only the gaps are rendered.
        const have = new Set([...framesIn(bakeDir()), ...framesIn(out)]);
        const gaps: Array<[number, number]> = [];
        for (let f = from; f <= to; f++) {
          if (have.has(f)) continue;
          const last = gaps[gaps.length - 1];
          if (last && last[1] === f - 1) last[1] = f;
          else gaps.push([f, f]);
        }
        if (gaps.length === 0) return json({ ok: true, rendered: 0, reason: 'every frame in the range is already rendered' });
        const args = gaps.map(([a, b]) => (a === b ? `${a}` : `${a}-${b}`));
        const run = async (): Promise<void> => {
          for (const spec of args) {
            const proc = Bun.spawn(
              ['bun', path.join(PACKAGE_DIR, 'bin', 'kc.ts'), 'render', entry, '--comp', comp.id, '--frames', spec, '--out', out, '--props', JSON.stringify(props)],
              { stdout: 'ignore', stderr: 'pipe' },
            );
            job = { from, to, proc };
            await proc.exited;
            if (proc.exitCode !== 0) {
              send({ type: 'render-error', message: (await new Response(proc.stderr).text()).slice(0, 600) });
              break;
            }
          }
          job = null;
          send({ type: 'render-done', from, to });
        };
        void run();
        return json({ ok: true, from, to, gaps: args });
      }
      // Reference board (L5, S47): images to compare the live frame against. Project films keep them
      // in <project>/.kinema/refs, labs in <entry folder>/refs. G in the player grabs the current frame.
      if (p === '/refs' && req.method === 'GET') {
        const dir = refsDir();
        const names = existsSync(dir) ? readdirSync(dir).filter((n) => /\.(png|jpe?g|webp)$/i.test(n)).sort() : [];
        return json({ ok: true, dir, refs: names.map((n) => ({ name: n, url: `/refs/${encodeURIComponent(n)}` })) });
      }
      if (p.startsWith('/refs/') && req.method === 'GET') {
        const target = inside(refsDir(), decodeURIComponent(p.slice('/refs/'.length)));
        return target === null ? new Response('forbidden', { status: 403 }) : file(target);
      }
      if (p === '/refs' && req.method === 'POST') {
        const body = (await req.json()) as { name?: string; png?: string };
        if (typeof body.png !== 'string' || !body.png.startsWith('data:image/png;base64,')) return json({ ok: false, error: 'png data URL expected' }, 400);
        const safe = String(body.name ?? `grab-${Date.now()}`).replace(/[^A-Za-z0-9_.-]/g, '_').slice(0, 80);
        const dir = refsDir();
        mkdirSync(dir, { recursive: true });
        writeFileSync(path.join(dir, `${safe}.png`), Buffer.from(body.png.slice('data:image/png;base64,'.length), 'base64'));
        return json({ ok: true, name: `${safe}.png` });
      }
      if (p === '/phone/host') return phone !== null && (req.headers.get('origin') ?? url.origin) === url.origin && self.upgrade(req, { data: undefined }) ? undefined : new Response('no phone here', { status: 404 });
      if (p === '/phone') return phone === null ? json({ error: 'start kc preview with --phone' }, 404) : json({ url: phone.url, svg: phone.svg });
      if (p === '/keys' && req.method === 'GET') {
        const all = readKeys(entry)[comp.id] ?? {};
        return json({ ok: true, takes: Object.keys(all), file: all[url.searchParams.get('take') ?? ''] ?? null, path: keyFile(entry, comp.id, url.searchParams.get('take') ?? '') });
      }
      if (p === '/keys' && req.method === 'PUT') {
        const body = (await req.json()) as { take?: string; file?: { tracks?: unknown } };
        const take = body.take ?? '';
        if (!/^[\w-]{0,40}$/.test(take)) return new Response('a take is named with letters, digits, - and _', { status: 400 });
        if (!body.file || typeof body.file.tracks !== 'object') return new Response('no tracks', { status: 400 });
        const to = keyFile(entry, comp.id, take);
        if (Object.keys(body.file.tracks as object).length === 0 && take === '') { if (existsSync(to)) unlinkSync(to); }
        else { writeFileSync(`${to}.tmp`, `${keysText(body.file)}\n`); renameSync(`${to}.tmp`, to); }
        lastKeys = JSON.stringify(readKeys(entry)[comp.id] ?? {});
        bundle = await bundleRuntime(entry);
        digest = short(await sourceDigest(entry)) + '-' + short(propsDigest(props));
        return json({ ok: true, path: to });
      }
      if (p === '/compare') return new Response(comparePage(config, Object.keys(readKeys(entry)[comp.id] ?? {}), url.searchParams), { headers: { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' } });
      if (p === '/notes' && req.method === 'GET') {
        if (project === null) return json({ ok: true, requests: [] });
        const r = await runKin(['requests', 'list', '--project', project]);
        return json(r.out, r.ok ? 200 : 500);
      }
      if (p === '/notes' && req.method === 'POST') {
        if (project === null) return json({ ok: false, error: 'start the preview with --project to save notes' }, 400);
        const body = (await req.json()) as {
          note: string;
          frame?: number;
          from?: number;
          to?: number;
          box?: { x: number; y: number; w: number; h: number };
          crop?: string;
        };
        const args = ['requests', 'new', '--project', project, '--note', String(body.note ?? '')];
        if (body.from !== undefined && body.to !== undefined) args.push('--from', String(body.from), '--to', String(body.to));
        else if (body.frame !== undefined) args.push('--frame', String(Math.floor(body.frame)));
        if (body.box) {
          const b = body.box;
          args.push('--box', [b.x, b.y, b.w, b.h].map((n) => Math.round(n)).join(','));
        }
        if (typeof body.crop === 'string' && body.crop.startsWith('data:image/png;base64,')) {
          const dir = path.join(project, '.kinema', 'requests', 'crops');
          mkdirSync(dir, { recursive: true });
          const cropPath = path.join(dir, `crop-${Date.now()}.png`);
          writeFileSync(cropPath, Buffer.from(body.crop.slice('data:image/png;base64,'.length), 'base64'));
          args.push('--crop', cropPath);
        }
        args.push('--layer', asset);
        const r = await runKin(args);
        return json(r.out, r.ok ? 200 : 500);
      }
      return new Response('not found', { status: 404 });
    },
  });

  return {
    url: `http://127.0.0.1:${server.port}/`,
    ...(phone !== null ? { phone: { url: phone.url, text: phone.text } } : {}),
    stop() {
      phone?.stop();
      for (const w of watchers) w.close();
      job?.proc.kill();
      server.stop(true);
    },
  };
}
