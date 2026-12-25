/**
 * The `kc` command line. JSON on stdout for results; typed JSON errors on stderr.
 * Exit codes: 0 ok, 1 failure or lint findings, 2 bad arguments.
 */

import { VideoFrames } from '../render/video.ts';
import { KinemaComposeError, toErrorJSON } from '../errors.ts';
import { loadEntry } from '../render/entry.ts';
import { EXR_PASS_NAMES, packFrames, renderFrames, renderStill } from '../render/renderer.ts';
import { lintFiles } from '../lint/purity.ts';
import { sourceDigest, propsDigest } from '../render/digest.ts';
import { VERSION } from '../version.ts';
import { startPreview } from '../preview/server.ts';
import { writeTurntableEntry } from './turntable.ts';
import { batch } from './batch.ts';
import { tuneFile, tuneScene } from './tune.ts';
import type { Tune } from '../three/tune.ts';
import { addVersion, answer, decide, openReview, told } from '../preview/review.ts';
import { writeStage } from './stage.ts';
import { exportScene } from './export.ts';
import { writeMotions } from './motion.ts';
import * as path from 'node:path';
import { readFileSync, writeFileSync } from 'node:fs';
import { curveGraphSvg, curveSummary, curveTable, sampleCurve, tracksFromKeyFile, type KeyFile } from '../anim/graph.ts';
import { checkMotion } from '../anim/analyze.ts';

export const USAGE = `kc: Kinema composition runtime

  kc list   <entry.tsx>
  kc batch  <entry.tsx> --comp <id> --data <rows.csv|json> --out "out/{column}" [--still <n>] [--frames all] [--at-once 2] [--only 3,7]   (one clip or picture a row; columns are props)
  kc turntable <model.glb> --out <dir> [--frames 8] [--hdr <file.hdr>]   (studio and night lighting)
  kc still  <entry.tsx> --comp <id> --frame <n> --out <file.png> [--props '{...}'] [--timeout <ms>]
  kc render <entry.tsx> --comp <id> --frames <a-b|a|all> --out <dir> [--props '{...}'] [--timeout <ms>] [--transparent] [--text-manifest] [--handles N] [--resume] [--workers N] [--take <name>] [--tuned] [--draft] [--exr all|beauty,diffuse,...] [--aovs depth,normal,id,albedo]
  kc tune   <entry.tsx> --comp <id> --budget-ms 40 [--budget-mb 2000] [--frames 0,40,80] [--worst 12] [--write]   (finds the savings that show least; used by the preview and by render --tuned)
  kc pack   <entry.tsx> --comp <id> --frames <a-b|a|all> --out <dir> [--exr ...]   (film scenes for \`kin film trace <dir>\`: no browser, any machine, several cards; then kc render ... --traced <dir>)
  kc info   <entry.tsx> --comp <id> [--props '{...}']
  kc lint   <files...>
  kc curves <keys.json> [--out graph.svg] [--fps 30] [--from s] [--to s] [--table]
             value, speed and acceleration of each keyed track, keys marked, plus motion checks (O11, O12)
  kc review add <folder> <film.mp4|frames/> [--name n] [--note ...] | open <folder> | list <folder> | answer <folder> <note> --text ... [--done] | approve|changes <folder> <version> [--note ...] [--by name]
             versions of a film: watch, compare, draw on frames, decide; \`list\` is what an agent reads
  kc preview <entry.tsx> --comp <id> [--audio <file>] [--project <dir> [--asset <id>]] [--port <n>] [--props '{...}'] [--phone]
             plays the composition live in a browser; prints the URL and runs until stopped (Ctrl+C)

frames: "a-b" is inclusive on both ends, "a" is one frame, "all" is the whole composition; "/2" after it takes every second one, for a quick look at movement.
`;

interface Parsed {
  positional: string[];
  flags: Map<string, string>;
}

/** Flags that take no value: `--transparent` never swallows the next token. */
const BOOLEAN_FLAGS = new Set(['write', 'draft', 'tuned', 'done', 'phone', 'resume', 'transparent', 'help', 'text-manifest']);

