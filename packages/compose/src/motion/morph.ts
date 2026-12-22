// Turning any shape into any other: letters, icons, words, drawings. Corners go to corners, holes to holes,
// one piece splits into several, and what turns keeps its size on the way instead of collapsing.
import { parsePath, type Path } from '../path/ops.ts';

type P2 = [number, number];
interface Ring { pts: P2[]; area: number; hole: boolean; mid: P2 }
export interface MorphOptions {
  /** What happens to pieces with no partner: `split` parts them from the nearest piece, `grow` from a point. Default split. */
  extra?: 'split' | 'grow';
  /** Points along each outline. Default 160. */
  detail?: number;
  /** Turn shapes the short way round while they change. Default true. */
  turn?: boolean;
}

const sub = (a: P2, b: P2): P2 => [a[0] - b[0], a[1] - b[1]];
const len = (a: P2) => Math.hypot(a[0], a[1]);
const areaOf = (p: P2[]) => { let s = 0; for (let i = 0; i < p.length; i++) { const [a, b] = [p[i]!, p[(i + 1) % p.length]!]; s += a[0] * b[1] - b[0] * a[1]; } return s / 2; };
const middle = (p: P2[]): P2 => { let [x, y, w] = [0, 0, 0]; for (let i = 0; i < p.length; i++) { const [a, b] = [p[i]!, p[(i + 1) % p.length]!]; const l = len(sub(b, a)); x += ((a[0] + b[0]) / 2) * l; y += ((a[1] + b[1]) / 2) * l; w += l; } return w > 0 ? [x / w, y / w] : p[0] ?? [0, 0]; };
const inside = (q: P2, p: P2[]) => { let c = false; for (let i = 0, j = p.length - 1; i < p.length; j = i++) { const [a, b] = [p[i]!, p[j]!]; if (a[1] > q[1] !== b[1] > q[1] && q[0] < ((b[0] - a[0]) * (q[1] - a[1])) / (b[1] - a[1]) + a[0]) c = !c; } return c; };

/** Even points along each outline, with every corner kept exactly. */
function rings(path: Path, n: number): Ring[] {
  const out: Ring[] = [];
  for (const s of path) {
    if (!s.segs.length) continue; const fine: P2[] = []; const corner: boolean[] = [];
    s.segs.forEach((c, i) => { const prev = s.segs[(i + s.segs.length - 1) % s.segs.length]!; const inD = sub([prev[6], prev[7]], [prev[4], prev[5]]); const outD = sub([c[2], c[3]], [c[0], c[1]]); const k = (len(inD) || 1) * (len(outD) || 1); const straight = (inD[0] * outD[0] + inD[1] * outD[1]) / k; const m = 24; for (let j = 0; j < m; j++) { const t = j / m; const u = 1 - t; const [a, b, d, e] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]; fine.push([a * c[0] + b * c[2] + d * c[4] + e * c[6], a * c[1] + b * c[3] + d * c[5] + e * c[7]]); corner.push(j === 0 && straight < 0.9); } });
    const last = s.segs[s.segs.length - 1]!; if (Math.hypot(last[6] - fine[0]![0], last[7] - fine[0]![1]) > 1e-6) { fine.push([last[6], last[7]]); corner.push(true); }
    const at = [0]; for (let i = 0; i < fine.length; i++) at.push(at[i]! + len(sub(fine[(i + 1) % fine.length]!, fine[i]!))); const total = at[fine.length]!; if (total < 1e-9) continue; const pts: P2[] = []; const marks = corner.map((c, i) => (c ? i : -1)).filter((i) => i >= 0); const stops = marks.length ? marks : [0];
    // Between two corners: evenly, as many points as the piece is long.
    stops.forEach((from, k) => { const a = at[from]!; let b = at[stops[(k + 1) % stops.length]!]!; if (b <= a) b += total; const m = Math.max(1, Math.round((n * (b - a)) / total)); for (let j = 0; j < m; j++) { let d = a + ((b - a) * j) / m; if (d >= total) d -= total; let [lo, hi] = [0, fine.length]; while (lo + 1 < hi) { const c = (lo + hi) >> 1; if (at[c]! <= d) lo = c; else hi = c; } const f = (d - at[lo]!) / Math.max(1e-12, at[lo + 1]! - at[lo]!); const [p, q] = [fine[lo]!, fine[(lo + 1) % fine.length]!]; pts.push([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]); } });
    out.push({ pts, area: areaOf(pts), hole: false, mid: middle(pts) });
  }
  // A ring inside an odd number of others is a hole; outer ones run one way, holes the other.
  for (const r of out) { const deep = out.filter((o) => o !== r && Math.abs(o.area) > Math.abs(r.area) && inside(r.pts[0]!, o.pts)).length; r.hole = deep % 2 === 1; if (r.area > 0 === r.hole) { r.pts.reverse(); r.area = -r.area; } }
  return out;
}

