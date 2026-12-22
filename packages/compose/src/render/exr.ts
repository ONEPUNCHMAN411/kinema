/**
 * OpenEXR writer (scanline, ZIP), from the published file layout: any number of named layers, half or
 * float per channel, in one file per frame. Pure data in, bytes out; blocks deflate in parallel.
 */
import { deflate } from 'node:zlib';
import { promisify } from 'node:util';

const deflateAsync = promisify(deflate);

export interface ExrLayer {
  /** Channel names, in the order the samples are interleaved. Dots make layers: `diffuse.R`. */
  channels: string[];
  type: 'half' | 'float';
  /** Interleaved samples, top row first, little-endian. */
  data: Uint8Array;
}

export interface ExrImage {
  width: number;
  height: number;
  layers: ExrLayer[];
  /** x, y of red, green, blue and white: what RGB means in this file. */
  chromaticities?: [number, number, number, number, number, number, number, number];
  fps?: number;
  /** Extra string attributes (Cryptomatte manifests, provenance). */
  strings?: Record<string, string>;
}

const ZIP_LINES = 16;
const text = (s: string) => Buffer.from(`${s}\0`, 'utf8');
const i32 = (...v: number[]) => { const b = Buffer.alloc(4 * v.length); v.forEach((x, i) => b.writeInt32LE(x, 4 * i)); return b; };
const f32 = (...v: number[]) => { const b = Buffer.alloc(4 * v.length); v.forEach((x, i) => b.writeFloatLE(x, 4 * i)); return b; };

function attribute(name: string, type: string, value: Buffer): Buffer {
  return Buffer.concat([text(name), text(type), i32(value.length), value]);
}

/** ZIP's pre-filter: split low and high bytes, then store differences. */
export function filterBlock(raw: Uint8Array): Uint8Array {
  const n = raw.length;
  const out = new Uint8Array(n);
  const half = (n + 1) >> 1;
  for (let i = 0; i < n; i++) out[(i & 1) === 0 ? i >> 1 : half + (i >> 1)] = raw[i]!;
  for (let i = n - 1; i > 0; i--) out[i] = (out[i]! - out[i - 1]! + 384) & 255;
  return out;
}

export async function encodeExr(img: ExrImage): Promise<Buffer> {
  const { width, height } = img;
  const flat = img.layers.flatMap((l) => {
    const bytes = l.type === 'half' ? 2 : 4;
    if (l.data.length !== width * height * l.channels.length * bytes) {
      throw new Error(`EXR layer ${l.channels[0]}: ${l.data.length} bytes for ${width}x${height}x${l.channels.length} ${l.type}`);
    }
    return l.channels.map((name, offset) => ({ name, bytes, offset, stride: l.channels.length, data: l.data }));
  });
  // The format requires channels in byte order of their names.
  flat.sort((a, b) => Buffer.compare(Buffer.from(a.name), Buffer.from(b.name)));
  for (let i = 1; i < flat.length; i++) if (flat[i]!.name === flat[i - 1]!.name) throw new Error(`EXR channel ${flat[i]!.name} appears twice`);

  const channels = Buffer.concat([...flat.flatMap((c) => [text(c.name), i32(c.bytes === 2 ? 1 : 2), Buffer.from([0, 0, 0, 0]), i32(1, 1)]), Buffer.from([0])]);
  const long = flat.some((c) => c.name.length > 31) || Object.keys(img.strings ?? {}).some((k) => k.length > 31);
  const window = i32(0, 0, width - 1, height - 1);
  const header = Buffer.concat([
    i32(20000630, 2 | (long ? 0x400 : 0)),
    attribute('channels', 'chlist', channels),
    ...(img.chromaticities ? [attribute('chromaticities', 'chromaticities', f32(...img.chromaticities))] : []),
    attribute('compression', 'compression', Buffer.from([3])),
    attribute('dataWindow', 'box2i', window),
    attribute('displayWindow', 'box2i', window),
    ...(img.fps ? [attribute('framesPerSecond', 'rational', Buffer.concat([i32(Math.round(img.fps * 1000)), i32(1000)]))] : []),
    attribute('lineOrder', 'lineOrder', Buffer.from([0])),
    attribute('pixelAspectRatio', 'float', f32(1)),
    attribute('screenWindowCenter', 'v2f', f32(0, 0)),
    attribute('screenWindowWidth', 'float', f32(1)),
    ...Object.entries(img.strings ?? {}).map(([k, v]) => attribute(k, 'string', Buffer.from(v, 'utf8'))),
    Buffer.from([0]),
  ]);

  const rowBytes = width * flat.reduce((s, c) => s + c.bytes, 0);
  const starts = Array.from({ length: Math.ceil(height / ZIP_LINES) }, (_, i) => i * ZIP_LINES);
  const blocks = await Promise.all(starts.map(async (y0) => {
    const rows = Math.min(ZIP_LINES, height - y0);
    const raw = new Uint8Array(rowBytes * rows);
    let at = 0;
    for (let y = y0; y < y0 + rows; y++) {
      for (const c of flat) {
        let from = (y * width * c.stride + c.offset) * c.bytes;
        const step = c.stride * c.bytes;
        for (let x = 0; x < width; x++, from += step) for (let b = 0; b < c.bytes; b++) raw[at++] = c.data[from + b]!;
      }
    }
    const packed = await deflateAsync(filterBlock(raw), { level: 4 });
    const body = packed.length < raw.length ? packed : Buffer.from(raw);
    return Buffer.concat([i32(y0, body.length), body]);
  }));
  const table = Buffer.alloc(8 * blocks.length);
  let offset = header.length + table.length;
  blocks.forEach((b, i) => { table.writeBigUInt64LE(BigInt(offset), 8 * i); offset += b.length; });
  return Buffer.concat([header, table, ...blocks]);
}

