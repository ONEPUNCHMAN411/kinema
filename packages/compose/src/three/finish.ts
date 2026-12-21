/**
 * `finish`: the finishing stage both renderers end in (Workstream B, plus P10 film emulation, P11
 * lens flares and the S1/S3/S4 camera items). It takes the averaged linear-HDR frame and does, in
 * order:
 *
 *   1. glow: a dual-filter mip pyramid with a weight per level (equal weights = the old bloom;
 *      a falloff < 1 gives the long, soft "deep glow" tail), tinted
 *   2. halation: the wide glow levels again, red-orange, as film emulsion scatters light
 *   3. god rays: radial blur of the bright pass toward up to four lights on screen
 *   4. lens flares: ghosts along the optical axis, a soft source glow and an optional streak
 *   5. white balance (Kelvin + tint), local exposure (compress the blurred log-luminance base
 *      only), exposure and flashes in EV, lift
 *   6. tone curve: ACES fitted (default) or Kinema's own log sigmoid ("filmic")
 *   7. grade: saturation, split-tone, lift/gamma/gain, contrast around mid grey
 *   8. sRGB, an optional 3D LUT (`.cube`), vignette, grain sized by film gauge
 *
 * Shake, roll and gate weave move the image with a small overscan so edges never show. Everything
 * is a pure function of the settings and the frame number: two renders of a frame are identical.
 * With every new setting at its default the output equals the previous CineCanvas post chain.
 */
import { ACES2_GLSL, ACES2_HUES, ACES2_TABLE } from './aces2View.ts';
import * as THREE from 'three';

// ---------------------------------------------------------------------------------------------
// Settings

export interface FinishLight {
  /** Position on screen in UV (0-1, origin bottom-left). Use `lightOnScreen`. */
  uv: [number, number];
  /** Linear colour of the light. */
  color: [number, number, number];
  /** Strength multiplier. */
  intensity: number;
  /** 0 hidden (behind something or off screen) to 1 fully visible. */
  visibility: number;
}

export interface FinishSettings {
  exposure: number;
  /** Extra exposure in stops: flashes, eye adaptation (S3). 0 = none. */
  ev: number;
  /** The colour temperature that should look neutral, in Kelvin (S4). 6500 = no change. */
  whiteBalance: number;
  /** Green (-) to magenta (+) correction, -1..1. */
  tint: number;
  bloomStrength: number;
  bloomThreshold: number;
  /** Weight of each successively wider glow level: 1 = equal (classic bloom), 0.6-0.8 = deep glow. */
  glowFalloff: number;
  glowTint: [number, number, number];
  /** Film halation: red-orange glow around highlights. 0 = off; 0.05-0.2 is filmic. */
  halation: number;
  halationTint: [number, number, number];
  vignette: number;
  grain: number;
  /** Grain size by gauge: 1 = 35 mm (fine), 2 = 16 mm, 4 = 8 mm. */
  grainSize: number;
  aberration: number;
  lift: number;
  saturation: number;
  split: number;
  /** 'aces' (default) or 'filmic' (Kinema's own log sigmoid: softer highlight roll-off). */
  /**
   * 'aces' (the older ACES fit), 'filmic', 'agx' (Kinema's own AgX-like curve: saturated highlights
   * roll to white), or 'aces2' (the film industry's current view: highlights dim and pale without
   * changing hue; mid grey sits lower, so expose about half a stop up).
   */
  toneCurve: 'aces' | 'filmic' | 'agx' | 'aces2';
  /** Contrast around mid grey after tone mapping. 1 = unchanged. */
  contrast: number;
  liftRGB: [number, number, number];
  gammaRGB: [number, number, number];
  gainRGB: [number, number, number];
  /** A 3D LUT applied in display space, and how much of it. */
  lut: CubeLut | null;
  lutStrength: number;
  /** Local exposure: 0 off, 1 flattens large-scale brightness differences completely (keep 0.2-0.5). */
  localExposure: number;
  /** Image shake in pixels at this frame (beat shake: `beatShake`). */
  shake: [number, number];
  /** Image roll in degrees. */
  roll: number;
  /** Gate weave amplitude in pixels (film's mechanical frame movement). 0 = off; 0.3-1 is subtle. */
  gateWeave: number;
  /** Film breath: frame-to-frame exposure flicker as a fraction (0.01-0.03). */
  breath: number;
  /** Lights for god rays and flares. At most four are used. */
  lights: FinishLight[];
  godRays: number;
  /** Ray length as a fraction of the distance to the light. */
  godRayLength: number;
  godRayDecay: number;
  flares: number;
  /** Horizontal streak through each light (widescreen-lens look). 0 = off. */
  flareStreak: number;
  /** Light wrap: the background's light bleeds over the subject's edges (needs a subject mask). 0 = off; 0.3-0.8. */
  lightWrap: number;
  /** Seed for weave and breath. */
  seed: number;
  /** Which glow level feeds halation: 1 (tight) to 5 (wide). Default 2. */
  halationLevel: number;
  /** Lens warp: + barrel (fisheye), - pinch, 0 off; about -0.6..0.6. */
  warp: number;
  /** Per-axis stretch of the warped image (1, 1 = none); one axis above 1 is a directional suck/stretch. */
  warpStretch: [number, number];
  /** Warp centre in frame UV (0.5, 0.5 = middle). */
  warpCenter: [number, number];
  /** Tile the frame: repeats across and down (1, 1 = off; 5, 1 = five across). */
  tile: [number, number];
  /** Tile offset in tiles (animate it to slide the repeats). */
  tilePhase: [number, number];
  /** Mirror alternate tiles so every seam is a fold, not a butt join. */
  tileMirror: boolean;
  /** Vignette in stops of edge darkening, applied in scene light before the tone curve. 0 = off (the
   * older single-amount vignette still works). Film emulators use about 0.3-1.5 stops. */
  vignetteStops: number;
  /** Where the darkening starts (0 = centre, 1 = corners) and how wide its ramp is. */
  vignetteMid: number;
  vignetteSoft: number;
  /** Anamorphic ratio: 1 = round; 2 = an oval twice as wide (anamorphic lenses). */
  vignetteRatio: number;
  /** Highlight shoulder: scene-linear level where compression starts (0 = off; 0.8-2 typical). */
  knee: number;
  /** Letterbox to this aspect ratio (2.39 for cinemascope); 0 = off. Bars are pure black. */
  letterbox: number;
  /** Glitch (P22) 0-1: block displacement, RGB split and horizontal smears, re-seeded per frame. 0 = off.
   * Taste rule: at most one glitch moment per minute (GLITCH-OVERUSE), used for tech beats only. */
  glitch: number;
  /** Glitch blocks across the frame (rows are wider than tall, like a corrupted stream). Default 24. */
  glitchBlocks: number;
  /** Ink mode (P20) 0-1: dark lines where brightness changes sharply, and tones posterised to `inkLevels`. */
  ink: number;
  inkLevels: number;
  /** Edge strength (in log-luminance steps) where ink lines start. Default 0.35. */
  inkThreshold: number;
  /** Halftone mode (P20) 0-1: ink dots on paper, dot cells `halftoneSize` pixels at 45 degrees. */
  halftone: number;
  halftoneSize: number;
}

export const FINISH_DEFAULTS: FinishSettings = {
  exposure: 1,
  ev: 0,
  whiteBalance: 6500,
  tint: 0,
  bloomStrength: 0.08,
  bloomThreshold: 1.0,
  glowFalloff: 1,
  glowTint: [1, 1, 1],
  halation: 0,
  halationTint: [1, 0.32, 0.12],
  vignette: 0.28,
  grain: 0.035,
  grainSize: 1,
  aberration: 0.0012,
  lift: 0,
  saturation: 1,
  split: 0,
  toneCurve: 'aces',
  halationLevel: 2,
  warp: 0,
  warpStretch: [1, 1],
  warpCenter: [0.5, 0.5],
  tile: [1, 1],
  tilePhase: [0, 0],
  tileMirror: true,
  vignetteStops: 0,
  vignetteMid: 0.35,
  vignetteSoft: 0.65,
  vignetteRatio: 1,
  knee: 0,
  letterbox: 0,
  glitch: 0,
  glitchBlocks: 24,
  ink: 0,
  inkLevels: 4,
  inkThreshold: 0.35,
  halftone: 0,
  halftoneSize: 6,
  contrast: 1,
  liftRGB: [0, 0, 0],
  gammaRGB: [1, 1, 1],
  gainRGB: [1, 1, 1],
  lut: null,
  lutStrength: 1,
  localExposure: 0,
  shake: [0, 0],
  roll: 0,
  gateWeave: 0,
  breath: 0,
  lights: [],
  godRays: 0,
  godRayLength: 0.6,
  godRayDecay: 0.965,
  flares: 0,
  flareStreak: 0,
  lightWrap: 0,
  seed: 1,
};

