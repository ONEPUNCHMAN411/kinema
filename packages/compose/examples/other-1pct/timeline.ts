/**
 * Narration time -> Part time.
 *
 * A Part opens with its vault shot (OPEN seconds of 3D, ending on the plane lock); the UI comp starts on
 * the lock frame. Narration begins LEAD seconds into the UI comp. Silent gaps for demo beats are inserted
 * after chosen clauses, in the pause between two words, so the narration stays verbatim.
 *
 * The UI comp's clock (u) is what the Builder uses. Film time = OPEN + u.
 */

import SENT from './data/sentences.json' with { type: 'json' };

export interface Word { t: string; s: number; e: number }
export interface Clause { i: number; s: number; e: number; w0: number; w1: number; end: string; text: string }
export interface PartNarration { words: Word[]; clauses: Clause[]; duration: number }

export const OPEN = 5.0;
export const LEAD = 1.2;

export class Narr {
  words: Word[];
  clauses: Clause[];
  gaps: { at: number; d: number; clause: number }[];
  private cursor = 0;
  constructor(public pid: string, gaps: Record<number, number>, public tail = 2.0, public lead = LEAD) {
    const n = (SENT as Record<string, PartNarration>)[pid];
    this.words = n.words;
    this.clauses = n.clauses;
    this.gaps = Object.entries(gaps)
      .map(([c, d]) => {
        const ci = Number(c);
        const cl = this.clauses[ci];
        const next = this.clauses[ci + 1];
        // cut in the silence after the clause: 0.12 s after its last word, or the middle of a short pause
        const at = next ? Math.min(cl.e + 0.12, (cl.e + next.s) / 2) : cl.e + 0.12;
        return { at, d, clause: ci };
      })
      .sort((a, b) => a.at - b.at);
  }
  /** UI-comp time of a narration time. */
  u(tn: number): number {
    let shift = 0;
    for (const g of this.gaps) if (tn >= g.at) shift += g.d;
    return this.lead + tn + shift;
  }
  /** UI-comp time where the gap after clause c starts. */
  gap(c: number): number {
    const g = this.gaps.find((x) => x.clause === c);
    if (!g) throw new Error(`${this.pid}: no gap after clause ${c}`);
    let shift = 0;
    for (const x of this.gaps) if (x.at < g.at) shift += x.d;
    return this.lead + g.at + shift;
  }
  gapLen(c: number): number { return this.gaps.find((x) => x.clause === c)!.d; }
  /** UI-comp time of the first word of a phrase (searching forward from the last match unless from is given). */
  private memo = new Map<string, number>();
  w(phrase: string, opts: { from?: number; end?: boolean } = {}): number {
    const mkey = phrase + (opts.end ? '|end' : '');
    if (opts.from === undefined && this.memo.has(mkey)) return this.memo.get(mkey)!;
    const v = this.find(phrase, opts);
    if (opts.from === undefined) this.memo.set(mkey, v);
    return v;
  }
  private find(phrase: string, opts: { from?: number; end?: boolean }): number {
    const norm = (x: string) => x.toLowerCase().replace(/[^a-z0-9]/g, '');
    const target = phrase.split(/\s+/).map(norm).filter(Boolean);
    const start = opts.from ?? this.cursor;
    for (let i = start; i <= this.words.length - target.length; i++) {
      let ok = true;
      for (let k = 0; k < target.length; k++) if (norm(this.words[i + k].t) !== target[k]) { ok = false; break; }
      if (ok) {
        this.cursor = i + 1;
        const w = opts.end ? this.words[i + target.length - 1].e : this.words[i].s;
        return this.u(w);
      }
    }
    throw new Error(`${this.pid}: phrase not found after word ${start}: "${phrase}"`);
  }
  /** UI-comp time the clause's last word ends. */
  ce(c: number): number { return this.u(this.clauses[c].e); }
  cs(c: number): number { return this.u(this.clauses[c].s); }
  /** Length of the UI comp. */
  get length(): number {
    const last = this.words[this.words.length - 1].e;
    return this.u(last) + this.tail;
  }
  /** Audio placements: narration pieces as [srcStart, srcEnd, uStart]. */
  pieces(): [number, number, number][] {
    const cuts = this.gaps.map((g) => g.at);
    const out: [number, number, number][] = [];
    let a = 0;
    for (const c of [...cuts, Infinity]) {
      const b = Math.min(c, this.words[this.words.length - 1].e + 0.6);
      out.push([a, b, this.u(a)]);
      a = c;
      if (!isFinite(c)) break;
    }
    return out;
  }
}
