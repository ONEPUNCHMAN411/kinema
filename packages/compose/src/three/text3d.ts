/**
 * Extruded, bevelled 3D type for compositions.
 *
 * three.js can extrude type, but its stock path has three gaps for film work: it ignores kerning,
 * it builds one rigid block per string (no per-letter animation), and its normals are faceted, so a
 * polished bevel shows bands. This module lays a string out itself and builds one mesh per glyph:
 *
 *   - Layout. Advances from the typeface, pair kerning from its `kern` table (written by
 *     tools/typeface.py from the font's GPOS), tracking in em, alignment per line, and an anchor on
 *     the cap height's centre so a title sits where it is placed.
 *   - Size. `height` is the cap height in world units (metres): "letters 6 m tall" means 6.
 *   - Geometry. Each glyph is extruded with a bevel that eats inward (bevelOffset = -bevelSize), so
 *     the outline keeps the font's drawing and kerned letters never collide, then given creased
 *     normals: smooth across the bevel, sharp at the face edge. Material group 0 is the faces, group
 *     1 the sides and bevel (so a metal face can carry a different edge material).
 *   - Animation. Every glyph is its own mesh with its pivot at the bottom-centre of the glyph on the
 *     baseline and its resting place in `userData.home`, so a kinetic-type entrance (a flip up, a
 *     rise, a stagger) is a transform per glyph.
 *
 * Pure geometry: no DOM, no renderer, deterministic.
 */

import * as THREE from 'three';
import { toCreasedNormals } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

export interface TypefaceGlyph {
  /** Horizontal advance in font units. */
  ha: number;
  /** Outline: `m x y`, `l x y`, `q x y cx cy`, `b x y c1x c1y c2x c2y` (three.js typeface format). */
  o?: string;
  x_min?: number;
  x_max?: number;
  /** Vertical ink extents in font units (y up, baseline 0); descenders go below 0. */
  y_min?: number;
  y_max?: number;
}

export interface TypefaceData {
  glyphs: Record<string, TypefaceGlyph>;
  /** Pair kerning: "<left><right>" -> advance adjustment in font units. */
  kern?: Record<string, number>;
  resolution: number;
  ascender: number;
  descender: number;
  capHeight?: number;
  xHeight?: number;
  familyName?: string;
  boundingBox?: { xMin: number; yMin: number; xMax: number; yMax: number };
  underlineThickness?: number;
  /**
   * Present when the typeface was made by `kin shape-text` (complex scripts: Devanagari, Tamil,
   * Arabic, ligatures): `text` spells the shaped line in the typeface's private-use glyph keys, so
   * `extrudedText(font, font.shaped.text, ...)` draws it; `source` is the original text.
   */
  shaped?: { text: string; source: string; clusters?: Array<{ glyph: string; text: string }>; shaper?: string };
}

export interface TextLayoutOptions {
  /** Cap height in world units. Default 1. */
  height?: number;
  /** Extra space between letters, in em (display type tightens: -0.02). Default 0. */
  tracking?: number;
  /** Apply the typeface's pair kerning. Default true. */
  kerning?: boolean;
  /** Line alignment. Default 'center'. */
  align?: 'left' | 'center' | 'right';
  /** Line pitch as a multiple of the em. Default 1.15. */
  lineHeight?: number;
  /**
   * Vertical anchor. 'baseline': the first line's baseline sits at y = 0. 'center': the centre of the
   * block's cap height. 'ink-bottom': the lowest ink of the block (descenders included) sits at y = 0,
   * the anchor to use when type rests on a surface (a 'baseline' word on a plinth buries its g, p and y).
   * Default 'center'.
   */
  anchor?: 'baseline' | 'center' | 'ink-bottom';
}

export interface LaidGlyph {
  char: string;
  /** Index of the glyph in the string (spaces included), and of its line. */
  index: number;
  line: number;
  /** The glyph's left edge on its baseline, after kerning, tracking, alignment and anchor. */
  x: number;
  y: number;
  /** Advance in world units (before tracking). */
  advance: number;
  /** Ink extents relative to x. */
  inkMin: number;
  inkMax: number;
  /** Vertical ink extents relative to y (the glyph's baseline): a descender gives a negative inkBottom. */
  inkBottom: number;
  inkTop: number;
}

export interface TextLayout {
  glyphs: LaidGlyph[];
  /** Widest line, from the first glyph's left edge to the last glyph's advance. */
  width: number;
  /** World units per font unit. */
  scale: number;
  capHeight: number;
  lines: number;
  /** Lowest and highest ink of the whole block, in the layout's own coordinates (after the anchor). */
  inkBottom: number;
  inkTop: number;
}

function capUnits(font: TypefaceData): number {
  if (font.capHeight !== undefined && font.capHeight > 0) return font.capHeight;
  const h = font.glyphs.H;
  if (h?.o !== undefined) {
    let max = 0;
    const t = h.o.split(' ');
    for (let i = 0; i < t.length; ) {
      const n = ({ m: 2, l: 2, q: 4, b: 6 } as Record<string, number>)[t[i]] ?? 0;
      for (let k = 0; k < n; k += 2) max = Math.max(max, Number(t[i + 2 + k]));
      i += 1 + n;
    }
    if (max > 0) return max;
  }
  return font.resolution * 0.7;
}