/** A deep file: each pixel holds any number of places in depth (Z to ZBack, cover A, colour). `samples`: six floats a place, front to back. */
export async function encodeDeepExr(img: { width: number; height: number; counts: Uint8Array; samples: Float32Array; chromaticities?: ExrImage['chromaticities']; strings?: Record<string, string> }): Promise<Buffer> {
  const { width, height, counts, samples } = img; const names = ['A', 'B', 'G', 'R', 'Z', 'ZBack']; const from = [2, 5, 4, 3, 0, 1]; const window = i32(0, 0, width - 1, height - 1); let most = 0; for (const c of counts) most = Math.max(most, c);
  const header = Buffer.concat([i32(20000630, 2 | 0x800 | (Object.keys(img.strings ?? {}).some((k) => k.length > 31) ? 0x400 : 0)), attribute('channels', 'chlist', Buffer.concat([...names.flatMap((n) => [text(n), i32(2), Buffer.from([0, 0, 0, 0]), i32(1, 1)]), Buffer.from([0])])), ...(img.chromaticities ? [attribute('chromaticities', 'chromaticities', f32(...img.chromaticities))] : []), attribute('chunkCount', 'int', i32(height)), attribute('compression', 'compression', Buffer.from([2])), attribute('dataWindow', 'box2i', window), attribute('displayWindow', 'box2i', window), attribute('lineOrder', 'lineOrder', Buffer.from([0])), attribute('maxSamplesPerPixel', 'int', i32(most)), attribute('pixelAspectRatio', 'float', f32(1)), attribute('screenWindowCenter', 'v2f', f32(0, 0)), attribute('screenWindowWidth', 'float', f32(1)), ...Object.entries(img.strings ?? {}).map(([k, v]) => attribute(k, 'string', Buffer.from(v, 'utf8'))), attribute('type', 'string', Buffer.from('deepscanline')), attribute('version', 'int', i32(1)), Buffer.from([0])]);
  const starts = new Uint32Array(height + 1); for (let y = 0; y < height; y++) { let s = 0; for (let x = 0; x < width; x++) s += counts[y * width + x]!; starts[y + 1] = starts[y]! + s; }
  const pack = async (raw: Uint8Array) => { if (raw.length === 0) return Buffer.alloc(0); const z = await deflateAsync(filterBlock(raw), { level: 4 }); return z.length < raw.length ? z : Buffer.from(raw); }; const i64 = (...v: number[]) => { const b = Buffer.alloc(8 * v.length); v.forEach((x, i) => b.writeBigUInt64LE(BigInt(x), 8 * i)); return b; };
  const blocks = await Promise.all(Array.from({ length: height }, async (_, y) => { const table = new Int32Array(width); let n = 0; for (let x = 0; x < width; x++) table[x] = n += counts[y * width + x]!; const v = new Float32Array(n * 6); const at = starts[y]! * 6; from.forEach((c, k) => { for (let i = 0; i < n; i++) v[k * n + i] = samples[at + i * 6 + c]!; }); const [a, b] = await Promise.all([pack(new Uint8Array(table.buffer)), pack(new Uint8Array(v.buffer))]); return Buffer.concat([i32(y), i64(a.length, b.length, n * 24), a, b]); }));
  let offset = header.length + 8 * height; const list = blocks.map((b) => { const o = offset; offset += b.length; return o; }); return Buffer.concat([header, i64(...list), ...blocks]);
}

/** ACEScg primaries and white, for `chromaticities`. */
export const AP1_CHROMATICITIES: ExrImage['chromaticities'] = [0.713, 0.293, 0.165, 0.83, 0.128, 0.044, 0.32168, 0.33767];