/** Named starting points. Numbers are design judgement, tuned by eye (see the `finishing` skill). */
export const FINISH_PRESETS: Record<string, Partial<FinishSettings>> = {
  neutral: {},
  'deep-glow': { bloomStrength: 0.16, glowFalloff: 0.72, halation: 0.06 },
  'film-35': { halation: 0.1, grain: 0.045, grainSize: 1, gateWeave: 0.35, breath: 0.012, toneCurve: 'filmic', vignette: 0.3 },
  'film-16': { halation: 0.14, grain: 0.07, grainSize: 2, gateWeave: 0.7, breath: 0.02, toneCurve: 'filmic', vignette: 0.36 },
  'night-neon': { bloomStrength: 0.14, glowFalloff: 0.75, halation: 0.08, whiteBalance: 5600, split: 0.6, saturation: 1.08, contrast: 1.05 },
  'devotional-warm': { bloomStrength: 0.18, glowFalloff: 0.7, halation: 0.12, whiteBalance: 7400, split: 0.8, gainRGB: [1.04, 1.0, 0.94], toneCurve: 'filmic' },
};

export function resolveFinish(...parts: Array<Partial<FinishSettings> | undefined>): FinishSettings {
  return Object.assign({}, FINISH_DEFAULTS, ...parts.filter(Boolean)) as FinishSettings;
}

// ---------------------------------------------------------------------------------------------
// CPU helpers (pure)

/** Linear RGB of a blackbody at `kelvin`, normalised to max 1 (Tanner Helland's fit of the Planck locus). */
/** CPU twin of the finishing stage's tile: the source UV shown at `uv`. */
export function tileUv(uv: [number, number], count: [number, number], phase: [number, number] = [0, 0], mirror = true): [number, number] {
  return [0, 1].map((k) => {
    const t = (uv[k]! - 0.5) * count[k]! + 0.5 + phase[k]!;
    if (!mirror) return t - Math.floor(t);
    const m = ((t % 2) + 2) % 2;
    return m < 1 ? m : 2 - m;
  }) as [number, number];
}

/** CPU twin of the lens warp: the source UV shown at `uv` (aspect = width / height). */
export function warpUv(uv: [number, number], k: number, aspect: number, stretch: [number, number] = [1, 1], center: [number, number] = [0.5, 0.5]): [number, number] {
  let qx = (uv[0] - center[0]) * aspect;
  let qy = uv[1] - center[1];
  const f = 1 + k * (qx * qx + qy * qy);
  qx = (qx * f) / stretch[0];
  qy = (qy * f) / stretch[1];
  return [qx / aspect + center[0], qy + center[1]];
}

/** CPU twin of the vignette in stops: the light factor at `uv`. */
export function vignetteStopsFactor(uv: [number, number], stops: number, mid = 0.35, soft = 0.65, ratio = 1): number {
  const qx = ((uv[0] - 0.5) * 2) / ratio;
  const qy = (uv[1] - 0.5) * 2;
  const r = Math.hypot(qx, qy) / Math.hypot(1 / ratio, 1);
  const x = Math.min(1, Math.max(0, (r - mid) / Math.max(1e-6, soft)));
  return 2 ** (-stops * x * x * (3 - 2 * x));
}

/** CPU twin of the highlight knee on a scene-linear luminance. */
export function kneeCompress(l: number, knee: number): number {
  if (knee <= 0 || l <= knee) return l;
  return knee + (l - knee) / (1 + (l - knee) / knee);
}

/** The picture area inside letterbox bars, in pixels, and its title-safe area (90%). */
export function letterboxRect(width: number, height: number, aspect: number): { x: number; y: number; w: number; h: number; safe: { x: number; y: number; w: number; h: number } } {
  const bar = aspect > 0 ? Math.max(0, (height - width / aspect) / 2) : 0;
  const h = height - 2 * bar;
  return { x: 0, y: bar, w: width, h, safe: { x: width * 0.05, y: bar + h * 0.05, w: width * 0.9, h: h * 0.9 } };
}

/**
 * A glitch burst for `post`: 0 before `at`, a hard on, a few flickering frames, off after `length`
 * seconds (default 0.35). Keep it to one moment a minute (GLITCH-OVERUSE).
 */
export function glitchBurst(t: number, at: number, amount = 0.8, length = 0.35): number {
  const dt = t - at;
  if (dt < 0 || dt > length) return 0;
  const flick = 0.55 + 0.45 * Math.sin(dt * 97.0) * Math.sin(dt * 41.0 + 1.3);
  return amount * flick * (1 - (dt / length) ** 3);
}

/** CPU twin of the 'agx' tone curve: scene-linear RGB in, display-linear RGB out. */
export function agxTone(rgb: [number, number, number], exposure = 1): [number, number, number] {
  const c = rgb.map((v) => Math.max(0, v * exposure)) as [number, number, number];
  const L = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  const inset = c.map((v) => L + (v - L) * 0.82);
  const y = inset.map((v) => {
    const t = Math.min(1, Math.max(0, (Math.log2(Math.max(v, 1e-9) / 0.18) + 12) / 16.5));
    const p = t ** 2.6, q = (1 - t) ** 2;
    return p / (p + 6.885 * q);
  });
  const m = 0.2126 * y[0]! + 0.7152 * y[1]! + 0.0722 * y[2]!;
  return y.map((v) => Math.min(1, Math.max(0, Math.min(1, Math.max(0, m + (v - m) * 1.12)) ** 2.2))) as [number, number, number];
}

