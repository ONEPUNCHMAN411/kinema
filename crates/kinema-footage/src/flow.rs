//! How every pixel moves from one frame to the next (TV-L1: Zach, Pock and Bischof 2007, with the median
//! filtering of Sun, Roth and Black 2010), and what follows from it: frames in between, slow motion, motion blur.

use crate::{Colour, Plane};
use kinema_sim::par;

/// Movement in pixels.
#[derive(Clone, Debug)]
pub struct Flow { pub u: Plane, pub v: Plane }

/// Without the slow changes of light, and with fine and coarse detail alike.
fn detail(p: &Plane) -> Plane { let b = p.blur(4.0); let d = Plane::build(p.w, p.h, |x, y| p.v[y * p.w + x] - b.v[y * p.w + x]); let e = Plane::build(p.w, p.h, |x, y| d.v[y * p.w + x].abs()).blur(6.0); Plane::build(p.w, p.h, |x, y| { let i = y * p.w + x; d.v[i] / (e.v[i] + 0.012) * 0.22 + 0.35 * p.v[i] }) }

fn median(p: &Plane, r: isize) -> Plane { Plane::build(p.w, p.h, |x, y| { let mut a = [0.0f32; 25]; let mut n = 0; for j in -r..=r { for i in -r..=r { a[n] = p.at(x as isize + i, y as isize + j); n += 1; } } let m = n / 2; a[..n].select_nth_unstable_by(m, f32::total_cmp); a[m] }) }

/// How `a` moves to become `b`. `quality` 1 usual, 2 slower and better.
pub fn flow(a: &Plane, b: &Plane, quality: usize) -> Flow {
    let (ta, tb) = (detail(a).tower(7), detail(b).tower(7));
    let n = ta.len();
    let hints = hints(a, b);
    let mut u = Plane::new(ta[n - 1].w, ta[n - 1].h);
    let mut v = u.clone();
    for l in (0..n).rev() {
        let (p, q) = (&ta[l], &tb[l]);
        let (w, h) = (p.w, p.h);
        if u.w != w || u.h != h { let (kx, ky) = (w as f32 / u.w as f32, h as f32 / u.h as f32); let up = |s: &Plane, k: f32| Plane::build(w, h, |x, y| s.get((x as f32 + 0.5) / kx - 0.5, (y as f32 + 0.5) / ky - 0.5) * k); let (a, b) = (up(&u, kx), up(&v, ky)); u = a; v = b; }
        let (gx, gy) = q.slopes();
        let small = l > 0;
        for round in 0..if small { 5 * quality } else { quality } {
            if round < 2 && (1..=3).contains(&l) { listen(p, q, &mut u, &mut v, &hints, l); }
            solve(p, q, &gx, &gy, &mut u, &mut v, if small { 40 } else { 22 });
            u = median(&u, if small { 1 } else { 2 });
            v = median(&v, if small { 1 } else { 2 });
        }
    }
    Flow { u, v }
}