export function parseArgs(argv: string[]): Parsed {
  const positional: string[] = [];
  const flags = new Map<string, string>();
  for (let i = 0; i < argv.length; i++) {
    const token = argv[i]!;
    if (token.startsWith('--')) {
      const key = token.slice(2);
      if (BOOLEAN_FLAGS.has(key)) {
        flags.set(key, 'true');
        continue;
      }
      const value = argv[i + 1];
      if (value === undefined || value.startsWith('--')) {
        throw new KinemaComposeError('BAD_ARGS', `--${key} needs a value`, { hint: 'run `kc --help` for the accepted arguments' });
      }
      flags.set(key, value);
      i++;
    } else {
      positional.push(token);
    }
  }
  return { positional, flags };
}

function required(flags: Map<string, string>, key: string): string {
  const value = flags.get(key);
  if (value === undefined) {
    throw new KinemaComposeError('BAD_ARGS', `missing --${key}`, { hint: 'run `kc --help` for the accepted arguments' });
  }
  return value;
}

function parseProps(raw: string | undefined): Record<string, unknown> {
  if (raw === undefined) return {};
  try {
    const value = JSON.parse(raw) as unknown;
    if (value === null || typeof value !== 'object' || Array.isArray(value)) {
      throw new Error('not an object');
    }
    return value as Record<string, unknown>;
  } catch (cause) {
    throw new KinemaComposeError('BAD_ARGS', `--props must be a JSON object: ${(cause as Error).message}`, {
      hint: `pass --props '{"title":"Hello"}'`,
    });
  }
}

function parseWorkers(raw: string | undefined): number {
  const n = raw === undefined ? 1 : Number(raw);
  if (!Number.isInteger(n) || n < 1 || n > 16) throw new KinemaComposeError('BAD_ARGS', `--workers is 1 to 16, got "${raw}"`);
  return n;
}

/** `--exr all`, or a comma list. */
function parseExrPasses(raw: string | undefined): string[] {
  const names = (raw ?? 'all').split(',').map((a) => a.trim()).filter(Boolean);
  return names.includes('all') ? [...EXR_PASS_NAMES] : names;
}

function parseTimeout(raw: string | undefined): number | undefined {
  if (raw === undefined) return undefined;
  const value = Number(raw);
  if (!Number.isFinite(value) || value <= 0) {
    throw new KinemaComposeError('BAD_ARGS', `--timeout must be a positive number of milliseconds, got ${raw}`, {
      hint: 'omit --timeout to use the default',
    });
  }
  return value;
}

/** Expand `a-b` (inclusive), `a`, or `all` against the composition length; `/n` after it keeps every nth frame. */
export function parseFrames(spec: string, durationInFrames: number): number[] {
  const by = /^(.+)\/([1-9]\d*)$/.exec(spec);
  if (by !== null) return parseFrames(by[1]!, durationInFrames).filter((_, i) => i % Number(by[2]) === 0);
  if (spec === 'all') {
    return Array.from({ length: durationInFrames }, (_, i) => i);
  }
  const match = /^(\d+)(?:-(\d+))?$/.exec(spec);
  if (match === null) {
    throw new KinemaComposeError('BAD_ARGS', `bad --frames "${spec}"`, {
      hint: 'use "a-b" (inclusive), "a", or "all"; "/2" after it takes every second frame',
    });
  }
  const start = Number(match[1]);
  const end = match[2] === undefined ? start : Number(match[2]);
  if (end < start) {
    throw new KinemaComposeError('BAD_ARGS', `--frames range ${spec} ends before it starts`, {
      hint: 'write the range as start-end with start <= end',
    });
  }
  if (end >= durationInFrames) {
    throw new KinemaComposeError('FRAME_OUT_OF_RANGE', `frame ${end} is outside [0, ${durationInFrames})`, {
      details: { requested: end, durationInFrames },
    });
  }
  return Array.from({ length: end - start + 1 }, (_, i) => start + i);
}

