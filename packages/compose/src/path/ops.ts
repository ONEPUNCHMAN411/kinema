// Path operators: SVG path parsing, measuring, trimming, offsetting, corner rounding, wiggle, repeat.
// Every segment is a cubic; a straight line is a cubic with its handles on the line.

/** One cubic Bezier: x0,y0, x1,y1, x2,y2, x3,y3. */
export type Cubic = [number, number, number, number, number, number, number, number];
export interface SubPath { segs: Cubic[]; closed: boolean }
export type Path = SubPath[];

type P2 = [number, number];
const EPS = 1e-9;
const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
// Trim cut points land on exact joints; rounding stops 1e-16 float noise from breaking exact equality.
const snap = (v: number) => Math.round(v * 1e9) / 1e9;
const pt = (c: Cubic, i: number): P2 => [c[2 * i]!, c[2 * i + 1]!];
const cub = (...p: P2[]) => p.flat() as Cubic;
const lerp = (a: P2, b: P2, t: number): P2 => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
const dist = (a: P2, b: P2) => Math.hypot(b[0] - a[0], b[1] - a[1]);
const unit = (v: P2): P2 => { const l = Math.hypot(v[0], v[1]) || 1; return [v[0] / l, v[1] / l]; };
const line = (a: P2, b: P2): Cubic => cub(a, lerp(a, b, 1 / 3), lerp(a, b, 2 / 3), b);
const bez = (c: Cubic, t: number): P2 => {
  const u = 1 - t, a = u * u * u, b = 3 * u * u * t, e = 3 * u * t * t, f = t * t * t;
  return [a * c[0] + b * c[2] + e * c[4] + f * c[6], a * c[1] + b * c[3] + e * c[5] + f * c[7]];
};
const deriv = (c: Cubic, t: number): P2 => {
  const u = 1 - t, a = 3 * u * u, b = 6 * u * t, e = 3 * t * t;
  return [a * (c[2] - c[0]) + b * (c[4] - c[2]) + e * (c[6] - c[4]), a * (c[3] - c[1]) + b * (c[5] - c[3]) + e * (c[7] - c[5])];
};
/** Unit tangent; falls back to the chord where the handle is zero. */
const tan = (c: Cubic, t: number): P2 => {
  const d = deriv(c, t);
  return Math.hypot(d[0], d[1]) > 1e-12 ? unit(d) : unit([c[6] - c[0], c[7] - c[1]]);
};
const split = (c: Cubic, t: number): [Cubic, Cubic] => {
  const [p0, p1, p2, p3] = [0, 1, 2, 3].map((i) => pt(c, i));
  const a = lerp(p0!, p1!, t), b = lerp(p1!, p2!, t), d = lerp(p2!, p3!, t);
  const e = lerp(a, b, t), f = lerp(b, d, t), g = lerp(e, f, t);
  return [cub(p0!, a, e, g), cub(g, f, d, p3!)];
};
/** Part of the cubic between parameters u0 and u1. */
const sub = (c: Cubic, u0: number, u1: number): Cubic => {
  const r = u0 > 0 ? split(c, u0)[1] : c;
  return u1 >= 1 ? r : split(r, (u1 - u0) / (1 - u0))[0];
};

