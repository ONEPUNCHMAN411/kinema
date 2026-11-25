import { describe, expect, test } from 'bun:test';
import { existsSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import * as THREE from 'three';
import { extrudedText, glyphShapes, layoutText, type TypefaceData } from '../src/three/text3d.ts';

// A tiny typeface: 1000 units per em, cap height 700. "H" is a box with a counter-free bar shape,
// "O" a square ring (outer clockwise, inner counter-clockwise: a hole), "A" and "V" kern by -100.
const box = (x0: number, y0: number, x1: number, y1: number, cw = true) =>
  cw
    ? `m ${x0} ${y0} l ${x0} ${y1} l ${x1} ${y1} l ${x1} ${y0}`
    : `m ${x0} ${y0} l ${x1} ${y0} l ${x1} ${y1} l ${x0} ${y1}`;
const FONT: TypefaceData = {
  resolution: 1000,
  ascender: 900,
  descender: -250,
  capHeight: 700,
  familyName: 'Test',
  glyphs: {
    H: { ha: 600, o: box(50, 0, 550, 700), x_min: 50, x_max: 550 },
    O: { ha: 700, o: `${box(50, 0, 650, 700)} ${box(200, 150, 500, 550, false)}`, x_min: 50, x_max: 650 },
    A: { ha: 600, o: 'm 0 0 l 300 700 l 600 0', x_min: 0, x_max: 600 },
    V: { ha: 600, o: 'm 0 700 l 600 700 l 300 0', x_min: 0, x_max: 600 },
    q: { ha: 500, o: 'm 0 0 q 500 0 250 500 l 0 0', x_min: 0, x_max: 500 },
    // A descender: ink from -200 to 500, read from the outline (no y_min/y_max recorded).
    g: { ha: 500, o: box(50, -200, 450, 500), x_min: 50, x_max: 450 },
    ' ': { ha: 250 },
    '?': { ha: 500, o: box(0, 0, 500, 700) },
  },
  kern: { AV: -100 },
};

describe('vertical ink', () => {
  test('glyphs carry ink bottom and top, read from the outline when not recorded', () => {
    const l = layoutText(FONT, 'Hg', { height: 0.7, anchor: 'baseline' });
    const [h, g] = l.glyphs;
    expect(h!.inkBottom).toBeCloseTo(0, 6);
    expect(h!.inkTop).toBeCloseTo(0.7, 6);
    expect(g!.inkBottom).toBeCloseTo(-0.2, 6);
    expect(l.inkBottom).toBeCloseTo(-0.2, 6);
    expect(l.inkTop).toBeCloseTo(0.7, 6);
  });

  test("anchor 'ink-bottom' rests the lowest ink (the descender) on y = 0", () => {
    const l = layoutText(FONT, 'Hg', { height: 0.7, anchor: 'ink-bottom' });
    expect(l.inkBottom).toBeCloseTo(0, 6);
    expect(l.glyphs[0]!.y).toBeCloseTo(0.2, 6);
    // A word with no descender rests its baseline on the surface.
    const flat = layoutText(FONT, 'HO', { height: 0.7, anchor: 'ink-bottom' });
    expect(flat.glyphs[0]!.y).toBeCloseTo(0, 6);
  });

  test('extruded text names its string for the ink probe', () => {
    const t = extrudedText(FONT, 'Hg', new THREE.MeshBasicMaterial(), { height: 0.7 });
    expect(t.userData.text).toBe('Hg');
  });
});

describe('layoutText', () => {
  test('height is the cap height in world units', () => {
    const l = layoutText(FONT, 'H', { height: 7, anchor: 'baseline', align: 'left' });
    expect(l.scale).toBeCloseTo(0.01, 12);
    expect(l.capHeight).toBeCloseTo(7, 12);
    expect(l.glyphs[0].advance).toBeCloseTo(6, 12);
  });

  test('applies pair kerning, and can be told not to', () => {
    const kerned = layoutText(FONT, 'AV', { height: 0.7, align: 'left', anchor: 'baseline' });
    const plain = layoutText(FONT, 'AV', { height: 0.7, align: 'left', anchor: 'baseline', kerning: false });
    expect(kerned.glyphs[1].x).toBeCloseTo(0.5, 12);
    expect(plain.glyphs[1].x).toBeCloseTo(0.6, 12);
    expect(kerned.width).toBeCloseTo(1.1, 12);
  });

  test('tracking is in em and not added after the last glyph', () => {
    const l = layoutText(FONT, 'HH', { height: 0.7, tracking: 0.1, align: 'left', anchor: 'baseline' });
    expect(l.glyphs[1].x).toBeCloseTo(0.6 + 0.1, 12);
    expect(l.width).toBeCloseTo(1.3, 12);
  });

  test('centres lines and anchors on the middle of the cap height', () => {
    const l = layoutText(FONT, 'HH', { height: 1 });
    const w = l.width;
    expect(l.glyphs[0].x).toBeCloseTo(-w / 2, 12);
    expect(l.glyphs[0].y).toBeCloseTo(-0.5, 12);
    const two = layoutText(FONT, 'H\nH', { height: 1, lineHeight: 1.2 });
    // Pitch is 1.2 em = 1.2 * (1000 * 1/700) world units; the block's centre sits at 0.
    const pitch = 1.2 * (1000 / 700);
    expect(two.lines).toBe(2);
    expect(two.glyphs[0].y - two.glyphs[1].y).toBeCloseTo(pitch, 9);
    const top = two.glyphs[0].y + 1;
    const bottom = two.glyphs[1].y;
    expect((top + bottom) / 2).toBeCloseTo(0, 9);
  });

  test('right alignment ends every line at x = 0', () => {
    const l = layoutText(FONT, 'H\nHH', { height: 0.7, align: 'right', anchor: 'baseline' });
    for (const line of [0, 1]) {
      const last = l.glyphs.filter((g) => g.line === line).at(-1)!;
      expect(last.x + last.advance).toBeCloseTo(0, 12);
    }
  });

  test('refuses a character the typeface lacks only when there is no fallback', () => {
    const noFallback: TypefaceData = { ...FONT, glyphs: { H: FONT.glyphs.H } };
    expect(() => layoutText(noFallback, 'Hx')).toThrow(/not in the typeface/);
    expect(layoutText(FONT, 'x').glyphs[0].advance).toBeGreaterThan(0);
  });
});

describe('glyphShapes', () => {
  test('a ring becomes one shape with one hole', () => {
    const shapes = glyphShapes(FONT, 'O', 0.001);
    expect(shapes.length).toBe(1);
    expect(shapes[0].holes.length).toBe(1);
  });

  test('quadratic commands are endpoint first, then the control point', () => {
    const [shape] = glyphShapes(FONT, 'q', 1);
    const curve = shape.curves.find((c) => c instanceof THREE.QuadraticBezierCurve) as THREE.QuadraticBezierCurve;
    expect(curve.v1.x).toBe(250);
    expect(curve.v1.y).toBe(500);
    expect(curve.v2.x).toBe(500);
    expect(curve.v2.y).toBe(0);
  });

  test('a space has no outline', () => {
    expect(glyphShapes(FONT, ' ', 1)).toEqual([]);
  });
});

describe('extrudedText', () => {
  const mat = new THREE.MeshStandardMaterial();
  const edge = new THREE.MeshStandardMaterial();

  test('one mesh per visible glyph, homes on the layout, pivots on the ink centre', () => {
    const t = extrudedText(FONT, 'H OH', [mat, edge], { height: 0.7, align: 'left', anchor: 'baseline' });
    expect(t.userData.glyphs.length).toBe(3);
    expect(t.children.length).toBe(3);
    const [h0, o, h1] = t.userData.glyphs;
    expect(h0.userData.char).toBe('H');
    expect(o.userData.index).toBe(2);
    expect(h1.userData.order).toBe(2);
    // H's ink runs 0.05..0.55, so its pivot is at 0.3 on the baseline.
    expect((h0.userData.home as THREE.Vector3).x).toBeCloseTo(0.3, 9);
    expect(h0.position.y).toBeCloseTo(0, 9);
    // Repeated letters share one geometry.
    expect(h1.geometry).toBe(h0.geometry);
  });

  test('the bevel eats inward: the ink width is the font drawing, depth is centred', () => {
    const t = extrudedText(FONT, 'H', mat, { height: 0.7, depth: 0.2, bevelThickness: 0.03, bevelSize: 0.02 });
    const g = t.userData.glyphs[0].geometry;
    const bb = g.boundingBox!;
    expect(bb.max.x - bb.min.x).toBeCloseTo(0.5, 6);
    expect(bb.max.y - bb.min.y).toBeCloseTo(0.7, 6);
    const depth = 0.2 * 0.7 + 2 * 0.03 * 0.7;
    expect(bb.max.z - bb.min.z).toBeCloseTo(depth, 6);
    expect(bb.max.z + bb.min.z).toBeCloseTo(0, 6);
    expect(t.userData.depth).toBeCloseTo(depth, 9);
  });

  test('faces and sides are separate material groups, with unit normals', () => {
    const t = extrudedText(FONT, 'O', [mat, edge], { height: 1 });
    const g = t.userData.glyphs[0].geometry;
    const groups = new Set(g.groups.map((gr) => gr.materialIndex));
    expect(groups).toEqual(new Set([0, 1]));
    const n = g.getAttribute('normal');
    for (let i = 0; i < n.count; i += 37) {
      expect(Math.hypot(n.getX(i), n.getY(i), n.getZ(i))).toBeCloseTo(1, 4);
    }
  });

  test('the front face points at +z', () => {
    const t = extrudedText(FONT, 'H', mat, { height: 1, bevelThickness: 0 });
    const g = t.userData.glyphs[0].geometry;
    const pos = g.getAttribute('position');
    const nor = g.getAttribute('normal');
    const front = (g.boundingBox as THREE.Box3).max.z;
    let found = false;
    for (let i = 0; i < pos.count; i++) {
      if (Math.abs(pos.getZ(i) - front) < 1e-9 && Math.abs(nor.getZ(i)) > 0.99) {
        expect(nor.getZ(i)).toBeGreaterThan(0);
        found = true;
      }
    }
    expect(found).toBe(true);
  });
});

// The converter, end to end, against the real font when the flagship assets are on disk.
const INTER = join(import.meta.dir, '../examples/flagship-v5/assets/fonts/Inter.ttf');
const python = spawnSync('python', ['-c', 'import fontTools'], { encoding: 'utf8' });
describe.skipIf(!existsSync(INTER) || python.status !== 0)('tools/typeface.py', () => {
  test('instances Inter, keeps its outlines and kerning, and lays out', () => {
    const out = join(mkdtempSync(join(tmpdir(), 'typeface-')), 'inter.json');
    const run = spawnSync('python', ['-I', join(import.meta.dir, '../tools/typeface.py'), INTER, out, '--wght', '680', '--chars', 'AVTokinema '], {
      encoding: 'utf8',
    });
    expect(run.status).toBe(0);
    const font = JSON.parse(readFileSync(out, 'utf8')) as TypefaceData;
    expect(font.resolution).toBe(2048);
    expect(Object.keys(font.glyphs).sort().join('')).toBe(' AVTaeikmno'.split('').sort().join(''));
    expect(font.kern?.AV).toBeLessThan(0);
    expect(font.kern?.To).toBeLessThan(0);
    // Vertical ink bounds are recorded: the cap of T reaches its cap height, k starts at the baseline.
    expect(font.glyphs.T!.y_max).toBeGreaterThan(1400);
    expect(font.glyphs.k!.y_min).toBeCloseTo(0, 0);
    const t = extrudedText(font, 'kinema', new THREE.MeshStandardMaterial(), { height: 1 });
    expect(t.userData.glyphs.length).toBe(6);
    // Overlaps removed: every glyph triangulates to a closed, non-empty mesh.
    for (const m of t.userData.glyphs) expect(m.geometry.getAttribute('position').count).toBeGreaterThan(30);
  }, 30000);
});
