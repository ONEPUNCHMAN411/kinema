/**
 * v5 look: "graphite and ember".
 *
 * One world, one camera, one continuous take: a dark graphite studio that falls off into black, a warm
 * key from the upper left, a cool rim from behind, frosted glass and brushed metal. One accent hue —
 * ember — and it has one job: it is the light of an op travelling through the film. Text is a warm
 * off-white; secondary text is the same hue at lower lightness. Inter for words, JetBrains Mono for
 * the document and the CLI (data, so a utility face is right for them).
 *
 * Motion follows the corpus (kin moves curves): the bell cubic-bezier(0.333, 0, 0.667, 1) for moves,
 * long drifts for the camera, and nothing linear. The camera is a time-knotted Catmull-Rom (Barry-
 * Goldman), so its velocity is continuous through every key: no key is ever a stop.
 */

import * as THREE from 'three';
import { cubicBezier } from '../../src/index.ts';
import { MONO, SANS } from './fonts.ts';

export const FPS = 60;
export const WIDTH = 1920;
export const HEIGHT = 1080;

export const COLOR = {
  ground: '#060a12',
  /** The far floor and the fog meet here: a deep blue horizon instead of black. */
  horizon: '#08121f',
  zenith: '#03050a',
  floor: 0x070c15,
  cyan: '#5EC8FF',
  indigo: '#2B3A8F',
  ink: '#EEEBE5',
  muted: '#8E8A84',
  dim: '#55524D',
  ember: '#FF8A3D',
  emberHot: new THREE.Color(1.0, 0.5, 0.18),
  keyLight: 0xffd9b0,
  /** The sun: a slightly warm white. */
  sun: 0xfff3e6,
  rimLight: 0x8cc4ff,
};

/** Corpus curves (assets/curves.json): bell for moves, settle, long drift. */
export const bell = cubicBezier(0.333, 0, 0.667, 1);
export const settle = cubicBezier(0.333, 0.722, 0.667, 1.0);
export const drift = cubicBezier(0.333, -0.217, 0.667, 1);
export const easeOut = cubicBezier(0.167, 0.0, 0.0, 1.0);
export const easeIn = cubicBezier(0.6, 0.0, 0.833, 0.6);
/** A long, soft ease-out with no overshoot: arrivals that glide in rather than bounce. */
export const glide = cubicBezier(0.22, 0.61, 0.36, 1);

export const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;
/** 0..1 progress of `t` (seconds) through [a, a + d], unshaped. */
export const prog = (t: number, a: number, d: number) => clamp01((t - a) / d);
/** Bell-eased progress. */
export const move = (t: number, a: number, d: number) => bell(prog(t, a, d));
export const smooth = (e0: number, e1: number, x: number) => {
  const t = clamp01((x - e0) / (e1 - e0));
  return t * t * (3 - 2 * t);
};

// ---------------------------------------------------------------------------------------------
// Time-knotted Catmull-Rom (Barry-Goldman): C1 through every key, keys at arbitrary times.

export interface Key<T> {
  t: number;
  v: T;
}

function bg(p0: number, p1: number, p2: number, p3: number, t0: number, t1: number, t2: number, t3: number, t: number): number {
  const a1 = ((t1 - t) / (t1 - t0)) * p0 + ((t - t0) / (t1 - t0)) * p1;
  const a2 = ((t2 - t) / (t2 - t1)) * p1 + ((t - t1) / (t2 - t1)) * p2;
  const a3 = ((t3 - t) / (t3 - t2)) * p2 + ((t - t2) / (t3 - t2)) * p3;
  const b1 = ((t2 - t) / (t2 - t0)) * a1 + ((t - t0) / (t2 - t0)) * a2;
  const b2 = ((t3 - t) / (t3 - t1)) * a2 + ((t - t1) / (t3 - t1)) * a3;
  return ((t2 - t) / (t2 - t1)) * b1 + ((t - t1) / (t2 - t1)) * b2;
}

export function spline(keys: Key<number[]>[], t: number): number[] {
  const n = keys.length;
  if (t <= keys[0].t) return keys[0].v.slice();
  if (t >= keys[n - 1].t) return keys[n - 1].v.slice();
  let i = 0;
  while (i < n - 2 && t > keys[i + 1].t) i++;
  const k1 = keys[i];
  const k2 = keys[i + 1];
  const k0 = i > 0 ? keys[i - 1] : { t: 2 * k1.t - k2.t, v: k1.v.map((x, j) => 2 * x - k2.v[j]) };
  const k3 = i + 2 < n ? keys[i + 2] : { t: 2 * k2.t - k1.t, v: k2.v.map((x, j) => 2 * x - k1.v[j]) };
  return k1.v.map((_, j) => bg(k0.v[j], k1.v[j], k2.v[j], k3.v[j], k0.t, k1.t, k2.t, k3.t, t));
}

// ---------------------------------------------------------------------------------------------
// Type as textures (so it lives in the world, takes the light, the blur and the focus).

export interface TextSpec {
  lines: { text: string; font: string; color: string; tracking?: number; dy?: number }[];
  width: number;
  height: number;
  align?: 'left' | 'center';
  padX?: number;
  /** Fill colour painted after the clear; omit for a transparent canvas. */
  background?: string;
}

export function drawText(g: CanvasRenderingContext2D, spec: TextSpec): void {
  g.clearRect(0, 0, spec.width, spec.height);
  if (spec.background !== undefined) {
    g.fillStyle = spec.background;
    g.fillRect(0, 0, spec.width, spec.height);
  }
  g.textBaseline = 'alphabetic';
  let y = 0;
  for (const line of spec.lines) {
    y += line.dy ?? 0;
    g.font = line.font;
    g.fillStyle = line.color;
    const tracking = line.tracking ?? 0;
    // Canvas letterSpacing (Chrome) keeps kerning; tracking is in px.
    (g as unknown as { letterSpacing: string }).letterSpacing = `${tracking}px`;
    const w = g.measureText(line.text).width;
    const x = spec.align === 'center' ? (spec.width - w) / 2 : (spec.padX ?? 0);
    g.fillText(line.text, x, y);
  }
}

export function textTexture(spec: TextSpec): { texture: THREE.CanvasTexture; canvas: HTMLCanvasElement; g: CanvasRenderingContext2D } {
  const canvas = document.createElement('canvas');
  canvas.width = spec.width;
  canvas.height = spec.height;
  const g = canvas.getContext('2d')!;
  drawText(g, spec);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 16;
  texture.generateMipmaps = true;
  texture.minFilter = THREE.LinearMipmapLinearFilter;
  return { texture, canvas, g };
}

export const font = {
  display: (px: number, w = 600) => `${w} ${px}px ${SANS}`,
  mono: (px: number, w = 400) => `${w} ${px}px ${MONO}`,
};

/** A plane carrying a texture, sized in world units by width; height follows the canvas aspect. */
export function textPlane(spec: TextSpec, worldWidth: number, opts: { emissive?: number } = {}): THREE.Mesh {
  const { texture } = textTexture(spec);
  const h = (worldWidth * spec.height) / spec.width;
  const mat = new THREE.MeshBasicMaterial({ map: texture, transparent: true, depthWrite: false, toneMapped: false });
  if (opts.emissive !== undefined) mat.color.setScalar(opts.emissive);
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(worldWidth, h), mat);
  mesh.renderOrder = 10;
  return mesh;
}