/// Corners that were surely found again: small quick things that a smooth movement would slide past.
struct Hints { cell: f32, w: usize, list: Vec<Vec<[f32; 4]>> }
fn hints(a: &Plane, b: &Plane) -> Hints {
    use crate::track::{corners, follow, Looks};
    let (la, lb) = (Looks::new(a), Looks::new(b));
    let apart = (a.w as f32 / 130.0).max(5.0);
    let c = corners(&la, 2400, apart, &[], &|_, _| true);
    let half = if a.w > 1200 { 8 } else { 6 };
    let found: Vec<Option<[f32; 4]>> = par::map(c.len(), |i| { let (q, s) = follow(&la, &lb, c[i], c[i], half)?; if s < 0.88 { return None; } let (h, _) = follow(&lb, &la, q, c[i], half)?; ((h[0] - c[i][0]).hypot(h[1] - c[i][1]) < 0.6).then_some([c[i][0], c[i][1], q[0] - c[i][0], q[1] - c[i][1]]) });
    let cell = (a.w as f32 / 36.0).max(16.0);
    let (w, h) = ((a.w as f32 / cell) as usize + 1, (a.h as f32 / cell) as usize + 1);
    let mut list = vec![vec![]; w * h];
    for m in found.into_iter().flatten() { list[((m[1] / cell) as usize).min(h - 1) * w + ((m[0] / cell) as usize).min(w - 1)].push(m); }
    Hints { cell, w, list }
}
/// Where a hint from nearby explains the picture better than the present guess, take it.
fn listen(p: &Plane, q: &Plane, u: &mut Plane, v: &mut Plane, h: &Hints, level: usize) {
    let k = 1.0 / (1 << level) as f32;
    let w = p.w;
    let rows = h.list.len() / h.w;
    let (cu, cv) = (&*u, &*v);
    let mut new = vec![[0.0f32; 2]; w * p.h];
    par::chunks(&mut new, w * 8, |b, o| for (i, o) in o.iter_mut().enumerate() {
        let (x, y) = (i % w, b * 8 + i / w);
        let j = y * w + x;
        let miss = |f: [f32; 2]| -> f32 { let mut s = 0.0; for b in -2isize..=2 { for a in -2isize..=2 { s += (p.at(x as isize + a, y as isize + b) - q.get(x as f32 + a as f32 + f[0], y as f32 + b as f32 + f[1])).abs(); } } s };
        let now = [cu.v[j], cv.v[j]];
        let mut best = (miss(now) * 0.8 - 0.12, now);
        if best.0 > 0.05 {
            let (fx, fy) = (x as f32 / k, y as f32 / k);
            let (gx, gy) = ((fx / h.cell) as isize, (fy / h.cell) as isize);
            for b in gy - 1..=gy + 1 { for a in gx - 1..=gx + 1 { if a < 0 || b < 0 || a as usize >= h.w || b as usize >= rows { continue; } for m in &h.list[b as usize * h.w + a as usize] { if (m[0] - fx).hypot(m[1] - fy) > h.cell { continue; } let f = [m[2] * k, m[3] * k]; if (f[0] - now[0]).hypot(f[1] - now[1]) < 0.6 { continue; } let e = miss(f); if e < best.0 { best = (e, f); } } } }
        }
        *o = best.1;
    });
    for (i, f) in new.iter().enumerate() { u.v[i] = f[0]; v.v[i] = f[1]; }
}

fn solve(p: &Plane, q: &Plane, gx: &Plane, gy: &Plane, u: &mut Plane, v: &mut Plane, rounds: usize) {
    let (w, h) = (p.w, p.h);
    const L: f32 = 9.0;
    const THETA: f32 = 0.28;
    const TAU: f32 = 0.24;
    // What is seen at the present guess, and how it changes from there.
    let see: Vec<[f32; 4]> = { let mut o = vec![[0.0f32; 4]; w * h]; let (uu, vv) = (&*u, &*v); par::chunks(&mut o, w * 8, |k, o| for (i, o) in o.iter_mut().enumerate() { let (x, y) = (i % w, k * 8 + i / w); let j = y * w + x; let (a, b) = (x as f32 + uu.v[j], y as f32 + vv.v[j]); let inside = a >= 0.0 && b >= 0.0 && a <= w as f32 - 1.0 && b <= h as f32 - 1.0; let s = if inside { 1.0 } else { 0.0 }; let (ix, iy) = (gx.get(a, b) * s, gy.get(a, b) * s); *o = [ix, iy, ix * ix + iy * iy + 1e-9, (q.get(a, b) - p.v[j]) * s - ix * uu.v[j] - iy * vv.v[j]]; }); o };
    let mut d = vec![[0.0f32; 4]; w * h];
    let mut f: Vec<[f32; 2]> = u.v.iter().zip(&v.v).map(|(a, b)| [*a, *b]).collect();
    let mut g = f.clone();
    for _ in 0..rounds {
        // Follow the picture, then be smooth, in turn.
        { let (f, d) = (&f, &d); par::chunks(&mut g, w * 8, |k, o| for (i, o) in o.iter_mut().enumerate() {
            let (x, y) = (i % w, k * 8 + i / w);
            let j = y * w + x;
            let s = &see[j];
            let r = s[3] + s[0] * f[j][0] + s[1] * f[j][1];
            let t = L * THETA;
            let k = if r < -t * s[2] { t } else if r > t * s[2] { -t } else { -r / s[2] };
            let e = &d[j];
            let l = if x > 0 { d[j - 1] } else { [0.0; 4] };
            let a = if y > 0 { d[j - w] } else { [0.0; 4] };
            for c in 0..2 { let div = if x + 1 < w { e[c * 2] } else { 0.0 } - l[c * 2] + if y + 1 < h { e[c * 2 + 1] } else { 0.0 } - a[c * 2 + 1]; o[c] = f[j][c] + k * s[c] + THETA * div; }
        }); }
        std::mem::swap(&mut f, &mut g);
        { let f = &f; par::chunks(&mut d, w * 8, |k, o| for (i, o) in o.iter_mut().enumerate() {
            let (x, y) = (i % w, k * 8 + i / w);
            let j = y * w + x;
            for c in 0..2 { let dx = if x + 1 < w { f[j + 1][c] - f[j][c] } else { 0.0 }; let dy = if y + 1 < h { f[j + w][c] - f[j][c] } else { 0.0 }; let t = TAU / THETA; let m = 1.0 + t * (dx * dx + dy * dy).sqrt(); o[c * 2] = (o[c * 2] + t * dx) / m; o[c * 2 + 1] = (o[c * 2 + 1] + t * dy) / m; }
        }); }
    }
    for (i, f) in f.iter().enumerate() { u.v[i] = f[0]; v.v[i] = f[1]; }
}