export async function main(argv: string[]): Promise<number> {
  try {
    const { positional, flags } = parseArgs(argv);
    const command = positional[0];
    if (command === undefined || command === '--help' || command === 'help' || flags.has('help')) {
      process.stdout.write(USAGE);
      return command === undefined ? 2 : 0;
    }
    switch (command) {
      case 'list': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc list needs an entry file');
        const loaded = await loadEntry(entry);
        process.stdout.write(`${JSON.stringify({ entry: loaded.absolutePath, compositions: loaded.compositions }, null, 2)}\n`);
        return 0;
      }
      case 'batch': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc batch needs an entry file');
        const done = await batch(entry, flags);
        process.stdout.write(`${JSON.stringify(done, null, 2)}\n`);
        return done.ok ? 0 : 1;
      }
      case 'motion': {
        process.stdout.write(`${JSON.stringify(await writeMotions(positional.slice(1), flags), null, 2)}\n`);
        return 0;
      }
      case 'export': {
        if (positional[1] === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc export needs an entry file');
        process.stdout.write(`${JSON.stringify(await exportScene(positional[1], flags), null, 2)}\n`);
        return 0;
      }
      case 'stage': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc stage needs an entry file');
        process.stdout.write(`${JSON.stringify(await writeStage(entry, flags), null, 2)}\n`);
        return 0;
      }
      case 'proxy': {
        const files = positional.slice(1); if (files.length === 0) throw new KinemaComposeError('BAD_ARGS', 'kc proxy needs one or more video files'); const v = new VideoFrames(); const made: Array<Record<string, unknown>> = [];
        for (const f of files) { const p = await v.proxy(f); const i = await v.probe(f); made.push({ file: f, proxy: p, size: [i.width, i.height], fps: i.fps, seconds: i.seconds }); } process.stdout.write(`${JSON.stringify({ ok: true, proxies: made }, null, 2)}\n`); return 0;
      }
      case 'turntable': {
        const model = positional[1];
        if (model === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc turntable needs a .glb or .gltf model');
        const outDir = required(flags, 'out');
        const frames = Math.max(4, Math.min(48, Number(flags.get('frames') ?? 8)));
        const setup = writeTurntableEntry(path.resolve(model), flags.get('hdr') ? path.resolve(flags.get('hdr')!) : undefined);
        const pick = Array.from({ length: frames }, (_, i) => Math.round((i * 48) / frames));
        const written: Record<string, number> = {};
        for (const light of ['studio', 'night']) {
          const m = await renderFrames({ entry: setup.entry, compositionId: light, frames: pick, outDir: path.join(outDir, light) });
          written[light] = m.frames.length;
        }
        process.stdout.write(`${JSON.stringify({ ok: true, out: outDir, frames: written, angles: pick.map((f) => Math.round((f / 48) * 360)) }, null, 2)}
`);
        return 0;
      }
      case 'curves': {
        const file = positional[1];
        if (file === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc curves needs a key file: {"fps": 30, "tracks": {"name": {"keys": [{"t": 0, "v": 0}, ...]}}}');
        const spec = JSON.parse(readFileSync(path.resolve(file), 'utf8')) as KeyFile;
        const fps = Number(flags.get('fps') ?? spec.fps ?? 30);
        const tracks = tracksFromKeyFile(spec);
        const from = flags.get('from') !== undefined ? Number(flags.get('from')) : Math.min(...tracks.map(([, t]) => t.start));
        const to = flags.get('to') !== undefined ? Number(flags.get('to')) : Math.max(...tracks.map(([, t]) => t.end));
        const samples = tracks.map(([name, t]) => sampleCurve(name, t, from, to, fps));
        const out = flags.get('out');
        if (out !== undefined) writeFileSync(path.resolve(out), curveGraphSvg(samples));
        const result = {
          ok: true,
          fps,
          graph: out ?? null,
          tracks: tracks.map(([name, t], i) => ({ ...curveSummary(samples[i]!), findings: checkMotion(t, { fps }) })),
          tables: flags.has('table') ? Object.fromEntries(samples.map((s) => [s.name, curveTable(s)])) : undefined,
        };
        process.stdout.write(`${JSON.stringify(result, null, 2)}
`);
        return 0;
      }
      case 'still': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc still needs an entry file');
        const frameRaw = required(flags, 'frame');
        if (!/^\d+$/.test(frameRaw)) {
          throw new KinemaComposeError('BAD_ARGS', `--frame must be a non-negative integer, got ${frameRaw}`);
        }
        const result = await renderStill({
          entry,
          compositionId: required(flags, 'comp'),
          frame: Number(frameRaw),
          outFile: required(flags, 'out'),
          props: parseProps(flags.get('props')),
          ...(parseTimeout(flags.get('timeout')) !== undefined ? { timeoutMs: parseTimeout(flags.get('timeout'))! } : {}),
        });
        process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
        return 0;
      }
      case 'render': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc render needs an entry file');
        const compositionId = required(flags, 'comp');
        const loaded = await loadEntry(entry);
        const config = loaded.compositions.find((c) => c.id === compositionId);
        if (config === undefined) {
          throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition with id "${compositionId}"`, {
            details: { available: loaded.compositions.map((c) => c.id) },
          });
        }
        const handlesRaw = flags.get('handles');
        const handles = handlesRaw === undefined ? 0 : Number(handlesRaw);
        if (!Number.isInteger(handles) || handles < 0) {
          throw new KinemaComposeError('BAD_ARGS', `--handles must be a whole number of frames, got "${handlesRaw}"`);
        }
        // With handles the files are the whole range [0, duration + 2 handles): only `all` makes sense.
        let frames: number[];
        if (handles > 0) {
          if (required(flags, 'frames') !== 'all') {
            throw new KinemaComposeError('BAD_ARGS', '--handles needs --frames all');
          }
          frames = Array.from({ length: config.durationInFrames + 2 * handles }, (_, i) => i);
        } else {
          frames = parseFrames(required(flags, 'frames'), config.durationInFrames);
        }
        let progress: { reused: number; restarts: number; page_errors?: string[] } = { reused: 0, restarts: 0 };
        const manifest = await renderFrames({
          entry,
          compositionId,
          frames,
          handles,
          outDir: required(flags, 'out'),
          props: parseProps(flags.get('props')),
          transparent: flags.has('transparent'),
          textManifest: flags.has('text-manifest'),
          ...(flags.get('aovs') ? { aovs: flags.get('aovs')!.split(',').map((a) => a.trim()).filter(Boolean) } : {}),
          resume: flags.has('resume'),
          ...(flags.get('traced') ? { traced: flags.get('traced')! } : {}),
          ...(flags.get('take') ? { take: flags.get('take')! } : {}),
          ...(flags.has('draft') ? { tune: { draft: true } as Tune } : {}),
          ...(flags.has('tuned') ? { tune: JSON.parse(readFileSync(tuneFile(entry, compositionId), 'utf8')) as Tune } : {}),
          workers: parseWorkers(flags.get('workers')),
          onProgress: ({ problems, ...p }) => { progress = { ...p, ...(problems.length ? { page_errors: problems } : {}) }; },
          ...(flags.has('exr') ? { exr: parseExrPasses(flags.get('exr')) } : {}),
          ...(parseTimeout(flags.get('timeout')) !== undefined ? { timeoutMs: parseTimeout(flags.get('timeout'))! } : {}),
        });
        process.stdout.write(
          `${JSON.stringify({ out: required(flags, 'out'), frames: manifest.frames.length, audio: manifest.audio.length, ...progress }, null, 2)}\n`,
        );
        return 0;
      }
      case 'tune': {
        if (positional[1] === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc tune needs an entry file');
        process.stdout.write(`${JSON.stringify(await tuneScene(positional[1], flags), null, 2)}\n`);
        return 0;
      }
      case 'pack': {
        const entry = positional[1]; if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc pack needs an entry file'); const compositionId = required(flags, 'comp'); const loaded = await loadEntry(entry); const config = loaded.compositions.find((c) => c.id === compositionId); if (config === undefined) throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition with id "${compositionId}"`, { details: { available: loaded.compositions.map((c) => c.id) } });
        const r = await packFrames({ entry, compositionId, frames: parseFrames(required(flags, 'frames'), config.durationInFrames), outDir: required(flags, 'out'), props: parseProps(flags.get('props')), ...(flags.has('exr') ? { exr: parseExrPasses(flags.get('exr')) } : {}), ...(parseTimeout(flags.get('timeout')) !== undefined ? { timeoutMs: parseTimeout(flags.get('timeout'))! } : {}) }); process.stdout.write(`${JSON.stringify({ out: required(flags, 'out'), ...r }, null, 2)}\n`); return 0;
      }
      case 'info': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc info needs an entry file');
        const compositionId = required(flags, 'comp');
        const props = parseProps(flags.get('props'));
        const loaded = await loadEntry(entry);
        const config = loaded.compositions.find((c) => c.id === compositionId);
        if (config === undefined) {
          throw new KinemaComposeError('COMPOSITION_NOT_FOUND', `no composition with id "${compositionId}"`, {
            details: { available: loaded.compositions.map((c) => c.id) },
          });
        }
        const info = {
          comp: config.id,
          width: config.width,
          height: config.height,
          fps: config.fps,
          durationInFrames: config.durationInFrames,
          sourceDigest: await sourceDigest(loaded.absolutePath),
          propsDigest: propsDigest(props),
          toolVersion: VERSION,
        };
        process.stdout.write(`${JSON.stringify(info, null, 2)}
`);
        return 0;
      }
      case 'lint': {
        const files = positional.slice(1);
        if (files.length === 0) throw new KinemaComposeError('BAD_ARGS', 'kc lint needs at least one file');
        const findings = await lintFiles(files);
        process.stdout.write(`${JSON.stringify({ ok: findings.length === 0, findings }, null, 2)}\n`);
        return findings.length === 0 ? 0 : 1;
      }
      case 'review': {
        const [, act, dir, ...rest] = positional; if (!act || !dir) throw new KinemaComposeError('BAD_ARGS', 'kc review add|open|list|answer|approve|changes <folder> ...'); const say = (v: unknown) => { process.stdout.write(`${JSON.stringify(v, null, 2)}\n`); return 0; }; const o = { ...(flags.get('by') ? { by: flags.get('by')! } : {}), ...(flags.get('note') ? { note: flags.get('note')! } : {}) };
        if (act === 'list') return say(told(dir));
        if (act === 'add') { if (!rest[0]) throw new KinemaComposeError('BAD_ARGS', 'kc review add <folder> <film.mp4 or folder of frames>'); return say(addVersion(dir, rest[0], { ...o, ...(flags.get('name') ? { name: flags.get('name')! } : {}), ...(flags.get('fps') ? { fps: Number(flags.get('fps')) } : {}) })); }
        if (act === 'answer') { if (!rest[0]) throw new KinemaComposeError('BAD_ARGS', 'kc review answer <folder> <note> --text "..." [--done]'); return say(answer(dir, rest[0], flags.get('text'), flags.has('done'))); }
        if (act === 'approve' || act === 'changes') { if (!rest[0]) throw new KinemaComposeError('BAD_ARGS', `kc review ${act} <folder> <version>`); return say(decide(dir, rest[0], act === 'approve' ? 'approved' : 'changes', { ...o, ...(o.note ? { why: o.note } : {}) })); }
        if (act === 'open') { const r = await openReview(dir, Number(flags.get('port') ?? 0)); process.stdout.write(`${JSON.stringify({ ok: true, url: r.url, note: 'open it in a browser; Ctrl+C stops it' }, null, 2)}\n`); await new Promise(() => {}); return 0; }
        throw new KinemaComposeError('BAD_ARGS', `kc review has no "${act}"`, { hint: 'add, open, list, answer, approve, changes' });
      }
      case 'preview': {
        const entry = positional[1];
        if (entry === undefined) throw new KinemaComposeError('BAD_ARGS', 'kc preview needs an entry file');
        const portRaw = flags.get('port');
        const server = await startPreview({
          entry,
          comp: required(flags, 'comp'),
          audio: flags.get('audio'),
          project: flags.get('project'),
          asset: flags.get('asset'),
          port: portRaw === undefined ? undefined : Number(portRaw),
          props: parseProps(flags.get('props')),
          kin: flags.get('kin'),
          phone: flags.has('phone'),
        });
        process.stdout.write(`${JSON.stringify({ ok: true, url: server.url, ...(server.phone ? { phone: server.phone.url } : {}), stop: 'Ctrl+C' })}\n`);
        if (server.phone && process.stdout.isTTY) process.stdout.write(`${server.phone.text}\n`);
        await new Promise<void>((resolve) => {
          const done = (): void => {
            server.stop();
            resolve();
          };
          process.on('SIGINT', done);
          process.on('SIGTERM', done);
        });
        return 0;
      }
      default:
        throw new KinemaComposeError('BAD_ARGS', `unknown command "${command}"`, {
          hint: 'run `kc --help` for the commands',
        });
    }
  } catch (error) {
    const json = toErrorJSON(error);
    process.stderr.write(`${JSON.stringify(json, null, 2)}\n`);
    return json.code === 'BAD_ARGS' || json.code === 'FRAME_OUT_OF_RANGE' ? 2 : 1;
  }
}