/** The upright line a shape mirrors itself on, or null. */
function mirror(p: P2[]): number | null { let [x0, x1, y0, y1] = [Infinity, -Infinity, Infinity, -Infinity]; for (const q of p) { x0 = Math.min(x0, q[0]); x1 = Math.max(x1, q[0]); y0 = Math.min(y0, q[1]); y1 = Math.max(y1, q[1]); } const c = (x0 + x1) / 2; const off = Math.max(x1 - x0, y1 - y0) * 0.02; for (let i = 0; i < p.length; i += 3) { const [x, y] = [2 * c - p[i]![0], p[i]![1]]; if (!p.some((q, j) => { const r = p[(j + 1) % p.length]!; const [dx, dy] = [r[0] - q[0], r[1] - q[1]]; const t = Math.min(1, Math.max(0, ((x - q[0]) * dx + (y - q[1]) * dy) / (dx * dx + dy * dy || 1))); return Math.hypot(q[0] + dx * t - x, q[1] + dy * t - y) < off; })) return null; } return c; }
/** The right half of a mirrored outline, from the top of the line to its foot, the way the outline runs. */
function rightHalf(p: P2[], c: number): P2[] | null { const hits: Array<{ i: number; q: P2 }> = []; p.forEach((q, i) => { const r = p[(i + 1) % p.length]!; if (q[0] - c > 0 !== r[0] - c > 0) { const t = (c - q[0]) / (r[0] - q[0]); hits.push({ i, q: [c, q[1] + (r[1] - q[1]) * t] }); } }); if (hits.length !== 2) return null; hits.sort((u, v) => u.q[1] - v.q[1]); const [top, foot] = hits as [(typeof hits)[0], (typeof hits)[0]]; const out: P2[] = [top.q]; const n = p.length; const fwd = p[(top.i + 1) % n]![0] > c; for (let k = fwd ? (top.i + 1) % n : top.i; ; k = (k + (fwd ? 1 : n - 1)) % n) { out.push(p[k]!); if (k === (fwd ? foot.i : (foot.i + 1) % n)) break; } out.push(foot.q); return out; }

