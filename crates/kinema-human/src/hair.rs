//! Hair as single strands: where it grows, how it is cut and combed, how it falls over head and shoulders.
use crate::data::*;
use crate::skin::Pic;
use crate::v::*;
use kinema_sim::par;
use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    /// buzz crop sidepart quiff messy bob long wavy curly afro ponytail bun bald
    pub cut: String,
    pub colour: String, pub grey: f32,
    /// Factors on the cut's own numbers, 1 is as cut.
    pub length: f32, pub volume: f32, pub curl: Option<f32>, pub frizz: Option<f32>,
    /// Where the parting lies: -1 their right ear, 0 the middle, 1 the left.
    pub part: Option<f32>,
    pub strands: usize, /** Millimetres; real hair is 0.05 to 0.1. */ pub thick: f32, pub seed: u64,
}
impl Default for Style { fn default() -> Self { Style { cut: "crop".into(), colour: "darkbrown".into(), grey: 0.0, length: 1.0, volume: 1.0, curl: None, frizz: None, part: None, strands: 60_000, thick: 0.1, seed: 1 } } }
#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Beard { /** stubble short full goatee moustache */ pub cut: String, pub colour: Option<String>, pub length: f32, pub grey: f32 }
impl Default for Beard { fn default() -> Self { Beard { cut: "short".into(), colour: None, length: 1.0, grey: 0.0 } } }

pub const CUTS: [&str; 13] = ["buzz", "crop", "sidepart", "quiff", "messy", "bob", "long", "wavy", "curly", "afro", "ponytail", "bun", "bald"];
/// Colours as light comes back from a full head of it (linear).
pub const COLOURS: [(&str, V3); 13] = [("black", [0.0075, 0.0065, 0.0065]), ("darkbrown", [0.027, 0.0155, 0.0095]), ("brown", [0.068, 0.036, 0.0185]), ("lightbrown", [0.155, 0.088, 0.044]), ("auburn", [0.115, 0.034, 0.013]), ("red", [0.24, 0.07, 0.018]), ("ginger", [0.36, 0.135, 0.036]), ("darkblond", [0.24, 0.155, 0.077]), ("blond", [0.44, 0.31, 0.165]), ("platinum", [0.66, 0.565, 0.41]), ("grey", [0.33, 0.325, 0.32]), ("white", [0.72, 0.71, 0.69]), ("blue", [0.02, 0.05, 0.25])];
pub fn colour(n: &str) -> Res<V3> { COLOURS.iter().find(|c| c.0 == n).map(|c| c.1).ok_or_else(|| format!("no hair colour {n}; there are {}", COLOURS.map(|c| c.0).join(", "))) }

/// Strands with the same number of points each.
#[derive(Default, Clone)]
pub struct Strands { pub per: usize, pub points: Vec<V3>, /** Thickness of each, metres. */ pub thick: Vec<f32>, /** How far its shade differs, and whether it is grey. */ pub shade: Vec<[f32; 2]>, /** The guides it follows. */ pub on: Vec<([u32; 3], V3)>, pub guides: Vec<u32> }

