import { expect, test } from 'bun:test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { renderStill } from '../src/render/renderer.ts';

/** Three cards before open sky: black at 100% cover, black at 50%, and an additive grey glow. */
test('smoke hides the sky by its cover, and a glow only adds to it', async () => {
  const outFile = path.join(mkdtempSync(path.join(tmpdir(), 'cover-')), 'c.png');
  await renderStill({ entry: path.join(import.meta.dir, 'fixtures/sky-cover.tsx'), compositionId: 'sky-cover', frame: 0, outFile });
  const raw = Bun.spawnSync(['ffmpeg', '-nostdin', '-v', 'error', '-i', outFile, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-']).stdout; const at = (x: number) => raw[(90 * 320 + x) * 3 + 2]!;
  const [sky, full, half, glow] = [at(8), at(80), at(160), at(240)]; console.log({ sky, full, half, glow });
  expect(sky).toBeGreaterThan(90); expect(full).toBeLessThan(6); expect(half).toBeLessThan(sky - 20); expect(half).toBeGreaterThan(40); expect(glow).toBeGreaterThan(sky + 5);
}, 60000);