/** The best way round: pairs of points, corners against corners, never crossing. */
function pair(a: P2[], b: P2[], ma: P2, mb: P2): Array<[P2, P2]> {
  // Two shapes that mirror themselves keep doing so all the way: top to top, foot to foot, left as right.
  const [xa, xb] = [mirror(a), mirror(b)]; if (xa !== null && xb !== null) { const [u, v] = [rightHalf(a, xa), rightHalf(b, xb)]; if (u && v) { const half = match(u, v, ma, mb, true); const back = half.slice(1, -1).reverse().map(([p, q]): [P2, P2] => [[2 * xa - p[0], p[1]], [2 * xb - q[0], q[1]]]); const all = [...half, ...back]; return areaOf(all.map((e) => e[0])) * areaOf(a) < 0 ? all.reverse() : all; } }
  return match(a, b, ma, mb, false);
}
/** `open`: lines whose ends belong together, not rings. */
function match(a: P2[], b: P2[], ma: P2, mb: P2, open: boolean): Array<[P2, P2]> {
  const size = (p: P2[], m: P2) => Math.sqrt(p.reduce((s, q) => s + (q[0] - m[0]) ** 2 + (q[1] - m[1]) ** 2, 0) / p.length) || 1; const [sa, sb] = [size(a, ma), size(b, mb)]; const na = a.map((p): P2 => [(p[0] - ma[0]) / sa, (p[1] - ma[1]) / sa]); const nb = b.map((p): P2 => [(p[0] - mb[0]) / sb, (p[1] - mb[1]) / sb]); const dir = (p: P2[]) => p.map((_, i) => { const d = sub(p[(i + 1) % p.length]!, p[(i + p.length - 1) % p.length]!); const l = len(d) || 1; return [d[0] / l, d[1] / l] as P2; }); const [da, db] = [dir(na), dir(nb)];
  const turnAt = (p: P2[]) => p.map((_, i) => { const u = sub(p[i]!, p[(i + p.length - 1) % p.length]!); const v = sub(p[(i + 1) % p.length]!, p[i]!); return Math.atan2(u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]); }); const [ta, tb] = [turnAt(na), turnAt(nb)];
  const cost = (i: number, j: number) => { const [p, q, u, v] = [na[i]!, nb[j]!, da[i]!, db[j]!]; return (p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2 + 0.35 * (1 - (u[0] * v[0] + u[1] * v[1])) + 0.25 * Math.abs(ta[i]! - tb[j]!); };
  const [n, m] = [a.length, b.length]; let shift = 0; let best = Infinity; for (let s = 0; s < (open ? 0 : m); s++) { let c = 0; for (let i = 0; i < n; i += 2) c += cost(i, (s + Math.round((i * m) / n)) % m); if (c < best) { best = c; shift = s; } }
  // Walk both outlines together, each step along one or both, at the least total cost.
  const W = m + 1; const d = new Float64Array((n + 1) * W).fill(Infinity); const from = new Uint8Array((n + 1) * W); d[0] = 0; const band = Math.max(12, Math.ceil(Math.max(n, m) * 0.25)); for (let i = 0; i <= n; i++) for (let j = Math.max(0, Math.floor((i * m) / n) - band); j <= Math.min(m, Math.ceil((i * m) / n) + band); j++) { if (i === 0 && j === 0) continue; const c = cost(i % n, (j + shift) % m); const [x, y, z] = [i > 0 && j > 0 ? d[(i - 1) * W + j - 1]! + c : Infinity, i > 0 ? d[(i - 1) * W + j]! + c * 1.15 + 0.004 : Infinity, j > 0 ? d[i * W + j - 1]! + c * 1.15 + 0.004 : Infinity]; const k = x <= y && x <= z ? 0 : y <= z ? 1 : 2; d[i * W + j] = [x, y, z][k]!; from[i * W + j] = k; }
  const way: Array<[number, number]> = []; { let [i, j] = [n, m]; while (i > 0 || j > 0) { const k = from[i * W + j]!; if (k !== 2) i--; if (k !== 1) j--; way.push([i, j]); } way.reverse(); }
  // Corners hold the two outlines together; between them points are spread evenly on both, so edges stay clean.
  const sharp = (t: number[], i: number) => { const l = t.length; const v = Math.abs(t[i]!); return v > 0.45 && v >= Math.abs(t[(i + 1) % l]!) && v >= Math.abs(t[(i + l - 1) % l]!); }; const best2 = (on: 0 | 1, at: number) => way.filter((w) => w[on] === at).reduce((p, q) => (cost(q[0] % n, (q[1] + shift) % m) < cost(p[0] % n, (p[1] + shift) % m) ? q : p)); let hold: Array<[number, number, number]> = []; for (let i = 0; i < n; i++) if (sharp(ta, i)) { const w = best2(0, i); hold.push([w[0], w[1], Math.abs(ta[i]!) + (sharp(tb, (w[1] + shift) % m) ? 2 : 0)]); } for (let j = 0; j < m; j++) if (sharp(tb, (j + shift) % m)) { const w = best2(1, j); hold.push([w[0], w[1], Math.abs(tb[(j + shift) % m]!) + (sharp(ta, w[0] % n) ? 2 : 0)]); }
  // Strongest first; a corner is dropped when it crowds or crosses one already held.
  hold.sort((p, q) => q[2] - p[2]); const kept: Array<[number, number]> = []; const near = Math.max(2, Math.round(Math.min(n, m) * 0.02)); for (const [i, j] of hold) { if (kept.every(([x, y]) => Math.abs(i - x) >= near && Math.abs(j - y) >= near && i > x === j > y && n - Math.abs(i - x) >= near && m - Math.abs(j - y) >= near)) kept.push([i, j]); } if (open) { const inner = kept.filter(([i, j]) => i >= near && j >= near && i <= n - 1 - near && j <= m - 1 - near); kept.length = 0; kept.push([0, 0], ...inner); } kept.sort((p, q) => p[0] - q[0]); hold = []; if (!kept.length) kept.push([0, 0]);
  const run = (p: P2[], s0: number, s1: number, k: number): P2[] => { const l = p.length; const pts: P2[] = []; for (let i = s0; i <= s1; i++) pts.push(p[((i % l) + l) % l]!); const at = [0]; for (let i = 1; i < pts.length; i++) at.push(at[i - 1]! + len(sub(pts[i]!, pts[i - 1]!))); const all = at[at.length - 1]!; let c = 0; return Array.from({ length: k }, (_, q): P2 => { const d = (all * q) / k; while (c < at.length - 2 && at[c + 1]! < d) c++; const f = all > 0 ? (d - at[c]!) / Math.max(1e-12, at[c + 1]! - at[c]!) : 0; const [u, v] = [pts[c]!, pts[c + 1] ?? pts[c]!]; return [u[0] + (v[0] - u[0]) * f, u[1] + (v[1] - u[1]) * f]; }); };
  const pairs: Array<[P2, P2]> = []; kept.forEach(([i, j], k) => { const [i2, j2] = k + 1 < kept.length ? kept[k + 1]! : open ? [n - 1, m - 1] : [kept[0]![0] + n, kept[0]![1] + m]; const c = Math.max(2, Math.round((i2 - i + j2 - j) / 2)); const [u, v] = [run(a, i, i2, c), run(b, j + shift, j2 + shift, c)]; for (let q = 0; q < c; q++) pairs.push([u[q]!, v[q]!]); }); if (open) pairs.push([a[n - 1]!, b[m - 1]!]); return pairs;
}