/// How far a point is from the skin, in a box around head and shoulders.
pub struct Near { low: V3, step: f32, n: [usize; 3], v: Vec<f32> }
impl Near {
    pub fn of(points: &[V3], tris: &[[u32; 3]], low: V3, high: V3, step: f32) -> Near {
        let n: [usize; 3] = std::array::from_fn(|k| ((high[k] - low[k]) / step).ceil() as usize + 1); let band = 0.03f32; let slab = n[0] * n[1]; let mut v = vec![f32::NAN; slab * n[2]]; let mut per: Vec<Vec<u32>> = vec![vec![]; n[2]];
        for (i, t) in tris.iter().enumerate() { let z = t.map(|j| points[j as usize][2]); let (a, b) = (z.iter().copied().fold(f32::MAX, f32::min) - band, z.iter().copied().fold(f32::MIN, f32::max) + band); let (a, b) = (((a - low[2]) / step).ceil().max(0.0) as usize, ((b - low[2]) / step).floor()); if b < 0.0 { continue; } for p in per.iter_mut().take((b as usize + 1).min(n[2])).skip(a) { p.push(i as u32); } }
        par::chunks(&mut v, slab, |z, plane| for &t in &per[z] { let q = tris[t as usize].map(|j| points[j as usize]); let nm = unit(cross(sub(q[1], q[0]), sub(q[2], q[0]))); let r = |k: usize| { let (a, b) = (q.iter().map(|p| p[k]).fold(f32::MAX, f32::min) - band, q.iter().map(|p| p[k]).fold(f32::MIN, f32::max) + band); (((a - low[k]) / step).ceil().max(0.0) as usize, (((b - low[k]) / step).floor().max(-1.0) + 1.0) as usize) }; let ((x0, x1), (y0, y1)) = (r(0), r(1));
            for y in y0..y1.min(n[1]) { for x in x0..x1.min(n[0]) { let p = [low[0] + x as f32 * step, low[1] + y as f32 * step, low[2] + z as f32 * step]; let (c, _) = closest(p, q); let d = sub(p, c); let l = len(d); if l > band { continue; } let e = &mut plane[y * n[0] + x]; let mut s = dot(d, nm); if e.is_nan() || l < e.abs() - 1e-6 || (l < e.abs() + 1e-6 && s.abs() > 0.0 && s.signum() != e.signum() && s.abs() > 0.7 * l) { if s == 0.0 { s = 1.0; } *e = l.copysign(s); } } } });
        // What was not reached is far out, or deep inside when shut in.
        let mut out = vec![false; v.len()]; let mut todo = vec![0usize, v.len() - 1, n[0] * (n[1] - 1)]; todo.retain(|i| v[*i].is_nan()); for i in &todo { out[*i] = true; } while let Some(i) = todo.pop() { let (x, y, z) = (i % n[0], i / n[0] % n[1], i / slab); for (c, m, s) in [(x, n[0], 1), (y, n[1], n[0]), (z, n[2], slab)] { for (ok, j) in [(c > 0, i.wrapping_sub(s)), (c + 1 < m, i + s)] { if ok && !out[j] && (v[j].is_nan() || v[j] > 0.0) { out[j] = true; todo.push(j); } } } }
        for (i, d) in v.iter_mut().enumerate() { if d.is_nan() { *d = if out[i] { band } else { -band }; } } Near { low, step, n, v }
    }
    pub fn at(&self, p: V3) -> f32 { let q: V3 = std::array::from_fn(|k| ((p[k] - self.low[k]) / self.step).clamp(0.0, self.n[k] as f32 - 1.001)); let i = q.map(|x| x as usize); let f: V3 = std::array::from_fn(|k| q[k] - i[k] as f32); let g = |x: usize, y: usize, z: usize| self.v[((i[2] + z) * self.n[1] + i[1] + y) * self.n[0] + i[0] + x]; let l = |a: f32, b: f32, t: f32| a + (b - a) * t; l(l(l(g(0, 0, 0), g(1, 0, 0), f[0]), l(g(0, 1, 0), g(1, 1, 0), f[0]), f[1]), l(l(g(0, 0, 1), g(1, 0, 1), f[0]), l(g(0, 1, 1), g(1, 1, 1), f[0]), f[1]), f[2]) }
    pub fn out(&self, p: V3) -> V3 { let h = self.step * 0.75; unit(std::array::from_fn(|k| { let mut a = p; a[k] += h; let mut b = p; b[k] -= h; self.at(a) - self.at(b) })) }
}
/// The nearest point of a triangle, with its shares.
pub fn closest(p: V3, t: [V3; 3]) -> (V3, V3) {
    let (ab, ac, ap) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(p, t[0])); let (d1, d2) = (dot(ab, ap), dot(ac, ap)); let put = |w: V3| (add(add(mul(t[0], w[0]), mul(t[1], w[1])), mul(t[2], w[2])), w); if d1 <= 0.0 && d2 <= 0.0 { return put([1.0, 0.0, 0.0]); }
    let bp = sub(p, t[1]); let (d3, d4) = (dot(ab, bp), dot(ac, bp)); if d3 >= 0.0 && d4 <= d3 { return put([0.0, 1.0, 0.0]); } let vc = d1 * d4 - d3 * d2; if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { let v = d1 / (d1 - d3); return put([1.0 - v, v, 0.0]); }
    let cp = sub(p, t[2]); let (d5, d6) = (dot(ab, cp), dot(ac, cp)); if d6 >= 0.0 && d5 <= d6 { return put([0.0, 0.0, 1.0]); } let vb = d5 * d2 - d1 * d6; if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { let w = d2 / (d2 - d6); return put([1.0 - w, 0.0, w]); }
    let va = d3 * d6 - d5 * d4; if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return put([0.0, 1.0 - w, w]); } let k = 1.0 / (va + vb + vc); put([1.0 - (vb + vc) * k, vb * k, vc * k])
}

