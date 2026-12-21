#!/usr/bin/env bun
/**
 * Quality benchmark: fixed frames of fixed scenes, scored against stored reference pictures.
 *
 *   bun tools/dev/bench.ts             draw every case, compare, and exit 1 if a picture changed
 *   bun tools/dev/bench.ts --accept    store today's pictures as the references (after looking at them)
 *   bun tools/dev/bench.ts <name>...   only these cases
 *
 * PSNR compares pixels (60 dB and above is invisible). Pictures below the limit are written next to a
 * difference picture in the report folder, so a change can be judged by eye: better, or broken?
 * Cases run three at a time; times are for finding big changes only, not for small ones.
 */
import { mkdirSync, existsSync, readFileSync, writeFileSync, copyFileSync } from 'node:fs';
import path from 'node:path';
import { deflateSync, inflateSync, crc32 } from 'node:zlib';
import { renderStill } from '../../packages/compose/src/render/renderer.ts';

interface Case { name: string; entry: string; comp: string; frame: number; props?: Record<string, unknown> }
const root = path.resolve(import.meta.dir, '../..');
const store = path.join(root, 'bench');
const cases = JSON.parse(readFileSync(path.join(store, 'cases.json'), 'utf8')) as Case[];
const LIMIT = 45;

/** 8-bit RGB or RGBA PNG without interlacing: what Chrome writes. */
function decode(b: Buffer): { w: number; h: number; px: Uint8Array } {
  let [w, h, n] = [0, 0, 4];
  const parts: Buffer[] = [];
  for (let at = 8; at < b.length;) {
    const size = b.readUInt32BE(at); const kind = b.toString('latin1', at + 4, at + 8); const body = b.subarray(at + 8, at + 8 + size);
    if (kind === 'IHDR') { w = body.readUInt32BE(0); h = body.readUInt32BE(4); n = body[9] === 6 ? 4 : 3; }
    if (kind === 'IDAT') parts.push(body);
    at += size + 12;
  }
  const raw = inflateSync(Buffer.concat(parts)); const row = w * n; const cur = new Uint8Array(row); const px = new Uint8Array(w * h * 3);
  for (let y = 0, p = 0; y < h; y++) {
    const f = raw[p++]!; const up = cur.slice();
    for (let i = 0; i < row; i++) {
      const a = i >= n ? cur[i - n]! : 0; const u = up[i]!; const c = i >= n ? up[i - n]! : 0;
      const e = a + u - c; const [da, du, dc] = [Math.abs(e - a), Math.abs(e - u), Math.abs(e - c)];
      cur[i] = raw[p++]! + (f === 0 ? 0 : f === 1 ? a : f === 2 ? u : f === 3 ? (a + u) >> 1 : da <= du && da <= dc ? a : du <= dc ? u : c);
    }
    for (let x = 0; x < w; x++) for (let c = 0; c < 3; c++) px[(y * w + x) * 3 + c] = cur[x * n + c]!;
  }
  return { w, h, px };
}

function encode(w: number, h: number, px: Uint8Array): Buffer {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) raw.set(px.subarray(y * w * 3, (y + 1) * w * 3), y * (w * 3 + 1) + 1);
  const chunk = (kind: string, body: Buffer) => { const o = Buffer.alloc(body.length + 12); o.writeUInt32BE(body.length); o.write(kind, 4, 'latin1'); body.copy(o, 8); o.writeUInt32BE(crc32(o.subarray(4, 8 + body.length)), 8 + body.length); return o; };
  const head = Buffer.alloc(13); head.writeUInt32BE(w); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const args = process.argv.slice(2);
const accept = args.includes('--accept');
const names = args.filter((a) => !a.startsWith('--'));
const todo = cases.filter((c) => names.length === 0 || names.includes(c.name));
const out = path.join(root, 'target', 'bench');
mkdirSync(out, { recursive: true });
let changed = 0;
const lines: string[] = [];
async function one(c: Case): Promise<void> {
  const file = path.join(out, `${c.name}.png`); const ref = path.join(store, `${c.name}.png`);
  const t = performance.now();
  try {
    await renderStill({ entry: path.join(root, 'packages/compose/examples', c.entry), compositionId: c.comp, frame: c.frame, outFile: file, props: c.props ?? {} });
  } catch (e) {
    changed++; lines.push(`FAILED   ${c.name}: ${(e as Error).message}`); return;
  }
  const s = `${((performance.now() - t) / 1000).toFixed(1)} s`;
  if (accept) { copyFileSync(file, ref); lines.push(`stored   ${c.name}  ${s}`); return; }
  if (!existsSync(ref)) { changed++; lines.push(`NEW      ${c.name}: no reference yet; look at ${file}, then --accept ${c.name}`); return; }
  const [a, b] = [decode(readFileSync(file)), decode(readFileSync(ref))];
  if (a.w !== b.w || a.h !== b.h) { changed++; lines.push(`CHANGED  ${c.name}: size ${a.w}x${a.h}, was ${b.w}x${b.h}`); return; }
  let sum = 0; const diff = new Uint8Array(a.px.length);
  for (let i = 0; i < a.px.length; i++) { const d = a.px[i]! - b.px[i]!; sum += d * d; diff[i] = Math.min(255, Math.abs(d) * 8); }
  const psnr = sum === 0 ? Infinity : 10 * Math.log10((255 * 255 * a.px.length) / sum);
  const bad = psnr < LIMIT;
  if (bad) { changed++; writeFileSync(path.join(out, `${c.name}.diff.png`), encode(a.w, a.h, diff)); }
  lines.push(`${bad ? 'CHANGED ' : 'ok      '} ${c.name}  ${psnr === Infinity ? 'identical' : `${psnr.toFixed(1)} dB`}  ${s}${bad ? `  see ${path.join(out, c.name)}.diff.png` : ''}`);
}
const queue = [...todo];
await Promise.all([0, 1, 2].map(async () => { for (let c = queue.shift(); c !== undefined; c = queue.shift()) await one(c); }));
console.log(lines.sort().join('\n'));
console.log(changed === 0 ? `BENCH OK (${todo.length} cases)` : `BENCH: ${changed} of ${todo.length} need a look`);
process.exit(changed === 0 ? 0 : 1);