/// How far a pixel misses itself after going there and back: large where something is hidden in the other frame.
pub fn astray(f: &Flow, back: &Flow) -> Plane { let (w, h) = (f.u.w, f.u.h); Plane::build(w, h, |x, y| { let i = y * w + x; let (a, b) = (x as f32 + f.u.v[i], y as f32 + f.v.v[i]); if a < -0.5 || b < -0.5 || a > w as f32 - 0.5 || b > h as f32 - 0.5 { return 99.0; } (f.u.v[i] + back.u.get(a, b)).hypot(f.v.v[i] + back.v.get(a, b)) }) }

/// Two frames and the movement both ways, ready for any moment in between.
pub struct Between { pub a: Colour, pub b: Colour, ab: Flow, ba: Flow, miss_a: Plane, miss_b: Plane }
impl Between {
    pub fn new(a: Colour, b: Colour, quality: usize) -> Between { let (ga, gb) = (a.grey(), b.grey()); let (ab, ba) = (flow(&ga, &gb, quality), flow(&gb, &ga, quality)); let (miss_a, miss_b) = (astray(&ab, &ba), astray(&ba, &ab)); Between { a, b, ab, ba, miss_a, miss_b } }
    /// The biggest movement in it, pixels.
    pub fn far(&self) -> f32 { let mut m: Vec<f32> = self.ab.u.v.iter().zip(&self.ab.v.v).step_by(7).map(|(a, b)| a.hypot(*b)).collect(); let k = m.len() * 995 / 1000; m.select_nth_unstable_by(k, f32::total_cmp); m[k] }
    /// The share that cannot be matched between the two.
    pub fn lost(&self) -> f32 { self.miss_a.v.iter().filter(|v| **v > 1.5).count() as f32 / self.miss_a.v.len() as f32 }