interface Piece { pairs: Array<[P2, P2]>; ca: P2; cb: P2; angle: number; scale: number; /** Each pair in the first shape's own frame: start, and where it ends once turn and size are taken out. */ rel: Array<[number, number, number, number]> }

function piece(pairs: Array<[P2, P2]>, turn: boolean): Piece {
  const mean = (k: 0 | 1): P2 => { let [x, y] = [0, 0]; for (const p of pairs) { x += p[k][0]; y += p[k][1]; } return [x / pairs.length, y / pairs.length]; }; const [ca, cb] = [mean(0), mean(1)]; let [c, s, w] = [0, 0, 0]; for (const [p, q] of pairs) { const [u, v] = [sub(p, ca), sub(q, cb)]; c += u[0] * v[0] + u[1] * v[1]; s += u[0] * v[1] - u[1] * v[0]; w += u[0] * u[0] + u[1] * u[1]; }
  // Turn only when the shapes really are alike up to a turn; else a plain change looks calmer.
  const fit = Math.hypot(c, s); const all = Math.sqrt(w * pairs.reduce((e, [, q]) => { const v = sub(q, cb); return e + v[0] * v[0] + v[1] * v[1]; }, 0)) || 1; const angle = turn && fit / all > 0.6 ? Math.atan2(s, c) : 0; const scale = angle !== 0 && w > 0 ? Math.max(0.05, fit / w) : 1; const [co, si] = [Math.cos(-angle) / scale, Math.sin(-angle) / scale];
  return { pairs, ca, cb, angle, scale, rel: pairs.map(([p, q]) => { const [u, v] = [sub(p, ca), sub(q, cb)]; return [u[0], u[1], v[0] * co - v[1] * si, v[0] * si + v[1] * co]; }) };
}

const text = (p: P2[], dp: number) => { const k = 10 ** dp; const r = (v: number) => Math.round(v * k) / k; return `M${p.map((q) => `${r(q[0])} ${r(q[1])}`).join('L')}Z`; };

/**
 * The way from one shape to another, as SVG path data for any t from 0 to 1.
 *
 *   const go = morph(heart, star);  <path d={go(progress)} />
 *
 * Fill with the default (nonzero) rule. At 0 and 1 the shapes are the originals, curve for curve.
 */
