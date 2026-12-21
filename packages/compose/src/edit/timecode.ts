/**
 * Timecode <-> frame conversion. Frames count from 00:00:00:00. Pure, no dependencies.
 */
export interface Rate { num: number; den: number } // 24/1, 24000/1001, 25/1, 30000/1001, 30/1, 50/1, 60000/1001, 60/1

// Labels run at the nominal rate: 29.97 -> 30, 59.94 -> 60, 23.976 -> 24.
const nominal = (r: Rate) => Math.round(r.num / r.den);
// Drop frame exists only at 29.97 and 59.94.
const dropOk = (r: Rate, drop: boolean) => drop && r.den === 1001 && [30, 60].includes(nominal(r));
// Labels skipped at the start of each minute (2 or 4), except each tenth minute.
const skipOf = (r: Rate) => nominal(r) / 15;

export function parseTimecode(tc: string, rate: Rate, drop = false): number {
  const m = /^(\d+):(\d{1,2}):(\d{1,2})([:;.])(\d{1,3})$/.exec(tc.trim());
  if (!m) throw new Error(`bad timecode: ${tc}`);
  const h = +m[1], mi = +m[2], s = +m[3], f = +m[5];
  const base = nominal(rate), df = dropOk(rate, drop || m[4] !== ':');
  const tm = h * 60 + mi; // total minutes
  if (mi > 59 || s > 59 || f >= base) throw new Error(`timecode out of range: ${tc}`);
  if (df && s === 0 && f < skipOf(rate) && tm % 10 !== 0) throw new Error(`timecode skipped by drop frame: ${tc}`);
  const n = (tm * 60 + s) * base + f;
  return df ? n - skipOf(rate) * (tm - Math.floor(tm / 10)) : n;
}

export function formatTimecode(frame: number, rate: Rate, drop = false): string {
  const base = nominal(rate), df = dropOk(rate, drop), skip = skipOf(rate);
  let n = frame;
  if (df) { // add back the labels that drop frame skips before this frame
    const per10 = base * 600 - skip * 9, per1 = base * 60 - skip;
    const d = Math.floor(frame / per10), m = frame % per10;
    n = frame + skip * 9 * d + (m > skip ? skip * Math.floor((m - skip) / per1) : 0);
  }
  const f = n % base, s = Math.floor(n / base) % 60, mi = Math.floor(n / (base * 60)) % 60, h = Math.floor(n / (base * 3600));
  const p = (x: number) => String(x).padStart(2, '0');
  return `${p(h)}:${p(mi)}:${p(s)}${df ? ';' : ':'}${p(f)}`;
}