/// Points strewn over the skin where a map says so.
pub struct Root { pub at: V3, pub n: V3 }
pub fn strew(m: &Poly, normals: &[V3], count: usize, seed: u64, keep: &(dyn Fn(V3, V3, [f32; 2]) -> f32 + Sync)) -> Vec<Root> {
    let mut tris = vec![]; let mut sum = 0.0f64; for f in &m.faces { for k in 1..f.len() - 1 { let c = [f[0], f[k], f[k + 1]]; let p = c.map(|x| m.points[x.0 as usize]); let mid = mul(add(add(p[0], p[1]), p[2]), 1.0 / 3.0); let uv = c.map(|x| m.uv[x.1 as usize]); let w = keep(mid, normals[c[0].0 as usize], [(uv[0][0] + uv[1][0] + uv[2][0]) / 3.0, (uv[0][1] + uv[1][1] + uv[2][1]) / 3.0]).max(uv.iter().zip(p).map(|(u, p)| keep(p, normals[c[0].0 as usize], *u)).fold(0.0, f32::max)); if w <= 0.0 { continue; } sum += f64::from(len(cross(sub(p[1], p[0]), sub(p[2], p[0])))); tris.push((c, sum)); } }
    let mut r = Dice::new(seed); let mut out = Vec::with_capacity(count); if tris.is_empty() { return out; } let mut tries = 0; while out.len() < count && tries < count * 30 { tries += 1; let x = f64::from(r.one()) * sum + f64::from(r.one()) * 1e-7 * sum; let (c, _) = tris[tris.partition_point(|t| t.1 < x).min(tris.len() - 1)]; let (a, b) = (r.one(), r.one()); let (a, b) = if a + b > 1.0 { (1.0 - a, 1.0 - b) } else { (a, b) }; let w = [1.0 - a - b, a, b]; let (mut p, mut n, mut u) = ([0.0; 3], [0.0; 3], [0.0; 2]); for k in 0..3 { p = mad(p, m.points[c[k].0 as usize], w[k]); n = mad(n, normals[c[k].0 as usize], w[k]); for e in 0..2 { u[e] += m.uv[c[k].1 as usize][e] * w[k]; } } let n = unit(n); if r.one() < keep(p, n, u) { out.push(Root { at: p, n }); } } out
}

#[derive(Clone, Copy, Debug)]
struct Cut { top: f32, side: f32, back: f32, fade: f32, lift: f32, layer: f32, fall: f32, comb: V3, part: Option<f32>, fringe: f32, curl: f32, turns: f32, frizz: f32, clump: f32, lock: f32, per: usize, tie: Option<(V3, f32)>, even: Option<f32> }
fn cut(s: &Style) -> Res<Cut> {
    // comb: to the front, up and away from the middle, on top of falling. Lengths in metres.
    let z = Cut { top: 0.05, side: 0.025, back: 0.03, fade: 0.0, lift: 0.35, layer: 0.012, fall: 0.6, comb: [0.0; 3], part: None, fringe: 1.0, curl: 0.0, turns: 20.0, frizz: 0.12, clump: 0.45, lock: 0.007, per: 12, tie: None, even: None };
    let mut c = match s.cut.as_str() {
        "bald" => Cut { top: 0.0, side: 0.0, back: 0.0, ..z }, "buzz" => Cut { top: 0.007, side: 0.005, back: 0.005, lift: 0.75, layer: 0.004, fall: 0.0, clump: 0.0, frizz: 0.05, per: 5, ..z },
        "crop" => Cut { top: 0.042, side: 0.014, back: 0.016, fade: 0.8, lift: 0.42, layer: 0.014, fall: 0.35, comb: [0.8, 0.0, 0.1], frizz: 0.16, clump: 0.55, lock: 0.008, ..z },
        "sidepart" => Cut { top: 0.085, side: 0.022, back: 0.022, fade: 0.7, lift: 0.2, layer: 0.011, fall: 0.9, comb: [-0.35, 0.0, 0.7], part: Some(0.38), frizz: 0.07, clump: 0.5, lock: 0.011, per: 16, ..z },
        "quiff" => Cut { top: 0.07, side: 0.012, back: 0.014, fade: 1.0, lift: 0.5, layer: 0.02, fall: 0.25, comb: [-1.5, 0.3, 0.0], frizz: 0.09, clump: 0.5, lock: 0.01, per: 16, ..z },
        "messy" => Cut { top: 0.075, side: 0.045, back: 0.05, lift: 0.5, layer: 0.028, fall: 0.5, comb: [0.35, 0.1, 0.25], curl: 0.006, turns: 14.0, frizz: 0.35, clump: 0.7, lock: 0.013, per: 16, ..z },
        "bob" => Cut { top: 0.24, side: 0.2, back: 0.19, lift: 0.14, layer: 0.016, fall: 1.6, part: Some(0.28), frizz: 0.05, clump: 0.32, lock: 0.013, per: 24, even: Some(-0.035), ..z },
        "long" => Cut { top: 0.46, side: 0.42, back: 0.42, lift: 0.13, layer: 0.013, fall: 2.4, part: Some(0.05), frizz: 0.045, clump: 0.34, lock: 0.015, per: 30, ..z },
        "wavy" => Cut { top: 0.4, side: 0.36, back: 0.36, lift: 0.18, layer: 0.019, fall: 2.0, part: Some(0.3), curl: 0.0085, turns: 9.0, frizz: 0.09, clump: 0.5, lock: 0.016, per: 34, ..z },
        "curly" => Cut { top: 0.2, side: 0.17, back: 0.18, lift: 0.38, layer: 0.036, fall: 1.0, part: Some(0.2), curl: 0.0065, turns: 30.0, frizz: 0.2, clump: 0.82, lock: 0.011, per: 44, ..z },
        "afro" => Cut { top: 0.085, side: 0.075, back: 0.075, lift: 1.0, layer: 0.0, fall: 0.0, curl: 0.0035, turns: 95.0, frizz: 0.5, clump: 0.6, lock: 0.006, per: 36, ..z },
        "ponytail" => Cut { top: 0.42, side: 0.4, back: 0.36, lift: 0.12, layer: 0.012, fall: 2.2, frizz: 0.05, clump: 0.3, lock: 0.012, per: 34, tie: Some(([0.0, 0.028, -1.0], 0.012)), ..z },
        "bun" => Cut { top: 0.36, side: 0.34, back: 0.3, lift: 0.12, layer: 0.011, fall: 0.0, frizz: 0.06, clump: 0.3, lock: 0.01, per: 40, tie: Some(([0.0, 0.05, -1.0], 0.03)), ..z },
        o => return Err(format!("no cut called {o}; there are {}", CUTS.join(", "))),
    };
    for l in [&mut c.top, &mut c.side, &mut c.back] { *l *= s.length; } c.layer *= s.volume; c.lift = (c.lift * (0.5 + 0.5 * s.volume)).min(1.0); if let Some(v) = s.curl { if c.curl == 0.0 { c.turns = 12.0; } c.curl = 0.009 * v; } if let Some(v) = s.frizz { c.frizz = v; } if let Some(p) = s.part { c.part = Some(p); } Ok(c)
}

