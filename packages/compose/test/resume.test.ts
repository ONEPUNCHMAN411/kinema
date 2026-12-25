import { afterAll, expect, test } from 'bun:test';
import { execSync } from 'node:child_process';
import { existsSync, readdirSync, rmSync, unlinkSync } from 'node:fs';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { renderFrames } from '../src/render/renderer.ts';

const dirs: string[] = [];
afterAll(() => dirs.forEach((d) => rmSync(d, { recursive: true, force: true })));
const base = { entry: path.join(import.meta.dir, '../examples/exr-lab/index.tsx'), compositionId: 'exr-lab', frames: [0, 1, 2, 3, 4, 5], props: { samples: 1 } };
const fresh = async () => { const d = await mkdtemp(path.join(tmpdir(), 'kres-')); dirs.push(d); return d; };
const hashes = (m: { frames: Array<{ sha256: string }> }) => m.frames.map((f) => f.sha256);

test('resume redraws only what is missing, and workers draw the same pixels', async () => {
  const outDir = await fresh();
  const seen: number[] = [];
  const onProgress = (p: { reused: number }) => { seen.push(p.reused); };
  const whole = await renderFrames({ ...base, outDir, onProgress });
  unlinkSync(path.join(outDir, 'frame-000003.png'));
  const again = await renderFrames({ ...base, outDir, resume: true, onProgress });
  const changed = await renderFrames({ ...base, outDir, resume: true, props: { samples: 2 }, onProgress });
  const many = await renderFrames({ ...base, outDir: await fresh(), workers: 3, onProgress });
  expect(seen).toEqual([0, 5, 0, 0]);
  expect(hashes(again)).toEqual(hashes(whole));
  expect(hashes(many)).toEqual(hashes(whole));
  expect(hashes(changed)).not.toEqual(hashes(whole));
  expect(readdirSync(outDir).some((f) => f.endsWith('.part'))).toBe(false);
}, 90_000);

test.skipIf(process.platform === 'win32')('a browser that dies is replaced and the render finishes', async () => {
  const outDir = await fresh();
  let restarts = 0;
  const run = renderFrames({ ...base, frames: Array.from({ length: 20 }, (_, i) => i), outDir, onProgress: (p) => { restarts = p.restarts; } });
  while (!existsSync(path.join(outDir, 'frame-000002.png'))) await Bun.sleep(5);
  execSync(`pkill -9 -P ${process.pid} -f '[c]hrome' || true`);
  expect((await run).frames.length).toBe(20);
  expect(restarts).toBe(1);
}, 90_000);

test.skipIf(process.platform === 'win32')('a render told to stop stops, and does not raise new browsers', async () => {
  const outDir = await fresh();
  const p = Bun.spawn(['bun', path.join(import.meta.dir, '../bin/kc.ts'), 'render', base.entry, '--comp', base.compositionId, '--frames', '0-23', '--workers', '2', '--out', outDir, '--props', '{"samples":1}'], { stdout: 'ignore', stderr: 'ignore' });
  while (!existsSync(path.join(outDir, 'frame-000002.png'))) await Bun.sleep(5);
  p.kill('SIGTERM');
  const ended = await Promise.race([p.exited, Bun.sleep(15_000).then(() => 'still running')]);
  if (ended === 'still running') p.kill('SIGKILL');
  expect(ended).not.toBe(0);
  expect(ended).not.toBe('still running');
  const n = readdirSync(outDir).filter((f) => f.startsWith('frame-')).length;
  expect(n).toBeLessThan(24);
}, 60_000);
