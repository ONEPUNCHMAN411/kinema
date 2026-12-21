import { expect, test } from 'bun:test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { renderStill } from '../src/render/renderer.ts';

const dir = mkdtempSync(path.join(tmpdir(), 'tone-'));
async function shot(curve: string, exposure: number, gain: number): Promise<Uint8Array> {
  const outFile = path.join(dir, `${curve}-${exposure}-${gain}.png`);
  await renderStill({ entry: path.join(import.meta.dir, '../examples/view-lab/index.tsx'), compositionId: 'view-lab', frame: 0, props: { curve, exposure, gain }, outFile });
  return Bun.spawnSync(['ffmpeg', '-nostdin', '-v', 'error', '-i', outFile, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-']).stdout;
}
const gap = (a: Uint8Array, b: Uint8Array) => { let m = 0; let sum = 0; for (let i = 0; i < a.length; i++) { const d = Math.abs(a[i]! - b[i]!); m = Math.max(m, d); sum += d; } return { max: m, mean: sum / a.length }; };

for (const curve of ['aces', 'filmic', 'agx', 'aces2']) {
  test.concurrent(`${curve}: exposure 4 on a scene four times darker is the same picture`, async () => {
    const [plain, same, bright] = await Promise.all([shot(curve, 1, 1), shot(curve, 4, 0.25), shot(curve, 4, 1)]);
    expect(gap(plain, same).max).toBeLessThanOrEqual(1); expect(gap(plain, bright).mean).toBeGreaterThan(10);
  }, 60000);
}
