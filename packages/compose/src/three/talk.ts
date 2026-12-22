/**
 * Talking faces: mouths from `kin audio lips`, with blinks and the small movements a speaker makes.
 *
 *   const lips = readLips(await (await fetch('lips.json')).json());
 *   hero.face(addFaces(lipsAt(lips, t), blinks(t, 3), { mouthSmileLeft: 0.15, mouthSmileRight: 0.12 }));
 */
import type { FaceShapes } from './human.ts';

export interface Lips { fps: number; length: number; shapes: string[]; frames: number[][]; sounds: Array<[string, number, number]>; words: Array<{ text: string; from: number; to: number }> }
export function readLips(v: unknown): Lips { const l = v as Lips & { kind?: string }; if (l?.kind !== 'lips' || !Array.isArray(l.frames)) throw new Error('readLips: this is not what `kin audio lips` writes'); return l; }
/** The mouth at a time of the recording. `strength` 1 is ordinary speech; 0.6 mumbles, 1.3 projects. Lips that meet still meet. */
export function lipsAt(l: Lips, t: number, strength = 1): FaceShapes {
  const o: FaceShapes = {}; if (t < -0.2 || t > l.length + 0.2) return o; const x = Math.max(0, Math.min(l.frames.length - 1.001, t * l.fps)); const i = Math.floor(x); const f = x - i; const [a, b] = [l.frames[i]!, l.frames[Math.min(i + 1, l.frames.length - 1)]!]; const edge = Math.min(1, Math.max(0, (t + 0.2) / 0.2), Math.max(0, (l.length + 0.2 - t) / 0.2));
  l.shapes.forEach((n, k) => { const v = (a[k]! + (b[k]! - a[k]!) * f) * edge; const w = /Press|Roll/.test(n) ? v : v * strength; if (w > 0.002) o[n] = Math.min(1, w); }); return o;
}
/** Shapes added together, each held at 1. */
export function addFaces(...l: FaceShapes[]): FaceShapes { const o: FaceShapes = {}; for (const s of l) for (const [k, v] of Object.entries(s)) o[k] = Math.min(1, (o[k] ?? 0) + v); return o; }
const chance = (a: number, b: number) => { const v = Math.sin(a * 127.1 + b * 311.7) * 43758.5453; return v - Math.floor(v); };
/** Blinks every few seconds, now and then two; the same for the same time and seed. Lids fall in 80 ms and rise in 160. */
export function blinks(t: number, seed = 1, every = 4): FaceShapes {
  let w = 0; const n = Math.floor(t / every); for (let i = n - 1; i <= n + 1; i++) { const at = (i + 0.15 + 0.7 * chance(i, seed)) * every; const all = chance(i, seed + 9) < 0.18 ? [at, at + 0.36] : [at]; for (const b of all) { const d = t - b; const v = d < 0 ? 1 + d / 0.08 : 1 - d / 0.16; if (v > 0) w = Math.max(w, v * v * (3 - 2 * v)); } } return w > 0.001 ? { eyeBlinkLeft: w, eyeBlinkRight: Math.min(1, w * 0.98) } : {};
}
/** Turns of the head and lifts of the brows a speaker makes with the words: radians (nod, turn, tilt) and the brows. */
export function gestures(l: Lips, t: number, seed = 1, strength = 1): { nod: number; turn: number; tilt: number; face: FaceShapes } {
  const soft = (k: number, f: number) => { const x = t * f; const i = Math.floor(x); const u = x - i; const s = u * u * (3 - 2 * u); return (chance(i, seed * 13 + k) * (1 - s) + chance(i + 1, seed * 13 + k) * s) * 2 - 1; }; let beat = 0; let brow = 0;
  // Long words carry the stress: the head dips with them, and the brows go up at some.
  l.words.forEach((w, i) => { const at = (w.from + w.to) / 2; const d = (t - at) / 0.16; if (Math.abs(d) > 3) return; const big = Math.min(1, Math.max(0, (w.to - w.from - 0.18) / 0.35)); const b = Math.exp(-d * d); beat += b * big; if (chance(i, seed + 5) < 0.4) brow += Math.exp(-(((t - at) / 0.24) ** 2)) * big; });
  const here = t > -0.3 && t < l.length + 0.3 ? 1 : 0.4; return { nod: strength * here * (0.02 * soft(1, 0.7) + 0.045 * Math.min(1, beat)), turn: strength * here * 0.06 * soft(2, 0.45), tilt: strength * here * 0.035 * soft(3, 0.35), face: { browInnerUp: strength * 0.3 * Math.min(1, brow), browOuterUpLeft: strength * 0.2 * Math.min(1, brow), browOuterUpRight: strength * 0.2 * Math.min(1, brow) } };
}