export function kelvinToRgb(kelvin: number): [number, number, number] {
  const t = Math.min(40000, Math.max(1000, kelvin)) / 100;
  let r: number;
  let g: number;
  let b: number;
  if (t <= 66) {
    r = 255;
    g = 99.4708025861 * Math.log(t) - 161.1195681661;
    b = t <= 19 ? 0 : 138.5177312231 * Math.log(t - 10) - 305.0447927307;
  } else {
    r = 329.698727446 * Math.pow(t - 60, -0.1332047592);
    g = 288.1221695283 * Math.pow(t - 60, -0.0755148492);
    b = 255;
  }
  const lin = (v: number) => {
    const c = Math.min(255, Math.max(0, v)) / 255;
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  const out: [number, number, number] = [lin(r), lin(g), lin(b)];
  const m = Math.max(...out);
  return [out[0] / m, out[1] / m, out[2] / m];
}

/**
 * Channel gains that make light of `kelvin` look neutral, with a green-magenta `tint`, normalised to
 * keep luminance. 6500 K and tint 0 give exactly [1, 1, 1].
 */
export function whiteBalanceGains(kelvin: number, tint = 0): [number, number, number] {
  if (kelvin === 6500 && tint === 0) return [1, 1, 1];
  const ref = kelvinToRgb(6500);
  const src = kelvinToRgb(kelvin);
  const g: [number, number, number] = [ref[0] / src[0], (ref[1] / src[1]) * (1 - 0.25 * tint), ref[2] / src[2]];
  const lum = 0.2126 * g[0] + 0.7152 * g[1] + 0.0722 * g[2];
  return [g[0] / lum, g[1] / lum, g[2] / lum];
}

/** Smooth deterministic noise in [-1, 1] from a float position and a seed (sum of incommensurate sines). */
function smoothNoise(x: number, seed: number): number {
  const s = seed * 12.9898;
  return (Math.sin(x * 1.7 + s) * 0.5 + Math.sin(x * 2.9 + s * 1.3) * 0.3 + Math.sin(x * 5.3 + s * 0.7) * 0.2);
}

/** Gate weave offset in pixels at `frame`: mostly vertical, slow, like a film transport. */
export function gateWeaveOffset(frame: number, px: number, seed = 1): [number, number] {
  if (px === 0) return [0, 0];
  return [px * 0.4 * smoothNoise(frame * 0.31, seed + 3), px * smoothNoise(frame * 0.23, seed)];
}

/** Film breath: an exposure multiplier near 1 that flickers frame to frame. */
export function breathFactor(frame: number, amount: number, seed = 1): number {
  if (amount === 0) return 1;
  const h = Math.sin((frame + 1) * 78.233 + seed * 37.719) * 43758.5453;
  const n = (h - Math.floor(h)) * 2 - 1;
  return 1 + amount * (0.6 * n + 0.4 * smoothNoise(frame * 0.5, seed + 9));
}

/** Beat times in seconds from `kin audio hear` JSON: its onsets, or the pulse's beats when present. */
export function beatsFromHear(hear: unknown): number[] {
  const h = hear as { onsets?: unknown[]; pulse?: { downbeats?: number[] } };
  const out: number[] = [];
  for (const o of h.onsets ?? []) {
    if (typeof o === 'number') out.push(o);
    else if (o && typeof o === 'object') {
      const r = o as Record<string, unknown>;
      const t = r.t ?? r.time ?? r.s ?? r.at;
      if (typeof t === 'number') out.push(t);
    }
  }
  return out.sort((a, b) => a - b);
}

/** A 0-1 envelope that jumps at each beat and decays: max over beats of attack-then-exponential-decay. */
export function beatEnvelope(t: number, beats: number[], opts: { attack?: number; decay?: number } = {}): number {
  const attack = opts.attack ?? 0.012;
  const decay = opts.decay ?? 0.22;
  let v = 0;
  for (const b of beats) {
    const d = t - b;
    if (d < -attack || d > decay * 6) continue;
    const e = d < 0 ? 1 + d / attack : Math.exp(-d / decay);
    if (e > v) v = e;
  }
  return Math.max(0, Math.min(1, v));
}

/** Beat shake in pixels: a direction per beat (seeded), scaled by the envelope, with a quick wobble. */
export function beatShake(t: number, beats: number[], px: number, seed = 1, opts: { decay?: number } = {}): [number, number] {
  let best = -1;
  for (let i = 0; i < beats.length; i++) if (beats[i]! <= t) best = i;
  if (best < 0 || px === 0) return [0, 0];
  const env = beatEnvelope(t, [beats[best]!], { decay: opts.decay ?? 0.12 });
  const h = Math.sin((best + 1) * 12.9898 + seed * 78.233) * 43758.5453;
  const a = (h - Math.floor(h)) * Math.PI * 2;
  const wob = Math.cos((t - beats[best]!) * 2 * Math.PI * 14);
  return [Math.cos(a) * px * env * wob, Math.sin(a) * px * env * wob];
}

/** Where a world point lands on screen (UV, origin bottom-left) and whether it is in front of the camera and on screen. */
export function lightOnScreen(camera: THREE.Camera, world: THREE.Vector3 | [number, number, number]): { uv: [number, number]; onScreen: boolean } {
  const p = Array.isArray(world) ? new THREE.Vector3(...world) : world.clone();
  const view = p.clone().applyMatrix4(camera.matrixWorldInverse);
  const ndc = p.project(camera);
  const uv: [number, number] = [ndc.x * 0.5 + 0.5, ndc.y * 0.5 + 0.5];
  return { uv, onScreen: view.z < 0 && uv[0] >= -0.1 && uv[0] <= 1.1 && uv[1] >= -0.1 && uv[1] <= 1.1 };
}

// ---------------------------------------------------------------------------------------------
// 3D LUTs (.cube)

export interface CubeLut {
  size: number;
  /** RGB triples, red fastest, then green, then blue (the .cube order). */
  data: Float32Array;
  domainMin: [number, number, number];
  domainMax: [number, number, number];
}

/** Parse an Adobe/Resolve `.cube` 3D LUT. Throws on 1D LUTs or a wrong entry count. */
export function parseCubeLut(text: string): CubeLut {
  let size = 0;
  let domainMin: [number, number, number] = [0, 0, 0];
  let domainMax: [number, number, number] = [1, 1, 1];
  const values: number[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (line === '' || line.startsWith('#') || line.startsWith('TITLE')) continue;
    const parts = line.split(/\s+/);
    if (parts[0] === 'LUT_3D_SIZE') size = Number(parts[1]);
    else if (parts[0] === 'LUT_1D_SIZE') throw new Error('1D LUTs are not supported; export a 3D .cube');
    else if (parts[0] === 'DOMAIN_MIN') domainMin = [Number(parts[1]), Number(parts[2]), Number(parts[3])];
    else if (parts[0] === 'DOMAIN_MAX') domainMax = [Number(parts[1]), Number(parts[2]), Number(parts[3])];
    else if (/^[-+0-9.eE]/.test(parts[0]!)) values.push(Number(parts[0]), Number(parts[1]), Number(parts[2]));
  }
  if (!(size >= 2 && size <= 256)) throw new Error(`LUT_3D_SIZE ${size} is missing or out of range`);
  if (values.length !== size * size * size * 3) throw new Error(`expected ${size ** 3} entries, found ${values.length / 3}`);
  if (values.some((v) => !Number.isFinite(v))) throw new Error('the LUT has a non-numeric entry');
  return { size, data: Float32Array.from(values), domainMin, domainMax };
}

/** The identity LUT of a size (for tests and as a neutral stand-in). */
export function identityLut(size: number): CubeLut {
  const data = new Float32Array(size * size * size * 3);
  let i = 0;
  for (let b = 0; b < size; b++)
    for (let g = 0; g < size; g++)
      for (let r = 0; r < size; r++) {
        data[i++] = r / (size - 1);
        data[i++] = g / (size - 1);
        data[i++] = b / (size - 1);
      }
  return { size, data, domainMin: [0, 0, 0], domainMax: [1, 1, 1] };
}

/** Sample a LUT on the CPU (trilinear), the same way the shader does; for tests and tools. */
export function sampleLut(lut: CubeLut, rgb: [number, number, number]): [number, number, number] {
  const n = lut.size;
  const at = (r: number, g: number, b: number, c: number) => lut.data[((b * n + g) * n + r) * 3 + c]!;
  const f = rgb.map((v, k) => {
    const t = (v - lut.domainMin[k]!) / (lut.domainMax[k]! - lut.domainMin[k]!);
    return Math.min(1, Math.max(0, t)) * (n - 1);
  }) as [number, number, number];
  const i0 = f.map((v) => Math.floor(v)) as [number, number, number];
  const i1 = i0.map((v) => Math.min(n - 1, v + 1)) as [number, number, number];
  const w = f.map((v, k) => v - i0[k]!) as [number, number, number];
  const out: [number, number, number] = [0, 0, 0];
  for (let c = 0; c < 3; c++) {
    const c00 = at(i0[0], i0[1], i0[2], c) * (1 - w[0]) + at(i1[0], i0[1], i0[2], c) * w[0];
    const c10 = at(i0[0], i1[1], i0[2], c) * (1 - w[0]) + at(i1[0], i1[1], i0[2], c) * w[0];
    const c01 = at(i0[0], i0[1], i1[2], c) * (1 - w[0]) + at(i1[0], i0[1], i1[2], c) * w[0];
    const c11 = at(i0[0], i1[1], i1[2], c) * (1 - w[0]) + at(i1[0], i1[1], i1[2], c) * w[0];
    out[c] = (c00 * (1 - w[1]) + c10 * w[1]) * (1 - w[2]) + (c01 * (1 - w[1]) + c11 * w[1]) * w[2];
  }
  return out;
}

let aces2Tex: THREE.DataTexture | undefined;
/** The view's hue table as a texture. */
function aces2Texture(): THREE.DataTexture {
  if (aces2Tex === undefined) {
    aces2Tex = new THREE.DataTexture(ACES2_TABLE, ACES2_HUES, 1, THREE.RGBAFormat, THREE.FloatType);
    aces2Tex.minFilter = aces2Tex.magFilter = THREE.NearestFilter;
    aces2Tex.colorSpace = THREE.NoColorSpace;
    aces2Tex.needsUpdate = true;
  }
  return aces2Tex;
}

function lutTexture(lut: CubeLut): THREE.DataTexture {
  const n = lut.size;
  // Slices of blue side by side: width n*n (red within a slice, slice index = blue), height n (green).
  const data = new Float32Array(n * n * n * 4);
  for (let b = 0; b < n; b++)
    for (let g = 0; g < n; g++)
      for (let r = 0; r < n; r++) {
        const src = ((b * n + g) * n + r) * 3;
        const dst = (g * n * n + b * n + r) * 4;
        data[dst] = lut.data[src]!;
        data[dst + 1] = lut.data[src + 1]!;
        data[dst + 2] = lut.data[src + 2]!;
        data[dst + 3] = 1;
      }
  const tex = new THREE.DataTexture(data, n * n, n, THREE.RGBAFormat, THREE.FloatType);
  tex.minFilter = THREE.LinearFilter;
  tex.magFilter = THREE.LinearFilter;
  tex.wrapS = THREE.ClampToEdgeWrapping;
  tex.wrapT = THREE.ClampToEdgeWrapping;
  tex.colorSpace = THREE.NoColorSpace;
  tex.needsUpdate = true;
  return tex;
}

// ---------------------------------------------------------------------------------------------
// Shaders

const QUAD_VS = /* glsl */ `
varying vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }
`;

const PREFILTER_FS = /* glsl */ `
uniform sampler2D src;
uniform float count;
uniform float threshold;
uniform vec2 texel;
uniform vec3 wb;
varying vec2 vUv;
vec3 tap(vec2 o) { return texture2D(src, vUv + o * texel).rgb / count * wb; }
void main() {
  vec3 c = (tap(vec2(-1.0, -1.0)) + tap(vec2(1.0, -1.0)) + tap(vec2(-1.0, 1.0)) + tap(vec2(1.0, 1.0))) * 0.25;
  float l = max(c.r, max(c.g, c.b));
  float knee = threshold * 0.5;
  float soft = clamp(l - threshold + knee, 0.0, 2.0 * knee);
  soft = soft * soft / (4.0 * knee + 1e-4);
  float w = max(soft, l - threshold) / max(l, 1e-4);
  gl_FragColor = vec4(c * w, 1.0);
}
`;

const DOWN_FS = /* glsl */ `
uniform sampler2D src;
uniform vec2 texel;
varying vec2 vUv;
void main() {
  vec3 c = texture2D(src, vUv).rgb * 4.0;
  c += texture2D(src, vUv + vec2(-1.0, -1.0) * texel).rgb;
  c += texture2D(src, vUv + vec2( 1.0, -1.0) * texel).rgb;
  c += texture2D(src, vUv + vec2(-1.0,  1.0) * texel).rgb;
  c += texture2D(src, vUv + vec2( 1.0,  1.0) * texel).rgb;
  gl_FragColor = vec4(c / 8.0, 1.0);
}
`;

const UP_FS = /* glsl */ `
uniform sampler2D low;
uniform sampler2D cur;
uniform vec2 texel;
uniform float lowWeight;
varying vec2 vUv;
void main() {
  vec3 c = vec3(0.0);
  c += texture2D(low, vUv + vec2(-2.0, 0.0) * texel).rgb;
  c += texture2D(low, vUv + vec2( 2.0, 0.0) * texel).rgb;
  c += texture2D(low, vUv + vec2(0.0, -2.0) * texel).rgb;
  c += texture2D(low, vUv + vec2(0.0,  2.0) * texel).rgb;
  c += texture2D(low, vUv + vec2(-1.0, -1.0) * texel).rgb * 2.0;
  c += texture2D(low, vUv + vec2( 1.0, -1.0) * texel).rgb * 2.0;
  c += texture2D(low, vUv + vec2(-1.0,  1.0) * texel).rgb * 2.0;
  c += texture2D(low, vUv + vec2( 1.0,  1.0) * texel).rgb * 2.0;
  gl_FragColor = vec4(c / 12.0 * lowWeight + texture2D(cur, vUv).rgb, 1.0);
}
`;

const LUMA_FS = /* glsl */ `
uniform sampler2D src;
uniform float count;
varying vec2 vUv;
void main() {
  vec3 c = texture2D(src, vUv).rgb / count;
  gl_FragColor = vec4(log2(max(dot(c, vec3(0.2126, 0.7152, 0.0722)), 1e-6)), 0.0, 0.0, 1.0);
}
`;

const BLUR_FS = /* glsl */ `
uniform sampler2D src;
uniform vec2 dir;
varying vec2 vUv;
void main() {
  float w[5];
  w[0] = 0.227027; w[1] = 0.1945946; w[2] = 0.1216216; w[3] = 0.054054; w[4] = 0.016216;
  float c = texture2D(src, vUv).r * w[0];
  for (int i = 1; i < 5; i++) {
    c += texture2D(src, vUv + dir * float(i)).r * w[i];
    c += texture2D(src, vUv - dir * float(i)).r * w[i];
  }
  gl_FragColor = vec4(c, 0.0, 0.0, 1.0);
}
`;

const WRAP_PREP_FS = /* glsl */ `
uniform sampler2D src;
uniform sampler2D mask;
uniform float count;
varying vec2 vUv;
void main() {
  float bg = 1.0 - texture2D(mask, vUv).r;
  gl_FragColor = vec4(texture2D(src, vUv).rgb / count * bg, bg);
}
`;

const BLUR4_FS = /* glsl */ `
uniform sampler2D src;
uniform vec2 dir;
varying vec2 vUv;
void main() {
  float w[5];
  w[0] = 0.227027; w[1] = 0.1945946; w[2] = 0.1216216; w[3] = 0.054054; w[4] = 0.016216;
  vec4 c = texture2D(src, vUv) * w[0];
  for (int i = 1; i < 5; i++) {
    c += texture2D(src, vUv + dir * float(i)) * w[i];
    c += texture2D(src, vUv - dir * float(i)) * w[i];
  }
  gl_FragColor = c;
}
`;

const RAYS_FS = /* glsl */ `
uniform sampler2D bright;
uniform int nLights;
uniform vec4 lightPos[4];
uniform vec3 lightColor[4];
uniform float length_;
uniform float decay;
varying vec2 vUv;
void main() {
  vec3 sum = vec3(0.0);
  for (int k = 0; k < 4; k++) {
    if (k >= nLights) break;
    vec2 lp = lightPos[k].xy;
    float strength = lightPos[k].z * lightPos[k].w;
    if (strength <= 0.0) continue;
    vec2 delta = (vUv - lp) * length_ / 48.0;
    // A per-pixel start offset turns the 48 discrete steps into fine noise instead of visible bands.
    float jitter = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    vec2 coord = vUv - delta * jitter;
    float illum = 1.0;
    vec3 acc = vec3(0.0);
    for (int i = 0; i < 48; i++) {
      coord -= delta;
      acc += texture2D(bright, clamp(coord, 0.0, 1.0)).rgb * illum;
      illum *= decay;
    }
    sum += acc / 48.0 * lightColor[k] * strength;
  }
  gl_FragColor = vec4(sum, 1.0);
}
`;

const FINAL_FS = /* glsl */ `
uniform sampler2D accum;
uniform sampler2D bloom;
uniform sampler2D halo;
uniform sampler2D rays;
uniform sampler2D lumBase;
uniform sampler2D lut;
uniform sampler2D aces2Hues;
uniform sampler2D wrap;
uniform sampler2D subject;
uniform float lightWrap;
uniform float count;
uniform float exposure;
uniform float bloomStrength;
uniform vec3 glowTint;
uniform float halation;
uniform vec3 halationTint;
uniform float vignette;
uniform float grain;
uniform float grainSize;
uniform float aberration;
uniform float lift;
uniform float saturation;
uniform float split;
uniform float frame;
uniform vec2 resolution;
uniform vec3 wb;
uniform float localExposure;
uniform float raysOn;
uniform float curve;
uniform float gradeOn;
uniform float contrast;
uniform vec3 liftRGB;
uniform vec3 gammaRGB;
uniform vec3 gainRGB;
uniform float lutStrength;
uniform float lutSize;
uniform float xformOn;
uniform vec2 shift;
uniform float roll;
uniform float overscan;
uniform int nLights;
uniform vec4 lightPos[4];
uniform vec3 lightColor[4];
uniform float flares;
uniform float streak;
uniform float warpK;
uniform vec2 warpStretch;
uniform vec2 warpCenter;
uniform vec2 tileCount;
uniform vec2 tilePhase;
uniform float tileMirror;
uniform float vStops;
uniform float vMid;
uniform float vSoft;
uniform float vRatio;
uniform float knee;
uniform float letterbox;
uniform float glitch;
uniform float glitchBlocks;
uniform float ink;
uniform float inkLevels;
uniform float inkThreshold;
uniform float halftone;
uniform float halftoneSize;
varying vec2 vUv;

vec3 hdr(vec2 uv) {
  vec3 c = texture2D(accum, uv).rgb / count * wb + texture2D(bloom, uv).rgb * bloomStrength * glowTint;
  if (halation > 0.0) c += texture2D(halo, uv).rgb * halation * halationTint;
  return c;
}
vec3 rrtOdt(vec3 v) {
  vec3 a = v * (v + 0.0245786) - 0.000090537;
  vec3 b = v * (0.983729 * v + 0.4329510) + 0.238081;
  return a / b;
}
vec3 aces(vec3 color) {
  const mat3 inM = mat3(vec3(0.59719, 0.07600, 0.02840), vec3(0.35458, 0.90834, 0.13383), vec3(0.04823, 0.01566, 0.83777));
  const mat3 outM = mat3(vec3(1.60475, -0.10208, -0.00327), vec3(-0.53108, 1.10813, -0.07276), vec3(-0.07367, -0.00605, 1.07602));
  color *= exposure / 0.6;
  color = inM * color;
  color = rrtOdt(color);
  color = outM * color;
  return clamp(color, 0.0, 1.0);
}
// Kinema's own filmic curve: a sigmoid over -10..+6.5 stops around mid grey, then to display-linear.
vec3 filmic(vec3 color) {
  vec3 l = log2(max(color * exposure, vec3(1e-7)) / 0.18);
  vec3 t = clamp((l + 10.0) / 16.5, 0.0, 1.0);
  // c = 3.3 puts mid grey (t = 0.606) at 0.46 display-encoded, i.e. 0.18 display-linear.
  vec3 p = pow(t, vec3(2.4));
  vec3 q = pow(1.0 - t, vec3(2.4));
  vec3 y = p / (p + 3.3 * q);
  // Pull saturated highlights toward white, as film does.
  float m = max(y.r, max(y.g, y.b));
  y = mix(y, vec3(m), smoothstep(0.7, 1.0, m) * 0.35);
  return clamp(pow(y, vec3(2.2)), 0.0, 1.0);
}
// Kinema's AgX-like curve (own implementation; the AgX config's licence is unverified): inset towards
// luminance, log encoding around mid grey, a long-toe sigmoid calibrated so mid grey 0.18 stays 0.18
// on the display, then a little saturation back in the mid tones. Saturated highlights go to white
// instead of clipping to a pure hue.
${ACES2_GLSL}
const mat3 SRGB_TO_ACESCG = mat3(0.6130974024, 0.0701937225, 0.0206155929, 0.3395231462, 0.9163538791, 0.1095697729, 0.0473794514, 0.0134523985, 0.8698146342);
vec3 agxCurve(vec3 color) {
  vec3 c = max(color * exposure, vec3(0.0));
  float L = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(L), c, 0.82);
  vec3 t = clamp((log2(max(c, vec3(1e-9)) / 0.18) + 12.0) / 16.5, 0.0, 1.0);
  vec3 p = pow(t, vec3(2.6));
  vec3 q = pow(1.0 - t, vec3(2.0));
  vec3 y = p / (p + 6.885 * q);
  float m = dot(y, vec3(0.2126, 0.7152, 0.0722));
  y = clamp(mix(vec3(m), y, 1.12), 0.0, 1.0);
  return clamp(pow(y, vec3(2.2)), 0.0, 1.0);
}
vec3 srgb(vec3 c) {
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
}
float hash(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}
vec3 applyLut(vec3 c) {
  float n = lutSize;
  vec3 s = clamp(c, 0.0, 1.0) * (n - 1.0);
  float b0 = floor(s.b);
  float b1 = min(b0 + 1.0, n - 1.0);
  float fb = s.b - b0;
  vec2 uv0 = vec2((s.r + 0.5 + b0 * n) / (n * n), (s.g + 0.5) / n);
  vec2 uv1 = vec2((s.r + 0.5 + b1 * n) / (n * n), (s.g + 0.5) / n);
  return mix(texture2D(lut, uv0).rgb, texture2D(lut, uv1).rgb, fb);
}
vec3 flareAt(vec2 uv) {
  vec3 sum = vec3(0.0);
  vec2 aspect = vec2(resolution.x / resolution.y, 1.0);
  for (int k = 0; k < 4; k++) {
    if (k >= nLights) break;
    vec2 lp = lightPos[k].xy;
    float s = lightPos[k].z * lightPos[k].w * flares;
    if (s <= 0.0) continue;
    vec3 col = lightColor[k];
    // Soft glow around the source.
    float d0 = length((uv - lp) * aspect);
    sum += col * s * 0.6 * exp(-d0 * 18.0);
    // Ghosts along the line through the frame centre, each a soft disc of its own size and tint.
    vec2 axis = lp - 0.5;
    float g[5]; g[0] = -1.55; g[1] = -0.85; g[2] = -0.42; g[3] = 0.32; g[4] = 0.68;
    float r[5]; r[0] = 0.10; r[1] = 0.05; r[2] = 0.025; r[3] = 0.04; r[4] = 0.07;
    for (int i = 0; i < 5; i++) {
      vec2 gp = 0.5 + axis * g[i];
      float d = length((uv - gp) * aspect);
      float disc = smoothstep(r[i], r[i] * 0.55, d);
      vec3 tint = mix(vec3(0.55, 0.75, 1.0), vec3(1.0, 0.7, 0.45), float(i) / 4.0);
      sum += col * tint * disc * s * 0.06;
    }
    if (streak > 0.0) {
      float sy = exp(-abs(uv.y - lp.y) * resolution.y * 0.12);
      float sx = exp(-abs(uv.x - lp.x) * 2.5);
      sum += col * s * streak * sy * sx * 0.5;
    }
  }
  return sum;
}
void main() {
  vec2 uv = vUv;
  if (xformOn > 0.5) {
    vec2 c = (uv - 0.5) * vec2(resolution.x / resolution.y, 1.0);
    float cr = cos(roll);
    float sr = sin(roll);
    c = vec2(c.x * cr - c.y * sr, c.x * sr + c.y * cr) / overscan;
    uv = c / vec2(resolution.x / resolution.y, 1.0) + 0.5 - shift / resolution;
  }
  // Tile (repeats with mirrored folds), then lens warp, both before any sampling.
  if (tileCount.x != 1.0 || tileCount.y != 1.0 || tilePhase.x != 0.0 || tilePhase.y != 0.0) {
    vec2 t = (uv - 0.5) * tileCount + 0.5 + tilePhase;
    if (tileMirror > 0.5) { vec2 m = mod(t, 2.0); t = mix(m, 2.0 - m, step(1.0, m)); }
    else t = fract(t);
    uv = t;
  }
  if (warpK != 0.0 || warpStretch.x != 1.0 || warpStretch.y != 1.0) {
    vec2 asp = vec2(resolution.x / resolution.y, 1.0);
    vec2 q = (uv - warpCenter) * asp;
    q *= 1.0 + warpK * dot(q, q);
    q /= warpStretch;
    uv = q / asp + warpCenter;
  }
  vec2 gSplit = vec2(0.0);
  if (glitch > 0.0) {
    // Blocks of rows (wider than tall) slide sideways; some stretch into smears; colour channels split.
    vec2 cell = floor(uv * vec2(glitchBlocks * 0.25, glitchBlocks));
    float r1 = hash(cell + vec2(frame * 3.1, frame * 1.7));
    float r2 = hash(cell.yx + vec2(frame * 5.3, 11.0));
    float hit = step(1.0 - glitch * 0.45, r1);
    uv.x += hit * (r2 - 0.5) * 0.18 * glitch;
    float smear = step(1.0 - glitch * 0.15, r2) * hit;
    uv.x = mix(uv.x, floor(uv.x * 6.0) / 6.0 + 0.08, smear);
    gSplit = vec2((hash(vec2(cell.y, frame)) - 0.5) * 0.02 * glitch + 0.004 * glitch, 0.0);
  }
  vec2 d = uv - 0.5;
  vec3 c;
  c.r = hdr(uv - d * aberration - gSplit).r;
  c.g = hdr(uv).g;
  c.b = hdr(uv + d * aberration + gSplit).b;
  if (raysOn > 0.5) c += texture2D(rays, uv).rgb;
  if (lightWrap > 0.0) {
    // Light wrap: blurred background light, added where the subject meets it.
    vec4 w = texture2D(wrap, uv);
    vec3 bgLight = w.rgb / max(w.a, 1e-3);
    float m = texture2D(subject, uv).r;
    c += bgLight * w.a * m * lightWrap;
  }
  if (flares > 0.0) c += flareAt(uv);
  if (localExposure > 0.0) {
    float L = max(dot(c, vec3(0.2126, 0.7152, 0.0722)), 1e-6);
    float lb = texture2D(lumBase, uv).r;
    float mid = log2(0.18 * 0.6 / max(exposure, 1e-4));
    float target = mid + (lb - mid) * (1.0 - localExposure) + (log2(L) - lb);
    c *= exp2(target - log2(L));
  }
  if (vStops > 0.0) {
    // Optical vignette in stops, in scene light; the ratio stretches it into an anamorphic oval.
    vec2 q = (vUv - 0.5) * 2.0;
    q.x /= vRatio;
    float r = length(q) / length(vec2(1.0 / vRatio, 1.0));
    c *= exp2(-vStops * smoothstep(vMid, vMid + vSoft, r));
  }
  if (knee > 0.0) {
    // Highlight shoulder: compress luminance above the knee towards twice the knee, keeping hue.
    float L = max(dot(c, vec3(0.2126, 0.7152, 0.0722)), 1e-6);
    if (L > knee) c *= (knee + (L - knee) / (1.0 + (L - knee) / knee)) / L;
  }
  c += lift;
  vec3 mapped = curve > 2.5 ? aces2View(SRGB_TO_ACESCG * (c * exposure)) : curve > 1.5 ? agxCurve(c) : (curve > 0.5 ? filmic(c) : aces(c));
  float l0 = dot(mapped, vec3(0.2126, 0.7152, 0.0722));
  mapped = mix(vec3(l0), mapped, saturation);
  mapped += split * (vec3(-0.004, 0.002, 0.012) * (1.0 - smoothstep(0.0, 0.45, l0)) + vec3(0.022, 0.008, -0.014) * smoothstep(0.45, 1.0, l0));
  if (gradeOn > 0.5) {
    mapped = gainRGB * (max(mapped, 0.0) + liftRGB * (1.0 - mapped));
    mapped = pow(max(mapped, 0.0), 1.0 / max(gammaRGB, vec3(1e-3)));
    mapped = 0.18 * pow(max(mapped, 0.0) / 0.18, vec3(contrast));
  }
  mapped = clamp(mapped, 0.0, 1.0);
  float v = 1.0 - vignette * smoothstep(0.25, 0.95, length(d * vec2(resolution.x / resolution.y, 1.0)) * 0.9);
  mapped *= v;
  vec3 outc = srgb(mapped);
  if (lutStrength > 0.0) outc = mix(outc, applyLut(outc), lutStrength);
  if (ink > 0.0) {
    // Sobel on log luminance of the scene, one pixel apart: lines where brightness changes sharply.
    vec2 px = 1.0 / resolution;
    float tl = log2(1.0 + dot(hdr(uv + px * vec2(-1.0, 1.0)), vec3(0.2126, 0.7152, 0.0722)));
    float tc = log2(1.0 + dot(hdr(uv + px * vec2(0.0, 1.0)), vec3(0.2126, 0.7152, 0.0722)));
    float tr = log2(1.0 + dot(hdr(uv + px * vec2(1.0, 1.0)), vec3(0.2126, 0.7152, 0.0722)));
    float ml = log2(1.0 + dot(hdr(uv + px * vec2(-1.0, 0.0)), vec3(0.2126, 0.7152, 0.0722)));
    float mr = log2(1.0 + dot(hdr(uv + px * vec2(1.0, 0.0)), vec3(0.2126, 0.7152, 0.0722)));
    float bl = log2(1.0 + dot(hdr(uv + px * vec2(-1.0, -1.0)), vec3(0.2126, 0.7152, 0.0722)));
    float bc = log2(1.0 + dot(hdr(uv + px * vec2(0.0, -1.0)), vec3(0.2126, 0.7152, 0.0722)));
    float br = log2(1.0 + dot(hdr(uv + px * vec2(1.0, -1.0)), vec3(0.2126, 0.7152, 0.0722)));
    float gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
    float gy = (tl + 2.0 * tc + tr) - (bl + 2.0 * bc + br);
    float edge = smoothstep(inkThreshold, inkThreshold * 2.0, length(vec2(gx, gy)));
    vec3 poster = inkLevels > 1.5 ? floor(outc * inkLevels + 0.5) / inkLevels : outc;
    outc = mix(outc, poster, ink);
    outc *= 1.0 - edge * ink * 0.9;
  }
  if (halftone > 0.0) {
    // Ink dots on paper: a 45-degree cell grid, dot area following darkness.
    vec2 p = vUv * resolution / max(2.0, halftoneSize);
    p = mat2(0.7071, -0.7071, 0.7071, 0.7071) * p;
    vec2 cellPos = fract(p) - 0.5;
    float dark = 1.0 - dot(outc, vec3(0.299, 0.587, 0.114));
    float r = sqrt(clamp(dark, 0.0, 1.0)) * 0.62;
    float dotv = 1.0 - smoothstep(r - 0.06, r + 0.06, length(cellPos));
    vec3 paper = vec3(0.95, 0.93, 0.88);
    vec3 inkc = mix(vec3(0.07, 0.07, 0.09), outc * 0.55, 0.35);
    outc = mix(outc, mix(paper, inkc, dotv), halftone);
  }
  // Grain cells: per pixel at 35 mm (exactly the original pattern), larger blocks for smaller gauges.
  vec2 gp = grainSize > 1.0 ? floor(vUv * resolution / grainSize) : vUv * resolution;
  float n = hash(gp + vec2(frame * 17.0, frame * 31.0)) + hash(gp * 1.7 + vec2(frame * 7.0, 3.0)) - 1.0;
  float luma = dot(outc, vec3(0.299, 0.587, 0.114));
  outc += n * grain * (0.6 + 0.4 * (1.0 - luma));
  if (letterbox > 0.0) {
    float bar = max(0.0, 0.5 - 0.5 * (resolution.x / resolution.y) / letterbox);
    if (vUv.y < bar || vUv.y > 1.0 - bar) outc = vec3(0.0);
  }
  gl_FragColor = vec4(outc, 1.0);
}
`;

// ---------------------------------------------------------------------------------------------
// The stage

function target(w: number, h: number): THREE.WebGLRenderTarget {
  return new THREE.WebGLRenderTarget(Math.max(1, w), Math.max(1, h), {
    type: THREE.HalfFloatType,
    format: THREE.RGBAFormat,
    minFilter: THREE.LinearFilter,
    magFilter: THREE.LinearFilter,
    depthBuffer: false,
    generateMipmaps: false,
  });
}

function mat(fs: string, uniforms: Record<string, THREE.IUniform>): THREE.ShaderMaterial {
  return new THREE.ShaderMaterial({ vertexShader: QUAD_VS, fragmentShader: fs, uniforms, depthTest: false, depthWrite: false, blending: THREE.NoBlending, toneMapped: false });
}

const LEVELS = 6;

export class Finisher {
  readonly width: number;
  readonly height: number;
  private readonly renderer: THREE.WebGLRenderer;
  private readonly quadScene = new THREE.Scene();
  private readonly quadCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  private readonly quad: THREE.Mesh;
  private readonly down: THREE.WebGLRenderTarget[] = [];
  private readonly up: THREE.WebGLRenderTarget[] = [];
  private readonly lumA: THREE.WebGLRenderTarget;
  private readonly lumB: THREE.WebGLRenderTarget;
  private readonly rays: THREE.WebGLRenderTarget;
  private readonly wrapA: THREE.WebGLRenderTarget;
  private readonly wrapB: THREE.WebGLRenderTarget;
  private readonly black: THREE.DataTexture;
  private readonly prefilter: THREE.ShaderMaterial;
  private readonly downMat: THREE.ShaderMaterial;
  private readonly upMat: THREE.ShaderMaterial;
  private readonly lumaMat: THREE.ShaderMaterial;
  private readonly blurMat: THREE.ShaderMaterial;
  private readonly raysMat: THREE.ShaderMaterial;
  private readonly wrapPrep: THREE.ShaderMaterial;
  private readonly blur4: THREE.ShaderMaterial;
  private readonly finalMat: THREE.ShaderMaterial;
  private lutCache: { lut: CubeLut; tex: THREE.DataTexture } | null = null;

  constructor(renderer: THREE.WebGLRenderer, width: number, height: number) {
    this.renderer = renderer;
    this.width = width;
    this.height = height;
    let w = Math.floor(width / 2);
    let h = Math.floor(height / 2);
    for (let i = 0; i < LEVELS; i++) {
      this.down.push(target(w, h));
      this.up.push(target(w, h));
      w = Math.floor(w / 2);
      h = Math.floor(h / 2);
    }
    this.lumA = target(Math.ceil(width / 16), Math.ceil(height / 16));
    this.lumB = target(Math.ceil(width / 16), Math.ceil(height / 16));
    this.rays = target(Math.ceil(width / 2), Math.ceil(height / 2));
    this.wrapA = target(Math.ceil(width / 4), Math.ceil(height / 4));
    this.wrapB = target(Math.ceil(width / 4), Math.ceil(height / 4));
    this.black = new THREE.DataTexture(new Float32Array([0, 0, 0, 1]), 1, 1, THREE.RGBAFormat, THREE.FloatType);
    this.black.needsUpdate = true;
    const lightUniforms = () => ({
      nLights: { value: 0 },
      lightPos: { value: [0, 1, 2, 3].map(() => new THREE.Vector4()) },
      lightColor: { value: [0, 1, 2, 3].map(() => new THREE.Vector3()) },
    });
    this.prefilter = mat(PREFILTER_FS, { src: { value: null }, count: { value: 1 }, threshold: { value: 1 }, texel: { value: new THREE.Vector2() }, wb: { value: new THREE.Vector3(1, 1, 1) } });
    this.downMat = mat(DOWN_FS, { src: { value: null }, texel: { value: new THREE.Vector2() } });
    this.upMat = mat(UP_FS, { low: { value: null }, cur: { value: null }, texel: { value: new THREE.Vector2() }, lowWeight: { value: 1 } });
    this.lumaMat = mat(LUMA_FS, { src: { value: null }, count: { value: 1 } });
    this.blurMat = mat(BLUR_FS, { src: { value: null }, dir: { value: new THREE.Vector2() } });
    this.wrapPrep = mat(WRAP_PREP_FS, { src: { value: null }, mask: { value: null }, count: { value: 1 } });
    this.blur4 = mat(BLUR4_FS, { src: { value: null }, dir: { value: new THREE.Vector2() } });
    this.raysMat = mat(RAYS_FS, { bright: { value: null }, length_: { value: 0.6 }, decay: { value: 0.965 }, ...lightUniforms() });
    this.finalMat = mat(FINAL_FS, {
      accum: { value: null },
      bloom: { value: null },
      halo: { value: this.black },
      rays: { value: this.black },
      lumBase: { value: this.black },
      lut: { value: this.black },
      wrap: { value: this.black },
      subject: { value: this.black },
      lightWrap: { value: 0 },
      count: { value: 1 },
      exposure: { value: 1 },
      bloomStrength: { value: 0 },
      glowTint: { value: new THREE.Vector3(1, 1, 1) },
      halation: { value: 0 },
      halationTint: { value: new THREE.Vector3() },
      vignette: { value: 0 },
      warpK: { value: 0 }, warpStretch: { value: new THREE.Vector2(1, 1) }, warpCenter: { value: new THREE.Vector2(0.5, 0.5) },
      tileCount: { value: new THREE.Vector2(1, 1) }, tilePhase: { value: new THREE.Vector2(0, 0) }, tileMirror: { value: 1 },
      vStops: { value: 0 }, vMid: { value: 0.35 }, vSoft: { value: 0.65 }, vRatio: { value: 1 }, knee: { value: 0 }, letterbox: { value: 0 },
      glitch: { value: 0 }, glitchBlocks: { value: 24 },
      ink: { value: 0 }, inkLevels: { value: 4 }, inkThreshold: { value: 0.35 }, halftone: { value: 0 }, halftoneSize: { value: 6 },
      grain: { value: 0 },
      grainSize: { value: 1 },
      aberration: { value: 0 },
      lift: { value: 0 },
      saturation: { value: 1 },
      split: { value: 0 },
      frame: { value: 0 },
      resolution: { value: new THREE.Vector2(width, height) },
      wb: { value: new THREE.Vector3(1, 1, 1) },
      localExposure: { value: 0 },
      raysOn: { value: 0 },
      curve: { value: 0 },
      aces2Hues: { value: null },
      gradeOn: { value: 0 },
      contrast: { value: 1 },
      liftRGB: { value: new THREE.Vector3() },
      gammaRGB: { value: new THREE.Vector3(1, 1, 1) },
      gainRGB: { value: new THREE.Vector3(1, 1, 1) },
      lutStrength: { value: 0 },
      lutSize: { value: 2 },
      xformOn: { value: 0 },
      shift: { value: new THREE.Vector2() },
      roll: { value: 0 },
      overscan: { value: 1 },
      flares: { value: 0 },
      streak: { value: 0 },
      ...lightUniforms(),
    });
    this.quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.finalMat);
    this.quad.frustumCulled = false;
    this.quadScene.add(this.quad);
  }

  private pass(m: THREE.ShaderMaterial, out: THREE.WebGLRenderTarget | null): void {
    this.quad.material = m;
    this.renderer.setRenderTarget(out);
    this.renderer.render(this.quadScene, this.quadCam);
  }

  private setLights(u: Record<string, THREE.IUniform>, lights: FinishLight[]): void {
    const n = Math.min(4, lights.length);
    u.nLights!.value = n;
    for (let i = 0; i < 4; i++) {
      const l = lights[i];
      (u.lightPos!.value as THREE.Vector4[])[i]!.set(l?.uv[0] ?? 0, l?.uv[1] ?? 0, l?.intensity ?? 0, l?.visibility ?? 0);
      (u.lightColor!.value as THREE.Vector3[])[i]!.set(l?.color[0] ?? 0, l?.color[1] ?? 0, l?.color[2] ?? 0);
    }
  }

  /**
   * Finish `input` (the sum of `count` linear-HDR samples) into `out` (null = the canvas).
   */
  render(input: THREE.Texture, count: number, s: FinishSettings, frame: number, out: THREE.WebGLRenderTarget | null = null, subjectMask: THREE.Texture | null = null): void {
    const wb = whiteBalanceGains(s.whiteBalance, s.tint);
    // 1. Glow pyramid (white balance applied, so glow takes the same colour as the image).
    const pu = this.prefilter.uniforms;
    pu.src!.value = input;
    pu.count!.value = count;
    pu.threshold!.value = s.bloomThreshold;
    (pu.texel!.value as THREE.Vector2).set(0.5 / this.width, 0.5 / this.height);
    (pu.wb!.value as THREE.Vector3).set(...wb);
    this.pass(this.prefilter, this.down[0]!);
    for (let i = 1; i < LEVELS; i++) {
      const src = this.down[i - 1]!;
      this.downMat.uniforms.src!.value = src.texture;
      (this.downMat.uniforms.texel!.value as THREE.Vector2).set(1 / src.width, 1 / src.height);
      this.pass(this.downMat, this.down[i]!);
    }
    let low = this.down[LEVELS - 1]!;
    for (let i = LEVELS - 2; i >= 0; i--) {
      this.upMat.uniforms.low!.value = low.texture;
      this.upMat.uniforms.cur!.value = this.down[i]!.texture;
      this.upMat.uniforms.lowWeight!.value = s.glowFalloff;
      (this.upMat.uniforms.texel!.value as THREE.Vector2).set(1 / low.width, 1 / low.height);
      this.pass(this.upMat, this.up[i]!);
      low = this.up[i]!;
    }
    const u = this.finalMat.uniforms;
    // 2. Local exposure base: log-luminance at 1/16 size, blurred twice.
    if (s.localExposure > 0) {
      this.lumaMat.uniforms.src!.value = input;
      this.lumaMat.uniforms.count!.value = count;
      this.pass(this.lumaMat, this.lumA);
      for (let k = 0; k < 2; k++) {
        this.blurMat.uniforms.src!.value = this.lumA.texture;
        (this.blurMat.uniforms.dir!.value as THREE.Vector2).set(1.5 / this.lumA.width, 0);
        this.pass(this.blurMat, this.lumB);
        this.blurMat.uniforms.src!.value = this.lumB.texture;
        (this.blurMat.uniforms.dir!.value as THREE.Vector2).set(0, 1.5 / this.lumA.height);
        this.pass(this.blurMat, this.lumA);
      }
      u.lumBase!.value = this.lumA.texture;
    }
    // 3. God rays from the bright pass.
    const lights = s.lights.slice(0, 4).map((l) => ({ ...l, intensity: l.intensity }));
    if (s.godRays > 0 && lights.length > 0) {
      this.raysMat.uniforms.bright!.value = this.down[0]!.texture;
      this.raysMat.uniforms.length_!.value = s.godRayLength;
      this.raysMat.uniforms.decay!.value = s.godRayDecay;
      this.setLights(this.raysMat.uniforms, lights.map((l) => ({ ...l, intensity: l.intensity * s.godRays })));
      this.pass(this.raysMat, this.rays);
      u.rays!.value = this.rays.texture;
      u.raysOn!.value = 1;
    } else u.raysOn!.value = 0;
    this.setLights(u, lights);
    // Light wrap: background-only light (rgb) and coverage (a) at quarter size, blurred twice.
    if (s.lightWrap > 0 && subjectMask !== null) {
      this.wrapPrep.uniforms.src!.value = input;
      this.wrapPrep.uniforms.mask!.value = subjectMask;
      this.wrapPrep.uniforms.count!.value = count;
      this.pass(this.wrapPrep, this.wrapA);
      for (let k = 0; k < 2; k++) {
        this.blur4.uniforms.src!.value = this.wrapA.texture;
        (this.blur4.uniforms.dir!.value as THREE.Vector2).set(1.5 / this.wrapA.width, 0);
        this.pass(this.blur4, this.wrapB);
        this.blur4.uniforms.src!.value = this.wrapB.texture;
        (this.blur4.uniforms.dir!.value as THREE.Vector2).set(0, 1.5 / this.wrapA.height);
        this.pass(this.blur4, this.wrapA);
      }
      u.wrap!.value = this.wrapA.texture;
      u.subject!.value = subjectMask;
      u.lightWrap!.value = s.lightWrap;
    } else u.lightWrap!.value = 0;
    // 4. LUT texture, cached per LUT object.
    if (s.lut !== null && s.lutStrength > 0) {
      if (this.lutCache?.lut !== s.lut) {
        this.lutCache?.tex.dispose();
        this.lutCache = { lut: s.lut, tex: lutTexture(s.lut) };
      }
      u.lut!.value = this.lutCache.tex;
      u.lutSize!.value = s.lut.size;
      u.lutStrength!.value = s.lutStrength;
    } else u.lutStrength!.value = 0;
    // 5. Final composite.
    const weave = gateWeaveOffset(frame, s.gateWeave, s.seed);
    const shift: [number, number] = [s.shake[0] + weave[0], s.shake[1] + weave[1]];
    const moving = shift[0] !== 0 || shift[1] !== 0 || s.roll !== 0;
    const margin = Math.abs(shift[0]) + Math.abs(shift[1]) + Math.abs(s.roll) * 6;
    u.accum!.value = input;
    u.bloom!.value = this.up[0]!.texture;
    u.halo!.value = s.halation > 0 ? this.up[Math.min(this.up.length - 1, Math.max(1, Math.round(s.halationLevel)))]!.texture : this.black;
    u.count!.value = count;
    u.exposure!.value = s.exposure * Math.pow(2, s.ev) * breathFactor(frame, s.breath, s.seed);
    u.bloomStrength!.value = s.bloomStrength;
    (u.glowTint!.value as THREE.Vector3).set(...s.glowTint);
    u.halation!.value = s.halation;
    (u.halationTint!.value as THREE.Vector3).set(...s.halationTint);
    u.vignette!.value = s.vignette;
    u.warpK!.value = s.warp;
    (u.warpStretch!.value as THREE.Vector2).set(...s.warpStretch);
    (u.warpCenter!.value as THREE.Vector2).set(...s.warpCenter);
    (u.tileCount!.value as THREE.Vector2).set(...s.tile);
    (u.tilePhase!.value as THREE.Vector2).set(...s.tilePhase);
    u.tileMirror!.value = s.tileMirror ? 1 : 0;
    u.vStops!.value = s.vignetteStops;
    u.vMid!.value = s.vignetteMid;
    u.vSoft!.value = s.vignetteSoft;
    u.vRatio!.value = Math.max(0.1, s.vignetteRatio);
    u.knee!.value = s.knee;
    u.letterbox!.value = s.letterbox;
    u.glitch!.value = Math.max(0, Math.min(1, s.glitch));
    u.glitchBlocks!.value = Math.max(2, s.glitchBlocks);
    u.ink!.value = Math.max(0, Math.min(1, s.ink));
    u.inkLevels!.value = s.inkLevels;
    u.inkThreshold!.value = Math.max(0.01, s.inkThreshold);
    u.halftone!.value = Math.max(0, Math.min(1, s.halftone));
    u.halftoneSize!.value = s.halftoneSize;
    u.grain!.value = s.grain;
    u.grainSize!.value = Math.max(1, s.grainSize);
    u.aberration!.value = s.aberration;
    u.lift!.value = s.lift;
    u.saturation!.value = s.saturation;
    u.split!.value = s.split;
    u.frame!.value = frame;
    (u.wb!.value as THREE.Vector3).set(...wb);
    u.localExposure!.value = s.localExposure;
    if (s.toneCurve === 'aces2') u.aces2Hues!.value = aces2Texture();
    u.curve!.value = s.toneCurve === 'aces2' ? 3 : s.toneCurve === 'agx' ? 2 : s.toneCurve === 'filmic' ? 1 : 0;
    const grade = s.contrast !== 1 || s.liftRGB.some((v) => v !== 0) || s.gammaRGB.some((v) => v !== 1) || s.gainRGB.some((v) => v !== 1);
    u.gradeOn!.value = grade ? 1 : 0;
    u.contrast!.value = s.contrast;
    (u.liftRGB!.value as THREE.Vector3).set(...s.liftRGB);
    (u.gammaRGB!.value as THREE.Vector3).set(...s.gammaRGB);
    (u.gainRGB!.value as THREE.Vector3).set(...s.gainRGB);
    u.xformOn!.value = moving ? 1 : 0;
    (u.shift!.value as THREE.Vector2).set(shift[0], shift[1]);
    u.roll!.value = (s.roll * Math.PI) / 180;
    u.overscan!.value = moving ? 1 + (2 * margin) / Math.min(this.width, this.height) : 1;
    u.flares!.value = s.flares;
    u.streak!.value = s.flareStreak;
    this.pass(this.finalMat, out);
  }

  dispose(): void {
    for (const t of [...this.down, ...this.up, this.lumA, this.lumB, this.rays, this.wrapA, this.wrapB]) t.dispose();
    for (const m of [this.prefilter, this.downMat, this.upMat, this.lumaMat, this.blurMat, this.raysMat, this.wrapPrep, this.blur4, this.finalMat]) m.dispose();
    this.lutCache?.tex.dispose();
    this.black.dispose();
  }
}
