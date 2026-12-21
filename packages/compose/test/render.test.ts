import { describe, expect, test } from 'bun:test';
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises';
import * as os from 'node:os';
import * as path from 'node:path';
import { findChrome, chromeCandidates } from '../src/render/chrome.ts';
import { renderFrames, renderStill, sha256Hex, MANIFEST_SCHEMA } from '../src/render/renderer.ts';
import { KinemaComposeError } from '../src/errors.ts';

const FIXTURE = path.resolve(import.meta.dir, 'fixtures', 'basic.tsx');

function hasChrome(): boolean {
  try {
    findChrome();
    return true;
  } catch {
    return false;
  }
}

const CHROME = hasChrome();
if (!CHROME) {
  console.warn('[kinema-compose] no Chrome or Edge found: skipping the browser render tests (set KINEMA_CHROME to run them)');
}

async function scratchDir(label: string): Promise<string> {
  return mkdtemp(path.join(os.tmpdir(), `kc-test-${label}-`));
}

describe('chrome discovery', () => {
  test('KINEMA_CHROME pointing at a missing file is NO_CHROME', () => {
    try {
      findChrome({ KINEMA_CHROME: 'C:\\does\\not\\exist\\chrome.exe' }, 'win32');
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('NO_CHROME');
      expect((e as KinemaComposeError).hint).toContain('KINEMA_CHROME');
    }
  });
  test('no install found is NO_CHROME with the probed list', () => {
    try {
      findChrome({}, 'linux');
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('NO_CHROME');
      expect(((e as KinemaComposeError).details.probed as string[]).length).toBeGreaterThan(0);
    }
  });
  test('windows probes Chrome and Edge under the standard folders', () => {
    const list = chromeCandidates({ ProgramFiles: 'D:\\PF', LOCALAPPDATA: 'C:\\L' }, 'win32');
    expect(list).toContain('D:\\PF\\Google\\Chrome\\Application\\chrome.exe');
    expect(list.some((p) => p.endsWith('msedge.exe'))).toBe(true);
  });
});

describe('render errors that do not need a browser', () => {
  test('an unknown composition id is COMPOSITION_NOT_FOUND and lists the ids', async () => {
    const out = await scratchDir('nf');
    try {
      await renderFrames({ entry: FIXTURE, compositionId: 'nope', frames: [0], outDir: out });
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('COMPOSITION_NOT_FOUND');
      expect((e as KinemaComposeError).details.available).toEqual(['basic']);
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  });
});

describe.skipIf(!CHROME)('deterministic render (needs Chrome)', () => {
  test('the same request twice gives byte-identical PNGs and manifests', async () => {
    const a = await scratchDir('a');
    const b = await scratchDir('b');
    try {
      const frames = [0, 12, 40];
      const first = await renderFrames({ entry: FIXTURE, compositionId: 'basic', frames, outDir: a });
      const second = await renderFrames({ entry: FIXTURE, compositionId: 'basic', frames, outDir: b });

      expect(first.schema).toBe(MANIFEST_SCHEMA);
      expect(first.frames.map((f) => f.sha256)).toEqual(second.frames.map((f) => f.sha256));
      for (const frame of frames) {
        const name = `frame-${String(frame).padStart(6, '0')}.png`;
        const x = await readFile(path.join(a, name));
        const y = await readFile(path.join(b, name));
        expect(Buffer.compare(x, y)).toBe(0);
        expect(sha256Hex(new Uint8Array(x))).toBe(first.frames.find((f) => f.frame === frame)!.sha256);
      }
      const manifestA = await readFile(path.join(a, 'manifest.json'), 'utf8');
      const manifestB = await readFile(path.join(b, 'manifest.json'), 'utf8');
      expect(manifestA).toBe(manifestB);
      // The motion manifest is what CAMERA-* reads, so it has to be as deterministic as the frames.
      const motionA = await readFile(path.join(a, 'motion-manifest.json'), 'utf8');
      const motionB = await readFile(path.join(b, 'motion-manifest.json'), 'utf8');
      expect(motionA).toBe(motionB);
      expect(JSON.parse(motionA).schema).toBe('kinema.compose.motion/1');
      expect(first.composition).toEqual({ id: 'basic', width: 320, height: 180, fps: 30, durationInFrames: 60 });
      expect((await readdir(a)).filter((f) => !f.startsWith('.')).sort()).toEqual([
        'frame-000000.png',
        'frame-000012.png',
        'frame-000040.png',
        'manifest.json',
        'motion-manifest.json',
      ]);
    } finally {
      await rm(a, { recursive: true, force: true });
      await rm(b, { recursive: true, force: true });
    }
  }, 180_000);

  test('the frame changes the picture: frame 0 and frame 40 differ', async () => {
    const out = await scratchDir('diff');
    try {
      const manifest = await renderFrames({ entry: FIXTURE, compositionId: 'basic', frames: [0, 40], outDir: out });
      expect(manifest.frames[0]!.sha256).not.toBe(manifest.frames[1]!.sha256);
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  }, 120_000);

  test('kc still writes one PNG of the requested frame', async () => {
    const out = await scratchDir('still');
    try {
      const file = path.join(out, 'one.png');
      const result = await renderStill({ entry: FIXTURE, compositionId: 'basic', frame: 12, outFile: file });
      const bytes = await readFile(file);
      expect(bytes.subarray(1, 4).toString('ascii')).toBe('PNG');
      expect(result.bytes).toBe(bytes.byteLength);
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  }, 120_000);

  test('ThreeCanvas draws the lit cube, and the cube turns with the frame', async () => {
    const out = await scratchDir('three');
    try {
      const cube = path.resolve(import.meta.dir, 'fixtures', 'cube3d.tsx');
      const manifest = await renderFrames({ entry: cube, compositionId: 'cube3d', frames: [0, 20], outDir: out });
      expect(manifest.frames[0]!.bytes).toBeGreaterThan(1000);
      expect(manifest.frames[0]!.sha256).not.toBe(manifest.frames[1]!.sha256);
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  }, 120_000);

  test('a frame past the end is FRAME_OUT_OF_RANGE', async () => {
    const out = await scratchDir('oob');
    try {
      await renderFrames({ entry: FIXTURE, compositionId: 'basic', frames: [60], outDir: out });
      throw new Error('expected throw');
    } catch (e) {
      expect((e as KinemaComposeError).code).toBe('FRAME_OUT_OF_RANGE');
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  }, 120_000);
});