/// The head: middle, half width, height and depth.
pub struct Head { pub mid: V3, pub half: V3 }

pub fn head(s: &Style, h: &Head, near: &Near, skin: &Poly, normals: &[V3], scalp: &Pic) -> Res<Strands> {
    let c = cut(s)?; if c.top <= 0.0 { return Ok(Strands::default()); }
    let keep = |p: V3, _n: V3, u: [f32; 2]| if p[1] < h.mid[1] - h.half[1] * 1.15 { 0.0 } else { scalp.at(u[0], u[1])[0] };
    let locks = strew(skin, normals, ((0.055 / (c.lock * c.lock)) as usize).clamp(500, 6000), s.seed * 7 + 1, &keep); let roots = strew(skin, normals, s.strands, s.seed * 7 + 2, &keep); if locks.is_empty() || roots.is_empty() { return Err("no scalp to grow hair on".into()); }
    let grown: Vec<Vec<V3>> = par::map(locks.len(), |i| grow(&c, h, near, &locks[i], &mut Dice::new(s.seed * 1000 + i as u64), 0.55, None));
    // Guides: some of the locks, spread out; the moving hair follows them.
    let mut guides: Vec<u32> = vec![]; let gap = 0.018f32; for i in 0..locks.len() { if guides.iter().all(|g| len(sub(locks[*g as usize].at, locks[i].at)) > gap) { guides.push(i as u32); } }
    let made: Vec<(Vec<V3>, f32, [f32; 2], ([u32; 3], V3))> = par::map(roots.len(), |i| {
        let r = &roots[i]; let mut dice = Dice::new(s.seed * 77_777 + i as u64); let mut best = (f32::MAX, 0usize); for (j, l) in locks.iter().enumerate() { let d = len(sub(l.at, r.at)) * (1.0 + 0.25 * noise(mul(r.at, 260.0))); if d < best.0 { best = (d, j); } }
        let stray = dice.one() < 0.012 + 0.03 * c.frizz; let mut p = grow(&c, h, near, r, &mut dice, -1.0, stray.then_some(1.0)); let g = &grown[best.1]; let shift = sub(r.at, locks[best.1].at); let n = c.per - 1; let grip = if stray { 0.0 } else { c.clump * (0.75 + 0.25 * dice.one()) };
        for k in 1..=n { let t = k as f32 / n as f32; let to = add(g[k], mul(shift, 1.0 - 0.55 * t)); p[k] = mix(p[k], to, grip * step(0.0, 0.45, t)); }
        // Waves and curls wind about the strand; hairs of a lock wind together.
        let mut out = p.clone(); let mut own = Dice::new(s.seed * 31 + best.1 as u64); let (ph, hand, tw) = (own.one() * std::f32::consts::TAU, if own.one() < 0.5 { -1.0 } else { 1.0 }, 0.8 + 0.4 * own.one()); let (jp, jr) = (dice.both() * (0.5 + 2.5 * c.frizz), 0.75 + 0.5 * dice.one()); let mut run = 0.0; let mut side = unit(cross(r.n, [0.3, 0.2, 0.9])); let seed = [dice.one() * 90.0, dice.one() * 90.0, dice.one() * 90.0];
        for k in 1..=n { let d = unit(sub(p[k], p[k - 1])); run += len(sub(p[k], p[k - 1])); side = unit(flat(side, d)); let up = cross(d, side); let t = k as f32 / n as f32; if c.curl > 0.0 { let a = ph + jp + hand * run * c.turns * std::f32::consts::TAU * tw; let rad = c.curl * jr * step(0.0, 0.3, t); out[k] = add(out[k], add(mul(side, a.cos() * rad), mul(up, a.sin() * rad))); }
            let f = c.frizz * (0.002 + 0.012 * t.min(1.0)) * if stray { 2.4 } else { 1.0 } * step(0.0, 0.05, run); let q = add(mul(out[k], 55.0), seed); out[k] = add(out[k], [noise(q) * f, noise(add(q, [17.0, 3.0, 5.0])) * f, noise(add(q, [2.0, 29.0, 7.0])) * f]); let dd = near.at(out[k]); if dd < 0.0012 { let o = near.out(out[k]); out[k] = mad(out[k], o, 0.0012 - dd); } }
        let mut w = [(f32::MAX, 0u32); 3]; for (gi, g) in guides.iter().enumerate() { let d = len(sub(locks[*g as usize].at, r.at)); if d < w[2].0 { w[2] = (d, gi as u32); w.sort_by(|a, b| a.0.total_cmp(&b.0)); } } let q = w.map(|x| 1.0 / (x.0 * x.0 + 1e-6)); let sum = q[0] + q[1] + q[2];
        (out, s.thick * 0.001 * (0.8 + 0.4 * dice.one()), [dice.bell() * 0.5, f32::from(dice.one() < s.grey)], (w.map(|x| x.1), q.map(|x| x / sum)))
    });
    let mut o = Strands { per: c.per, ..Strands::default() }; let per = c.per; for g in &guides { o.points.extend(&grown[*g as usize]); o.thick.push(s.thick * 0.001); o.shade.push([0.0, 0.0]); o.on.push(([o.guides.len() as u32; 3], [1.0, 0.0, 0.0])); o.guides.push(o.guides.len() as u32); } for (p, t, sh, on) in made { debug_assert_eq!(p.len(), per); o.points.extend(p); o.thick.push(t); o.shade.push(sh); o.on.push(on); } Ok(o)
}

