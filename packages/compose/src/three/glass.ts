/**
 * Real glass for CineCanvas: the shape of the blur, distortion, colour fringes and character of a lens.
 *
 *   <CineCanvas lens={() => ({ aperture: 0.03, focus: 4, glass: LENSES.anamorphic.glass })} post={() => ({ ...LENSES.anamorphic.post })} />
 *
 * - The aperture has blades, so highlights out of focus are hexagons, not discs; towards the edge of the
 *   picture the barrel cuts them to cat's eyes; an anamorphic lens makes them tall ovals.
 * - Distortion bends straight lines as measured lenses do. The scene is drawn a little wider so corners
 *   stay filled. The numbers k1 and k2 are those of the `lens` node in `kin comp`, so a shot can be
 *   flattened there and bent back, and `kin comp lens-solve` finds them from footage.
 * - Every sample is also blurred by its share of the aperture, by depth, so 16 samples give smooth blur.
 */
import * as THREE from 'three';

export interface Glass {
  /** Distortion: below 0 bulges (wide lenses), above 0 pinches (long ones). 0.05 is easy to see. */
  k1?: number; k2?: number;
  /** Difference of k1 between red and blue: fringes that grow to the corners. 0.002 is subtle. */
  fringe?: number;
  /** Aperture blades, 0 for a round one. `round` 0 straight blades, 1 curved to a circle. */
  blades?: number; round?: number; turn?: number;
  /** How much the barrel cuts blur near the edge, 0 to 1. */
  catEye?: number;
  /** Anamorphic squeeze: 2 for classic wide-screen glass. Blur becomes tall ovals. */
  squeeze?: number;
  /** Brighter rim (soap bubbles, above 0) or brighter middle (creamy, below 0) of blurred highlights, -1 to 1. */
  rim?: number;
  /** How much the picture zooms while focus is pulled. Old lenses 1, cinema lenses 0. */
  breathe?: number;
}

/** Straight to bent radius, 1 at the corner. */
export const bend = (v: number, k1: number, k2: number): number => v * (1 + v * v * (k1 + v * v * k2));
/** Bent to straight radius. */
export function unbend(d: number, k1: number, k2: number): number { let v = d; for (let i = 0; i < 12; i++) { const s = 1 + v * v * (3 * k1 + 5 * v * v * k2); v -= (bend(v, k1, k2) - d) / (Math.abs(s) < 0.1 ? 0.1 : s); } return v; }

/** How much wider to draw so that a bent picture has no empty corners. */
export function overscan(g: Glass, aspect: number): number {
  const [k2, q] = [g.k2 ?? 0, g.squeeze ?? 1]; const diag = Math.hypot(aspect, 1); let most = 1; for (const k1 of [(g.k1 ?? 0) - Math.abs(g.fringe ?? 0), (g.k1 ?? 0) + Math.abs(g.fringe ?? 0)]) for (let i = 0; i <= 24; i++) for (const [x, y] of [[aspect, i / 24], [(aspect * i) / 24, 1]] as const) { const d = Math.hypot(x, y * (q === 1 ? 1 : 1)) / diag; most = Math.max(most, unbend(d, k1, k2) / Math.max(d, 1e-6)); } return most * 1.002;
}

/** Point `i` of `n` on the aperture, within a circle of radius 1. */
export function apertureAt(i: number, n: number, g: Glass = {}): [number, number] {
  const r = Math.sqrt((i + 0.5) / n); const a = i * 2.399963229728653; const b = g.blades ?? 0; let k = 1; if (b >= 3) { const w = (2 * Math.PI) / b; const t = (((a - ((g.turn ?? 0) * Math.PI) / 180) % w) + w) % w; const edge = Math.cos(w / 2) / Math.cos(t - w / 2); k = edge + (1 - edge) * (g.round ?? 0.15); }
  const x = Math.cos(a) * r * k; return [x / (g.squeeze ?? 1), Math.sin(a) * r * k];
}

/** Focus breathing: the picture is this much narrower at a focus distance (metres). */
export const breathing = (g: Glass | undefined, focus: number): number => 1 - 0.06 * (g?.breathe ?? 0) * Math.min(1, 0.8 / Math.max(0.2, focus));

const QUAD = 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }';

