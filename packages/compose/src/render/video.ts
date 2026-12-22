/**
 * Frames of video files for the page, taken out by ffmpeg a stretch at a time and kept on disk. A preview asks for small ones: those
 * come from a light copy (a proxy) made once for each file; the final render always reads the original.
 */
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, renameSync, rmSync, statSync, utimesSync } from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

export interface VideoFacts { width: number; height: number; fps: number; seconds: number; matrix: string | null; alpha: boolean }
const run = (cmd: string, args: string[]): Promise<string> => new Promise((ok, no) => { const p = spawn(cmd, args, { stdio: ['ignore', 'pipe', 'pipe'] }); let out = ''; let err = ''; p.stdout.on('data', (d) => (out += d)); p.stderr.on('data', (d) => (err = (err + d).slice(-2000))); p.on('error', () => no(new Error(`${cmd} cannot be started: it is needed to read video files`))); p.on('close', (c) => (c === 0 ? ok(out) : no(new Error(`${path.basename(args[args.indexOf('-i') + 1] ?? cmd)}: ${err.trim().split('\n').pop() ?? 'cannot be read'}`)))); });
export const videoHome = (): string => process.env.KINEMA_VIDEO_CACHE ?? path.join(process.env.XDG_CACHE_HOME ?? path.join(os.homedir(), '.cache'), 'kinema', 'video');
const STRETCH = 48; const PROXY = 540;

