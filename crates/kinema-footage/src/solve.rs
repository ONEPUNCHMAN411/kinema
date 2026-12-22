//! The camera that took a shot: where it stood in every frame, its lens, and points of the scene in space.
//!
//! Two far enough apart views fix the first points, every other view is placed by the points it sees, and then
//! all views, all points and the lens are moved together until each point falls where it was seen (bundle
//! adjustment). A camera that only turns on a tripod is noticed and solved as that.

use crate::lin::*;
use crate::track::{agree, Trail};
use kinema_sim::par;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub struct Pose { pub r: M3, pub t: V3 }
impl Pose { pub fn place(&self) -> V3 { scale(apply(&turned(&self.r), self.t), -1.0) } fn see(&self, p: V3) -> V3 { add(apply(&self.r, p), self.t) } }

#[derive(Clone, Debug)]
pub struct Shot {
    pub w: f64, pub h: f64,
    /// Focal length in pixels, and how much the lens bends (1 + k1 r^2, r in focal lengths).
    pub f: f64, pub k1: f64,
    pub cameras: Vec<Option<Pose>>,
    /// Point, and which trail it came from.
    pub points: Vec<(usize, V3)>,
    /// How far off points land, pixels: the middle one, and root mean square.
    pub off: f64, pub rms: f64,
    pub tripod: bool,
    /// Does the shot tell its lens? If another lens fits as well, sizes and distances are a guess.
    pub lens_sure: bool,
}

struct Obs { cam: usize, pt: usize, x: f64, y: f64 }

/// A point as the lens throws it, from the middle of the picture.
fn project(f: f64, k1: f64, c: V3) -> [f64; 2] { let (u, v) = (c[0] / c[2], c[1] / c[2]); let a = 1.0 + k1 * (u * u + v * v); [f * a * u, f * a * v] }
/// And back to a direction.
fn unproject(f: f64, k1: f64, p: [f64; 2]) -> [f64; 2] { let (x, y) = (p[0] / f, p[1] / f); let r = x.hypot(y); if r < 1e-12 { return [x, y]; } let mut u = r; for _ in 0..12 { let e = u * (1.0 + k1 * u * u) - r; u -= e / (1.0 + 3.0 * k1 * u * u).max(0.2); } [x * u / r, y * u / r] }

/// `usual`: a focal length to lean to where the shot itself does not tell; 0 for none.
struct Free { focal: bool, bend: bool, moves: bool, usual: f64 }

