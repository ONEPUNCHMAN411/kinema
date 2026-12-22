/**
 * What a traced picture hands to compositing (`kc render --exr`): the same layers as <CineCanvas>, in scene-linear ACEScg, plus light
 * through glass (`through`), light in smoke (`volume`), the caught shadow (`shadow`) and light by distance (`deep`, a file of its own).
 */
import * as THREE from 'three';
import { Cryptomatte, SRGB_TO_ACESCG as M, toBase64, type FloatFrame } from '../passes.ts';
import type { FilmPicture, FilmWants } from './film.ts';

const half = (() => { const f = new Float32Array(1); const u = new Uint32Array(f.buffer); return (v: number) => { f[0] = v; const x = u[0]!; const s = (x >>> 16) & 0x8000; const e = ((x >>> 23) & 255) - 112; const m = x & 0x7fffff; if (e <= 0) return e < -10 ? s : s | ((m | 0x800000) >> (14 - e)); return e > 30 ? s | 0x7bff : s | (e << 10) | (m >> 13); }; })();
const wide = (r: number, g: number, b: number, k: number) => M[k * 3]! * r + M[k * 3 + 1]! * g + M[k * 3 + 2]! * b;

/** What the tracer has to keep for the layers a bake asked for. */
export function filmWants(ask: ReadonlySet<string>, matte: Cryptomatte | null, open: boolean): FilmWants { return { kinds: ['diffuse', 'specular', 'emission', 'noise'].some((k) => ask.has(k)), groups: ask.has('groups'), motion: ask.has('motion'), names: matte ? matte.idOf : undefined, deep: ask.has('deep') ? 8 : 0, open }; }