const OUTLINE_ARGS: Record<string, number> = { m: 2, l: 2, q: 4, b: 6 };
const inkYCache = new WeakMap<TypefaceGlyph, { min: number; max: number }>();

/**
 * A glyph's vertical ink extents in font units: its y_min/y_max when the typeface records them,
 * otherwise read from the outline (older typeface files carry only x_min/x_max).
 */
export function glyphInkY(g: TypefaceGlyph): { min: number; max: number } {
  if (g.y_min !== undefined && g.y_max !== undefined) return { min: g.y_min, max: g.y_max };
  const hit = inkYCache.get(g);
  if (hit) return hit;
  let min = Infinity;
  let max = -Infinity;
  if (g.o !== undefined) {
    const t = g.o.trim().split(/\s+/);
    for (let i = 0; i < t.length; ) {
      const n = OUTLINE_ARGS[t[i]!] ?? 0;
      if (n === 0) {
        i += 1;
        continue;
      }
      for (let k = 1; k < n; k += 2) {
        const y = Number(t[i + 1 + k]);
        if (Number.isFinite(y)) {
          min = Math.min(min, y);
          max = Math.max(max, y);
        }
      }
      i += 1 + n;
    }
  }
  const out = Number.isFinite(min) ? { min, max } : { min: 0, max: 0 };
  inkYCache.set(g, out);
  return out;
}

/** Lay a string out: kerned, tracked, aligned and anchored. Newlines break lines. */
export function layoutText(font: TypefaceData, text: string, options: TextLayoutOptions = {}): TextLayout {
  const cap = capUnits(font);
  const height = options.height ?? 1;
  const scale = height / cap;
  const em = font.resolution * scale;
  const tracking = (options.tracking ?? 0) * em;
  const kerning = options.kerning ?? true;
  const align = options.align ?? 'center';
  const pitch = (options.lineHeight ?? 1.15) * em;
  const chars = Array.from(text);

  const out: LaidGlyph[] = [];
  const lineWidths: number[] = [];
  let line = 0;
  let x = 0;
  let prev: string | undefined;
  let lineStart = 0;
  const closeLine = () => {
    // The tracking after the last glyph is not part of the line.
    const last = out.length > lineStart ? out[out.length - 1] : undefined;
    lineWidths.push(last === undefined ? 0 : last.x + last.advance);
  };
  chars.forEach((char, index) => {
    if (char === '\n') {
      closeLine();
      line += 1;
      x = 0;
      prev = undefined;
      lineStart = out.length;
      return;
    }
    const g = font.glyphs[char] ?? font.glyphs['?'];
    if (g === undefined) throw new Error(`layoutText: "${char}" is not in the typeface ${font.familyName ?? ''}`.trim());
    if (prev !== undefined) {
      if (kerning) x += (font.kern?.[prev + char] ?? 0) * scale;
      x += tracking;
    }
    out.push({
      char,
      index,
      line,
      x,
      y: -line * pitch,
      advance: g.ha * scale,
      inkMin: (g.x_min ?? 0) * scale,
      inkMax: (g.x_max ?? g.ha) * scale,
      inkBottom: glyphInkY(g).min * scale,
      inkTop: glyphInkY(g).max * scale,
    });
    x += g.ha * scale;
    prev = char;
  });
  closeLine();

  const width = Math.max(0, ...lineWidths);
  const lines = line + 1;
  const anchor = options.anchor ?? 'center';
  // Lowest ink before anchoring (spaces carry none and are skipped).
  let lowest = Infinity;
  for (const g of out) if (g.inkTop > g.inkBottom) lowest = Math.min(lowest, g.y + g.inkBottom);
  if (!Number.isFinite(lowest)) lowest = 0;
  const dy = anchor === 'center' ? -((cap * scale) / 2 - ((lines - 1) * pitch) / 2) : anchor === 'ink-bottom' ? -lowest : 0;
  let inkBottom = Infinity;
  let inkTop = -Infinity;
  for (const g of out) {
    const w = lineWidths[g.line];
    const dx = align === 'left' ? 0 : align === 'right' ? -w : -w / 2;
    g.x += dx;
    g.y += dy;
    if (g.inkTop > g.inkBottom) {
      inkBottom = Math.min(inkBottom, g.y + g.inkBottom);
      inkTop = Math.max(inkTop, g.y + g.inkTop);
    }
  }
  if (!Number.isFinite(inkBottom)) inkBottom = inkTop = 0;
  return { glyphs: out, width, scale, capHeight: cap * scale, lines, inkBottom, inkTop };
}