/// Move cameras, points and lens to where the points were seen. Gives the root mean square miss.
fn settle(cams: &mut [Pose], pts: &mut [V3], f: &mut f64, k1: &mut f64, obs: &[Obs], free: &Free, rounds: usize, soft: f64) -> f64 {
    let nc = cams.len();
    let n = nc * 6 + 2;
    let mut by: Vec<Vec<usize>> = vec![vec![]; pts.len()];
    for (i, o) in obs.iter().enumerate() { by[o.pt].push(i); }
    // Most lenses hardly bend: without a clear sign of it, straight is right.
    let doubt = obs.len() as f64 * 0.12 / (soft * soft);
    // And most lenses are neither very wide nor very long.
    let (lean, usual) = if free.usual > 0.0 { (obs.len() as f64 * 0.01 / (soft * soft), free.usual) } else { (0.0, 1.0) };
    // Misses beyond `soft` pixels count less and less (Cauchy).
    let cost = |cams: &[Pose], pts: &[V3], f: f64, k1: f64| -> f64 { par::sum(by.len().div_ceil(64), |k| { let mut s = 0.0; for p in k * 64..((k + 1) * 64).min(by.len()) { for i in &by[p] { let o = &obs[*i]; let c = cams[o.cam].see(pts[p]); if c[2] < 1e-6 { s += 100.0; continue; } let q = project(f, k1, c); let e = ((q[0] - o.x).powi(2) + (q[1] - o.y).powi(2)) / (soft * soft); s += (1.0 + e).ln(); } } s }) + doubt * k1 * k1 + lean * (f / usual).ln().powi(2) };
    let mut now = cost(cams, pts, *f, *k1);
    let mut damp = 1e-3;
    for _ in 0..rounds {
        let parts = par::cores().clamp(1, 8);
        struct Sum { s: Vec<f64>, b: Vec<f64> }
        type Pt = ([f64; 6], V3, Vec<(usize, [[f64; 3]; 6])>, [[f64; 3]; 2]);
        let (cams_, pts_, f_, k_) = (&*cams, &*pts, *f, *k1);
        // First everything about one point, then the point is folded into the cameras that see it.
        let halves: Vec<(Sum, Vec<Pt>)> = par::map(parts, |part| {
            let mut s = Sum { s: vec![0.0; n * n], b: vec![0.0; n] };
            let range = part * by.len() / parts..(part + 1) * by.len() / parts;
            let mut keep = Vec::with_capacity(range.len());
            for p in range {
                let (mut c, mut g) = ([0.0f64; 6], [0.0f64; 3]);
                let mut e: Vec<(usize, [[f64; 3]; 6])> = Vec::with_capacity(by[p].len());
                let mut lens = [[0.0f64; 3]; 2];
                for i in &by[p] {
                    let o = &obs[*i];
                    let q = apply(&cams_[o.cam].r, pts_[p]);
                    let x = add(q, cams_[o.cam].t);
                    if x[2] < 1e-6 { continue; }
                    let z = 1.0 / x[2];
                    let (u, v) = (x[0] * z, x[1] * z);
                    let r2 = u * u + v * v;
                    let a = 1.0 + k_ * r2;
                    let m = [f_ * a * u - o.x, f_ * a * v - o.y];
                    let w = 1.0 / (1.0 + (m[0] * m[0] + m[1] * m[1]) / (soft * soft));
                    let (uu, uv, vv) = (f_ * (a + 2.0 * k_ * u * u), f_ * 2.0 * k_ * u * v, f_ * (a + 2.0 * k_ * v * v));
                    // Slope of the picture place against the point in front of the camera.
                    let d = [[uu * z, uv * z, -(uu * u + uv * v) * z], [uv * z, vv * z, -(uv * u + vv * v) * z]];
                    let r = &cams_[o.cam].r;
                    for (k, dk) in d.iter().enumerate() {
                        let jt = *dk;
                        let jr = [q[1] * jt[2] - q[2] * jt[1], q[2] * jt[0] - q[0] * jt[2], q[0] * jt[1] - q[1] * jt[0]];
                        let jc = [jr[0], jr[1], jr[2], if free.moves { jt[0] } else { 0.0 }, if free.moves { jt[1] } else { 0.0 }, if free.moves { jt[2] } else { 0.0 }];
                        let jp: V3 = std::array::from_fn(|j| jt[0] * r[0][j] + jt[1] * r[1][j] + jt[2] * r[2][j]);
                        let dir = if k == 0 { u } else { v };
                        let jl = [if free.focal { f_ * a * dir } else { 0.0 }, if free.bend { f_ * r2 * dir } else { 0.0 }];
                        let b0 = o.cam * 6;
                        for i in 0..6 { for j in 0..6 { s.s[(b0 + i) * n + b0 + j] += w * jc[i] * jc[j]; } s.b[b0 + i] -= w * jc[i] * m[k]; for j in 0..2 { let q = w * jc[i] * jl[j]; s.s[(b0 + i) * n + nc * 6 + j] += q; s.s[(nc * 6 + j) * n + b0 + i] += q; } }
                        for i in 0..2 { for j in 0..2 { s.s[(nc * 6 + i) * n + nc * 6 + j] += w * jl[i] * jl[j]; } s.b[nc * 6 + i] -= w * jl[i] * m[k]; for j in 0..3 { lens[i][j] += w * jl[i] * jp[j]; } }
                        c[0] += w * jp[0] * jp[0]; c[1] += w * jp[0] * jp[1]; c[2] += w * jp[0] * jp[2]; c[3] += w * jp[1] * jp[1]; c[4] += w * jp[1] * jp[2]; c[5] += w * jp[2] * jp[2];
                        for j in 0..3 { g[j] -= w * jp[j] * m[k]; }
                        if e.last().is_none_or(|l| l.0 != o.cam) { e.push((o.cam, [[0.0; 3]; 6])); }
                        let l = &mut e.last_mut().expect("pushed").1;
                        for i in 0..6 { for j in 0..3 { l[i][j] += w * jc[i] * jp[j]; } }
                    }
                }
                keep.push((c, g, e, lens));
            }
            (s, keep)
        });
        let mut done = false;
        for _ in 0..8 {
            let grow = 1.0 + damp;
            let small: Vec<Sum> = par::map(parts, |part| {
                let mut s = Sum { s: vec![0.0; n * n], b: vec![0.0; n] };
                for (c, g, e, lens) in &halves[part].1 {
                    let m: M3 = [[c[0] * grow + 1e-9, c[1], c[2]], [c[1], c[3] * grow + 1e-9, c[4]], [c[2], c[4], c[5] * grow + 1e-9]];
                    let Some(i3) = inverse(&m) else { continue };
                    let mut rows: Vec<(usize, V3)> = Vec::with_capacity(e.len() * 6 + 2);
                    for (cam, l) in e { for (i, r) in l.iter().enumerate() { rows.push((cam * 6 + i, *r)); } }
                    for (i, r) in lens.iter().enumerate() { rows.push((nc * 6 + i, *r)); }
                    for (a, ra) in &rows { let y = apply(&i3, *ra); s.b[*a] -= dot(y, *g); let row = &mut s.s[a * n..(a + 1) * n]; for (b, rb) in &rows { if b <= a { row[*b] -= dot(y, *rb); } } }
                }
                s
            });
            let mut m = vec![0.0; n * n];
            let mut b = vec![0.0; n];
            for h in &halves { for (x, y) in m.iter_mut().zip(&h.0.s) { *x += y; } for (x, y) in b.iter_mut().zip(&h.0.b) { *x += y; } }
            for i in 0..n { m[i * n + i] = m[i * n + i] * grow + 1e-9; }
            for s in &small { for (x, y) in m.iter_mut().zip(&s.s) { *x += y; } for (x, y) in b.iter_mut().zip(&s.b) { *x += y; } }
            m[(n - 1) * n + n - 1] += doubt;
            b[n - 1] -= doubt * *k1;
            m[(n - 2) * n + n - 2] += lean;
            b[n - 2] -= lean * (*f / usual).ln();
            // The first camera stays where it is; what may not move is held.
            for i in 0..6 { m[i * n + i] += 1e12; }
            if !free.moves { for c in 0..nc { for i in 3..6 { m[(c * 6 + i) * n + c * 6 + i] += 1e12; } } }
            if !free.focal { m[(n - 2) * n + n - 2] += 1e12; }
            if !free.bend { m[(n - 1) * n + n - 1] += 1e12; }
            if !cholesky(&mut m, &mut b, n) { damp *= 10.0; continue; }
            let nc_: Vec<Pose> = cams.iter().enumerate().map(|(i, c)| { let d = &b[i * 6..i * 6 + 6]; Pose { r: mul(&turn([d[0], d[1], d[2]]), &c.r), t: add(c.t, [d[3], d[4], d[5]]) } }).collect();
            // Turning about the camera's own origin leaves t where it is: q = R X only.
            let (nf, nk) = (*f * b[n - 2].clamp(-0.3, 0.3).exp(), (*k1 + b[n - 1]).clamp(-0.6, 0.6));
            let mut np = pts.to_vec();
            let mut at = 0;
            for h in &halves { for (c, g, e, lens) in &h.1 { let m: M3 = [[c[0] * grow + 1e-9, c[1], c[2]], [c[1], c[3] * grow + 1e-9, c[4]], [c[2], c[4], c[5] * grow + 1e-9]]; if let Some(i3) = inverse(&m) { let mut r = *g; for (cam, l) in e { for i in 0..6 { for j in 0..3 { r[j] -= l[i][j] * b[cam * 6 + i]; } } } for i in 0..2 { for j in 0..3 { r[j] -= lens[i][j] * b[nc * 6 + i]; } } np[at] = add(np[at], apply(&i3, r)); } at += 1; } }
            let new = cost(&nc_, &np, nf, nk);
            if new < now { let gain = (now - new) / now.max(1e-30); cams.copy_from_slice(&nc_); pts.copy_from_slice(&np); *f = nf; *k1 = nk; now = new; damp = (damp * 0.2).max(1e-9); done = gain < 1e-6; break; }
            damp *= 6.0;
            if damp > 1e9 { done = true; break; }
        }
        if done { break; }
    }
    let (s, k) = obs.iter().fold((0.0, 0.0), |(s, k), o| { let c = cams[o.cam].see(pts[o.pt]); let q = project(*f, *k1, c); let e = (q[0] - o.x).powi(2) + (q[1] - o.y).powi(2); if e < 9.0 * soft * soft { (s + e, k + 1.0) } else { (s, k) } });
    (s / f64::max(k, 1.0)).sqrt()
}