// 5-point Gauss-Legendre on [-1, 1], as [weight, node].
const GL: P2[] = [[0.5688888888888889, 0], [0.4786286704993665, 0.5384693101056831], [0.4786286704993665, -0.5384693101056831], [0.2369268850561891, 0.906179845938664], [0.2369268850561891, -0.906179845938664]];
const glLen = (c: Cubic) => GL.reduce((s, [w, x]) => { const d = deriv(c, (x + 1) / 2); return s + w * Math.hypot(d[0], d[1]); }, 0) / 2;
/** Exact arc length by adaptive splitting until the halves agree with the whole. */
const cubicLen = (c: Cubic, depth = 0): number => {
  const whole = glLen(c), [a, b] = split(c, 0.5), halves = glLen(a) + glLen(b);
  return depth > 12 || Math.abs(halves - whole) <= EPS * Math.max(1, halves) ? halves : cubicLen(a, depth + 1) + cubicLen(b, depth + 1);
};
/** Parameter u at which the arc length from the start reaches s (bisection on partial length). */
const cutLen = (c: Cubic, s: number): number => {
  if (s <= 0) return 0;
  if (s >= cubicLen(c)) return 1;
  let lo = 0, hi = 1;
  for (let k = 0; k < 40; k++) { const m = (lo + hi) / 2; if (cubicLen(split(c, m)[0]) < s) lo = m; else hi = m; }
  return (lo + hi) / 2;
};
/** Point and direction at arc length s0 along a chain of cubics. */
const at = (segs: Cubic[], lens: number[], s0: number) => {
  let i = 0, s = s0;
  while (i < segs.length - 1 && s > lens[i]!) s -= lens[i++]!;
  const c = segs[i]!, u = cutLen(c, s), [x, y] = bez(c, u), [dx, dy] = deriv(c, u);
  return { x, y, angle: Math.hypot(dx, dy) > 1e-12 ? Math.atan2(dy, dx) : Math.atan2(c[7] - c[1], c[6] - c[0]) };
};
const isLine = (c: Cubic) => {
  const l = dist(pt(c, 0), pt(c, 3)) || 1, tol = EPS * Math.max(1, l);
  const off = (p: P2) => Math.abs((p[0] - c[0]) * (c[7] - c[1]) - (p[1] - c[1]) * (c[6] - c[0])) / l;
  return off(pt(c, 1)) < tol && off(pt(c, 2)) < tol;
};

/** Points of an SVG arc on the unit circle scaled to rx, ry and rotated by phi; pieces of at most 90 degrees. */
const arcCubics = (cx: number, cy: number, rx: number, ry: number, phi: number, a0: number, da: number): Cubic[] => {
  const n = Math.max(1, Math.ceil(Math.abs(da) / (Math.PI / 2) - 1e-9)), h = da / n, k = (4 / 3) * Math.tan(h / 4);
  const cs = Math.cos(phi), sn = Math.sin(phi);
  const P = (a: number): P2 => [cx + cs * rx * Math.cos(a) - sn * ry * Math.sin(a), cy + sn * rx * Math.cos(a) + cs * ry * Math.sin(a)];
  const D = (a: number): P2 => [-cs * rx * Math.sin(a) - sn * ry * Math.cos(a), -sn * rx * Math.sin(a) + cs * ry * Math.cos(a)];
  return Array.from({ length: n }, (_, i) => {
    const a = a0 + i * h, b = a + h, p0 = P(a), p3 = P(b), d0 = D(a), d3 = D(b);
    return cub(p0, [p0[0] + k * d0[0], p0[1] + k * d0[1]], [p3[0] - k * d3[0], p3[1] - k * d3[1]], p3);
  });
};
/** SVG endpoint-to-centre arc conversion (spec F.6.5). */
const arcTo = (x1: number, y1: number, rx0: number, ry0: number, deg: number, fa: number, fs: number, x2: number, y2: number): Cubic[] => {
  const phi = (deg * Math.PI) / 180, cs = Math.cos(phi), sn = Math.sin(phi);
  const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2, x1p = cs * dx + sn * dy, y1p = -sn * dx + cs * dy;
  let rx = Math.abs(rx0), ry = Math.abs(ry0);
  const lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lam > 1) { rx *= Math.sqrt(lam); ry *= Math.sqrt(lam); }
  const num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p, den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
  const co = (fa === fs ? -1 : 1) * Math.sqrt(Math.max(0, num / den));
  const cxp = (co * rx * y1p) / ry, cyp = (-co * ry * x1p) / rx;
  const cx = cs * cxp - sn * cyp + (x1 + x2) / 2, cy = sn * cxp + cs * cyp + (y1 + y2) / 2;
  const ux = (x1p - cxp) / rx, uy = (y1p - cyp) / ry, vx = (-x1p - cxp) / rx, vy = (-y1p - cyp) / ry;
  const a0 = Math.atan2(uy, ux);
  let da = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
  if (!fs && da > 0) da -= 2 * Math.PI;
  else if (fs && da < 0) da += 2 * Math.PI;
  return arcCubics(cx, cy, rx, ry, phi, a0, da);
};