export class VideoFrames {
  private facts = new Map<string, Promise<VideoFacts>>(); private busy = new Map<string, Promise<void>>(); private proxies = new Map<string, Promise<string>>(); private running = 0; private queue: Array<() => void> = [];
  constructor(readonly home = videoHome(), readonly most = 6e9) {}
  private id(file: string): string { const s = statSync(file); return createHash('sha256').update(`${path.resolve(file)}|${s.size}|${s.mtimeMs}`).digest('hex').slice(0, 20); }
  private async turn<T>(f: () => Promise<T>): Promise<T> { if (this.running >= 4) await new Promise<void>((r) => this.queue.push(r)); this.running++; try { return await f(); } finally { this.running--; this.queue.shift()?.(); } }
  probe(file: string): Promise<VideoFacts> {
    let f = this.facts.get(file); if (f) return f;
    f = run('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height,avg_frame_rate,r_frame_rate,duration,color_space,pix_fmt:stream_side_data=rotation:format=duration', '-of', 'json', '-i', file]).then((t) => { const j = JSON.parse(t) as { streams?: Array<Record<string, unknown> & { side_data_list?: Array<{ rotation?: number }> }>; format?: { duration?: string } }; const s = j.streams?.[0]; if (!s) throw new Error(`${path.basename(file)} has no picture in it`); const rate = (v: unknown) => { const [a, b] = String(v ?? '').split('/').map(Number); return a && b ? a / b : 0; }; const turned = Math.abs(s.side_data_list?.find((d) => d.rotation !== undefined)?.rotation ?? 0) % 180 === 90; const [w, h] = [Number(s.width), Number(s.height)]; return { width: turned ? h : w, height: turned ? w : h, fps: rate(s.avg_frame_rate) || rate(s.r_frame_rate) || 25, seconds: Number(s.duration ?? j.format?.duration ?? 0), matrix: s.color_space && s.color_space !== 'unknown' ? String(s.color_space) : null, alpha: /yuva|rgba|argb|bgra|gbrap/.test(String(s.pix_fmt)) }; });
    this.facts.set(file, f); f.catch(() => this.facts.delete(file)); return f;
  }
  /** A light copy that is quick to jump about in: every frame whole, 540 lines high. */
  proxy(file: string): Promise<string> {
    let p = this.proxies.get(file); if (p) return p; const to = path.join(this.home, 'proxies', `${this.id(file)}.mp4`);
    p = (async () => { if (existsSync(to)) return to; const f = await this.probe(file); if (f.height <= PROXY || f.alpha) return file; mkdirSync(path.dirname(to), { recursive: true }); const part = `${to}.${process.pid}.part.mp4`; await this.turn(() => run('ffmpeg', ['-v', 'error', '-nostdin', '-y', '-i', file, '-map', '0:v:0', '-map', '0:a:0?', '-vf', `scale=-2:${PROXY}`, '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '21', '-g', '1', '-pix_fmt', 'yuv420p', '-fps_mode', 'passthrough', '-c:a', 'aac', '-b:a', '128k', '-movflags', '+faststart', part])); renameSync(part, to); return to; })();
    this.proxies.set(file, p); p.catch(() => this.proxies.delete(file)); return p;
  }
  /** The picture shown at a time in seconds, as a file. Past the end the last one stays. */
  async at(file: string, seconds: number, small = false): Promise<string> {
    const f = await this.probe(file); const from = small ? await this.proxy(file) : file; const last = Math.max(0, Math.round(f.seconds * f.fps) - 1); const n = Math.min(last, Math.max(0, Math.floor(seconds * f.fps + 1e-3))); const dir = path.join(this.home, 'frames', `${this.id(file)}${small ? '-s' : ''}`); const k = Math.floor(n / STRETCH); const name = (i: number) => path.join(dir, `${String(k).padStart(5, '0')}-${String(i + 1).padStart(2, '0')}.${small ? 'jpg' : 'png'}`); const want = name(n - k * STRETCH); if (existsSync(want)) return want;
    const key = `${dir}|${k}`; let job = this.busy.get(key);
    if (!job) { job = this.turn(async () => { mkdirSync(dir, { recursive: true }); this.sweep(); const t = `${process.pid}-${k}`; const tmp = path.join(dir, `.${t}`); mkdirSync(tmp, { recursive: true }); // Half a frame early, so rounding never lands on the one before.
        const start = Math.max(0, (k * STRETCH - 0.5) / f.fps); const matrix = f.matrix === null && f.height >= 720 ? 'scale=in_color_matrix=bt709:in_range=tv,' : ''; await run('ffmpeg', ['-v', 'error', '-nostdin', '-y', '-ss', start.toFixed(6), '-i', from, '-map', '0:v:0', '-frames:v', String(STRETCH), '-vf', `${matrix}format=${f.alpha ? 'rgba' : 'rgb24'}`, '-fps_mode', 'passthrough', ...(small ? ['-q:v', '3'] : ['-compression_level', '1']), path.join(tmp, `%02d.${small ? 'jpg' : 'png'}`)]); for (const e of readdirSync(tmp)) renameSync(path.join(tmp, e), path.join(dir, `${String(k).padStart(5, '0')}-${e}`)); rmSync(tmp, { recursive: true, force: true }); }); this.busy.set(key, job); void job.finally(() => this.busy.delete(key)).catch(() => {}); }
    await job; if (existsSync(want)) return want; const have = readdirSync(dir).filter((e) => e.startsWith(`${String(k).padStart(5, '0')}-`)).sort(); if (!have.length) { if (k > 0) return this.at(file, ((k * STRETCH - 1) + 0.5) / f.fps, small); throw new Error(`${path.basename(file)} shows nothing at ${seconds.toFixed(2)} s`); } return path.join(dir, have[have.length - 1]!);
  }
  /** Frames not used for longest go when there is too much of them. */
  private swept = 0;
  private sweep() { if (Date.now() - this.swept < 30_000) return; this.swept = Date.now(); const root = path.join(this.home, 'frames'); if (!existsSync(root)) return; const dirs = readdirSync(root).map((d) => { const p = path.join(root, d); let size = 0; for (const e of readdirSync(p)) { try { size += statSync(path.join(p, e)).size; } catch { /* just renamed */ } } return { p, size, at: statSync(p).mtimeMs }; }).sort((a, b) => a.at - b.at); let all = dirs.reduce((s, d) => s + d.size, 0); for (const d of dirs) { if (all < this.most || Date.now() - d.at < 600_000) break; rmSync(d.p, { recursive: true, force: true }); all -= d.size; } }
  touch(file: string) { try { const n = new Date(); utimesSync(path.dirname(file), n, n); } catch { /* gone already */ } }
}