/** One glyph's outline as three.js Shapes, in world units, with its origin at the glyph's left edge on the baseline. */
export function glyphShapes(font: TypefaceData, char: string, scale: number): THREE.Shape[] {
  const g = font.glyphs[char] ?? font.glyphs['?'];
  if (g?.o === undefined || g.o.trim() === '') return [];
  const path = new THREE.ShapePath();
  const t = g.o.trim().split(/\s+/);
  const n = (i: number) => Number(t[i]) * scale;
  for (let i = 0; i < t.length; ) {
    switch (t[i]) {
      case 'm':
        path.moveTo(n(i + 1), n(i + 2));
        i += 3;
        break;
      case 'l':
        path.lineTo(n(i + 1), n(i + 2));
        i += 3;
        break;
      case 'q':
        path.quadraticCurveTo(n(i + 3), n(i + 4), n(i + 1), n(i + 2));
        i += 5;
        break;
      case 'b':
        path.bezierCurveTo(n(i + 3), n(i + 4), n(i + 5), n(i + 6), n(i + 1), n(i + 2));
        i += 7;
        break;
      default:
        throw new Error(`glyphShapes: unknown outline command "${t[i]}" in "${char}"`);
    }
  }
  // TrueType outers run clockwise in a y-up system, which is what toShapes(false) expects.
  return path.toShapes(false);
}

export interface ExtrudedTextOptions extends TextLayoutOptions {
  /** Extrusion depth (without the bevel), as a fraction of the cap height. Default 0.22. */
  depth?: number;
  /** Bevel depth and width as fractions of the cap height. Defaults 0.035 and 0.022; 0 turns the bevel off. */
  bevelThickness?: number;
  bevelSize?: number;
  /** Bevel segments: 5 reads as a rounded edge under a polished material. Default 5. */
  bevelSegments?: number;
  /** Segments per curve in the outline. Default 10. */
  curveSegments?: number;
  /** Normals smooth across edges sharper than this angle (radians). Default 35 degrees. */
  creaseAngle?: number;
}

export interface ExtrudedText extends THREE.Group {
  userData: {
    /** The string, so checks can name the word (TYPE-INK-HIDDEN). */
    text: string;
    layout: TextLayout;
    /** One mesh per visible glyph, in reading order. */
    glyphs: THREE.Mesh[];
    /** World-unit depth of the whole block including the bevel. */
    depth: number;
  };
}

/**
 * Build a string as extruded, bevelled glyph meshes in a Group. `material` may be one material or
 * [faces, sides]; group 0 is the front and back faces, group 1 the extrusion walls and the bevel.
 *
 * Each glyph mesh sits at `userData.home` (its pivot: the ink's horizontal centre on the baseline,
 * at the block's mid depth) with `userData.char`, `userData.index` and `userData.order` (its place
 * among visible glyphs), so per-letter motion is a transform away from home.
 */
export function extrudedText(
  font: TypefaceData,
  text: string,
  material: THREE.Material | [THREE.Material, THREE.Material],
  options: ExtrudedTextOptions = {},
): ExtrudedText {
  const layout = layoutText(font, text, options);
  const cap = layout.capHeight;
  const depth = (options.depth ?? 0.22) * cap;
  const bevelT = (options.bevelThickness ?? 0.035) * cap;
  const bevelS = (options.bevelSize ?? 0.022) * cap;
  const bevel = bevelT > 0 && bevelS > 0;
  const crease = options.creaseAngle ?? (35 * Math.PI) / 180;
  const cache = new Map<string, { geometry: THREE.BufferGeometry; centre: number } | null>();
  const group = new THREE.Group() as ExtrudedText;
  const meshes: THREE.Mesh[] = [];

  for (const g of layout.glyphs) {
    let entry = cache.get(g.char);
    if (entry === undefined) {
      const shapes = glyphShapes(font, g.char, layout.scale);
      if (shapes.length === 0) {
        entry = null;
      } else {
        let geometry: THREE.BufferGeometry = new THREE.ExtrudeGeometry(shapes, {
          depth,
          bevelEnabled: bevel,
          bevelThickness: bevelT,
          bevelSize: bevelS,
          bevelOffset: bevel ? -bevelS : 0,
          bevelSegments: options.bevelSegments ?? 5,
          curveSegments: options.curveSegments ?? 10,
        });
        geometry = toCreasedNormals(geometry, crease);
        const centre = (g.inkMin + g.inkMax) / 2;
        // Pivot at the ink's centre on the baseline, at mid depth.
        geometry.translate(-centre, 0, -depth / 2);
        geometry.computeBoundingBox();
        geometry.computeBoundingSphere();
        entry = { geometry, centre };
      }
      cache.set(g.char, entry);
    }
    if (entry === null) continue;
    const mesh = new THREE.Mesh(entry.geometry, material as THREE.Material | THREE.Material[]);
    const home = new THREE.Vector3(g.x + entry.centre, g.y, 0);
    mesh.position.copy(home);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    mesh.userData = { char: g.char, index: g.index, order: meshes.length, home };
    meshes.push(mesh);
    group.add(mesh);
  }
  group.userData = { text, layout, glyphs: meshes, depth: depth + 2 * (bevel ? bevelT : 0) };
  return group;
}