/// Place one camera by the points it sees, from a first guess. Gives it and the share of points that agree.
fn stand(mut c: Pose, seen: &[(V3, [f64; 2])], f: f64, k1: f64, moves: bool) -> (Pose, f64) {
    let miss = |c: &Pose, soft: f64| seen.iter().map(|(p, q)| { let x = c.see(*p); if x[2] < 1e-6 { return 20.0; } let r = project(f, k1, x); (1.0 + ((r[0] - q[0]).powi(2) + (r[1] - q[1]).powi(2)) / (soft * soft)).ln() }).sum::<f64>();
    for soft in [30.0, 8.0, 2.0] {
        let mut now = miss(&c, soft);
        let mut damp = 1e-3;
        for _ in 0..25 {
            let (mut m, mut b) = (vec![0.0; 36], vec![0.0; 6]);
            for (p, o) in seen {
                let q = apply(&c.r, *p);
                let x = add(q, c.t);
                if x[2] < 1e-6 { continue; }
                let z = 1.0 / x[2];
                let (u, v) = (x[0] * z, x[1] * z);
                let a = 1.0 + k1 * (u * u + v * v);
                let e = [f * a * u - o[0], f * a * v - o[1]];
                let w = 1.0 / (1.0 + (e[0] * e[0] + e[1] * e[1]) / (soft * soft));
                for (k, t) in [[f * a * z, 0.0, -f * a * u * z], [0.0, f * a * z, -f * a * v * z]].iter().enumerate() { let j = [q[1] * t[2] - q[2] * t[1], q[2] * t[0] - q[0] * t[2], q[0] * t[1] - q[1] * t[0], t[0], t[1], t[2]]; for i in 0..6 { b[i] -= w * j[i] * e[k]; for l in 0..6 { m[i * 6 + l] += w * j[i] * j[l]; } } }
            }
            if !moves { for i in 3..6 { m[i * 6 + i] += 1e12; } }
            let mut better = false;
            for _ in 0..8 { let (mut a, mut d) = (m.clone(), b.clone()); for i in 0..6 { a[i * 6 + i] = a[i * 6 + i] * (1.0 + damp) + 1e-9; } if cholesky(&mut a, &mut d, 6) { let n = Pose { r: mul(&turn([d[0], d[1], d[2]]), &c.r), t: add(c.t, [d[3], d[4], d[5]]) }; let v = miss(&n, soft); if v < now { better = now - v > now * 1e-7; c = n; now = v; damp = (damp * 0.2).max(1e-9); break; } } damp *= 6.0; }
            if !better { break; }
        }
    }
    let ok = seen.iter().filter(|(p, q)| { let x = c.see(*p); x[2] > 0.0 && { let r = project(f, k1, x); (r[0] - q[0]).hypot(r[1] - q[1]) < 3.0 } }).count();
    (c, ok as f64 / seen.len().max(1) as f64)
}

/// Where the lines of sight of several cameras meet.
fn meet(rays: &[(&Pose, [f64; 2])]) -> Option<V3> {
    let mut m = vec![0.0; 16];
    for (c, d) in rays { let row = |k: usize| -> [f64; 4] { [c.r[k][0], c.r[k][1], c.r[k][2], c.t[k]] }; let (a, b, z) = (row(0), row(1), row(2)); for r in [std::array::from_fn::<f64, 4, _>(|i| d[0] * z[i] - a[i]), std::array::from_fn(|i| d[1] * z[i] - b[i])] { for i in 0..4 { for j in 0..4 { m[i * 4 + j] += r[i] * r[j]; } } } }
    let (_, v) = eigen(&m, 4);
    let q = &v[0];
    if q[3].abs() < 1e-12 { return None; }
    let p = [q[0] / q[3], q[1] / q[3], q[2] / q[3]];
    rays.iter().all(|(c, _)| c.see(p)[2] > 1e-6).then_some(p)
}

