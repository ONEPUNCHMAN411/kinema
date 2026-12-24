/** Search trees grown on several cores: a large mesh is parted in space, each part grows in its own worker, and the parts are joined. */
import { simModule } from '../sim.ts';

export interface Tree { nodes: Uint32Array; order: Uint32Array }
const CODE = `let core; onmessage = async (e) => { const d = e.data; if (d.module) { core = (await WebAssembly.instantiate(d.module, {})).exports; return; } while (!core) await new Promise((r) => setTimeout(r, 1)); try { const hold = (a) => { const p = core.sim_hold(a.byteLength); new a.constructor(core.memory.buffer, p, a.length).set(a); return p; }; const p = hold(d.p), f = hold(d.f); core.tree_faces(p, d.p.length / 3, f, d.f.length / 3, 0, 0, 4); core.sim_drop(p, d.p.byteLength); core.sim_drop(f, d.f.byteLength); const at = core.sim_out(), m = core.memory.buffer, n = new DataView(m).getUint32(at, true); const nodes = new Uint32Array(m.slice(at + 4, at + 4 + n * 32)), order = new Uint32Array(m.slice(at + 4 + n * 32, at + core.sim_out_len())); postMessage({ id: d.id, nodes, order }, [nodes.buffer, order.buffer]); } catch (error) { postMessage({ id: d.id, error: String(error && error.stack || error) }); } };`;
/** A tree of a few million faces takes a second or two. What has not come by then never will. */
const PATIENCE = 90_000;