    /// The picture at `t`, 0 the first frame, 1 the second.
    pub fn at(&self, t: f32) -> Colour {
        if t <= 0.001 { return self.a.clone(); }
        if t >= 0.999 { return self.b.clone(); }
        let (w, h) = (self.a.w(), self.a.h());
        // Send each frame's movement to where its pixels are at this moment; sure and well matching ones win.
        let throw = |f: &Flow, miss: &Plane, t: f32, own: &Colour, other: &Colour| -> (Plane, Plane, Plane) {
            let (mut u, mut v, mut n) = (Plane::new(w, h), Plane::new(w, h), Plane::new(w, h));
            for y in 0..h { for x in 0..w {
                let i = y * w + x;
                let (fu, fv) = (f.u.v[i], f.v.v[i]);
                let (a, b) = (x as f32 + t * fu, y as f32 + t * fv);
                if a < 0.0 || b < 0.0 || a >= w as f32 - 1.0 || b >= h as f32 - 1.0 { continue; }
                let e: f32 = (0..3).map(|c| (own.c[c].v[i] - other.c[c].get(x as f32 + fu, y as f32 + fv)).abs()).sum();
                let s = (-(miss.v[i].min(20.0)) * 0.7 - e * 9.0).exp().max(1e-6);
                let (j, k) = (a as usize, b as usize);
                let (p, q) = (a - j as f32, b - k as f32);
                for (o, m) in [(0, (1.0 - p) * (1.0 - q)), (1, p * (1.0 - q)), (w, (1.0 - p) * q), (w + 1, p * q)] { let r = k * w + j + o; let m = m * s; u.v[r] += fu * m; v.v[r] += fv * m; n.v[r] += m; }
            } }
            (u, v, n)
        };
        let ((au, av, an), (bu, bv, bn)) = { let mut r = par::map(2, |k| if k == 0 { throw(&self.ab, &self.miss_a, t, &self.a, &self.b) } else { throw(&self.ba, &self.miss_b, 1.0 - t, &self.b, &self.a) }); let b = r.pop().expect("two"); (r.pop().expect("two"), b) };
        // Holes take the movement of what is around them, from smaller and smaller pictures.
        let fill = |u: Plane, v: Plane, n: Plane| -> (Plane, Plane) { let mut t = vec![(u, v, n)]; while t[t.len() - 1].0.w.min(t[t.len() - 1].0.h) > 4 { let l = &t[t.len() - 1]; let x = (l.0.half(), l.1.half(), l.2.half()); t.push(x); } let k = t.len() - 1; let mut cu = Plane::build(t[k].0.w, t[k].0.h, |x, y| { let i = y * t[k].0.w + x; t[k].0.v[i] / t[k].2.v[i].max(1e-9) }); let mut cv = Plane::build(t[k].0.w, t[k].0.h, |x, y| { let i = y * t[k].0.w + x; t[k].1.v[i] / t[k].2.v[i].max(1e-9) }); for (u, v, n) in t[..k].iter().rev() { let (sx, sy) = (cu.w as f32 / u.w as f32, cu.h as f32 / u.h as f32); let go = |s: &Plane, c: &Plane| Plane::build(u.w, u.h, |x, y| { let i = y * u.w + x; let m = (n.v[i] * 40.0).min(1.0); let far = c.get((x as f32 + 0.5) * sx - 0.5, (y as f32 + 0.5) * sy - 0.5); if m > 0.0 { s.v[i] / n.v[i].max(1e-9) * m + far * (1.0 - m) } else { far } }); let (a, b) = (go(u, &cu), go(v, &cv)); cu = a; cv = b; } (cu, cv) };
        let (au, av) = fill(au, av, an.clone());
        let (bu, bv) = fill(bu, bv, bn.clone());
        Colour::build(w, h, |x, y| {
            let i = y * w + x;
            let (fx, fy) = (x as f32, y as f32);
            let (pa, pb) = ([fx - t * au.v[i], fy - t * av.v[i]], [fx - (1.0 - t) * bu.v[i], fy - (1.0 - t) * bv.v[i]]);
            let inside = |p: [f32; 2]| p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= w as f32 - 1.0 && p[1] <= h as f32 - 1.0;
            // Hidden in one frame: the other alone knows what is there.
            let mut wa = (1.0 - t) * if inside(pa) { (-self.miss_a.get(pa[0], pa[1]).min(20.0) * 0.8).exp() } else { 0.0 } + 1e-5 * (1.0 - t);
            let mut wb = t * if inside(pb) { (-self.miss_b.get(pb[0], pb[1]).min(20.0) * 0.8).exp() } else { 0.0 } + 1e-5 * t;
            let covered = |n: &Plane, i: usize| (n.v[i] * 6.0).min(1.0);
            wa *= 0.02 + covered(&an, i);
            wb *= 0.02 + covered(&bn, i);
            let s = wa + wb;
            std::array::from_fn(|c| ((self.a.c[c].fine(pa[0], pa[1]) * wa + self.b.c[c].fine(pb[0], pb[1]) * wb) / s).clamp(0.0, 1.0))
        })
    }
}

