/** Simulations: the page version against the native one, the reader, and what the scene shows. */
import './pin-software-gl.ts';
import { describe, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { inflateSync } from 'node:zlib';
import { readSimFrame, simLive } from '../src/three/sim.ts';

const root = path.resolve(import.meta.dir, '../../..');
const spec = { kind: 'liquid', fps: 24, seconds: 0.5, low: [0, 0, 0], size: [1, 0.6, 0.4], cell: 0.05, fill: [{ shape: { form: { box: { half: [0.2, 0.25, 0.2] } }, at: [0.2, 0.25, 0.2] } }], solids: [{ form: { sphere: { r: 0.1 } }, at: [0.6, 0.1, 0.2] }] };

describe('simulations', () => {
  test('the page version gives the same frames as the native bake', async () => {
    const kin = [process.env.KINEMA_KIN, path.join(root, 'target/release/kin'), path.join(root, 'target/debug/kin')].find((p) => p && existsSync(p));
    if (!kin) { console.warn('no kin binary: build kinema-cli to compare with the native version'); return; }
    const dir = mkdtempSync(path.join(tmpdir(), 'sim-')); writeFileSync(path.join(dir, 's.json'), JSON.stringify(spec));
    const said = JSON.parse(execFileSync(kin, ['sim', 'run', path.join(dir, 's.json'), '--out', path.join(dir, 'c')], { stdio: ['ignore', 'pipe', 'ignore'] }).toString()) as { frames: number };
    expect(said.frames).toBe(13);
    const live = await simLive(spec); await live.prepare(0.5);
    const a = live.near(0.5).frame; const b = readSimFrame(new Uint8Array(inflateSync(readFileSync(path.join(dir, 'c/0012.ksf')))));
    expect(Object.keys(a.blocks)).toEqual(Object.keys(b.blocks)); expect(a.facts).toEqual(b.facts); let worst = 0;
    for (const [k, v] of Object.entries(a.blocks)) { expect(v.data.length).toBe(b.blocks[k]!.data.length); for (let i = 0; i < v.data.length; i++) worst = Math.max(worst, Math.abs(v.data[i]! - b.blocks[k]!.data[i]!)); }
    console.info(`${a.blocks['skin.points']!.data.length / 3} points, largest difference ${worst}`); expect(worst).toBe(0);
  }, 30_000);

  test('faces and points survive the packing, and a bad spec says what is wrong', async () => {
    const live = await simLive(spec); await live.prepare(0); const f = live.near(0).frame; const p = f.blocks['skin.points']!.data; const faces = f.blocks['skin.faces']!.data;
    let v = 0; for (let i = 0; i < faces.length; i += 3) { const [a, b, c] = [0, 1, 2].map((k) => [0, 1, 2].map((m) => p[faces[i + k]! * 3 + m]!)) as [number[], number[], number[]]; v += (a[0]! * (b[1]! * c[2]! - b[2]! * c[1]!) + a[1]! * (b[2]! * c[0]! - b[0]! * c[2]!) + a[2]! * (b[0]! * c[1]! - b[1]! * c[0]!)) / 6; }
    expect(Math.abs(v / (0.4 * 0.5 * 0.4) - 1)).toBeLessThan(0.12);
    expect(simLive({ ...spec, viscocity: 1 })).rejects.toThrow('viscocity'); expect(simLive({ ...spec, kind: 'jam' })).rejects.toThrow('liquid');
  });

  test('times between frames move on from the nearest one', async () => {
    const live = await simLive(spec); await live.prepare(0.21); const n = live.near(0.21); expect(n.index).toBe(5); expect(n.ahead).toBeCloseTo(0.21 - 5 / 24, 6); expect(live.near(99).ahead).toBe(0);
  });
});
