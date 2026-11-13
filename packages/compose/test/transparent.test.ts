import { describe, expect, test } from 'bun:test';
import { inflateSync } from 'node:zlib';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import * as os from 'node:os';
import * as path from 'node:path';
import { findChrome } from '../src/render/chrome.ts';
import { canonicalJSON, propsDigest, sourceDigest } from '../src/render/digest.ts';
import { renderFrames } from '../src/render/renderer.ts';
import { parseArgs } from '../src/cli/main.ts';

const CLEAR = path.resolve(import.meta.dir, 'fixtures', 'clear.tsx');

function hasChrome(): boolean {
  try {
    findChrome();
    return true;
  } catch {
    return false;
  }
}

/** Decode an 8-bit RGBA PNG into rows of [r, g, b, a] at (x, y). Enough for the test. */
function pixelAt(png: Buffer, x: number, y: number): number[] {
  let offset = 8;
  let width = 0;
  const idat: Buffer[] = [];
  while (offset < png.length) {
    const length = png.readUInt32BE(offset);
    const type = png.toString('ascii', offset + 4, offset + 8);
    const data = png.subarray(offset + 8, offset + 8 + length);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0);
      expect(data[8]).toBe(8);
      expect(data[9]).toBe(6);
    } else if (type === 'IDAT') {
      idat.push(data);
    }
    offset += 12 + length;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * 4;
  const rows: Buffer[] = [];
  let prev = Buffer.alloc(stride);
  let pos = 0;
  for (let row = 0; row <= y; row++) {
    const filter = raw[pos]!;
    const line = Buffer.from(raw.subarray(pos + 1, pos + 1 + stride));
    pos += 1 + stride;
    for (let i = 0; i < stride; i++) {
      const left = i >= 4 ? line[i - 4]! : 0;
      const up = prev[i]!;
      const upLeft = i >= 4 ? prev[i - 4]! : 0;
      let add = 0;
      if (filter === 1) add = left;
      else if (filter === 2) add = up;
      else if (filter === 3) add = (left + up) >> 1;
      else if (filter === 4) {
        const p = left + up - upLeft;
        const pa = Math.abs(p - left);
        const pb = Math.abs(p - up);
        const pc = Math.abs(p - upLeft);
        add = pa <= pb && pa <= pc ? left : pb <= pc ? up : upLeft;
      }
      line[i] = (line[i]! + add) & 0xff;
    }
    rows.push(line);
    prev = line;
  }
  const line = rows[y]!;
  return [line[x * 4]!, line[x * 4 + 1]!, line[x * 4 + 2]!, line[x * 4 + 3]!];
}

describe('digests and flags (no Chrome needed)', () => {
  test('canonical JSON ignores key order, so equal props have one digest', () => {
    expect(canonicalJSON({ b: 1, a: { d: 2, c: [1, 2] } })).toBe('{"a":{"c":[1,2],"d":2},"b":1}');
    expect(propsDigest({ a: 1, b: 2 })).toBe(propsDigest({ b: 2, a: 1 }));
    expect(propsDigest({ a: 1 })).not.toBe(propsDigest({ a: 2 }));
  });

  test('the source digest follows local imports and changes when one changes', async () => {
    const dir = await mkdtemp(path.join(os.tmpdir(), 'kc-digest-'));
    try {
      const entry = path.join(dir, 'entry.tsx');
      const dep = path.join(dir, 'dep.ts');
      await writeFile(dep, 'export const n = 1;\n');
      await writeFile(entry, "import { n } from './dep.ts';\nexport default n;\n");
      const first = await sourceDigest(entry);
      expect(await sourceDigest(entry)).toBe(first);
      await writeFile(dep, 'export const n = 2;\n');
      expect(await sourceDigest(entry)).not.toBe(first);
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  }, 60_000);

  test('a boolean flag does not swallow the next token', () => {
    const parsed = parseArgs(['render', 'e.tsx', '--transparent', '--comp', 'main']);
    expect(parsed.flags.get('transparent')).toBe('true');
    expect(parsed.flags.get('comp')).toBe('main');
  });
});

describe.skipIf(!hasChrome())('transparent render (needs Chrome)', () => {
  test('a pixel outside the drawn box has alpha 0, a pixel inside is opaque', async () => {
    const out = await mkdtemp(path.join(os.tmpdir(), 'kc-clear-'));
    try {
      const manifest = await renderFrames({ entry: CLEAR, compositionId: 'clear', frames: [0], outDir: out, transparent: true });
      expect(manifest.transparent).toBe(true);
      const png = await readFile(path.join(out, manifest.frames[0]!.file));
      expect(pixelAt(png, 150, 100)[3]).toBe(0);
      expect(pixelAt(png, 30, 30)).toEqual([255, 0, 0, 255]);
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  }, 120_000);
});
