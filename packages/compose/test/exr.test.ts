import { afterAll, describe, expect, test } from 'bun:test';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { inflateSync } from 'node:zlib';
import { encodeExr, filterBlock } from '../src/render/exr.ts';
import { EXR_PASS_NAMES, renderFrames } from '../src/render/renderer.ts';
import { cryptoId, EXR_PASSES, murmur3 } from '../src/three/passes.ts';

/** A minimal reader for the files our writer makes: ZIP scanlines, half and float. */
function read(b: Buffer) {
  let at = 8;
  const str = () => { const e = b.indexOf(0, at); const s = b.toString('utf8', at, e); at = e + 1; return s; };
  const channels: Array<{ name: string; bytes: number }> = [];
  let [w, h] = [0, 0];
  const strings: Record<string, string> = {};
  for (let name = str(); name !== ''; name = str()) {
    const type = str(); const size = b.readInt32LE(at); at += 4; const end = at + size;
    if (name === 'channels') for (let c = str(); c !== ''; c = str()) { channels.push({ name: c, bytes: b.readInt32LE(at) === 1 ? 2 : 4 }); at += 16; }
    if (name === 'dataWindow') { w = b.readInt32LE(at + 8) + 1; h = b.readInt32LE(at + 12) + 1; }
    if (type === 'string') strings[name] = b.toString('utf8', at, end);
    at = end;
  }
  const row = w * channels.reduce((s, c) => s + c.bytes, 0);
  const out = new Map(channels.map((c) => [c.name, new Float64Array(w * h)]));
  const half = (v: number) => { const e = (v >> 10) & 31; const m = v & 1023; return (v & 0x8000 ? -1 : 1) * (e === 0 ? m * 2 ** -24 : (1 + m / 1024) * 2 ** (e - 15)); };
  for (let k = 0; k < Math.ceil(h / 16); k++) {
    const o = Number(b.readBigUInt64LE(at + 8 * k)); const y0 = b.readInt32LE(o); const size = b.readInt32LE(o + 4);
    const rows = Math.min(16, h - y0);
    let raw = b.subarray(o + 8, o + 8 + size);
    if (size < row * rows) {
      const z = inflateSync(raw); for (let i = 1; i < z.length; i++) z[i] = (z[i]! + z[i - 1]! - 128) & 255;
      const n = z.length; const mid = (n + 1) >> 1; raw = Buffer.alloc(n); for (let i = 0; i < n; i++) raw[i] = z[(i & 1) === 0 ? i >> 1 : mid + (i >> 1)]!;
    }
    let p = 0;
    for (let y = y0; y < y0 + rows; y++) for (const c of channels) for (let x = 0; x < w; x++, p += c.bytes) out.get(c.name)![y * w + x] = c.bytes === 2 ? half(raw.readUInt16LE(p)) : raw.readFloatLE(p);
  }
  return { w, h, channels: out, strings };
}

const dirs: string[] = [];
afterAll(async () => { for (const d of dirs) await rm(d, { recursive: true, force: true }); });

describe('EXR', () => {
  test('writes channels in name order and gets every sample back', async () => {
    const w = 37; const h = 21;
    const f = new Float32Array(w * h * 2).map((_, i) => Math.sin(i) * 1000);
    const g = new Uint16Array(w * h).fill(0x3c00);
    const file = read(await encodeExr({ width: w, height: h, strings: { note: 'é' }, layers: [
      { channels: ['b.Y', 'a.X'], type: 'float', data: new Uint8Array(f.buffer) }, { channels: ['R'], type: 'half', data: new Uint8Array(g.buffer) },
    ] }));
    expect([...file.channels.keys()]).toEqual(['R', 'a.X', 'b.Y']);
    expect(file.channels.get('b.Y')![5]).toBe(f[10]!);
    expect(file.channels.get('a.X')![w * h - 1]).toBe(f[2 * w * h - 1]!);
    expect(file.channels.get('R')!.every((v) => v === 1)).toBe(true);
    expect(file.strings.note).toBe('é');
  });
  test('refuses wrong sizes and repeated channels', async () => {
    const layer = { channels: ['R'], type: 'half' as const, data: new Uint8Array(8) };
    expect(encodeExr({ width: 3, height: 1, layers: [layer] })).rejects.toThrow('bytes');
    expect(encodeExr({ width: 4, height: 1, layers: [layer, layer] })).rejects.toThrow('twice');
  });
  test('the filter keeps length', () => { expect(filterBlock(new Uint8Array([1, 2, 3])).length).toBe(3); });
});

test('Cryptomatte hashes match MurmurHash3 and are ordinary floats', () => {
  expect(murmur3('')).toBe(0);
  expect(murmur3('hello')).toBe(0x248bfa47);
  expect(murmur3('hello, world')).toBe(0x149bbb7f);
  expect(murmur3('The quick brown fox jumps over the lazy dog')).toBe(0x2e4ff723);
  for (let i = 0; i < 3000; i++) { const v = Math.abs(cryptoId(`object_${i}`).value); expect(v > 1e-38 && v < Infinity).toBe(true); }
});

test('the CLI pass list matches the pass module', () => { expect([...EXR_PASS_NAMES]).toEqual([...EXR_PASSES]); });

test('light passes and light groups add up to the picture', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'kexr-')); dirs.push(dir);
  await renderFrames({ entry: path.join(import.meta.dir, '../examples/exr-lab/index.tsx'), compositionId: 'exr-lab', frames: [10], outDir: dir, props: { samples: 2 }, exr: ['beauty', 'diffuse', 'specular', 'emission', 'groups', 'depth'] });
  const { channels: c } = read(await readFile(path.join(dir, 'exr', 'frame-000010.exr')));
  const n = c.get('R')!.length;
  for (const ch of ['R', 'G', 'B']) {
    let kinds = 0; let groups = 0;
    for (let i = 0; i < n; i++) {
      const v = c.get(ch)![i]!; const e = c.get(`emission.${ch}`)![i]!;
      kinds += Math.abs(c.get(`diffuse.${ch}`)![i]! + c.get(`specular.${ch}`)![i]! + e - v);
      groups += Math.abs(['key', 'rim', 'rest', 'ambient'].reduce((s, g) => s + c.get(`light_${g}.${ch}`)![i]!, e) - v);
    }
    expect(kinds / n).toBeLessThan(1e-3); expect(groups / n).toBeLessThan(1e-3);
  }
  expect(Math.max(...c.get('Z')!.filter((z) => z > 0).slice(0, 1000))).toBeGreaterThan(5);
}, 60_000);