/// How the second of two views stands to the first, from pairs of directions.
pub(crate) fn two(a: &[[f64; 2]], b: &[[f64; 2]], off: f64) -> Option<(Pose, usize, Vec<usize>)> {
    let mut d = Dice(0x51_7C_C1_B7_27_22_0A_95);
    let fit = |k: &[usize]| -> Option<M3> {
        let mut m = vec![0.0; 81];
        for i in k { let (p, q) = (a[*i], b[*i]); let r = [q[0] * p[0], q[0] * p[1], q[0], q[1] * p[0], q[1] * p[1], q[1], p[0], p[1], 1.0]; for i in 0..9 { for j in 0..9 { m[i * 9 + j] += r[i] * r[j]; } } }
        let (_, v) = eigen(&m, 9);
        let e: M3 = std::array::from_fn(|i| std::array::from_fn(|j| v[0][i * 3 + j]));
        let (u, s, w) = svd3(&e);
        let k = (s[0] + s[1]) / 2.0;
        Some(mul(&mul(&u, &[[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, 0.0]]), &w))
    };
    let miss = |e: &M3, i: usize| { let (p, q) = ([a[i][0], a[i][1], 1.0], [b[i][0], b[i][1], 1.0]); let (l, m) = (apply(e, p), apply(&turned(e), q)); dot(q, l).powi(2) / (l[0] * l[0] + l[1] * l[1] + m[0] * m[0] + m[1] * m[1]).max(1e-30) };
    let tries: Vec<[usize; 8]> = (0..480).map(|_| std::array::from_fn(|_| d.below(a.len()))).collect();
    let found: Vec<(f64, M3)> = par::map(tries.len(), |t| { let k = &tries[t]; if (0..8).any(|i| (0..i).any(|j| k[i] == k[j])) { return (f64::MAX, ONE); } match fit(k) { Some(e) => ((0..a.len()).map(|i| miss(&e, i).min(off * off)).sum(), e), None => (f64::MAX, ONE) } });
    // Eight points on a flat floor leave the answer open. Each good start, and the turn that carries most of the picture over with
    // many ways to move, is therefore settled as a turn and a direction, five numbers, over all points.
    let of = |r: &M3, t: V3| -> M3 { mul(&[[0.0, -t[2], t[1]], [t[2], 0.0, -t[0]], [-t[1], t[0], 0.0]], r) };
    let mut order: Vec<usize> = (0..found.len()).filter(|i| found[*i].0 < f64::MAX).collect(); order.sort_by(|x, y| found[*x].0.total_cmp(&found[*y].0)); let mut starts: Vec<(M3, V3)> = Vec::new(); let zed: M3 = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    for i in order.iter().take(8) { let (mut u, _, mut v) = svd3(&found[*i].1); if det(&u) < 0.0 { u = u.map(|r| r.map(|x| -x)); } if det(&v) < 0.0 { v = v.map(|r| r.map(|x| -x)); } let t = [u[0][2], u[1][2], u[2][2]]; starts.push((mul(&mul(&u, &zed), &v), t)); starts.push((mul(&mul(&u, &turned(&zed)), &v), t)); }
    if let Some((h, _)) = agree(a, b, off * 1.5, 5) { let (u, _, v) = svd3(&h); let mut q = mul(&u, &v); if det(&q) < 0.0 { q = q.map(|r| r.map(|x| -x)); } for t in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.7, 0.7, 0.0], [0.7, -0.7, 0.0], [0.7, 0.0, 0.7], [0.7, 0.0, -0.7], [0.0, 0.7, 0.7], [0.0, 0.7, -0.7]] { starts.push((q, unit(t))); } }
    let signed = |e: &M3, i: usize| { let (p, q) = ([a[i][0], a[i][1], 1.0], [b[i][0], b[i][1], 1.0]); let (l, m) = (apply(e, p), apply(&turned(e), q)); dot(q, l) / (l[0] * l[0] + l[1] * l[1] + m[0] * m[0] + m[1] * m[1]).max(1e-30).sqrt() }; let soft = off * off * 0.25; let cost = |e: &M3| (0..a.len()).map(|i| (1.0 + signed(e, i).powi(2) / soft).ln()).sum::<f64>();
    let done: Vec<(f64, M3)> = par::map(starts.len(), |k| {
        let (mut rr, mut t) = starts[k]; let mut now = cost(&of(&rr, t)); let mut damp = 1e-3;
        for _ in 0..40 {
            let side = unit(if t[0].abs() < 0.8 { cross(t, [1.0, 0.0, 0.0]) } else { cross(t, [0.0, 1.0, 0.0]) }); let up = cross(t, side); let step = |x: &[f64]| -> (M3, V3) { (mul(&turn([x[0], x[1], x[2]]), &rr), unit(add(t, add(scale(side, x[3]), scale(up, x[4]))))) }; let e0 = of(&rr, t); let d = 1e-6; let es: Vec<M3> = (0..5).map(|j| { let mut x = [0.0; 5]; x[j] = d; let (q, s) = step(&x); of(&q, s) }).collect();
            let (mut m, mut g) = (vec![0.0; 25], vec![0.0; 5]); for i in 0..a.len() { let v = signed(&e0, i); let w = 1.0 / (1.0 + v * v / soft); let j: [f64; 5] = std::array::from_fn(|c| (signed(&es[c], i) - v) / d); for p in 0..5 { g[p] -= w * j[p] * v; for q in 0..5 { m[p * 5 + q] += w * j[p] * j[q]; } } }
            let mut better = false; for _ in 0..6 { let mut n = m.clone(); for p in 0..5 { n[p * 6] *= 1.0 + damp; n[p * 6] += 1e-12; } let mut x = g.clone(); if !cholesky(&mut n, &mut x, 5) { damp *= 10.0; continue; } let (q, s) = step(&x); let c = cost(&of(&q, s)); if c < now { better = now - c > 1e-6 * now; rr = q; t = s; now = c; damp = (damp * 0.2).max(1e-9); break; } damp *= 6.0; } if !better { break; }
        } (now, of(&rr, t)) });
    let e = done.iter().min_by(|x, y| x.0.total_cmp(&y.0))?.1; let ok: Vec<usize> = (0..a.len()).filter(|i| miss(&e, *i) < off * off).collect(); if ok.len() < 12 { return None; }
    let (mut u, _, mut v) = svd3(&e);
    if det(&u) < 0.0 { u = u.map(|r| r.map(|x| -x)); }
    if det(&v) < 0.0 { v = v.map(|r| r.map(|x| -x)); }
    let w: M3 = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let t = [u[0][2], u[1][2], u[2][2]];
    let first = Pose { r: ONE, t: [0.0; 3] };
    [(w, 1.0), (w, -1.0), (turned(&w), 1.0), (turned(&w), -1.0)].iter().map(|(w, s)| { let c = Pose { r: mul(&mul(&u, w), &v), t: scale(t, *s) }; let n = ok.iter().filter(|i| meet(&[(&first, a[**i]), (&c, b[**i])]).is_some()).count(); (c, n) }).max_by_key(|x| x.1).map(|(c, n)| (c, n, ok.clone()))
}