/// One strand: from the root along the combing, over the skin, then down.
fn grow(c: &Cut, h: &Head, near: &Near, r: &Root, dice: &mut Dice, rank: f32, stray: Option<f32>) -> Vec<V3> {
    let q: V3 = std::array::from_fn(|k| (r.at[k] - h.mid[k]) / h.half[k]); let top = if c.fade > 0.0 { step(0.3, 0.92, q[1]) } else { step(0.05, 0.75, q[1]) }; let back = step(0.1, -0.5, q[2]); let front = step(0.35, 0.75, q[2]) * step(0.25, 0.6, q[1]);
    let low = step(0.35, -0.55, q[1]); let mut long = (c.side + (c.back - c.side) * back) * (1.0 - c.fade * low * 0.75); long += (c.top - long) * top; long *= 1.0 + (c.fringe - 1.0) * front; long *= 0.86 + 0.16 * dice.one(); let rank = if rank >= 0.0 { rank } else { dice.one() };
    if let Some(y) = c.even { let floor = h.mid[1] - h.half[1] + y; long = ((r.at[1] - floor).max(0.03) * 1.0 + 0.05 * top + 0.02 * rank) * (0.97 + 0.04 * dice.one()); }
    if long < 0.0008 { long = 0.0008; } let n = c.per; let seg = long / (n - 1) as f32; let mut p = r.at; let mut out = vec![p]; let crown = [h.mid[0] + 0.012, h.mid[1] + h.half[1] * 0.86, h.mid[2] - h.half[2] * 0.42];
    let part = c.part.map(|x| x * h.half[0] * 0.95); let tie = c.tie.map(|(d, gap)| { let d = unit([d[0], d[1] * 9.0, d[2]]); let mut a = add(h.mid, [0.0, h.half[1] * if c.fall > 0.0 { 0.28 } else { 0.5 }, 0.0]); for _ in 0..60 { a = mad(a, d, 0.004); if near.at(a) > 0.0 { break; } } (mad(a, d, gap), d) });
    let side = if let Some(x) = part { let wob = 0.0025 * noise([p[2] * 90.0, 3.0, 1.0]); if p[0] - h.mid[0] > x + wob { 1.0 } else { -1.0 } } else { (q[0] * 3.0).clamp(-1.0, 1.0) };
    let flow = |p: V3, o: V3| -> V3 { let q: V3 = std::array::from_fn(|k| (p[k] - h.mid[k]) / h.half[k]); if let Some((t, _)) = tie { return unit(flat(sub(t, p), o)); } let up = step(0.15, 0.7, q[1]); let mut d = mul(unit(sub(p, crown)), 0.45 * (1.0 - c.part.map_or(0.0, |_| 0.75))); let s = if part.is_some() { side } else { (q[0] * 3.0).clamp(-1.0, 1.0) }; d = add(d, [s * (c.comb[2] + if part.is_some() { 0.9 } else { 0.0 }) * up, c.comb[1] * up, c.comb[0] * up]); d = add(d, [0.0, -0.75 * (1.0 - up) - 0.1, -0.22 * (1.0 - up) * step(-0.6, 0.6, q[2])]); unit(flat(d, o)) };
    let lift = (c.lift * (0.85 + 0.3 * dice.one()) + stray.unwrap_or(0.0) * 0.25 * dice.one()).min(1.0) * if part.is_some() || c.tie.is_some() { 1.0 } else { 0.75 + 0.35 * top }; let mut d = unit(mix(flow(p, r.n), r.n, lift)); d = unit(add(d, mul([dice.both(), dice.both(), dice.both()], 0.05 + 0.18 * c.frizz)));
    let high = 0.0015 + c.layer * (0.12 + 0.88 * rank) * (0.35 + 0.65 * top.max(0.3)); let mut tied: Option<(f32, V3)> = None; let sp = [dice.both(), dice.both(), dice.both()];
    for k in 1..n { let run = k as f32 * seg; let o = near.out(p); let dd = near.at(p);
        if let Some((t, axis)) = tie { if tied.is_none() { let left = sub(t, p); if len(left) < seg * 1.3 + 0.006 { tied = Some((run, mul(unit(add(sp, mul(axis, 0.1))), 1.0))); p = add(t, mul(sp, 0.005)); out.push(p); d = axis; continue; } }
            if let Some((start, sp)) = tied { let s = run - start; if c.fall > 0.0 { d = unit(add(mul(axis, (0.9 - s * 9.0).max(0.0)), add([0.0, -1.0, 0.0], mul(flat(sp, [0.0, 1.0, 0.0]), 0.16 * (1.0 - 2.4 * s))))); p = mad(p, d, seg); let dd = near.at(p); if dd < 0.006 { let o = near.out(p); p = mad(p, o, 0.006 - dd); } } else { let a = s / 0.019 + sp[0] * 3.0; let u = unit(cross(axis, [1.0, 0.1, 0.0])); let v = cross(axis, u); let rr = 0.021 * (0.62 + 0.38 * sp[1].abs()); let tilt = sp[2] * 0.8; p = add(add(t, mul(axis, 0.013 + rr * 0.8 * a.sin() * tilt)), add(mul(u, a.cos() * rr), mul(v, a.sin() * rr))); } out.push(p); continue; }
            // Straight over the head to the tie.
            d = unit(mix(d, flow(p, o), 0.55)); }
        else if c.lift < 0.99 { let hold = step(0.03, 0.004, dd - high) * step(0.0, 0.015, run + 0.005); let f = flow(p, o); d = unit(mix(d, unit(add(f, mul(d, 0.35))), (seg / 0.011).min(1.0) * 0.6 * hold)); let g = c.fall * seg * (20.0 + run * 60.0); d = unit(add(d, [0.0, -g, 0.0])); }
        let mut nx = mad(p, d, seg); let need = high.min(0.001 + run * 0.6); for _ in 0..2 { let dd = near.at(nx); if dd < need { let o = near.out(nx); nx = mad(nx, o, need - dd); nx = mad(p, unit(sub(nx, p)), seg); } } d = unit(sub(nx, p)); p = nx; out.push(p); }
    out
}