/** One sample's own small blur. `share` is the radius of this sample's part of the aperture. */
export const spreadMaterial = (): THREE.ShaderMaterial => new THREE.ShaderMaterial({
  vertexShader: QUAD, depthTest: false, depthWrite: false, uniforms: { tColor: { value: null }, tDepth: { value: null }, uSize: { value: new THREE.Vector2() }, uNear: { value: new THREE.Vector2() }, uCoc: { value: new THREE.Vector4() }, uAt: { value: new THREE.Vector4() }, uSeed: { value: 0 }, uShape: { value: new THREE.Vector4() } },
  fragmentShader: /* glsl */ `precision highp float; uniform sampler2D tColor, tDepth; uniform vec2 uSize, uNear; uniform vec4 uCoc, uAt, uShape; uniform float uSeed; varying vec2 vUv;
// uCoc: aperture x pixels, 1 / focus, share of the aperture, most pixels. uAt: this sample's point on the aperture, cat's eye, rim.
float depthAt(vec2 uv) { float z = texture2D(tDepth, uv).x * 2.0 - 1.0; return z > 0.9999999 ? 1e9 : 2.0 * uNear.x * uNear.y / (uNear.y + uNear.x - z * (uNear.y - uNear.x)); }
float coc(float z) { return abs(1.0 / z - uCoc.y) * uCoc.x; }
float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031 + uSeed * 0.37); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
void main() {
  float zHere = depthAt(vUv), here = coc(zHere) * uCoc.z; vec3 sum = texture2D(tColor, vUv).rgb / max(here * here, 0.5); float all = 1.0 / max(here * here, 0.5); float most = uCoc.w, turn = hash(gl_FragCoord.xy) * 6.2832;
  if (most > 0.6) for (int i = 0; i < 96; i++) { float r = sqrt((float(i) + 0.5) / 96.0) * most, a = float(i) * 2.39996323 + turn, k = 1.0; if (uShape.y > 2.5) { float w = 6.2831853 / uShape.y, t = mod(a - uShape.w, w), e = cos(w * 0.5) / cos(t - w * 0.5); k = mix(e, 1.0, uShape.z); } vec2 o = vec2(cos(a) / uShape.x, sin(a)) * r * k; vec2 uv = vUv + o / uSize; float z = depthAt(uv), c = coc(z) * uCoc.z; if (z > zHere * 1.02) c = min(c, here); /* what is behind cannot spill over what is in front */ float w = smoothstep(c + 0.6, c - 0.6, r) / max(c * c, 0.5); sum += texture2D(tColor, uv).rgb * w; all += w; }
  // The barrel: from the corner the front ring covers part of the aperture. Points it covers do not count.
  vec2 p = (vUv * 2.0 - 1.0) * vec2(uSize.x / uSize.y, 1.0) / length(vec2(uSize.x / uSize.y, 1.0)); float cut = 1.0; if (uAt.z > 0.0) { float d = length(vec2(uAt.x * uShape.x, uAt.y) + p * uAt.z * 0.9); cut = smoothstep(1.08, 0.92, d); }
  float rim = max(0.05, 1.0 + uAt.w * 1.6 * (dot(uAt.xy * vec2(uShape.x, 1.0), uAt.xy * vec2(uShape.x, 1.0)) - 0.5)); float w = max(cut, 0.002) * rim; gl_FragColor = vec4(sum / all, 1.0) * w; }` });

/** Bends the finished average, fills fringes, and evens out what the barrel cut. */
export const bendMaterial = (): THREE.ShaderMaterial => new THREE.ShaderMaterial({
  vertexShader: QUAD, depthTest: false, depthWrite: false, uniforms: { tSum: { value: null }, uK: { value: new THREE.Vector4() }, uAspect: { value: 1 }, uOver: { value: 1 }, uCount: { value: 1 } },
  fragmentShader: /* glsl */ `precision highp float; uniform sampler2D tSum; uniform vec4 uK; uniform float uAspect, uOver, uCount; varying vec2 vUv;
float unbend(float d, float k1) { float v = d; for (int i = 0; i < 8; i++) { float s = 1.0 + v * v * (3.0 * k1 + 5.0 * v * v * uK.y); v -= (v * (1.0 + v * v * (k1 + v * v * uK.y)) - d) / (abs(s) < 0.1 ? 0.1 : s); } return v; }
vec3 at(float k1) { vec2 p = (vUv * 2.0 - 1.0) * vec2(uAspect, 1.0) / length(vec2(uAspect, 1.0)); float d = length(p); vec2 q = d < 1e-6 ? p : p * unbend(d, k1) / d; q = q * length(vec2(uAspect, 1.0)) / vec2(uAspect, 1.0) / uOver; vec4 c = texture2D(tSum, q * 0.5 + 0.5); return c.rgb / max(c.a, 1e-4); }
void main() { vec3 c = uK.z == 0.0 ? at(uK.x) : vec3(at(uK.x - uK.z).r, at(uK.x).g, at(uK.x + uK.z).b); gl_FragColor = vec4(c * uCount, uCount); }` });