/** `clean`: takes the grain out of one layer. `whole`: the picture with its sky, when that was drawn afterwards. */
export async function filmLayers(p: FilmPicture, o: { ask: ReadonlySet<string>; camera: THREE.PerspectiveCamera; matte: Cryptomatte | null; whole: Float32Array; clean: ((l: Float32Array) => Promise<Float32Array>) | null }): Promise<FloatFrame> {
  const { width, height } = p; const n = width * height; const L = p.layers; const out: FloatFrame = { width, height, layers: [], strings: {} };
  const colour = (name: string, v: Float32Array, step: number, alpha?: Float32Array) => { const k = alpha ? 4 : 3; const h = new Uint16Array(n * k); for (let i = 0; i < n; i++) { const [r, g, b] = [v[i * step]!, v[i * step + 1]!, v[i * step + 2]!]; for (let c = 0; c < 3; c++) h[i * k + c] = half(wide(r, g, b, c)); if (alpha) h[i * 4 + 3] = half(alpha[i]!); } out.layers.push({ channels: ['R', 'G', 'B', ...(alpha ? ['A'] : [])].map((c) => (name ? `${name}.${c}` : c)), type: 'half', data: toBase64(h) }); };
  const floats = (channels: string[], v: Float32Array) => out.layers.push({ channels, type: 'float', data: toBase64(v) });
  const tidy = async (v: Float32Array): Promise<[Float32Array, number]> => { if (!o.clean) return [v, 3]; let top = 0; const w = new Float32Array(n * 4); for (let i = 0; i < n; i++) for (let c = 0; c < 3; c++) { w[i * 4 + c] = v[i * 3 + c]!; if (v[i * 3 + c]! > top) top = v[i * 3 + c]!; } return top > 0 ? [await o.clean(w), 4] : [v, 3]; };
  if (o.ask.has('beauty')) { colour('', o.whole, 4, filmCover(p)); }
  if (L.kinds && ['diffuse', 'specular', 'emission'].some((k) => o.ask.has(k))) {
    // Whatever the layers do not hold (haze, a sky drawn later, what cleaning moved) goes to emission, so they add up to the picture.
    const rest = new Float32Array(n * 3); for (let i = 0; i < n; i++) for (let c = 0; c < 3; c++) rest[i * 3 + c] = o.whole[i * 4 + c]!;
    for (const k of ['diffuse', 'specular', 'through', 'volume'] as const) { const [v, s] = await tidy(L.kinds[k]); for (let i = 0; i < n; i++) for (let c = 0; c < 3; c++) rest[i * 3 + c]! -= v[i * s + c]!; if (o.ask.has(k) || (k !== 'diffuse' && k !== 'specular' && v.some((x) => x > 0))) colour(k, v, s); } if (o.ask.has('emission')) colour('emission', rest, 3);
  }
  if (L.groups) for (const [k, v] of Object.entries(L.groups)) { const [w, s] = await tidy(v); colour(`light_${k}`, w, s); }
  if (L.shade) { const v = new Float32Array(n * 3); for (let i = 0; i < n; i++) for (let c = 0; c < 3; c++) v[i * 3 + c] = 1 - L.shade[i * 4 + 3]! * (1 - L.shade[i * 4 + c]!); floats(['shadow.R', 'shadow.G', 'shadow.B'], v); }
  if (o.ask.has('noise') && L.noise) floats(['noise.Y'], L.noise);
  if (o.ask.has('albedo')) colour('albedo', p.albedo, 4);
  // Distance is along the ray in the tracer and along the view in the file.
  const tan = Math.tan((o.camera.getEffectiveFOV() * Math.PI) / 360); const ray = (i: number): [number, number] => [(((i % width) + 0.5) / width * 2 - 1) * tan * o.camera.aspect, (1 - ((Math.floor(i / width) + 0.5) / height) * 2) * tan];
  if (o.ask.has('depth')) { const z = new Float32Array(n); for (let i = 0; i < n; i++) { const [x, y] = ray(i); const open = p.albedo[i * 4 + 3]!; z[i] = open > 0.999 ? 0 : p.normal[i * 4 + 3]! / (1 - open) / Math.hypot(1, x, y); } floats(['Z'], z); }
  if (o.ask.has('normal')) { const v = new Float32Array(n * 3); for (let i = 0; i < n; i++) { const [x, y, z] = [p.normal[i * 4]!, p.normal[i * 4 + 1]!, p.normal[i * 4 + 2]!]; const l = Math.hypot(x, y, z) || 1; v[i * 3] = x / l; v[i * 3 + 1] = y / l; v[i * 3 + 2] = z / l; } floats(['N.X', 'N.Y', 'N.Z'], v); }
  if (o.ask.has('position')) { const v = new Float32Array(n * 3); const d = new THREE.Vector3(); for (let i = 0; i < n; i++) { const [x, y] = ray(i); if (p.albedo[i * 4 + 3]! > 0.999) continue; d.set(x, y, -1).normalize().multiplyScalar(p.normal[i * 4 + 3]! / (1 - p.albedo[i * 4 + 3]!)).applyMatrix4(o.camera.matrixWorld).toArray(v, i * 3); } floats(['P.X', 'P.Y', 'P.Z'], v); }
  if (L.motion) { const v = new Float32Array(n * 2); for (let i = 0; i < n; i++) { v[i * 2] = L.motion[i * 3]!; v[i * 2 + 1] = L.motion[i * 3 + 1]!; } floats(['motion.X', 'motion.Y'], v); }
  if (L.names && o.matte) { o.matte.take(L.names.ids, L.names.counts); const c = o.matte.layers(); out.layers.push(...c.layers); Object.assign(out.strings, c.strings); }
  if (L.deep) { const s = L.deep.samples.slice(); for (let i = 0; i < s.length; i += 6) { const [r, g, b] = [s[i + 3]!, s[i + 4]!, s[i + 5]!]; for (let c = 0; c < 3; c++) s[i + 3 + c] = wide(r, g, b, c); } out.deep = { counts: toBase64(L.deep.counts as unknown as Uint16Array), samples: toBase64(s) }; }
  return out;
}
/** How solid the picture is: things, and the shadow they throw on what only catches it. */
export function filmCover(p: FilmPicture): Float32Array { const s = p.layers.shade; const n = p.width * p.height; const a = new Float32Array(n); for (let i = 0; i < n; i++) { const k = s ? 0.2126 * s[i * 4]! + 0.7152 * s[i * 4 + 1]! + 0.0722 * s[i * 4 + 2]! : 1; a[i] = Math.min(1, p.light[i * 4 + 3]! + (s ? s[i * 4 + 3]! * (1 - k) : 0)); } return a; }
