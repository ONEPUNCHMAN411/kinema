import { describe, expect, test } from 'bun:test';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import * as os from 'node:os';
import * as path from 'node:path';
import { findChrome } from '../src/render/chrome.ts';
import { renderFrames } from '../src/render/renderer.ts';
import {
  isTextSampleFrame,
  mergeTextSamples,
  TEXT_MANIFEST_SCHEMA,
  TEXT_SAMPLE_STRIDE,
  textSampleFrames,
  type TextManifest,
} from '../src/render/textManifest.ts';
import { brandFamily } from '../src/runtime/text.ts';

const TWO_RUNS = path.resolve(import.meta.dir, 'fixtures', 'two-runs.tsx');

function hasChrome(): boolean {
  try {
    findChrome();
    return true;
  } catch {
    return false;
  }
}

describe('sampling and merge (no Chrome needed)', () => {
  test('the sampled frames are the first, the last and every stride-th one', () => {
    expect(TEXT_SAMPLE_STRIDE).toBe(6);
    expect(textSampleFrames(13)).toEqual([0, 6, 12]);
    expect(textSampleFrames(1)).toEqual([0]);
    expect(isTextSampleFrame(5, 13)).toBe(false);
    expect(isTextSampleFrame(12, 13)).toBe(true);
  });

  test('the brand alias and quotes are dropped from a computed family', () => {
    expect(brandFamily(`"Kinema Lato", "Lato", Helvetica, sans-serif`)).toBe('Lato');
    expect(brandFamily(`'PT Serif', Georgia, serif`)).toBe('PT Serif');
  });

  test('the same run on several frames is one run with first and last frame', () => {
    const sample = {
      block: 'data:h',
      text: 'Motion,',
      family: 'Lato',
      weight: 700,
      style: 'normal',
      size: 200,
      colour: '#111214',
      bbox: { x: 1, y: 2, w: 3, h: 4 },
      small: false,
    };
    const runs = mergeTextSamples([
      { frame: 0, samples: [sample] },
      { frame: 6, samples: [{ ...sample, bbox: { x: 9, y: 9, w: 9, h: 9 } }, { ...sample, text: 'other' }] },
      { frame: 12, samples: [sample] },
    ]);
    expect(runs.length).toBe(2);
    expect(runs[0]).toMatchObject({ text: 'Motion,', first_frame: 0, last_frame: 12, bbox: { x: 1, y: 2, w: 3, h: 4 } });
    expect(runs[1]).toMatchObject({ text: 'other', first_frame: 6, last_frame: 6 });
    expect(runs[0]).not.toHaveProperty('allow_mixed');
  });
});

describe.skipIf(!hasChrome())('text manifest from a bake (needs Chrome)', () => {
  test('two runs in one block are recorded with their computed style and merged across frames', async () => {
    const out = await mkdtemp(path.join(os.tmpdir(), 'kinema-text-'));
    try {
      const frames = await renderFrames({
        entry: TWO_RUNS,
        compositionId: 'two-runs',
        frames: [0, 1, 2, 3, 4, 5, 6, 7],
        outDir: out,
        textManifest: true,
      });
      expect(frames.frames.length).toBe(8);
      const manifest = JSON.parse(await readFile(path.join(out, 'text-manifest.json'), 'utf8')) as TextManifest;
      expect(manifest.schema).toBe(TEXT_MANIFEST_SCHEMA);
      expect(manifest.composition).toBe('two-runs');
      expect(manifest.width).toBe(640);
      expect(manifest.sampled_frames).toEqual([0, 6, 7]);

      const bold = manifest.runs.find((r) => r.text === 'Motion,');
      const slant = manifest.runs.find((r) => r.text === 'written.');
      const plain = manifest.runs.find((r) => r.text === 'Plain line');
      expect(bold).toBeDefined();
      expect(slant).toBeDefined();
      expect(plain).toBeDefined();

      // Same block: the headline's two runs share one block id, and it is the authored one.
      expect(bold!.block).toBe('data:headline');
      expect(slant!.block).toBe('data:headline');
      expect(plain!.block).not.toBe('data:headline');

      expect(bold).toMatchObject({ family: 'Lato', weight: 700, style: 'normal', size: 64, colour: '#111214', first_frame: 0, last_frame: 7 });
      expect(slant).toMatchObject({ family: 'PT Serif', weight: 400, style: 'italic', size: 64, colour: '#2b50ff', first_frame: 0, last_frame: 7 });
      expect(plain).toMatchObject({ family: 'Lato', weight: 400, style: 'normal', size: 40, colour: '#8b8f98' });
      expect(bold!.bbox.w).toBeGreaterThan(0);
      expect(bold!.bbox.x).toBeGreaterThanOrEqual(0);
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  });

  test('a render without the flag writes no text manifest', async () => {
    const out = await mkdtemp(path.join(os.tmpdir(), 'kinema-text-off-'));
    try {
      await renderFrames({ entry: TWO_RUNS, compositionId: 'two-runs', frames: [0], outDir: out });
      await expect(readFile(path.join(out, 'text-manifest.json'), 'utf8')).rejects.toThrow();
    } finally {
      await rm(out, { recursive: true, force: true });
    }
  });
});