export function morph(a: string | Path, b: string | Path, o: MorphOptions = {}): (t: number) => string {
  const n = o.detail ?? 160; const src = typeof a === 'string' ? a : null; const dst = typeof b === 'string' ? b : null; const ra = rings(typeof a === 'string' ? parsePath(a) : a, n); const rb = rings(typeof b === 'string' ? parsePath(b) : b, n); if (!ra.length || !rb.length) throw new Error('morph: a shape without an outline cannot be changed into another');
  const span = (r: Ring[]) => { let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity]; for (const q of r) for (const p of q.pts) { x0 = Math.min(x0, p[0]); y0 = Math.min(y0, p[1]); x1 = Math.max(x1, p[0]); y1 = Math.max(y1, p[1]); } return { x: x0, y: y0, w: x1 - x0 || 1, h: y1 - y0 || 1 }; }; const [ba, bb] = [span(ra), span(rb)]; const where = (r: Ring, s: ReturnType<typeof span>): P2 => [(r.mid[0] - s.x) / s.w, (r.mid[1] - s.y) / s.h]; const pieces: Piece[] = [];
  for (const hole of [false, true]) {
    const [la, lb] = [ra.filter((r) => r.hole === hole), rb.filter((r) => r.hole === hole)]; const far = (x: Ring, y: Ring) => { const [p, q] = [where(x, ba), where(y, bb)]; const [sx, sy] = [Math.sqrt(Math.abs(x.area) / (ba.w * ba.h)), Math.sqrt(Math.abs(y.area) / (bb.w * bb.h))]; return Math.hypot(p[0] - q[0], p[1] - q[1]) + 0.5 * Math.abs(sx - sy); };
    // Nearest partners first, each once; then what is left over.
    const all = la.flatMap((x, i) => lb.map((y, j) => ({ i, j, d: far(x, y) }))).sort((p, q) => p.d - q.d); const [ua, ub] = [new Set<number>(), new Set<number>()]; for (const { i, j } of all) if (!ua.has(i) && !ub.has(j)) { ua.add(i); ub.add(j); pieces.push(piece(pair(la[i]!.pts, lb[j]!.pts, la[i]!.mid, lb[j]!.mid), o.turn !== false)); }
    const rest = (mine: Ring[], used: Set<number>, others: Ring[], flip: boolean) => mine.forEach((r, i) => { if (used.has(i)) return; const near = others.length ? others.reduce((p, q) => ((flip ? far(q, r) : far(r, q)) < (flip ? far(p, r) : far(r, p)) ? q : p)) : null; if (near && (o.extra ?? 'split') === 'split' && !hole) { const p = flip ? pair(near.pts, r.pts, near.mid, r.mid) : pair(r.pts, near.pts, r.mid, near.mid); pieces.push(piece(p, false)); } else { const [sa, sb] = flip ? [bb, ba] : [ba, bb]; const at: P2 = near && !hole ? near.mid : [sb.x + ((r.mid[0] - sa.x) / sa.w) * sb.w, sb.y + ((r.mid[1] - sa.y) / sa.h) * sb.h]; pieces.push(piece(r.pts.map((q): [P2, P2] => (flip ? [at, q] : [q, at])), false)); } }); rest(la, ua, lb, false); rest(lb, ub, la, true);
  }
  const dp = Math.max(0, 3 - Math.floor(Math.log10(Math.max(ba.w, bb.w, ba.h, bb.h))));
  return (t) => { if (t <= 0 && src !== null) return src; if (t >= 1 && dst !== null) return dst; return pieces.map((p) => { const an = p.angle * t; const sc = p.scale ** t; const [c, s] = [Math.cos(an) * sc, Math.sin(an) * sc]; const [mx, my] = [p.ca[0] + (p.cb[0] - p.ca[0]) * t, p.ca[1] + (p.cb[1] - p.ca[1]) * t]; return text(p.rel.map(([x0, y0, x1, y1]): P2 => { const [x, y] = [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t]; return [mx + x * c - y * s, my + x * s + y * c]; }), dp); }).join(''); };
}

/** Outlines of a text from a three.js typeface file (the ones `kin type convert` writes), y pointing down, baseline at 0. */
export function textPath(font: { glyphs: Record<string, { ha: number; o?: string }>; resolution: number; kerning?: Record<string, number> }, text: string, size: number, o: { tracking?: number; align?: 'left' | 'center' | 'right' } = {}): string {
  const k = size / font.resolution; let x = 0; const out: string[] = []; const chars = [...text]; chars.forEach((ch, i) => { const g = font.glyphs[ch] ?? font.glyphs['?']; if (!g) return; const next = chars[i + 1]; if (g.o) { const w = g.o.split(' '); const n = (j: number) => Math.round(Number(w[j]) * k * 1000) / 1000; const p = (j: number) => `${Math.round((x + n(j)) * 1000) / 1000} ${-n(j + 1)}`; let open = false; for (let j = 0; j < w.length;) { const c = w[j++]; if (c === 'm') { if (open) out.push('Z'); out.push(`M${p(j)}`); open = true; j += 2; } else if (c === 'l') { out.push(`L${p(j)}`); j += 2; } else if (c === 'q') { out.push(`Q${p(j + 2)} ${p(j)}`); j += 4; } else if (c === 'b') { out.push(`C${p(j + 2)} ${p(j + 4)} ${p(j)}`); j += 6; } } if (open) out.push('Z'); } x += g.ha * k + (o.tracking ?? 0) * size + (next ? (font.kerning?.[`${ch}${next}`] ?? 0) * k : 0); }); const shift = o.align === 'center' ? -x / 2 : o.align === 'right' ? -x : 0; return shift ? out.join('').replace(/(-?[\d.]+) (-?[\d.]+)/g, (_, a: string, b: string) => `${Math.round((Number(a) + shift) * 1000) / 1000} ${b}`) : out.join('');
}
