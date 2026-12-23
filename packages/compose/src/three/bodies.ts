/**
 * The loops of `destroy` and `Sea` that are too heavy for JavaScript, from crates/kinema-bodies. The module is
 * small and loads at once, so both stay ordinary functions that give their answer straight away.
 */
import { BODIESCORE } from './bodiescore.ts';

interface Core {
  memory: WebAssembly.Memory; body_hold(doubles: number): number; body_drop(at: number, doubles: number): void; body_run(at: number, doubles: number): number; body_out(): number;
  sea_open(at: number, doubles: number): number; sea_at(sea: number, patch: number, t: number, chop: number, slopes: number): number; sea_inverse(at: number): void; sea_close(sea: number): void;
}
let loaded: Core | null = null;
function core(): Core {
  if (loaded) return loaded; const text = atob(BODIESCORE); const raw = new Uint8Array(text.length); for (let i = 0; i < raw.length; i++) raw[i] = text.charCodeAt(i);
  loaded = new WebAssembly.Instance(new WebAssembly.Module(raw), {}).exports as unknown as Core; return loaded;
}
function lend<T>(row: ArrayLike<number>, use: (c: Core, at: number) => T): T { const c = core(); const at = c.body_hold(row.length); new Float64Array(c.memory.buffer, at, row.length).set(row); try { return use(c, at); } finally { c.body_drop(at, row.length); } }

/** Run breaking solids; `row` and the answer are laid out as in crates/kinema-bodies/src/lib.rs (`read`, `write`). */
export function runBodies(row: Float64Array, bonds: number): { counts: Float64Array; events: Float64Array; until: Float64Array; poses: Float32Array } {
  return lend(row, (c, at) => {
    const size = c.body_run(at, row.length); if (!size) throw new Error('destroy: the pieces do not add up (a piece without corners or faces, or a bond to a piece that is not there)');
    const all = c.memory.buffer.slice(c.body_out(), c.body_out() + size); const n = new Float64Array(all, 0, 1)[0]!; const e = 32 + n * 72; return { counts: new Float64Array(all, 0, 4), events: new Float64Array(all, 32, n * 9), until: new Float64Array(all, e, bonds), poses: new Float32Array(all, e + bonds * 8) };
  });
}

const seas = new FinalizationRegistry<number>((id) => core().sea_close(id));
export interface Waves { idx: Int32Array; kx: Float32Array; kz: Float32Array; k: Float32Array; w: Float32Array; ar: Float32Array; ai: Float32Array; br: Float32Array; bi: Float32Array }
/** The transforms of a sea of 256 x 256 patches. `at` gives height, shift x, shift z, then (when asked) four numbers a place; read it before the next call. */
export class SeaCore {
  private readonly id: number;
  constructor(patches: Waves[]) { const row: number[] = []; for (const p of patches) { row.push(p.idx.length); for (const a of [p.idx, p.kx, p.kz, p.k, p.w, p.ar, p.ai, p.br, p.bi]) for (const v of a) row.push(v); } this.id = lend(row, (c, at) => c.sea_open(at, row.length)); if (this.id < 0) throw new Error('Sea: a wave lies outside its patch'); seas.register(this, this.id); }
  at(patch: number, t: number, chop: number, slopes: boolean): Float32Array { const c = core(); return new Float32Array(c.memory.buffer, c.sea_at(this.id, patch, t, chop, slopes ? 1 : 0), 65536 * (slopes ? 7 : 3)); }
}
/** Backward Fourier transform, without scaling, of a 256 x 256 field of complex numbers, in place. */
export function inverseFft(re: Float32Array, im: Float32Array): void { const n = 65536; const row = new Float64Array(n * 2); row.set(re); row.set(im, n); lend(row, (c, at) => { c.sea_inverse(at); const out = new Float64Array(c.memory.buffer, at, n * 2); re.set(out.subarray(0, n)); im.set(out.subarray(n)); }); }