struct Job<'a> { trails: &'a [Trail], frames: usize, w: f64, h: f64 }
impl Job<'_> {
    fn on(&self, t: usize, f: usize) -> Option<[f64; 2]> { self.trails[t].on(f).map(|p| [f64::from(p[0]) - (self.w - 1.0) / 2.0, f64::from(p[1]) - (self.h - 1.0) / 2.0]) }
    fn both(&self, a: usize, b: usize) -> Vec<usize> { (0..self.trails.len()).filter(|t| self.trails[*t].on(a).is_some() && self.trails[*t].on(b).is_some()).collect() }

    /// Build the shot from the pair (a, b) with a focal length. `keys`: the frames used.
    fn build(&self, keys: &[usize], a: usize, b: usize, f0: f64, k0: f64, lens: bool, full: bool) -> Result<Shot, String> {
        let (mut f, mut k1) = (f0, k0);
        let ids = self.both(a, b);
        let dir = |t: usize, fr: usize, f: f64, k: f64| unproject(f, k, self.on(t, fr).expect("both see it"));
        let (pa, pb): (Vec<_>, Vec<_>) = ids.iter().map(|t| (dir(*t, a, f, k1), dir(*t, b, f, k1))).unzip();
        let (c, n, _) = two(&pa, &pb, 1.2 / f).ok_or("the first two views do not fit together")?;
        if n < 12 { return Err("too few points between the first two views".into()); }
        let mut cams: Vec<Option<Pose>> = vec![None; self.frames];
        cams[a] = Some(Pose { r: ONE, t: [0.0; 3] });
        cams[b] = Some(c);
        let mut pts: Vec<Option<V3>> = vec![None; self.trails.len()];
        let spread = |cams: &[Option<Pose>], t: usize, f: f64, k: f64| -> Option<V3> {
            let r: Vec<(&Pose, [f64; 2])> = keys.iter().filter_map(|k_| { let c = cams[*k_].as_ref()?; let q = self.on(t, *k_)?; Some((c, unproject(f, k, q))) }).collect();
            if r.len() < 2 { return None; }
            let p = meet(&r)?;
            // Lines that run side by side say nothing about distance.
            let far = (0..r.len()).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| { let (x, y) = (unit(sub(p, r[i].0.place())), unit(sub(p, r[j].0.place()))); dot(x, y).clamp(-1.0, 1.0).acos() }).fold(0.0, f64::max);
            if far < 0.012 { return None; }
            let ok = r.iter().filter(|(c, d)| { let x = c.see(p); ((x[0] / x[2] - d[0]).hypot(x[1] / x[2] - d[1])) * f < 4.0 }).count();
            (ok == r.len() || (ok >= 3 && ok * 10 >= r.len() * 7)).then_some(p)
        };
        for t in &ids { pts[*t] = spread(&cams, *t, f, k1); }
        let run = |cams: &mut Vec<Option<Pose>>, pts: &mut Vec<Option<V3>>, f: &mut f64, k1: &mut f64, frames: &[usize], free: &Free, rounds: usize, soft: f64| -> f64 {
            // The first of the pair leads: it is the one that is held.
            let mut list: Vec<usize> = frames.iter().copied().filter(|k| cams[*k].is_some()).collect();
            list.sort_by_key(|k| (*k != a, *k));
            let at: std::collections::HashMap<usize, usize> = list.iter().enumerate().map(|(i, k)| (*k, i)).collect();
            let ids: Vec<usize> = (0..pts.len()).filter(|t| pts[*t].is_some()).collect();
            let mut obs = Vec::new();
            for (i, t) in ids.iter().enumerate() { for k in &list { if let Some(q) = self.on(*t, *k) { obs.push(Obs { cam: at[k], pt: i, x: q[0], y: q[1] }); } } }
            obs.sort_by_key(|o| (o.pt, o.cam));
            let mut c: Vec<Pose> = list.iter().map(|k| cams[*k].expect("placed")).collect();
            let mut p: Vec<V3> = ids.iter().map(|t| pts[*t].expect("known")).collect();
            let r = settle(&mut c, &mut p, f, k1, &obs, free, rounds, soft);
            for (k, c) in list.iter().zip(c) { cams[*k] = Some(c); }
            for (t, p) in ids.iter().zip(p) { pts[*t] = Some(p); }
            r
        };
        let early = Free { focal: false, bend: false, moves: true, usual: 0.0 };
        run(&mut cams, &mut pts, &mut f, &mut k1, &[a, b], &early, 15, 2.0);
        // Then view by view, always the one that sees most of what is known.
        let mut left: Vec<usize> = keys.iter().copied().filter(|k| cams[*k].is_none()).collect();
        let mut count = 2;
        while !left.is_empty() {
            let sees = |k: usize| (0..pts.len()).filter(|t| pts[*t].is_some() && self.trails[*t].on(k).is_some()).count();
            let Some((i, n)) = left.iter().enumerate().map(|(i, k)| (i, sees(*k))).max_by_key(|x| x.1) else { break };
            let k = left.swap_remove(i);
            if n < 10 { continue; }
            let near = keys.iter().copied().filter(|q| cams[*q].is_some()).min_by_key(|q| q.abs_diff(k)).expect("at least two");
            let seen: Vec<(V3, [f64; 2])> = (0..pts.len()).filter_map(|t| Some((pts[t]?, self.on(t, k)?))).collect();
            let (c, ok) = stand(cams[near].expect("placed"), &seen, f, k1, true);
            if ok < 0.45 { continue; }
            cams[k] = Some(c);
            count += 1;
            for t in 0..pts.len() { if pts[t].is_none() && self.trails[t].on(k).is_some() { pts[t] = spread(&cams, t, f, k1); } }
            if count < 6 || count % 5 == 0 { run(&mut cams, &mut pts, &mut f, &mut k1, keys, &Free { focal: lens && count >= 5, bend: false, moves: true, usual: self.w * 1.15 }, 6, 2.0); }
        }
        let lenses = Free { focal: lens, bend: lens, moves: true, usual: self.w * 1.15 };
        let clean = |cams: &[Option<Pose>], pts: &mut [Option<V3>], f: f64, k1: f64, most: f64| { for t in 0..pts.len() { if let Some(p) = pts[t] { let e: Vec<f64> = keys.iter().filter_map(|k| { let c = cams[*k]?; let q = self.on(t, *k)?; let x = c.see(p); if x[2] < 1e-6 { return Some(99.0); } let r = project(f, k1, x); Some((r[0] - q[0]).hypot(r[1] - q[1])) }).collect(); if e.len() < 2 || e.iter().sum::<f64>() / e.len() as f64 > most { pts[t] = None; } } } };
        let mut rms = run(&mut cams, &mut pts, &mut f, &mut k1, keys, &lenses, 25, 1.5);
        for most in if full { vec![3.0, 1.6] } else { vec![3.0] } {
            clean(&cams, &mut pts, f, k1, most);
            for t in 0..pts.len() { if pts[t].is_none() { pts[t] = spread(&cams, t, f, k1); } }
            clean(&cams, &mut pts, f, k1, most);
            rms = run(&mut cams, &mut pts, &mut f, &mut k1, keys, &lenses, if full { 40 } else { 12 }, 1.0);
        }
        if full {
            // Every frame, and all of them together once more.
            for k in 0..self.frames { if cams[k].is_some() { continue; } let seen: Vec<(V3, [f64; 2])> = (0..pts.len()).filter_map(|t| Some((pts[t]?, self.on(t, k)?))).collect(); if seen.len() < 8 { continue; } let near = (0..self.frames).filter(|q| cams[*q].is_some()).min_by_key(|q| q.abs_diff(k)).expect("placed"); let (c, ok) = stand(cams[near].expect("placed"), &seen, f, k1, true); if ok > 0.5 { cams[k] = Some(c); } }
            let all: Vec<usize> = (0..self.frames).collect();
            if self.frames <= 260 { rms = run(&mut cams, &mut pts, &mut f, &mut k1, &all, &lenses, 15, 1.0); }
        }
        let lens_sure = !full || !lens || {
            // A lens a fifth longer, everything else free to follow: does it fit worse?
            let (mut c, mut p, mut f2, mut k2) = (cams.clone(), pts.clone(), f * 1.2, k1);
            let r = run(&mut c, &mut p, &mut f2, &mut k2, keys, &Free { focal: false, bend: true, moves: true, usual: 0.0 }, 12, 1.0);
            let (mut c, mut p, mut f0, mut k0) = (cams.clone(), pts.clone(), f, k1);
            let own = run(&mut c, &mut p, &mut f0, &mut k0, keys, &Free { focal: false, bend: true, moves: true, usual: 0.0 }, 4, 1.0);
            r > own * 1.06 + 0.004
        };
        let mut e: Vec<f64> = Vec::new();
        for t in 0..pts.len() { if let Some(p) = pts[t] { for (k, c) in cams.iter().enumerate() { if let (Some(c), Some(q)) = (c, self.on(t, k)) { let r = project(f, k1, c.see(p)); e.push((r[0] - q[0]).hypot(r[1] - q[1])); } } } }
        e.sort_by(f64::total_cmp);
        Ok(Shot { w: self.w, h: self.h, f, k1, off: e.get(e.len() / 2).copied().unwrap_or(99.0), rms, points: pts.iter().enumerate().filter_map(|(t, p)| p.map(|p| (t, p))).collect(), cameras: cams, tripod: false, lens_sure })
    }

    /// A camera that turns on the spot: every point lies on a far sphere.
    fn tripod(&self, keys: &[usize], f0: Option<f64>) -> Result<Shot, String> {
        let first = keys[keys.len() / 2];
        let mut best: Option<Shot> = None;
        for f1 in f0.map_or_else(|| [0.6, 0.85, 1.2, 1.7, 2.4, 3.4].iter().map(|k| k * self.w).collect::<Vec<_>>(), |f| vec![f]) {
            let (mut f, mut k1) = (f1, 0.0);
            let mut cams: Vec<Option<Pose>> = vec![None; self.frames];
            let mut pts: Vec<Option<V3>> = vec![None; self.trails.len()];
            let still = Pose { r: ONE, t: [0.0; 3] };
            cams[first] = Some(still);
            let ray = |t: usize, k: usize, c: &Pose, f: f64, k1: f64| { let d = unproject(f, k1, self.on(t, k).expect("seen")); scale(unit(apply(&turned(&c.r), [d[0], d[1], 1.0])), 10.0) };
            for t in 0..pts.len() { if self.on(t, first).is_some() { pts[t] = Some(ray(t, first, &still, f, k1)); } }
            let mut order: Vec<usize> = (0..self.frames).filter(|k| *k != first).collect();
            order.sort_by_key(|k| k.abs_diff(first));
            for k in order { let near = (0..self.frames).filter(|q| cams[*q].is_some()).min_by_key(|q| q.abs_diff(k)).expect("one"); let seen: Vec<(V3, [f64; 2])> = (0..pts.len()).filter_map(|t| Some((pts[t]?, self.on(t, k)?))).collect(); if seen.len() < 6 { continue; } let (c, _) = stand(cams[near].expect("one"), &seen, f, k1, false); cams[k] = Some(c); for t in 0..pts.len() { if pts[t].is_none() && self.on(t, k).is_some() { pts[t] = Some(ray(t, k, &c, f, k1)); } } }
            let mut list: Vec<usize> = keys.iter().copied().filter(|k| cams[*k].is_some()).collect();
            list.sort_by_key(|k| (*k != first, *k));
            let ids: Vec<usize> = (0..pts.len()).filter(|t| pts[*t].is_some() && list.iter().filter(|k| self.on(*t, **k).is_some()).count() >= 2).collect();
            let mut obs = Vec::new();
            for (i, t) in ids.iter().enumerate() { for (j, k) in list.iter().enumerate() { if let Some(q) = self.on(*t, *k) { obs.push(Obs { cam: j, pt: i, x: q[0], y: q[1] }); } } }
            let mut c: Vec<Pose> = list.iter().map(|k| cams[*k].expect("placed")).collect();
            let mut p: Vec<V3> = ids.iter().map(|t| pts[*t].expect("known")).collect();
            let rms = settle(&mut c, &mut p, &mut f, &mut k1, &obs, &Free { focal: f0.is_none(), bend: f0.is_none(), moves: false, usual: 0.0 }, 50, 1.0);
            for (k, c) in list.iter().zip(&c) { cams[*k] = Some(*c); }
            let mut known: Vec<Option<V3>> = vec![None; self.trails.len()];
            for (t, p) in ids.iter().zip(&p) { known[*t] = Some(*p); }
            for k in 0..self.frames { if list.contains(&k) { continue; } let seen: Vec<(V3, [f64; 2])> = (0..known.len()).filter_map(|t| Some((known[t]?, self.on(t, k)?))).collect(); let near = list.iter().copied().min_by_key(|q| q.abs_diff(k)).expect("one"); if seen.len() >= 6 { cams[k] = Some(stand(cams[near].expect("one"), &seen, f, k1, false).0); } }
            let mut e: Vec<f64> = obs.iter().map(|o| { let r = project(f, k1, c[o.cam].see(p[o.pt])); (r[0] - o.x).hypot(r[1] - o.y) }).collect();
            e.sort_by(f64::total_cmp);
            let s = Shot { w: self.w, h: self.h, f, k1, off: e.get(e.len() / 2).copied().unwrap_or(99.0), rms, points: ids.iter().zip(&p).map(|(t, p)| (*t, *p)).collect(), cameras: cams, tripod: true, lens_sure: true };
            if best.as_ref().is_none_or(|b| s.rms < b.rms) { best = Some(s); }
        }
        best.ok_or_else(|| "nothing to follow".into())
    }
}