export interface LensLook { about: string; glass: Glass; /** Finishing settings that belong to this glass. */ post: { vignetteStops?: number; vignetteRatio?: number; vignette?: number; flares?: number; flareStreak?: number; bloomStrength?: number; halation?: number; aberration?: number } }

/** Characters of glass. Ours, set by eye and by published test charts of their kind; no brand's data. */
export const LENSES = {
  clean: { about: 'modern cinema prime: straight, even, round highlights', glass: { k1: -0.004, blades: 11, round: 0.7, catEye: 0.25, breathe: 0 }, post: { vignette: 0, vignetteStops: 0.25, aberration: 0 } },
  wide: { about: '18 mm: lines bulge near the edge, corners fall off', glass: { k1: -0.065, k2: 0.018, fringe: 0.0012, blades: 9, round: 0.4, catEye: 0.45, breathe: 0.2 }, post: { vignette: 0, vignetteStops: 0.9 } },
  vintage: { about: 'sixties prime: soft glow, hexagons, swirl to the corners', glass: { k1: -0.018, fringe: 0.0022, blades: 6, round: 0.05, catEye: 0.95, rim: 0.7, breathe: 1 }, post: { vignette: 0, vignetteStops: 1.1, bloomStrength: 0.22, halation: 0.25, flares: 0.5 } },
  anamorphic: { about: '2x wide-screen glass: tall ovals, long streaks, bent edges', glass: { k1: -0.05, k2: 0.012, fringe: 0.0018, squeeze: 2, blades: 0, catEye: 0.5, breathe: 0.8 }, post: { vignette: 0, vignetteStops: 0.7, vignetteRatio: 1.9, flareStreak: 0.7, bloomStrength: 0.12 } },
  long: { about: '135 mm portrait: compressed, creamy, slight pinch', glass: { k1: 0.009, blades: 9, round: 0.8, catEye: 0.35, rim: -0.35, breathe: 0.3 }, post: { vignette: 0, vignetteStops: 0.35 } },
  action: { about: 'helmet camera: strong bulge, everything sharp', glass: { k1: -0.24, k2: 0.05, fringe: 0.0015 }, post: { vignette: 0, vignetteStops: 0.5 } },
} satisfies Record<string, LensLook>;
export type LensName = keyof typeof LENSES;

/** Turn an entry of the Lensfun database (its XML text) into `k1` and `k2` for a focal length. */
export function fromLensfun(xml: string, model: string, focal: number, aspect = 1.5): Pick<Glass, 'k1' | 'k2'> {
  const lens = [...xml.matchAll(/<lens>([\s\S]*?)<\/lens>/g)].map((m) => m[1]!).find((l) => [...l.matchAll(/<model[^>]*>([^<]*)<\/model>/g)].some((m) => m[1]!.toLowerCase().includes(model.toLowerCase()))); if (!lens) throw new Error(`Lensfun: no lens called "${model}" in this file`);
  const rows = [...lens.matchAll(/<distortion\s([^>]*)\/?>/g)].map((m) => Object.fromEntries([...m[1]!.matchAll(/([\w-]+)="([^"]*)"/g)].map((a) => [a[1]!, a[2]!]))).sort((a, b) => Math.abs(Number(a.focal) - focal) - Math.abs(Number(b.focal) - focal)); const row = rows[0]; if (!row) throw new Error(`Lensfun: "${model}" has no distortion data`); const n = (k: string) => Number(row[k] ?? 0);
  // Lensfun counts radius from half the short side; here the corner is 1.
  const unit = Math.hypot(aspect, 1); const far = (ru: number) => { const r = ru * unit; const [a, b, c] = [n('a'), n('b'), n('c')]; return (row.model === 'ptlens' ? r * (a * r ** 3 + b * r * r + c * r + 1 - a - b - c) : row.model === 'poly5' ? r * (1 + n('k1') * r * r + n('k2') * r ** 4) : r * (1 - n('k1') + n('k1') * r * r)) / unit; };
  const base = far(0.001) / 0.001; let [s11, s12, s22, t1, t2] = [0, 0, 0, 0, 0]; for (let i = 1; i <= 60; i++) { const r = i / 60; const y = far(r) / base / r - 1; const [p, q] = [r * r, r ** 4]; s11 += p * p; s12 += p * q; s22 += q * q; t1 += p * y; t2 += q * y; } const det = s11 * s22 - s12 * s12; return { k1: (t1 * s22 - t2 * s12) / det, k2: (s11 * t2 - s12 * t1) / det };
}