export class Growers {
  private free: Worker[] = []; private wait: Array<{ msg: { id: number; p: Float32Array; f: Uint32Array }; done: (t: Tree) => void; fail: (e: Error) => void }> = []; /** What went wrong, for the notes of a render. */ readonly notes: string[] = []; private busy = new Map<number, { late: ReturnType<typeof setTimeout>; worker: Worker; done: (t: Tree) => void; fail: (e: Error) => void }>(); private next = 1; private all: Worker[] = [];
  static async create(count = Math.min(8, Math.max(1, (navigator.hardwareConcurrency || 4) - 1))): Promise<Growers | null> {
    if (typeof Worker === 'undefined') return null; const g = new Growers(); const module = await simModule(); const url = URL.createObjectURL(new Blob([CODE], { type: 'text/javascript' }));
    // An error inside the worker's own promise never reaches `onerror`: the worker says so itself. One that failed is not trusted again, another takes its place.
    g.hire = () => { const w = new Worker(url); w.postMessage({ module }); w.onmessage = (e: MessageEvent<Tree & { id: number; error?: string }>) => { const b = g.busy.get(e.data.id); if (!b) return; if (e.data.error) { g.lose(e.data.id, e.data.error); return; } clearTimeout(b.late); g.busy.delete(e.data.id); g.free.push(w); b.done(e.data); g.pump(); }; w.onerror = (e) => { for (const [id, b] of g.busy) if (b.worker === w) g.lose(id, e.message); }; g.free.push(w); g.all.push(w); };
    for (let i = 0; i < count; i++) g.hire(); return g;
  }
  private hire: () => void = () => undefined;
  private lose(id: number, why: string) { const b = this.busy.get(id); if (!b) return; clearTimeout(b.late); this.busy.delete(id); b.worker.terminate(); this.all = this.all.filter((w) => w !== b.worker); this.hire(); this.notes.push(`a tree worker failed and was replaced: ${why.slice(0, 160)}`); b.fail(new Error(`a tree worker failed: ${why}`)); this.pump(); }
  private pump() { while (this.free.length && this.wait.length) { const w = this.free.pop()!; const j = this.wait.shift()!; this.busy.set(j.msg.id, { worker: w, done: j.done, fail: j.fail, late: setTimeout(() => this.lose(j.msg.id, 'no answer in time'), PATIENCE) }); w.postMessage(j.msg, [j.msg.p.buffer, j.msg.f.buffer]); } }
  private send(p: Float32Array, f: Uint32Array): Promise<Tree> { return new Promise((done, fail) => { this.wait.push({ msg: { id: this.next++, p, f }, done, fail }); this.pump(); }); }
  async grow(p: Float32Array, f: Uint32Array): Promise<Tree> {
    const n = f.length / 3; const levels = Math.min(4, Math.max(0, Math.ceil(Math.log2(n / 90_000)))); if (levels === 0) return this.send(p.slice(), f.slice());
    const mid = new Float32Array(n * 3); for (let i = 0; i < n; i++) { const [a, b, c] = [f[i * 3]! * 3, f[i * 3 + 1]! * 3, f[i * 3 + 2]! * 3]; for (let k = 0; k < 3; k++) mid[i * 3 + k] = p[a + k]! + p[b + k]! + p[c + k]!; }
    // Halves by the middle of the longest side, found from a count in bins.
    const ids = Uint32Array.from({ length: n }, (_, i) => i); const parts: Array<[number, number]> = []; type Top = { part: number } | { kids: [Top, Top] }; const bins = new Uint32Array(1024);
    const part = (s: number, e: number, level: number): Top => {
      if (level === 0 || e - s < 8) { parts.push([s, e]); return { part: parts.length - 1 }; } const lo = [Infinity, Infinity, Infinity]; const hi = [-Infinity, -Infinity, -Infinity]; for (let i = s; i < e; i++) for (let k = 0; k < 3; k++) { const v = mid[ids[i]! * 3 + k]!; if (v < lo[k]!) lo[k] = v; if (v > hi[k]!) hi[k] = v; } const side = [0, 1, 2].map((k) => hi[k]! - lo[k]!); const k = side.indexOf(Math.max(...side)); if (!(side[k]! > 0)) { parts.push([s, e]); return { part: parts.length - 1 }; }
      const scale = 1023.999 / side[k]!; bins.fill(0); for (let i = s; i < e; i++) bins[((mid[ids[i]! * 3 + k]! - lo[k]!) * scale) | 0]!++; let cut = 0; for (let sum = 0; cut < 1023 && sum + bins[cut]! <= (e - s) / 2; cut++) sum += bins[cut]!; cut = Math.max(1, cut); let at = s; for (let i = s; i < e; i++) if ((((mid[ids[i]! * 3 + k]! - lo[k]!) * scale) | 0) < cut) { const t = ids[i]!; ids[i] = ids[at]!; ids[at++] = t; } if (at === s || at === e) { parts.push([s, e]); return { part: parts.length - 1 }; } return { kids: [part(s, at, level - 1), part(at, e, level - 1)] };
    }; const top = part(0, n, levels);
    const grown = await Promise.all(parts.map(([s, e]) => { const q = new Float32Array((e - s) * 9); const g = new Uint32Array((e - s) * 3); for (let i = s; i < e; i++) { const t = ids[i]! * 3; const o = (i - s) * 9; for (let c = 0; c < 3; c++) { const v = f[t + c]! * 3; q[o + c * 3] = p[v]!; q[o + c * 3 + 1] = p[v + 1]!; q[o + c * 3 + 2] = p[v + 2]!; g[(i - s) * 3 + c] = (i - s) * 3 + c; } } return this.send(q, g); }));
    const inner = parts.length * 2 - 1; const total = inner + grown.reduce((s, g) => s + g.nodes.length / 8 - 1, 0); const nodes = new Uint32Array(total * 8); const F = new Float32Array(nodes.buffer); const order = new Uint32Array(n); let base = inner; let slot = 1;
    const lay = (t: Top, at: number): void => {
      if ('part' in t) { const g = grown[t.part]!; const [s] = parts[t.part]!; const m = g.nodes.length / 8; const shift = base - 1; base += m - 1; for (let i = 0; i < m; i++) { const to = (i === 0 ? at : shift + i) * 8; for (let k = 0; k < 8; k++) nodes[to + k] = g.nodes[i * 8 + k]!; nodes[to + 3] = g.nodes[i * 8 + 7]! > 0 ? g.nodes[i * 8 + 3]! + s : g.nodes[i * 8 + 3]! + shift; } for (let i = 0; i < g.order.length; i++) order[s + i] = ids[s + g.order[i]!]!; return; }
      const a = slot; slot += 2; lay(t.kids[0], a); lay(t.kids[1], a + 1); for (let k = 0; k < 3; k++) { F[at * 8 + k] = Math.min(F[a * 8 + k]!, F[a * 8 + 8 + k]!); F[at * 8 + 4 + k] = Math.max(F[a * 8 + 4 + k]!, F[a * 8 + 12 + k]!); } nodes[at * 8 + 3] = a; nodes[at * 8 + 7] = 0;
    }; lay(top, 0); return { nodes, order };
  }
  dispose() { for (const w of this.all) w.terminate(); }
}