/// Find the camera. `focal` in pixels when it is known, or None to find it.
pub fn solve(trails: &[Trail], frames: usize, w: usize, h: usize, focal: Option<f64>) -> Result<Shot, String> { solve_heap(trails, frames, w, h, focal, false) }
/// `heap`: photographs in any order, each as weighty as the next.
pub fn solve_heap(trails: &[Trail], frames: usize, w: usize, h: usize, focal: Option<f64>, heap: bool) -> Result<Shot, String> {
    let j = Job { trails, frames, w: w as f64, h: h as f64 };
    if frames < 3 { return Err("a camera is found from at least three frames".into()); }
    let step = if heap { 1 } else { (frames as f64 / 36.0).ceil().max(1.0) as usize };
    let mut keys: Vec<usize> = (0..frames).step_by(step).collect();
    if keys.last() != Some(&(frames - 1)) { keys.push(frames - 1); }
    // How much is left of the motion after the best flat map: that is what depth does.
    let coarse: Vec<usize> = if heap { keys.clone() } else { keys.iter().copied().step_by((keys.len() / 9).max(1)).collect() };
    let pairs: Vec<(usize, usize)> = coarse.iter().flat_map(|a| coarse.iter().filter(move |b| *b > a).map(move |b| (*a, *b))).collect();
    let scores: Vec<(f64, f64)> = par::map(pairs.len(), |i| {
        let (a, b) = pairs[i];
        let ids = j.both(a, b);
        if ids.len() < 25 { return (0.0, 0.0); }
        let (p, q): (Vec<_>, Vec<_>) = ids.iter().map(|t| (j.on(*t, a).expect("both"), j.on(*t, b).expect("both"))).unzip();
        let Some((m, _)) = agree(&p, &q, 1.5, i as u64 + 7) else { return (0.0, 0.0) };
        let mut e: Vec<f64> = p.iter().zip(&q).map(|(p, q)| { let r = through(&m, *p); (r[0] - q[0]).hypot(r[1] - q[1]) }).collect();
        e.sort_by(f64::total_cmp);
        let d = e[e.len() * 7 / 10];
        (d.min(w as f64 * 0.03) * (ids.len() as f64 / 80.0).min(1.0), d)
    });
    let (best, top) = scores.iter().enumerate().max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(i, s)| (i, s.0)).ok_or("no two frames share enough points")?;
    if scores.iter().all(|s| s.0 == 0.0) { return Err("no two frames share enough points: too fast, too blurred or too empty".into()); }
    if scores.iter().map(|s| s.1).fold(0.0, f64::max) < 0.9 { return j.tripod(&keys, focal); }
    let _ = top;
    // A second look: the three best pairs, in case the best is a poor start.
    let mut order: Vec<usize> = (0..pairs.len()).collect();
    order.sort_by(|a, b| scores[*b].0.total_cmp(&scores[*a].0));
    let starts: Vec<(usize, usize)> = order.iter().take(3).filter(|i| scores[**i].0 > scores[best].0 * 0.4).map(|i| pairs[*i]).collect();
    let few: Vec<usize> = { let s = (keys.len() / 12).max(1); let mut v: Vec<usize> = keys.iter().copied().step_by(s).collect(); for (a, b) in &starts { v.extend([*a, *b]); } v.sort_unstable(); v.dedup(); if heap { let (a, b) = starts[0]; let mut o = keys.clone(); o.sort_by_key(|k| std::cmp::Reverse(j.both(a, *k).len() + j.both(b, *k).len())); o.truncate(10); o.extend([a, b]); for (a, b) in &starts { o.extend([*a, *b]); } o.sort_unstable(); o.dedup(); o } else { v } };
    let mut trial: Vec<(f64, f64, f64, (usize, usize))> = Vec::new();
    for s in &starts { for f in focal.map_or_else(|| [0.55, 0.75, 1.0, 1.35, 1.9, 2.7].iter().map(|k| k * w as f64).collect::<Vec<_>>(), |f| vec![f]) {
        if let Ok(r) = j.build(&few, s.0, s.1, f, 0.0, focal.is_none(), false) { let placed = few.iter().filter(|k| r.cameras[**k].is_some()).count() as f64 / few.len() as f64; if r.f > 0.25 * w as f64 && r.f < 8.0 * w as f64 { trial.push(((r.rms + 0.05) * (1.0 + 0.15 * (r.f / (1.15 * w as f64)).ln().powi(2)) / placed.powi(2) / (r.points.len() as f64).min(300.0).sqrt(), r.f, r.k1, *s)); } }
    } }
    trial.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Option<Shot> = None;
    for t in trial.iter().take(2) { if let Ok(s) = j.build(&keys, t.3 .0, t.3 .1, t.1, t.2, focal.is_none(), true) { let good = |s: &Shot| s.cameras.iter().flatten().count() as f64 / (0.1 + s.off); if out.as_ref().is_none_or(|o| good(&s) > good(o)) { out = Some(s); } if out.as_ref().is_some_and(|o| o.off < 0.5 && o.cameras.iter().all(Option::is_some)) { break; } } }
    out.ok_or_else(|| "the views do not fit together: is something large moving in the shot? mask it with --without".into())
}