/// Hair of the face: roots on the jaw, chin and lip.
pub fn beard(b: &Beard, thick: f32, mouth: V3, chin: V3, nose: V3, ear: V3, near: &Near, skin: &Poly, normals: &[V3], scalp: &Pic) -> Res<Strands> {
    let (long, fall, count, lip, jaw, only) = match b.cut.as_str() { "stubble" => (0.0016, 0.0, 14_000, true, true, false), "short" => (0.009, 0.3, 15_000, true, true, false), "full" => (0.032, 0.7, 20_000, true, true, false), "goatee" => (0.016, 0.5, 6_000, true, false, false), "moustache" => (0.011, 0.6, 3_000, true, false, true), o => return Err(format!("no beard called {o}; there are stubble, short, full, goatee, moustache")) }; let long = long * b.length;
    let keep = |p: V3, n: V3, u: [f32; 2]| -> f32 { let x = (p[0] - mouth[0]).abs(); let back = ear[2] - 0.004; if p[2] < back || n[2] < -0.4 { return 0.0; } let wob = 0.004 * noise(mul(p, 90.0)); let up = p[1] + wob; let lips = ((x / 0.031).powi(2) + ((p[1] - mouth[1]) / 0.0115).powi(2)).sqrt(); if lips < 1.0 { return 0.0; }
        let tash = step(nose[1] - 0.004, nose[1] - 0.009, up) * step(mouth[1] - 0.002, mouth[1] + 0.002, up) * step(0.036, 0.028, x) * step(0.0, 0.002, x + 0.0008); if only { return tash; }
        let front = step(0.034, 0.026, x) * step(mouth[1] + 0.004, mouth[1] - 0.004, up) * step(chin[1] - 0.026, chin[1] - 0.012, up); if !jaw { return front.max(if lip { tash } else { 0.0 }); }
        // The cheek line runs from the corner of the mouth to the ear.
        let t = ((p[2] - back) / (mouth[2] - back)).clamp(0.0, 1.0); let line = ear[1] + 0.012 + (mouth[1] + 0.006 - ear[1] - 0.012) * step(0.05, 0.85, t); let cheek = step(line + 0.004, line - 0.006, up); let neck = chin[1] - 0.03 + 0.02 * (1.0 - t); let under = step(neck - 0.008, neck + 0.008, up); let bare = 1.0 - 0.75 * step(0.8, 0.3, scalp.at(u[0], u[1])[0].max(1.0 - t)) * step(0.018, 0.03, x) * step(mouth[1] - 0.004, mouth[1] + 0.012, up) * step(0.6, 0.9, t); (cheek * under * bare).max(tash).max(front) };
    let roots = strew(skin, normals, count, 91, &|p, n, u| keep(p, n, u) * (0.75 + 0.25 * noise(mul(p, 200.0)))); let per = if long < 0.003 { 4 } else { 9 };
    let made = par::map(roots.len(), |i| { let r = &roots[i]; let mut dice = Dice::new(9000 + i as u64); let l = long * (0.6 + 0.5 * dice.one()) * if r.at[1] > mouth[1] - 0.002 { 0.62 } else { 1.0 }; let seg = l / (per - 1) as f32; let sidew = ((r.at[0] - mouth[0]) / 0.03).clamp(-1.0, 1.0); let mut d = unit(add(mul(r.n, 0.55 + 0.25 * dice.one()), add([sidew * 0.35, -0.75, 0.0], mul([dice.both(), dice.both(), dice.both()], 0.3)))); let mut p = r.at; let mut o = vec![p]; let w = [dice.one() * 50.0, dice.one() * 50.0, 0.0]; for k in 1..per { let t = k as f32 * seg; d = unit(add(d, add([0.0, -fall * seg * 40.0, 0.0], mul([noise([w[0], t * 160.0, 0.0]), noise([w[1], t * 160.0, 4.0]), noise([w[0], t * 160.0, 8.0])], 0.35)))); let mut nx = mad(p, d, seg); let need = (0.0004 + t * 0.35).min(0.012); let dd = near.at(nx); if dd < need { nx = mad(nx, near.out(nx), need - dd); } d = unit(sub(nx, p)); p = nx; o.push(p); } (o, thick * 0.001 * (0.9 + 0.5 * dice.one()), [dice.bell() * 0.7, f32::from(dice.one() < b.grey)]) });
    let mut o = Strands { per, ..Strands::default() }; for (p, t, s) in made { o.points.extend(p); o.thick.push(t); o.shade.push(s); } Ok(o)
}