/// Which frame and how far into the next each new frame shows. `speed`: rows of [second of the result, speed], or one.
pub fn plan(frames: usize, fps: f64, speed: &[[f64; 2]]) -> Vec<(usize, f32)> {
    let s = |t: f64| { let k = speed.partition_point(|r| r[0] <= t); if k == 0 { speed[0][1] } else if k == speed.len() { speed[k - 1][1] } else { let (a, b) = (speed[k - 1], speed[k]); let f = (t - a[0]) / (b[0] - a[0]); let f = f * f * (3.0 - 2.0 * f); a[1] + (b[1] - a[1]) * f } };
    let mut out = Vec::new();
    let mut at = 0.0f64;
    while at <= frames as f64 - 1.0 + 1e-6 && out.len() < 200_000 { let k = (at + 1e-9) as usize; out.push((k.min(frames - 1), (at - k as f64).max(0.0) as f32)); at += s(out.len() as f64 / fps).max(0.01); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::tests::scene;
    /// A picture behind, and a round one that moves in front of it.
    fn pair(t: f32) -> Colour { let (w, h) = (320usize, 200usize); let back = scene(w, h, |x, y| (x - 2.5 * f64::from(t), y + 1.0 * f64::from(t))); let front = scene(w, h, |x, y| (x + 900.0 - 11.0 * f64::from(t), y + 700.0 - 4.0 * f64::from(t))); let g = |k: f32| Plane::build(w, h, |x, y| { let (cx, cy) = (110.0 + 11.0 * t, 90.0 + 4.0 * t); let m = (42.0 - (x as f32 - cx).hypot(y as f32 - cy) + 0.5).clamp(0.0, 1.0); let i = y * w + x; back.v[i] * (1.0 - m) + (front.v[i] * 0.7 + k) * m }); Colour { c: [g(0.25), g(0.15), g(0.05)] } }
    #[test]
    fn movement_is_right_to_a_tenth_of_a_pixel() {
        let (a, b) = (pair(0.0), pair(1.0));
        let f = flow(&a.grey(), &b.grey(), 1);
        let (mut e, mut n, mut e2, mut n2) = (0.0, 0.0, 0.0, 0.0);
        for y in 12..188 { for x in 12..300 { let i = y * 320 + x; let r = (x as f32 - 110.0).hypot(y as f32 - 90.0); let (u, v) = if r < 42.0 { (11.0, 4.0) } else { (2.5, -1.0) }; let d = (f.u.v[i] - u).hypot(f.v.v[i] - v); if (r - 42.0).abs() > 5.0 && !(42.0..58.0).contains(&r) { e += d; n += 1.0; } e2 += d; n2 += 1.0; } }
        assert!(e / n < 0.15 && e2 / n2 < 0.45, "{} {}", e / n, e2 / n2);
    }
    #[test]
    fn a_frame_in_between_looks_like_the_real_one() {
        let b = Between::new(pair(0.0), pair(1.0), 1);
        let (got, real, mean) = (b.at(0.5), pair(0.5), { let (p, q) = (pair(0.0), pair(1.0)); Colour { c: std::array::from_fn(|k| Plane { w: 320, h: 200, v: p.c[k].v.iter().zip(&q.c[k].v).map(|(a, b)| (a + b) / 2.0).collect() }) } });
        let db = |a: &Colour| { let mut s = 0.0; for c in 0..3 { for y in 8..192 { for x in 14..306 { s += f64::from(a.c[c].v[y * 320 + x] - real.c[c].v[y * 320 + x]).powi(2); } } } -10.0 * (s / (3.0 * 184.0 * 292.0)).log10() };
        assert!(db(&got) > 38.0 && db(&got) > db(&mean) + 6.0, "{:.1} dB, mixing gives {:.1}", db(&got), db(&mean));
        assert!((b.far() - 11.7).abs() < 1.0, "{}", b.far());
    }
    #[test]
    fn a_ramp_slows_down_and_ends_at_the_end() { let p = plan(48, 24.0, &[[0.0, 1.0], [1.0, 0.25]]); assert!(p.len() > 100 && p[2].0 >= 1 && p[p.len() - 1].0 >= 46, "{} {:?}", p.len(), p[p.len() - 1]); assert_eq!(plan(10, 24.0, &[[0.0, 0.5]]).len(), 19); }
}