export function parsePath(d: string): Path {
  const out: Path = [], re = /[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/iy;
  let i = 0, cmd = '', x = 0, y = 0, sx = 0, sy = 0, kind = '', qx = 0, qy = 0;
  let cur: SubPath | undefined;
  const skip = () => { while (i < d.length && /[\s,]/.test(d[i]!)) i++; };
  const num = () => { skip(); re.lastIndex = i; const m = re.exec(d); if (!m) throw new Error(`path: number expected at ${i}`); i += m[0].length; return +m[0]; };
  const flag = () => { skip(); const c = d[i++]; if (c !== '0' && c !== '1') throw new Error(`path: flag expected at ${i}`); return +c; };
  const add = (c: Cubic) => { if (!cur) out.push((cur = { segs: [], closed: false })); cur.segs.push(c); x = c[6]; y = c[7]; };
  for (skip(); i < d.length; skip()) {
    if (/[a-z]/i.test(d[i]!)) cmd = d[i++]!;
    else if (!cmd || cmd === 'Z' || cmd === 'z') throw new Error(`path: unexpected token at ${i}`);
    else if (cmd === 'M') cmd = 'L';
    else if (cmd === 'm') cmd = 'l';
    const U = cmd.toUpperCase(), rel = cmd !== U, bx = rel ? x : 0, by = rel ? y : 0, pk = kind;
    kind = '';
    switch (U) {
      case 'M': x = bx + num(); y = by + num(); sx = x; sy = y; out.push((cur = { segs: [], closed: false })); break;
      case 'Z': if (cur && (x !== sx || y !== sy)) cur.segs.push(line([x, y], [sx, sy])); if (cur) cur.closed = true; x = sx; y = sy; cur = undefined; break;
      case 'L': add(line([x, y], [bx + num(), by + num()])); break;
      case 'H': add(line([x, y], [bx + num(), y])); break;
      case 'V': add(line([x, y], [x, by + num()])); break;
      case 'C': {
        const a: P2 = [bx + num(), by + num()], b: P2 = [bx + num(), by + num()], e: P2 = [bx + num(), by + num()];
        add(cub([x, y], a, b, e)); kind = 'C'; qx = b[0]; qy = b[1]; break;
      }
      case 'S': {
        const a: P2 = pk === 'C' ? [2 * x - qx, 2 * y - qy] : [x, y];
        const b: P2 = [bx + num(), by + num()], e: P2 = [bx + num(), by + num()];
        add(cub([x, y], a, b, e)); kind = 'C'; qx = b[0]; qy = b[1]; break;
      }
      case 'Q': {
        const q: P2 = [bx + num(), by + num()], e: P2 = [bx + num(), by + num()];
        add(cub([x, y], lerp([x, y], q, 2 / 3), lerp(e, q, 2 / 3), e)); kind = 'Q'; qx = q[0]; qy = q[1]; break;
      }
      case 'T': {
        const q: P2 = pk === 'Q' ? [2 * x - qx, 2 * y - qy] : [x, y];
        const e: P2 = [bx + num(), by + num()];
        add(cub([x, y], lerp([x, y], q, 2 / 3), lerp(e, q, 2 / 3), e)); kind = 'Q'; qx = q[0]; qy = q[1]; break;
      }
      case 'A': {
        const rx = num(), ry = num(), ph = num(), fa = flag(), fs = flag(), e: P2 = [bx + num(), by + num()];
        if (e[0] === x && e[1] === y) break;
        if (!rx || !ry) add(line([x, y], e));
        else for (const c of arcTo(x, y, rx, ry, ph, fa, fs, e[0], e[1])) add(c);
        x = e[0]; y = e[1]; break;
      }
      default: throw new Error(`path: unknown command ${cmd}`);
    }
  }
  return out.filter((s) => s.segs.length > 0);
}

export function toPathData(p: Path, digits = 3): string {
  const f = (v: number) => String(+v.toFixed(digits));
  return p.filter((s) => s.segs.length > 0).map((s) => {
    const sx = f(s.segs[0]![0]), sy = f(s.segs[0]![1]);
    let segs = s.segs, tail = '';
    if (s.closed) {
      // a closing line is written as Z, so drop it when it already ends at the start
      const last = segs.at(-1)!;
      if (isLine(last) && f(last[6]) === sx && f(last[7]) === sy) segs = segs.slice(0, -1);
      tail = 'Z';
    }
    const body = segs.map((c) => (isLine(c) ? `L${f(c[6])} ${f(c[7])}` : `C${f(c[2])} ${f(c[3])} ${f(c[4])} ${f(c[5])} ${f(c[6])} ${f(c[7])}`)).join('');
    return `M${sx} ${sy}${body}${tail}`;
  }).join('');
}

export function pathLength(p: Path): number {
  return p.reduce((a, s) => a + s.segs.reduce((b, c) => b + cubicLen(c), 0), 0);
}

export function pointAt(p: Path, t: number): { x: number; y: number; angle: number } {
  const segs = p.flatMap((s) => s.segs);
  if (!segs.length) return { x: 0, y: 0, angle: 0 };
  const lens = segs.map((c) => cubicLen(c)), total = lens.reduce((a, b) => a + b, 0);
  return at(segs, lens, clamp01(t) * total);
}

/** Cut one line (a chain of subpaths) at a start..end share of its length. */
const trimLine = (g: Path, start: number, end: number, offset: number): Path => {
  if (Math.abs(end - start) >= 1) return g.map((s) => ({ closed: s.closed, segs: [...s.segs] }));
  const lens = g.map((s) => s.segs.map((c) => cubicLen(c))), total = lens.flat().reduce((a, b) => a + b, 0);
  const m = (v: number) => ((v % 1) + 1) % 1;
  const a = m(start + offset);
  let b = m(end + offset);
  if (!total || a === b) return [];
  if (b === 0) b = 1;
  // a range that wraps past the seam becomes two pieces, joined when the whole line is one closed subpath
  const ivs: P2[] = a < b ? [[a, b]] : [[a, 1], [0, b]];
  const whole = g.length === 1 && g[0]!.closed;
  const out: Path = [];
  let cur: Cubic[] = [], curK = -1;
  const flush = () => { if (cur.length) out.push({ segs: cur, closed: false }); cur = []; curK = -1; };
  for (const [u0, u1] of ivs) {
    if (!whole) flush();
    const x0 = u0 * total, x1 = u1 * total;
    let cum = 0;
    g.forEach((s, k) => s.segs.forEach((c, i) => {
      const l = lens[k]![i]!, lo = Math.max(x0, cum), hi = Math.min(x1, cum + l);
      if (hi > lo) {
        if (k !== curK) { flush(); curK = k; }
        const q = sub(c, lo <= cum ? 0 : cutLen(c, lo - cum), hi >= cum + l ? 1 : cutLen(c, hi - cum));
        for (const j of [0, 1, 6, 7]) q[j] = snap(q[j]!);
        cur.push(q);
      }
      cum += l;
    }));
  }
  flush();
  return out;
};

/** Keep the part between start and end (0..1 of true length). offset shifts both and wraps around. 'all' treats all subpaths as one line in order, 'each' trims every subpath by itself. start > end after wrapping keeps both ends of the line. On a closed subpath a piece across the seam is ONE joined subpath. */
export function trimPath(p: Path, start: number, end: number, offset = 0, mode: 'all' | 'each' = 'all'): Path {
  const groups = mode === 'each' ? p.map((s) => [s]) : [p];
  return groups.flatMap((g) => trimLine(g, start, end, offset));
}

const signedArea = (s: SubPath) => {
  const q = s.segs.flatMap((c) => [0, 0.25, 0.5, 0.75].map((t) => bez(c, t)));
  return q.reduce((a, p, i) => { const r = q[(i + 1) % q.length]!; return a + p[0] * r[1] - r[0] * p[1]; }, 0);
};

/** Offset of one cubic, split until the offset cubic is within tol of the true offset at sample points. */
const offsetCubic = (c: Cubic, d: number, f: number, tol: number, depth = 0): Cubic[] => {
  const nrm = (t: number): P2 => { const v = tan(c, t); return [f * v[1], -f * v[0]]; };
  const p0 = pt(c, 0), p3 = pt(c, 3), n0 = nrm(0), n1 = nrm(1);
  const q0: P2 = [p0[0] + d * n0[0], p0[1] + d * n0[1]], q3: P2 = [p3[0] + d * n1[0], p3[1] + d * n1[1]];
  const ch = dist(p0, p3), k = ch > 1e-12 ? dist(q0, q3) / ch : 1;
  const a = cub(q0, [q0[0] + (c[2] - c[0]) * k, q0[1] + (c[3] - c[1]) * k], [q3[0] + (c[4] - c[6]) * k, q3[1] + (c[5] - c[7]) * k], q3);
  const err = Math.max(...[0.25, 0.5, 0.75].map((t) => {
    const [x, y] = bez(c, t), n = nrm(t), [u, v] = bez(a, t);
    return Math.hypot(u - (x + d * n[0]), v - (y + d * n[1]));
  }));
  if (err <= tol || depth > 12) return [a];
  const [l, r] = split(c, 0.5);
  return [...offsetCubic(l, d, f, tol, depth + 1), ...offsetCubic(r, d, f, tol, depth + 1)];
};

/** Where two cubics cross near their shared corner: best polyline crossing, then Newton on both parameters. */
const hit = (a: Cubic, b: Cubic): P2 | null => {
  const N = 12;
  const pa = Array.from({ length: N + 1 }, (_, i) => bez(a, i / N)), pb = Array.from({ length: N + 1 }, (_, i) => bez(b, i / N));
  let best: P2 | null = null, score = Infinity;
  for (let i = 0; i < N; i++) for (let j = 0; j < N; j++) {
    const p = pa[i]!, q = pa[i + 1]!, r = pb[j]!, s = pb[j + 1]!;
    const den = (q[0] - p[0]) * (s[1] - r[1]) - (q[1] - p[1]) * (s[0] - r[0]);
    if (Math.abs(den) < 1e-12) continue;
    const t = ((r[0] - p[0]) * (s[1] - r[1]) - (r[1] - p[1]) * (s[0] - r[0])) / den;
    const w = ((r[0] - p[0]) * (q[1] - p[1]) - (r[1] - p[1]) * (q[0] - p[0])) / den;
    if (t < 0 || t > 1 || w < 0 || w > 1) continue;
    const u = (i + t) / N, v = (j + w) / N;
    if (1 - u + v < score) { score = 1 - u + v; best = [u, v]; }
  }
  if (!best) return null;
  let [u, v] = best as P2;
  for (let k = 0; k < 30; k++) {
    const A = bez(a, u), B = bez(b, v), da = deriv(a, u), db = deriv(b, v);
    const fx = A[0] - B[0], fy = A[1] - B[1];
    const det = -da[0] * db[1] + db[0] * da[1];
    if (Math.abs(det) < 1e-14) break;
    const du = ((-fx) * (-db[1]) - (-db[0]) * (-fy)) / det, dv = (da[0] * (-fy) - da[1] * (-fx)) / det;
    u = clamp01(u + du); v = clamp01(v + dv);
    if (Math.abs(du) + Math.abs(dv) < 1e-13) break;
  }
  return dist(bez(a, u), bez(b, v)) < 1e-6 ? [u, v] : null;
};

/** Join pieces on the outer side of a corner at P, from offset point A to offset point B (both at distance |d|). */
const joinOuter = (P: P2, A: P2, B: P2, d: number, join: string, ml: number): Cubic[] => {
  const r = Math.abs(d), u1 = unit([A[0] - P[0], A[1] - P[1]]), u2 = unit([B[0] - P[0], B[1] - P[1]]);
  const dot = u1[0] * u2[0] + u1[1] * u2[1], ch = Math.sqrt((1 + dot) / 2);
  if (join === 'round') {
    const a0 = Math.atan2(u1[1], u1[0]);
    const da = ((Math.atan2(u2[1], u2[0]) - a0 + 3 * Math.PI) % (2 * Math.PI)) - Math.PI;
    return arcCubics(P[0], P[1], r, r, 0, a0, da);
  }
  if (join === 'miter' && ch > 1e-9 && 1 / ch <= ml) {
    const m: P2 = [P[0] + (r * (u1[0] + u2[0])) / (1 + dot), P[1] + (r * (u1[1] + u2[1])) / (1 + dot)];
    return [line(A, m), line(m, B)];
  }
  return [line(A, B)];
};

const offsetSub = (s: SubPath, d: number, join: string, ml: number, tol: number): SubPath => {
  // f = +1 for counter-clockwise outlines; d > 0 then moves to the outside whatever the winding
  const f = signedArea(s) < 0 ? -1 : 1, n = s.segs.length, sg = Math.sign(d);
  const pieces = s.segs.map((c) => offsetCubic(c, d, f, tol));
  const J: Cubic[][] = s.segs.map(() => []);
  for (let i = s.closed ? 0 : 1; i < n; i++) {
    const pv = (i - 1 + n) % n, pa = pieces[pv]!, pb = pieces[i]!;
    const A = pt(pa.at(-1)!, 3), B = pt(pb[0]!, 0), P = pt(s.segs[i]!, 0);
    if (dist(A, B) < EPS) continue;
    const tp = tan(s.segs[pv]!, 1), tn = tan(s.segs[i]!, 0);
    if ((tp[0] * tn[1] - tp[1] * tn[0]) * f * sg <= 0) {
      // inner corner: the two neighbours overlap, so cut each at their meeting point
      const h = hit(pa.at(-1)!, pb[0]!);
      if (h) { pa[pa.length - 1] = sub(pa.at(-1)!, 0, h[0]); pb[0] = sub(pb[0]!, h[1], 1); }
      else J[i] = [line(A, B)];
    } else J[i] = joinOuter(P, A, B, d, join, ml);
  }
  const out: Cubic[] = [];
  pieces.forEach((pc, i) => out.push(...(i ? J[i]! : []), ...pc));
  if (s.closed) out.push(...J[0]!);
  return { closed: s.closed, segs: out };
};

/** Move the outline sideways. Positive makes a closed shape larger whatever its winding. Curves stay within `tolerance` (default 0.05) of the true offset. Joins on outer corners: 'miter' (limit 4, then bevel), 'round', 'bevel'. */
export function offsetPath(p: Path, distance: number, o: { join?: 'miter' | 'round' | 'bevel'; miterLimit?: number; tolerance?: number } = {}): Path {
  const { join = 'miter', miterLimit = 4, tolerance = 0.05 } = o;
  if (distance === 0) return p.map((s) => ({ closed: s.closed, segs: [...s.segs] }));
  // A shape inside another is a hole, one inside that is solid again: when the shape grows, its holes shrink.
  const rings = p.map((s) => (s.closed ? s.segs.flatMap((c) => [0, 0.25, 0.5, 0.75].map((t) => bez(c, t))) : []));
  const within = (q: P2, ring: P2[]) => ring.reduce((n, [x, y], i) => { const [u, v] = ring[(i + 1) % ring.length]!; return (y > q[1]) !== (v > q[1]) && q[0] < ((u - x) * (q[1] - y)) / (v - y) + x ? !n : n; }, false);
  return p.map((s, i) => { const hole = s.closed && rings.filter((r, j) => j !== i && r.length > 2 && within(rings[i]![0]!, r)).length % 2 === 1; return offsetSub(s, hole ? -distance : distance, join, miterLimit, tolerance); }).filter((s) => s.segs.length > 0);
}

/** Round corners between segments (where direction changes by more than 1 degree). The radius shrinks so neighbouring corners never overlap. */
export function roundCorners(p: Path, radius: number): Path {
  return p.map((s) => {
    const n = s.segs.length, L = s.segs.map((c) => cubicLen(c));
    // th[i]: turn angle at the start of segment i; corner i sits there
    const th = s.segs.map((_, i) => {
      const a = tan(s.segs[(i - 1 + n) % n]!, 1), b = tan(s.segs[i]!, 0);
      return Math.acos(Math.max(-1, Math.min(1, a[0] * b[0] + a[1] * b[1])));
    });
    // tangent length: at most half of each neighbouring segment, so corners never overlap
    const T = s.segs.map((_, i) => (!s.closed && i === 0) || th[i]! <= Math.PI / 180 ? 0 : Math.min(radius * Math.tan(th[i]! / 2), L[(i - 1 + n) % n]! / 2, L[i]! / 2));
    const tEnd = (i: number) => (!s.closed && i === n - 1 ? 0 : T[(i + 1) % n]!);
    const mid = s.segs.map((c, i) => sub(c, T[i]! > 0 ? cutLen(c, T[i]!) : 0, tEnd(i) > 0 ? cutLen(c, L[i]! - tEnd(i)) : 1));
    const fil: Cubic[][] = s.segs.map(() => []);
    for (let i = 0; i < n; i++) {
      if (!T[i]) continue;
      // corner tangents come from the untrimmed segments: a fully consumed piece has no direction
      const pv = (i - 1 + n) % n, A = pt(mid[pv]!, 3), B = pt(mid[i]!, 0), tA = tan(s.segs[pv]!, 1), tB = tan(s.segs[i]!, 0);
      // one cubic per corner: handle length of a circular arc with tangent length T
      const h = ((4 / 3) * Math.tan(th[i]! / 4) * T[i]!) / Math.tan(th[i]! / 2);
      fil[i] = [cub(A, [A[0] + tA[0] * h, A[1] + tA[1] * h], [B[0] - tB[0] * h, B[1] - tB[1] * h], B)];
    }
    const out: Cubic[] = [];
    mid.forEach((m, i) => out.push(...(i ? fil[i]! : []), m));
    out.push(...fil[0]!);
    return { closed: s.closed, segs: out };
  });
}

/** Displace points along the path with smooth noise. Same seed and time: same result. Continuous in time. `detail` = points per 100 units of length. size 0 returns the same shape. Closed paths stay closed without a jump at the seam. */
export function wigglePath(p: Path, o: { size: number; detail?: number; seed?: number; time?: number; smooth?: boolean }): Path {
  const { size, detail = 20, seed = 0, time = 0, smooth = true } = o;
  const copy = () => p.map((s) => ({ closed: s.closed, segs: [...s.segs] }));
  if (size === 0) return copy();
  const fade = (t: number) => (smooth ? t * t * (3 - 2 * t) : t);
  const hash = (i: number, j: number, a: number) => { const v = Math.sin(i * 127.1 + j * 311.7 + (seed * 2 + a) * 74.7) * 43758.5453; return (v - Math.floor(v)) * 2 - 1; };
  return p.map((s) => {
    const lens = s.segs.map((c) => cubicLen(c)), total = lens.reduce((a, b) => a + b, 0);
    if (!total) return { closed: s.closed, segs: [...s.segs] };
    // value noise on a lattice of N cells around the length; N is whole so closed paths wrap seamlessly
    const N = Math.max(3, Math.round(total / 20)), cell = total / N;
    const noise = (x: number, y: number, a: number) => {
      const i = Math.floor(x), j = Math.floor(y), fx = fade(x - i), fy = fade(y - j);
      const h = (u: number, v: number) => hash(((u % N) + N) % N, v, a);
      return (h(i, j) * (1 - fx) + h(i + 1, j) * fx) * (1 - fy) + (h(i, j + 1) * (1 - fx) + h(i + 1, j + 1) * fx) * fy;
    };
    const n = Math.max(3, Math.ceil((total / 100) * detail)), pts: P2[] = [];
    for (let j = 0; j < (s.closed ? n : n + 1); j++) {
      const sl = (j * total) / n, q = at(s.segs, lens, sl), x = sl / cell;
      pts.push([q.x + size * noise(x, time, 0), q.y + size * noise(x, time, 1)]);
    }
    const segs: Cubic[] = [];
    for (let j = 0; j + 1 < pts.length; j++) segs.push(line(pts[j]!, pts[j + 1]!));
    if (s.closed) segs.push(line(pts.at(-1)!, pts[0]!));
    return { closed: s.closed, segs };
  });
}

/** Copies, each moved, turned (degrees) and scaled once more than the last, about `anchor`. copies 1 = the original. */
export function repeatPath(p: Path, o: { copies: number; move?: P2; rotate?: number; scale?: number; anchor?: P2 }): Path {
  const { copies, move = [0, 0], rotate = 0, scale = 1, anchor = [0, 0] } = o;
  const out: Path = [];
  for (let k = 0; k < copies; k++) {
    const a = (rotate * k * Math.PI) / 180, s = scale ** k, c = s * Math.cos(a), sn = s * Math.sin(a);
    const T = (q: P2): P2 => {
      const dx = q[0] - anchor[0], dy = q[1] - anchor[1];
      return [anchor[0] + c * dx - sn * dy + move[0] * k, anchor[1] + sn * dx + c * dy + move[1] * k];
    };
    for (const sp of p) out.push({ closed: sp.closed, segs: sp.segs.map((g) => cub(T(pt(g, 0)), T(pt(g, 1)), T(pt(g, 2)), T(pt(g, 3)))) });
  }
  return out;
}