/// Strands whose points hang on points of the body, so they move with the face. Each point: up to four of the body's points with shares, and an offset.
#[derive(Default)]
pub struct Tied { pub per: usize, pub on: Vec<([u32; 4], [f32; 4], V3)>, pub thick: Vec<f32>, pub shade: Vec<[f32; 2]> }
impl Tied { pub fn put(&self, body: &[V3]) -> Vec<V3> { self.on.iter().map(|(i, w, o)| { let mut p = *o; for k in 0..4 { p = mad(p, body[i[k] as usize], w[k]); } p }).collect() } pub fn moved(&self, dense: &[V3]) -> Shape { self.on.iter().enumerate().filter_map(|(j, (i, w, _))| { let mut p = [0.0; 3]; for k in 0..4 { p = mad(p, dense[i[k] as usize], w[k]); } (len(p) > 1e-6).then_some((j as u32, p)) }).collect() } }

const UPPER: ([u32; 12], [u32; 12]) = ([14785, 14771, 14764, 14775, 14794, 14795, 14791, 14790, 14789, 14788, 14787, 14786], [14808, 14807, 14806, 14809, 14816, 14817, 14815, 14814, 14813, 14812, 14811, 14810]);
const LOWER: ([u32; 9], [u32; 9]) = ([14776, 14777, 14778, 14779, 14780, 14781, 14782, 14783, 14784], [14833, 14834, 14835, 14836, 14837, 14838, 14839, 14840, 14841]);
/// `twin` is the point of the other side for each of the left lash points.
pub fn lashes(body: &[V3], eyes: [V3; 2], twin: &dyn Fn(u32) -> u32, woman: f32) -> Tied {
    let per = 7; let mut o = Tied { per, ..Tied::default() }; let mut r = Dice::new(5); let scale = 1.0;
    for side in 0..2 { for (roots, tips, count, long, up) in [(&UPPER.0[..], &UPPER.1[..], 105, 0.0068 + 0.0025 * woman, 1.0), (&LOWER.0[..], &LOWER.1[..], 36, 0.0034 + 0.001 * woman, -1.0f32)] {
        let id = |i: u32| if side == 0 { i } else { twin(i) }; let n = roots.len() - 1; for k in 0..count { let t = ((k as f32 + 0.5 + r.both() * 0.45) / count as f32 * 0.94 + 0.03) * n as f32; let i = (t as usize).min(n - 1); let f = t - i as f32; let ids = [id(roots[i]), id(roots[i + 1]), id(tips[i]), id(tips[i + 1])]; let a = mix(body[ids[0] as usize], body[ids[1] as usize], f); let b = mix(body[ids[2] as usize], body[ids[3] as usize], f); let mut out = sub(b, a); out = unit(out); let away = unit(sub(a, eyes[side])); let l = long * (0.72 + 0.4 * r.one()) * (0.62 + 0.38 * step(0.0, 0.35, t / n as f32)) * (0.75 + 0.25 * step(1.0, 0.85, t / n as f32)) * scale; let full = len(sub(b, a)).max(1e-5); let lean = r.both() * 0.16; let along = unit(sub(body[ids[1] as usize], body[ids[0] as usize])); let fan = (t / n as f32 - 0.45) * 0.55 + lean; let deep = r.both() * 0.0006;
            for j in 0..per { let s = j as f32 / (per - 1) as f32; let go = l * s; // Bends up at the end for the upper lid, down for the lower.
                let share = (go / full).min(1.6) * 0.62; let bow = add(mul([0.0, up, 0.0], l * 0.42 * s * s), add(mul(away, l * 0.42 * s * (1.0 - 0.35 * s) + deep * (1.0 - s)), mul(along, l * fan * s))); let bow = add(bow, mul(out, 0.0)); o.on.push((ids, [(1.0 - f) * (1.0 - share), f * (1.0 - share), (1.0 - f) * share, f * share], bow)); }
            o.thick.push(0.00011 * (0.8 + 0.4 * r.one())); o.shade.push([0.0, 0.0]); } } }
    o
}
pub fn brows(d: &Data, name: &str, body: &[V3], near: &Near) -> Res<Tied> {
    let f = d.fit("eyebrows", name)?; let pic = { let p = std::fs::read_dir(&f.dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png")).ok_or("eyebrows without a picture")?; Pic::read(&p, true)? }; let at = f.put(body); let per = 6; let mut o = Tied { per, ..Tied::default() }; let mut r = Dice::new(8);
    let mut tris = vec![]; let mut sum = 0.0; for q in &f.mesh.faces { for k in 1..q.len() - 1 { let c = [q[0], q[k], q[k + 1]]; let p = c.map(|x| at[x.0 as usize]); sum += len(cross(sub(p[1], p[0]), sub(p[2], p[0]))); tris.push((c, sum)); } }
    let (mut a, mut b) = (f32::MAX, 0.0f32); for (c, _) in &tris { for x in c { let u = f.mesh.uv[x.1 as usize]; if pic.at(u[0], u[1])[3] > 0.25 { let x = at[x.0 as usize][0].abs(); a = a.min(x); b = b.max(x); } } }
    let mut made = 0; let mut tries = 0; while made < 760 && tries < 200_000 { tries += 1; let x = r.one() * sum; let (c, _) = tris[tris.partition_point(|t| t.1 < x).min(tris.len() - 1)]; let (u, v) = (r.one(), r.one()); let (u, v) = if u + v > 1.0 { (1.0 - u, 1.0 - v) } else { (u, v) }; let w = [1.0 - u - v, u, v]; let uv: [f32; 2] = std::array::from_fn(|k| (0..3).map(|j| f.mesh.uv[c[j].1 as usize][k] * w[j]).sum()); if r.one() > pic.at(uv[0], uv[1])[3].powf(0.8) { continue; }
        // The three card points, each on three of the body: keep the four strongest.
        let mut on: Vec<(u32, f32)> = vec![]; let mut p = [0.0; 3]; for j in 0..3 { let k = c[j].0 as usize; p = mad(p, at[k], w[j]); let (i, s, _) = f.on[k]; for e in 0..3 { match on.iter_mut().find(|x| x.0 == i[e]) { Some(x) => x.1 += s[e] * w[j], None => on.push((i[e], s[e] * w[j])) } } } on.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs())); on.truncate(4); while on.len() < 4 { on.push((0, 0.0)); } let t: f32 = on.iter().map(|x| x.1).sum(); let ids: [u32; 4] = std::array::from_fn(|k| on[k].0); let ws: [f32; 4] = std::array::from_fn(|k| on[k].1 / t); let mut base = [0.0; 3]; for k in 0..4 { base = mad(base, body[ids[k] as usize], ws[k]); }
        let n = near.out(p); let p = mad(p, n, 0.0002 - near.at(p)); let side = p[0].signum(); let far = ((p[0].abs() - a) / (b - a)).clamp(0.0, 1.0); let up = 1.15 - 1.55 * far.powf(0.8) + r.both() * 0.22; let dir = unit(flat([side * (0.35 + far), up, 0.0], n)); let l = (0.0055 + 0.003 * step(0.0, 0.3, far) - 0.002 * step(0.75, 1.0, far)) * (0.7 + 0.5 * r.one());
        for j in 0..per { let s = j as f32 / (per - 1) as f32; let mut q = mad(p, dir, l * s); q = add(q, [side * l * 0.18 * s * s, -l * 0.16 * s * s, 0.0]); let dd = near.at(q); let need = 0.0002 + 0.0011 * (s * std::f32::consts::PI * 0.8).sin(); q = mad(q, near.out(q), need - dd); o.on.push((ids, ws, sub(q, base))); }
        o.thick.push(0.000_085 * (0.8 + 0.4 * r.one())); o.shade.push([r.bell() * 0.4, 0.0]); made += 1; }
    Ok(o)
}