/// Turn, move and size the found world: floor flat at height 0 if there is one, first camera above the middle,
/// and `size` metres for one unit when known, else the camera 1.6 m up.
pub struct World { pub turn: M3, pub middle: V3, pub scale: f64, pub floor: Option<usize> }
impl Shot {
    pub fn world(&self, high: f64) -> World {
        let cams: Vec<&Pose> = self.cameras.iter().flatten().collect();
        // Up is where the tops of the pictures point.
        let up = unit(cams.iter().fold([0.0; 3], |s, c| add(s, scale(c.r[1], -1.0))));
        let eye = scale(cams.iter().fold([0.0; 3], |s, c| add(s, c.place())), 1.0 / cams.len() as f64);
        let mut found: Option<(usize, V3, f64)> = None;
        if !self.tripod && self.points.len() > 30 {
            let far = { let mut d: Vec<f64> = self.points.iter().map(|p| len(sub(p.1, eye))).collect(); d.sort_by(f64::total_cmp); d[d.len() / 2] };
            let near = far * 0.012;
            let mut dice = Dice(99);
            let under: Vec<V3> = self.points.iter().map(|p| p.1).filter(|p| dot(sub(*p, eye), up) < 0.0).collect();
            for _ in 0..if under.len() > 12 { 1500 } else { 0 } {
                let q: [V3; 3] = std::array::from_fn(|_| under[dice.below(under.len())]);
                let n = cross(sub(q[1], q[0]), sub(q[2], q[0]));
                if len(n) < 1e-9 { continue; }
                let n = unit(n);
                let n = if dot(n, up) < 0.0 { scale(n, -1.0) } else { n };
                if dot(n, up) < 0.85 { continue; }
                let d = dot(n, q[0]);
                let k = under.iter().filter(|p| (dot(n, **p) - d).abs() < near).count();
                // A floor has nothing much below it.
                let below = under.iter().filter(|p| dot(n, **p) - d < -3.0 * near).count();
                let k = k.saturating_sub(below);
                if found.is_none_or(|f| k > f.0) { found = Some((k, n, d)); }
            }
            found = found.filter(|f| f.0 > 15 && f.0 * 8 > under.len());
        }
        let y = found.map_or(up, |f| f.1);
        let first = cams[0];
        let ahead = first.r[2];
        let z = unit(scale(sub(ahead, scale(y, dot(ahead, y))), -1.0));
        let x = cross(y, z);
        let turn: M3 = [x, y, z];
        let foot = match found { Some(f) => sub(first.place(), scale(y, dot(first.place(), y) - f.2)), None => first.place() };
        let height = found.map_or(0.0, |f| dot(first.place(), y) - f.2);
        World { turn, middle: foot, scale: if height > 1e-9 { high / height } else if self.tripod { 1.0 } else { let mut d: Vec<f64> = self.points.iter().map(|p| len(sub(p.1, eye))).collect(); d.sort_by(f64::total_cmp); 5.0 / d.get(d.len() / 2).copied().unwrap_or(5.0).max(1e-9) }, floor: found.map(|f| f.0) }
    }
    /// For three.js: y up, the camera looks along its own -z.
    pub fn to_json(&self, fps: f64, w: &World) -> Value {
        let r5 = |v: f64| (v * 1e5).round() / 1e5;
        let place = |p: V3| scale(apply(&w.turn, sub(p, w.middle)), w.scale).map(r5);
        let cams: Vec<Value> = self.cameras.iter().enumerate().filter_map(|(f, c)| c.map(|c| { let back = mul(&w.turn, &turned(&c.r)); let q = quaternion(&std::array::from_fn(|i| [back[i][0], -back[i][1], -back[i][2]])); json!([f, place(c.place()), q.map(r5)]) })).collect();
        let pts: Vec<Value> = self.points.iter().map(|p| json!(place(p.1))).collect();
        json!({"schema": "kinema.camera/1", "width": self.w, "height": self.h, "fps": fps, "fov": r5(2.0 * (self.h / 2.0 / self.f).atan().to_degrees()), "focal_px": r5(self.f), "k1": r5(self.k1), "tripod": self.tripod, "off_px": r5(self.off), "floor": w.floor.is_some(), "frames": cams, "points": pts})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Points in a room and on its floor, seen by a camera that walks and looks round, with noise and liars.
    fn walk(frames: usize, f: f64, k1: f64, moves: f64) -> (Vec<Trail>, Vec<Pose>, Vec<V3>) {
        let mut d = Dice(5);
        let mut g = || { let (a, b) = (d.next().max(1e-12), d.next()); (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos() };
        let mut e = Dice(77);
        let pts: Vec<V3> = (0..420).map(|i| if i < 180 { [e.next() * 10.0 - 5.0, 1.5, 2.0 + e.next() * 9.0] } else { [e.next() * 9.0 - 4.5, e.next() * 4.0 - 2.5, 3.0 + e.next() * 8.0] }).collect();
        let cams: Vec<Pose> = (0..frames).map(|i| { let t = i as f64 / frames as f64; let r = turn([0.06 * (5.0 * t).sin(), 0.5 * t - 0.2, 0.03 * (3.0 * t).cos()]); let at = [moves * (2.4 * t - 1.0), moves * 0.15 * (7.0 * t).sin(), moves * 1.6 * t]; Pose { r, t: scale(apply(&r, at), -1.0) } }).collect();
        let mut out = Vec::new();
        for (i, p) in pts.iter().enumerate() {
            let mut at = Vec::new();
            let mut start = 0;
            for (k, c) in cams.iter().enumerate() { let x = c.see(*p); let q = project(f, k1, x); let q = [q[0] + 640.0, q[1] + 360.0]; if x[2] > 0.1 && q[0] > 0.0 && q[1] > 0.0 && q[0] < 1280.0 && q[1] < 720.0 { if at.is_empty() { start = k; } let lie = if i % 11 == 0 { k as f64 * 0.7 } else { 0.0 }; at.push([(q[0] + 0.25 * g() + lie) as f32 - 0.5, (q[1] + 0.25 * g()) as f32 - 0.5]); } else if !at.is_empty() { break; } }
            if at.len() > 3 { out.push(Trail { start, at }); }
        }
        (out, cams, pts)
    }
    #[test]
    fn a_walking_camera_and_its_lens_are_found() {
        for (f, k1) in [(1100.0, -0.08), (700.0, 0.0)] {
            let (t, cams, _) = walk(70, f, k1, 1.0);
            let s = solve(&t, 70, 1280, 720, None).unwrap();
            assert!(s.lens_sure && !s.tripod && s.cameras.iter().all(Option::is_some) && s.off < 0.45, "{} {}", s.tripod, s.off);
            assert!((s.f / f - 1.0).abs() < 0.02 && (s.k1 - k1).abs() < 0.02, "{} {}", s.f, s.k1);
            // Same way walked, but for place, turn and size.
            let g: Vec<Pose> = s.cameras.iter().map(|c| c.unwrap()).collect();
            let size = len(sub(cams[69].place(), cams[0].place())) / len(sub(g[69].place(), g[0].place()));
            for k in [10, 35, 60] {
                let a = angle(&mul(&cams[k].r, &turned(&cams[0].r)), &mul(&g[k].r, &turned(&g[0].r)));
                assert!(a < 0.12, "turn at {k}: {a:.3}");
                let to = |c: &[Pose], k: usize| apply(&c[0].r, sub(c[k].place(), c[0].place()));
                let d = len(sub(to(&cams, k), scale(to(&g, k), size)));
                assert!(d < 0.025, "place at {k}: {d:.4} of a way of 3 m");
            }
            let w = s.world(1.5);
            assert!(w.floor.is_some_and(|n| n > 60), "{:?}", w.floor);
            let j = s.to_json(24.0, &w);
            // 1.5 m over the floor at the start, looking along -z.
            assert!((j["frames"][0][1][1].as_f64().unwrap() - 1.5).abs() < 1e-3, "{}", j["frames"][0]);
        }
    }
    #[test]
    fn a_tripod_is_known_as_one() {
        let (t, cams, _) = walk(60, 1300.0, 0.0, 0.0);
        let s = solve(&t, 60, 1280, 720, None).unwrap();
        assert!(s.tripod && (s.f / 1300.0 - 1.0).abs() < 0.03, "{} {}", s.tripod, s.f);
        let g: Vec<Pose> = s.cameras.iter().map(|c| c.unwrap()).collect();
        let a = angle(&mul(&cams[50].r, &turned(&cams[5].r)), &mul(&g[50].r, &turned(&g[5].r)));
        assert!(a < 0.3, "{a}");
    }
}
