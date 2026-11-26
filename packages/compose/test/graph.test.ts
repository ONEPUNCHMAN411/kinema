import { describe, expect, test } from 'bun:test';
import * as THREE from 'three';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import * as path from 'node:path';
import { Track } from '../src/anim/track.ts';
import { curveGraphSvg, curveSummary, curveTable, readCurves, sampleCurve, showCurves } from '../src/anim/graph.ts';
import { ghosts, motionTrail, removeGuides, trailPoints } from '../src/three/trail.ts';
import { main } from '../src/cli/main.ts';

describe('see the curves (O11)', () => {
  const ease = new Track([{ t: 0, v: 0, interp: 'bezier', out: [0.33, 0] }, { t: 1, v: 10, interp: 'bezier', in: [-0.33, 0] }]);

  test('speed and acceleration of a linear move', () => {
    const lin = new Track([{ t: 0, v: 0, interp: 'linear' }, { t: 2, v: 20 }]);
    const s = sampleCurve('lin', lin, 0, 2, 30);
    expect(s.value.length).toBe(61);
    expect(s.speed[30]).toBeCloseTo(10, 6);
    expect(Math.abs(s.accel[30]!)).toBeLessThan(1e-6);
    expect(s.keys).toEqual([0, 2]);
  });

  test('an eased move peaks in speed in the middle and the summary says so', () => {
    const s = sampleCurve('ease', ease, 0, 1, 60);
    const sum = curveSummary(s);
    expect(sum.peak_speed.at).toBeGreaterThan(0.35);
    expect(sum.peak_speed.at).toBeLessThan(0.65);
    expect(sum.max).toBeCloseTo(10, 3);
    const table = curveTable(s, 10);
    expect(table.split('\n')[0]).toContain('speed');
    expect(table).toContain('◆');
  });

  test('the SVG graph has three panels and a diamond per key', () => {
    const svg = curveGraphSvg([sampleCurve('ease', ease, 0, 1, 30)]);
    expect(svg.startsWith('<svg')).toBe(true);
    expect((svg.match(/<polyline/g) ?? []).length).toBe(3);
    expect((svg.match(/<path d="M/g) ?? []).length).toBe(2);
    expect(svg).toContain('acceleration');
  });

  test('showCurves registers for the preview panel', () => {
    showCurves({ height: ease, wobble: (t: number) => Math.sin(t) });
    const got = readCurves(30, 31);
    expect(got.map((c) => c.name)).toEqual(expect.arrayContaining(['height', 'wobble']));
    expect(got.find((c) => c.name === 'height')!.keys).toEqual([0, 1]);
  });

  test('a motion trail ticks every frame and its spacing shows the ease', () => {
    const pos = (t: number) => new THREE.Vector3(ease.value(t), 0, 0);
    const { spacing } = trailPoints(pos, { from: 0, to: 1, fps: 30 });
    expect(spacing[15]!).toBeGreaterThan(spacing[1]! * 3);
    const g = motionTrail(pos, { from: 0, to: 1, fps: 30, keys: [0, 1] });
    expect((g.children[1] as THREE.InstancedMesh).count).toBe(31);
  });

  test('ghosts pose copies at nearby frames and guides can be removed', () => {
    const scene = new THREE.Scene();
    const box = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshStandardMaterial());
    scene.add(box);
    const g = ghosts(box, (c, t) => c.position.set(ease.value(t), 0, 0), { at: 0.5, fps: 30 });
    scene.add(g);
    expect(g.children.length).toBe(6);
    const first = g.children[0]!;
    expect(first.position.x).toBeLessThan(ease.value(0.5));
    expect(removeGuides(scene)).toBe(1);
    expect(scene.children.length).toBe(1);
  });

  test('kc curves writes a graph and runs the motion checks', async () => {
    const dir = mkdtempSync(path.join(tmpdir(), 'kc-curves-'));
    const keys = path.join(dir, 'keys.json');
    writeFileSync(keys, JSON.stringify({ fps: 30, tracks: { x: { keys: [{ t: 0, v: 0, interp: 'linear' }, { t: 1, v: 5, interp: 'linear' }, { t: 2, v: 5 }] } } }));
    const out = path.join(dir, 'g.svg');
    let printed = '';
    const write = process.stdout.write.bind(process.stdout);
    process.stdout.write = ((s: string) => ((printed += s), true)) as typeof process.stdout.write;
    try {
      expect(await main(['curves', keys, '--out', out])).toBe(0);
    } finally {
      process.stdout.write = write;
    }
    const res = JSON.parse(printed);
    expect(res.tracks[0].name).toBe('x');
    expect(res.tracks[0].findings.length).toBeGreaterThan(0);
    expect(readFileSync(out, 'utf8')).toContain('<svg');
  });
});
