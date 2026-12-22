//! Following points and flat surfaces.
//!
//! A point is followed from frame to frame (Lucas and Kanade, coarse to fine), then set against what it looked
//! like at the start, so small errors do not add up. It is checked backwards; a point that does not come home
//! is lost. A flat surface is followed as a whole, with its perspective, always against its first look.

use crate::lin::{apply, homography, inverse, mul, through, Dice, M3, ONE};
use crate::Plane;
use kinema_sim::par;

/// Everything a frame needs for following: the tower of sizes and their slopes.
pub struct Looks { pub at: Vec<(Plane, Plane, Plane)> }
impl Looks { pub fn new(p: &Plane) -> Looks { Looks { at: p.tower(5).into_iter().map(|p| { let p = p.blur(0.6); let (x, y) = p.slopes(); (p, x, y) }).collect() } } }

/// Corners worth following, best first and spread out: `want` of them at least `apart` pixels from each other
/// and from `taken`.
pub fn corners(l: &Looks, want: usize, apart: f32, taken: &[[f32; 2]], allowed: &(dyn Fn(f32, f32) -> bool + Sync)) -> Vec<[f32; 2]> {
    let (p, gx, gy) = &l.at[0];
    let (xx, yy, xy) = (Plane::build(p.w, p.h, |x, y| { let v = gx.v[y * p.w + x]; v * v }).blur(2.0), Plane::build(p.w, p.h, |x, y| { let v = gy.v[y * p.w + x]; v * v }).blur(2.0), Plane::build(p.w, p.h, |x, y| gx.v[y * p.w + x] * gy.v[y * p.w + x]).blur(2.0));
    // The weaker of the two directions in which it changes.
    let s = Plane::build(p.w, p.h, |x, y| { let i = y * p.w + x; let (a, b, c) = (xx.v[i], yy.v[i], xy.v[i]); 0.5 * (a + b - ((a - b) * (a - b) + 4.0 * c * c).sqrt()) });
    let edge = 12usize;
    let mut found: Vec<(f32, usize, usize)> = par::map(p.h, |y| { let mut o = Vec::new(); if y >= edge && y + edge < p.h { for x in edge..p.w.saturating_sub(edge) { let v = s.v[y * p.w + x]; if v > 1e-6 && (-1isize..=1).all(|j| (-1isize..=1).all(|i| s.at(x as isize + i, y as isize + j) <= v)) && allowed(x as f32, y as f32) { o.push((v, x, y)); } } } o }).into_iter().flatten().collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let top = found.first().map_or(0.0, |f| f.0);
    let cell = apart.max(2.0);
    let (cw, ch) = ((p.w as f32 / cell) as usize + 1, (p.h as f32 / cell) as usize + 1);
    let mut grid: Vec<Vec<[f32; 2]>> = vec![vec![]; cw * ch];
    let spot = |q: [f32; 2]| ((q[0].max(0.0) / cell) as usize).min(cw - 1) + ((q[1].max(0.0) / cell) as usize).min(ch - 1) * cw;
    for t in taken { let k = spot(*t); grid[k].push(*t); }
    let mut out = Vec::new();
    for (v, x, y) in found {
        if out.len() >= want || v < top * 2e-4 { break; }
        let q = [x as f32, y as f32];
        let (cx, cy) = ((q[0] / cell) as isize, (q[1] / cell) as isize);
        let clear = (-1..=1).all(|j| (-1..=1).all(|i| { let (a, b) = (cx + i, cy + j); a < 0 || b < 0 || a as usize >= cw || b as usize >= ch || grid[b as usize * cw + a as usize].iter().all(|r| (r[0] - q[0]).hypot(r[1] - q[1]) >= apart) }));
        if clear { let k = spot(q); grid[k].push(q); out.push(q); }
    }
    out
}

/// Move a patch of `a` around `p` onto `b`, starting from `guess`. Gives the place and how alike they are, -1 to 1.
pub fn follow(a: &Looks, b: &Looks, p: [f32; 2], guess: [f32; 2], half: usize) -> Option<([f32; 2], f32)> {
    let n = (2 * half + 1) * (2 * half + 1);
    let mut d = [guess[0] - p[0], guess[1] - p[1]];
    let levels = a.at.len().min(b.at.len());
    let r = half as f32;
    let mut like = -1.0;
    for l in (0..levels).rev() {
        let k = 1.0 / (1 << l) as f32;
        let (pa, gx, gy) = &a.at[l];
        let pb = &b.at[l].0;
        let c = [p[0] * k, p[1] * k];
        let mut t = Vec::with_capacity(n);
        for j in -(half as isize)..=half as isize { for i in -(half as isize)..=half as isize { let (x, y) = (c[0] + i as f32, c[1] + j as f32); let w = 1.0 - 0.5 * ((i * i + j * j) as f32 / (2.0 * r * r)); t.push((pa.get(x, y), gx.get(x, y) * w, gy.get(x, y) * w, i as f32, j as f32)); } }
        let (mut xx, mut yy, mut xy) = (1e-9f32, 1e-9f32, 0.0f32);
        for q in &t { xx += q.1 * q.1; yy += q.2 * q.2; xy += q.1 * q.2; }
        let det = xx * yy - xy * xy;
        if det < 1e-12 * n as f32 { if l == 0 { return None; } continue; }
        let mean_a = t.iter().map(|q| q.0).sum::<f32>() / n as f32;
        let var_a = (t.iter().map(|q| (q.0 - mean_a).powi(2)).sum::<f32>() / n as f32).sqrt().max(1e-5);
        let mut e = [d[0] * k, d[1] * k];
        for _ in 0..14 {
            let v: Vec<f32> = t.iter().map(|q| pb.get(c[0] + e[0] + q.3, c[1] + e[1] + q.4)).collect();
            let mean_b = v.iter().sum::<f32>() / n as f32;
            let var_b = (v.iter().map(|q| (q - mean_b).powi(2)).sum::<f32>() / n as f32).sqrt().max(1e-5);
            // Brighter or flatter light on the same spot does not move it.
            let g = (var_a / var_b).clamp(0.4, 2.5);
            let (mut bx, mut by) = (0.0, 0.0);
            for (q, v) in t.iter().zip(&v) { let r = (v - mean_b) * g - (q.0 - mean_a); bx += q.1 * r; by += q.2 * r; }
            let s = [(yy * bx - xy * by) / det, (xx * by - xy * bx) / det];
            e = [e[0] - s[0], e[1] - s[1]];
            if l == 0 { like = t.iter().zip(&v).map(|(q, v)| (q.0 - mean_a) * (v - mean_b)).sum::<f32>() / n as f32 / (var_a * var_b); }
            if s[0].hypot(s[1]) < 0.01 { break; }
        }
        d = [e[0] / k, e[1] / k];
    }
    let q = [p[0] + d[0], p[1] + d[1]];
    let f = &b.at[0].0;
    (q[0] >= 1.0 && q[1] >= 1.0 && q[0] < f.w as f32 - 2.0 && q[1] < f.h as f32 - 2.0 && q[0].is_finite()).then_some((q, like))
}

/// Where a point is in each frame from `start` on; None once it is lost.
#[derive(Clone, Debug)]
pub struct Trail { pub start: usize, pub at: Vec<[f32; 2]> }
impl Trail { pub fn on(&self, frame: usize) -> Option<[f32; 2]> { frame.checked_sub(self.start).and_then(|i| self.at.get(i)).copied().filter(|p| p[0].is_finite()) } pub fn end(&self) -> usize { self.start + self.at.len() } }

/// Follow many points through a shot. `frame(i)` gives picture i; lost ones are replaced where the picture is empty.
pub fn trails(count: usize, frame: &mut dyn FnMut(usize) -> Plane, want: usize, allowed: &(dyn Fn(usize, f32, f32) -> bool + Sync)) -> Vec<Trail> {
    if count == 0 { return vec![]; }
    struct Live { id: usize, speed: [f32; 2], anchor: usize, lean: Lean }
    let mut all: Vec<Trail> = Vec::new();
    let mut before = std::sync::Arc::new(Looks::new(&frame(0)));
    let (w, h) = (before.at[0].0.w as f32, before.at[0].0.h as f32);
    let apart = ((w * h / want as f32).sqrt() * 0.62).max(6.0);
    let half = if w > 1400.0 { 10 } else { 8 };
    let first = before.clone();
    let mut anchors: Vec<(usize, std::sync::Arc<Looks>)> = vec![(0, first)];
    let mut live: Vec<Live> = Vec::new();
    for q in corners(&before, want, apart, &[], &|x, y| allowed(0, x, y)) { live.push(Live { id: all.len(), speed: [0.0; 2], anchor: 0, lean: [0.0; 4] }); all.push(Trail { start: 0, at: vec![q] }); }
    for f in 1..count {
        let now = std::sync::Arc::new(Looks::new(&frame(f)));
        let next: Vec<Option<([f32; 2], Lean)>> = par::map(live.len(), |i| {
            let t = &all[live[i].id];
            let p = t.at[t.at.len() - 1];
            let g = [p[0] + live[i].speed[0], p[1] + live[i].speed[1]];
            let (q, like) = follow(&before, &now, p, g, half).filter(|r| r.1 > 0.7).or_else(|| follow(&before, &now, p, p, half))?;
            if like < 0.75 { return None; }
            let (home, _) = follow(&now, &before, q, p, half)?;
            if (home[0] - p[0]).hypot(home[1] - p[1]) > 0.7 { return None; }
            // Against the first look: only a small step is a correction, a large one means it changed.
            let a = anchors.iter().find(|a| a.0 == live[i].anchor);
            let (q, lean) = match a { Some((k, l)) if *k < f && *k >= t.start => { match follow_near(l, &now, t.on(*k).expect("anchored"), q, live[i].lean, half) { Some((r, s, e)) if s > 0.93 && (r[0] - q[0]).hypot(r[1] - q[1]) < 1.5 => (r, e), _ => (q, live[i].lean) } } _ => (q, live[i].lean) };
            // At the rim half of the patch is not there.
            let m = half as f32 * 0.8;
            (q[0] > m && q[1] > m && q[0] < w - m && q[1] < h - m && allowed(f, q[0], q[1])).then_some((q, lean))
        });
        let mut keep = Vec::with_capacity(live.len());
        for (mut l, q) in live.into_iter().zip(next) { if let Some((q, lean)) = q { l.lean = lean; let t = &mut all[l.id]; let p = t.at[t.at.len() - 1]; l.speed = [q[0] - p[0], q[1] - p[1]]; t.at.push(q); keep.push(l); } }
        live = keep;
        if live.len() < want * 8 / 10 || f % 12 == 0 {
            let taken: Vec<[f32; 2]> = live.iter().map(|l| { let t = &all[l.id]; t.at[t.at.len() - 1] }).collect();
            let more = want.saturating_sub(live.len());
            if more > 0 { for q in corners(&now, more, apart, &taken, &|x, y| allowed(f, x, y)) { live.push(Live { id: all.len(), speed: [0.0; 2], anchor: f, lean: [0.0; 4] }); all.push(Trail { start: f, at: vec![q] }); } }
            anchors.push((f, now.clone()));
            // Points change their look when things turn: take a newer one every so often.
            for l in &mut live { if f - l.anchor >= 60 || l.lean.iter().any(|v| v.abs() > 0.35) { l.anchor = f; l.lean = [0.0; 4]; } }
            anchors.retain(|a| live.iter().any(|l| l.anchor == a.0));
        }
        before = now;
    }
    all.retain(|t| t.at.len() > 2);
    all
}
/// How a patch turned, grew and leaned since its first look.
type Lean = [f32; 4];
/// Only the finest size, for a last correction.
fn follow_near(a: &Looks, b: &Looks, p: [f32; 2], guess: [f32; 2], lean: Lean, half: usize) -> Option<([f32; 2], f32, Lean)> { let n = (2 * half + 1).pow(2) as f32; let (pa, gx, gy) = &a.at[0]; let pb = &b.at[0].0; let h = half as isize; let mut t = Vec::with_capacity(n as usize); for j in -h..=h { for i in -h..=h { let (x, y) = (p[0] + i as f32, p[1] + j as f32); t.push((pa.get(x, y), gx.get(x, y), gy.get(x, y), i as f32, j as f32)); } }
    // Six numbers: it may also turn, grow and lean.
    let mut m = [0.0f64; 36];
    let row = |q: &(f32, f32, f32, f32, f32)| -> [f64; 6] { [q.1, q.2, q.1 * q.3, q.1 * q.4, q.2 * q.3, q.2 * q.4].map(f64::from) };
    for q in &t { let r = row(q); for i in 0..6 { for j in 0..6 { m[i * 6 + j] += r[i] * r[j]; } } }
    for i in 0..6 { m[i * 6 + i] += 1e-6; }
    let mean = t.iter().map(|q| q.0).sum::<f32>() / n;
    let var = (t.iter().map(|q| (q.0 - mean).powi(2)).sum::<f32>() / n).sqrt().max(1e-5);
    let mut s = [guess[0] - p[0], guess[1] - p[1], lean[0], lean[1], lean[2], lean[3]];
    let mut like = -1.0;
    for _ in 0..12 {
        let v: Vec<f32> = t.iter().map(|q| pb.get(p[0] + q.3 + s[0] + s[2] * q.3 + s[3] * q.4, p[1] + q.4 + s[1] + s[4] * q.3 + s[5] * q.4)).collect();
        let mb = v.iter().sum::<f32>() / n;
        let vb = (v.iter().map(|q| (q - mb).powi(2)).sum::<f32>() / n).sqrt().max(1e-5);
        like = t.iter().zip(&v).map(|(q, v)| (q.0 - mean) * (v - mb)).sum::<f32>() / n / (var * vb);
        let g = (var / vb).clamp(0.4, 2.5);
        let mut b = [0.0f64; 6];
        for (q, v) in t.iter().zip(&v) { let e = f64::from((v - mb) * g - (q.0 - mean)); let r = row(q); for i in 0..6 { b[i] += r[i] * e; } }
        let mut a = m;
        if !crate::lin::cholesky(&mut a, &mut b, 6) { return None; }
        for i in 0..6 { s[i] -= b[i] as f32; }
        if b[0].hypot(b[1]) < 0.005 { break; }
    }
    if s[2].abs().max(s[3].abs()).max(s[4].abs()).max(s[5].abs()) > 0.6 { return None; }
    Some(([p[0] + s[0], p[1] + s[1]], like, [s[2], s[3], s[4], s[5]]))
}

/// One point the user chose, over the whole shot, both ways from `from`. `like`: how sure, 0 to 1.
pub fn point(count: usize, frame: &mut dyn FnMut(usize) -> Plane, from: usize, p: [f32; 2], half: usize) -> Vec<Option<([f32; 2], f32)>> {
    let mut out = vec![None; count];
    out[from] = Some((p, 1.0));
    let first = Looks::new(&frame(from));
    for way in [1isize, -1] {
        let mut before = Looks::new(&frame(from));
        let (mut q, mut speed, mut lean) = (p, [0.0f32; 2], [0.0f32; 4]);
        let (mut gone, mut tired) = (0, 0);
        // The last frame in which it was seen whole: half covered, its place and speed cannot be trusted.
        let mut whole = (from as isize, p, [0.0f32; 2], [0.0f32; 4]);
        // What it looked like at first; a newer look when it has changed a lot while being followed surely.
        let mut known = (Looks { at: first.at.clone() }, p);
        let mut f = from as isize + way;
        let mut seen = vec![whole];
        while f >= 0 && (f as usize) < count {
            let now = Looks::new(&frame(f as usize));
            let g = [q[0] + speed[0], q[1] + speed[1]];
            let step = follow(&before, &now, q, g, half).filter(|r| r.1 > 0.6).or_else(|| follow(&before, &now, q, q, half));
            let see = |g: [f32; 2], e: Lean| follow_near(&known.0, &now, known.1, g, e, half);
            let mut best: Option<([f32; 2], f32, Lean)> = None;
            if gone == 0 { if let Some((r, s)) = step {
                match see(r, lean) { Some(n) if n.1 > 0.8 && (n.0[0] - r[0]).hypot(n.0[1] - r[1]) < 2.5 && (0..4).all(|k| (n.2[k] - lean[k]).abs() < 0.12) => best = Some(n), Some(n) if n.1 > 0.55 && s > 0.94 => best = Some((r, s.min(0.8), lean)), _ => {} }
            } }
            // Hidden or lost: look for its first look around where it should be.
            if best.is_none() {
                // A cover slides over it: the last looks were already half hidden.
                if gone == 0 { whole = seen[seen.len().saturating_sub(6)]; }
                let t = (f - whole.0).abs() as f32;
                let g = [whole.1[0] + whole.2[0] * t, whole.1[1] + whole.2[1] * t];
                let lean = whole.3;
                let r = (8 + gone * 3).min(90) as isize; let c: Vec<[f32; 2]> = (-r..=r).step_by(4).flat_map(|j| (-r..=r).step_by(4).map(move |i| [g[0] + i as f32, g[1] + j as f32])).collect(); best = par::map(c.len(), |i| see(c[i], lean).filter(|n| n.1 > 0.93 && (0..4).all(|k| (n.2[k] - lean[k]).abs() < 0.15) && (n.0[0] - c[i][0]).hypot(n.0[1] - c[i][1]) < 6.0)).into_iter().flatten().max_by(|a, b| a.1.total_cmp(&b.1)); }
            match best {
                Some((r, s, e)) => { if gone == 0 { speed = [r[0] - q[0], r[1] - q[1]]; }
                    if s > 0.97 { let t = (f - whole.0).abs() as f32; let v = [(r[0] - whole.1[0]) / t, (r[1] - whole.1[1]) / t]; let k = if whole.0 == from as isize { 1.0 } else { 0.35 }; whole = (f, r, [whole.2[0] + (v[0] - whole.2[0]) * k, whole.2[1] + (v[1] - whole.2[1]) * k], e); if gone > 0 { speed = whole.2; seen.clear(); } seen.push(whole); }
                    q = r; lean = e; gone = 0; out[f as usize] = Some((r, s)); tired = if s < 0.9 { tired + 1 } else { 0 }; if tired > 14 && step.is_some_and(|x| x.1 > 0.97) || (lean.iter().any(|v| v.abs() > 0.35) && step.is_some_and(|x| x.1 > 0.98)) { known = (Looks { at: now.at.clone() }, r); lean = [0.0; 4]; tired = 0; } }
                None => { q = [whole.1[0] + whole.2[0] * (f - whole.0).abs() as f32, whole.1[1] + whole.2[1] * (f - whole.0).abs() as f32]; gone += 1; if gone > 48 { break; } }
            }
            before = now;
            f += way;
        }
    }
    out
}

/// Follow a flat surface inside four corners. Gives the map from frame `from` to every frame, and how alike it is.
pub fn surface(count: usize, frame: &mut dyn FnMut(usize) -> Plane, from: usize, quad: [[f64; 2]; 4]) -> Vec<Option<(M3, f64)>> {
    let mut out = vec![None; count];
    out[from] = Some((ONE, 1.0));
    let first = frame(from).tower(5);
    let (cx, cy) = (quad.iter().map(|q| q[0]).sum::<f64>() / 4.0, quad.iter().map(|q| q[1]).sum::<f64>() / 4.0);
    let size = quad.iter().map(|q| (q[0] - cx).hypot(q[1] - cy)).fold(0.0, f64::max).max(4.0);
    let inside = |x: f64, y: f64| (0..4).all(|i| { let (a, b) = (quad[i], quad[(i + 1) % 4]); (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) >= 0.0 }) || (0..4).all(|i| { let (a, b) = (quad[i], quad[(i + 1) % 4]); (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) <= 0.0 });
    // In units of the surface, so all eight numbers weigh alike.
    let unit: M3 = [[size, 0.0, cx], [0.0, size, cy], [0.0, 0.0, 1.0]];
    let back = inverse(&unit).expect("a size");
    struct Level { k: f64, px: Vec<([f64; 2], f32, [f64; 8])>, m: Vec<f64> }
    let levels: Vec<Level> = first.iter().enumerate().filter_map(|(l, p)| {
        let k = 1.0 / f64::from(1u32 << l);
        if size * k < 7.0 && l > 0 { return None; }
        let p = p.blur(0.7);
        let (gx, gy) = p.slopes();
        let step = (((size * k * size * k * 2.0) / 14_000.0).sqrt().floor() as usize).max(1);
        let mut px = Vec::new();
        let mut m = vec![0.0; 64];
        for y in (2..p.h.saturating_sub(2)).step_by(step) { for x in (2..p.w.saturating_sub(2)).step_by(step) {
            let (fx, fy) = (x as f64 / k, y as f64 / k);
            if !inside(fx, fy) { continue; }
            let (u, v) = ((fx - cx) / size, (fy - cy) / size);
            let (a, b) = (f64::from(gx.v[y * p.w + x]) * size * k, f64::from(gy.v[y * p.w + x]) * size * k);
            let r = [a * u, a * v, a, b * u, b * v, b, -(a * u + b * v) * u, -(a * u + b * v) * v];
            for i in 0..8 { for j in 0..8 { m[i * 8 + j] += r[i] * r[j]; } }
            px.push(([u, v], p.v[y * p.w + x], r));
        } }
        (px.len() > 40).then(|| { for i in 0..8 { m[i * 8 + i] *= 1.0 + 1e-6; m[i * 8 + i] += 1e-9; } Level { k, px, m } })
    }).collect();
    for way in [1isize, -1] {
        let mut h = ONE; // Around the surface's own middle.
        let mut speed = ONE;
        let mut f = from as isize + way;
        while f >= 0 && (f as usize) < count {
            let now: Vec<Plane> = frame(f as usize).tower(5).iter().map(|p| p.blur(0.7)).collect();
            let run = |start: M3| -> (M3, f64) {
                let mut h = start;
                let mut like = -1.0;
                for (l, lv) in levels.iter().enumerate().rev() {
                    let p = &now[(1.0 / lv.k).log2().round() as usize];
                    let mut own = vec![1.0f64; lv.px.len()];
                    for it in 0..if l == 0 { 25 } else { 18 } {
                        let see: Vec<Option<f32>> = lv.px.iter().map(|q| { let w = apply(&unit, apply(&h, [q.0[0], q.0[1], 1.0])); let (x, y) = (w[0] / w[2] * lv.k, w[1] / w[2] * lv.k); (w[2] > 0.0 && x >= 0.0 && y >= 0.0 && x < p.w as f64 - 1.0 && y < p.h as f64 - 1.0).then(|| p.get(x as f32, y as f32)) }).collect();
                        let n = see.iter().flatten().count();
                        if n < lv.px.len() / 5 { return (h, -1.0); }
                        let (mut wn, mut ma, mut mb) = (1e-9, 0.0, 0.0);
                        for ((q, s), w) in lv.px.iter().zip(&see).zip(&own) { if let Some(s) = s { wn += w; ma += w * f64::from(q.1); mb += w * f64::from(*s); } }
                        let (ma, mb) = (ma / wn, mb / wn);
                        let (mut aa, mut bb, mut ab) = (1e-9, 1e-9, 0.0);
                        for ((q, s), w) in lv.px.iter().zip(&see).zip(&own) { if let Some(s) = s { let (a, b) = (f64::from(q.1) - ma, f64::from(*s) - mb); aa += w * a * a; bb += w * b * b; ab += w * a * b; } }
                        like = ab / (aa * bb).sqrt();
                        let g = (aa / bb).sqrt().clamp(0.3, 3.0);
                        let err: Vec<Option<f64>> = lv.px.iter().zip(&see).map(|(q, s)| s.map(|s| (f64::from(s) - mb) * g - (f64::from(q.1) - ma))).collect();
                        let mut a: Vec<f64> = err.iter().flatten().map(|e| e.abs()).collect();
                        let mid = a.len() / 2;
                        a.select_nth_unstable_by(mid, f64::total_cmp);
                        // What does not belong to the surface (a hand in front) has no say.
                        let limit = (a[mid] * 4.0).max(0.012);
                        let (mut m, mut b) = (vec![0.0; 64], vec![0.0; 8]);
                        let robust = err.iter().flatten().any(|e| e.abs() > limit) || n < lv.px.len();
                        for ((q, e), o) in lv.px.iter().zip(&err).zip(own.iter_mut()) { let Some(e) = e else { *o = 0.0; continue }; if e.abs() > limit { *o = 0.0; continue; } let w = (1.0 - (e / limit).powi(2)).powi(2); *o = w; for i in 0..8 { b[i] += w * q.2[i] * e; if robust { for j in 0..=i { m[i * 8 + j] += w * q.2[i] * q.2[j]; } } } }
                        if robust { for i in 0..8 { for j in 0..i { m[j * 8 + i] = m[i * 8 + j]; } m[i * 8 + i] = m[i * 8 + i] * (1.0 + 1e-6) + 1e-9; } } else { m.copy_from_slice(&lv.m); }
                        if !crate::lin::cholesky(&mut m, &mut b, 8) { return (h, -1.0); }
                        let d: M3 = [[1.0 + b[0], b[1], b[2]], [b[3], 1.0 + b[4], b[5]], [b[6], b[7], 1.0]];
                        let Some(d) = inverse(&d) else { return (h, -1.0) };
                        h = mul(&h, &d);
                        let s = h[2][2];
                        h = h.map(|r| r.map(|v| v / s));
                        let far = b.iter().map(|v| v.abs()).fold(0.0, f64::max) * size;
                        if far < 0.004 / lv.k.max(0.25) || (it > 3 && far > size * 3.0) { break; }
                    }
                }
                (h, like)
            };
            let guess = mul(&speed, &h);
            let (mut g, mut s) = run(guess);
            if s < 0.85 { let (g2, s2) = run(h); if s2 > s { g = g2; s = s2; } }
            if s < 0.55 { break; }
            speed = inverse(&h).map_or(ONE, |i| mul(&g, &i));
            h = g;
            out[f as usize] = Some((mul(&unit, &mul(&h, &back)), s));
            f += way;
        }
    }
    out
}

/// The map that most pairs agree on (RANSAC, then all who agree). `off`: pixels a pair may miss by.
pub fn agree(from: &[[f64; 2]], to: &[[f64; 2]], off: f64, seed: u64) -> Option<(M3, Vec<bool>)> {
    if from.len() < 4 { return None; }
    let mut d = Dice(seed | 1);
    let mut best: (usize, M3) = (0, ONE);
    let fits = |h: &M3| from.iter().zip(to).map(|(p, q)| { let r = through(h, *p); (r[0] - q[0]).hypot(r[1] - q[1]) < off }).collect::<Vec<bool>>();
    for _ in 0..400 {
        let k: [usize; 4] = std::array::from_fn(|_| d.below(from.len()));
        if (0..4).any(|i| (0..i).any(|j| k[i] == k[j])) { continue; }
        if let Some(h) = homography(&k.map(|i| from[i]), &k.map(|i| to[i])) { let n = fits(&h).iter().filter(|v| **v).count(); if n > best.0 { best = (n, h); if n * 10 > from.len() * 9 { break; } } }
    }
    let mut h = best.1;
    let mut ok = fits(&h);
    for _ in 0..3 { let (a, b): (Vec<_>, Vec<_>) = from.iter().zip(to).zip(&ok).filter(|p| *p.1).map(|p| (*p.0 .0, *p.0 .1)).unzip(); h = homography(&a, &b)?; ok = fits(&h); }
    Some((h, ok))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// A detailed picture made of soft blobs, seen through any map.
    pub fn scene(w: usize, h: usize, map: impl Fn(f64, f64) -> (f64, f64) + Sync) -> Plane {
        // Large shapes, middle ones and fine ones, as pictures have.
        let v = |x: f64, y: f64| { let mut s = 0.5; for (o, z) in [14.0, 45.0, 140.0].into_iter().enumerate() { let (i, j) = ((x / z).floor() as i64, (y / z).floor() as i64); for b in j - 1..=j + 1 { for a in i - 1..=i + 1 { let r = |k: u64| (mix((a as u64).wrapping_mul(73_856_093) ^ (b as u64).wrapping_mul(19_349_663) ^ (k + 10 * o as u64)) >> 40) as f64 / (1u64 << 24) as f64; let (cx, cy) = ((a as f64 + r(1)) * z, (b as f64 + r(2)) * z); let g = z * (0.14 + 0.25 * r(3)); s += (r(4) - 0.5) * 0.7 * (-((x - cx).powi(2) + (y - cy).powi(2)) / (2.0 * g * g)).exp(); } } } s.clamp(0.0, 1.0) as f32 };
        Plane::build(w, h, |x, y| { let (a, b) = map(x as f64, y as f64); v(a, b) })
    }
    pub fn mix(mut x: u64) -> u64 { x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); x ^ (x >> 31) }

    #[test]
    fn a_point_is_found_to_a_fiftieth_of_a_pixel() {
        let a = Looks::new(&scene(320, 240, |x, y| (x, y)));
        for (dx, dy) in [(0.3, -0.7), (6.4, 3.2), (-17.8, 9.1)] {
            let b = Looks::new(&scene(320, 240, |x, y| (x - dx, y - dy)));
            let c = corners(&a, 60, 12.0, &[], &|x, y| x > 40.0 && y > 40.0 && x < 280.0 && y < 200.0);
            assert!(c.len() > 40);
            let mut e: Vec<f64> = c.iter().filter_map(|p| follow(&a, &b, *p, *p, 8)).zip(&c).filter(|(r, _)| r.1 > 0.9).map(|(r, p)| (f64::from(r.0[0] - p[0]) - dx).hypot(f64::from(r.0[1] - p[1]) - dy)).collect();
            assert!(e.len() * 10 > c.len() * 8, "{} of {}", e.len(), c.len());
            e.sort_by(f64::total_cmp);
            assert!(e[e.len() / 2] < 0.02 && e[e.len() * 9 / 10] < 0.06, "{dx} {dy}: {:.3} {:.3}", e[e.len() / 2], e[e.len() * 9 / 10]);
        }
    }
    #[test]
    fn trails_do_not_drift() {
        // 60 frames of drifting, turning and growing.
        let to = |f: usize, x: f64, y: f64| { let t = f as f64; let (s, c) = (0.004 * t).sin_cos(); let k = 1.0 + 0.003 * t; (160.0 + k * (c * (x - 160.0) - s * (y - 120.0)) + 0.8 * t, 120.0 + k * (s * (x - 160.0) + c * (y - 120.0)) + 6.0 * (0.2 * t).sin()) };
        let back = |f: usize, u: f64, v: f64| { let t = f as f64; let (s, c) = (0.004 * t).sin_cos(); let k = 1.0 + 0.003 * t; let (a, b) = ((u - 160.0 - 0.8 * t) / k, (v - 120.0 - 6.0 * (0.2 * t).sin()) / k); (160.0 + c * a + s * b, 120.0 - s * a + c * b) };
        let tr = trails(60, &mut |f| scene(320, 240, |x, y| back(f, x, y)), 150, &|_, _, _| true);
        let long: Vec<&Trail> = tr.iter().filter(|t| t.at.len() >= 45).collect();
        assert!(long.len() > 60, "{} of {}", long.len(), tr.len());
        let mut e: Vec<f64> = long.iter().map(|t| { let a = back(t.start, f64::from(t.at[0][0]), f64::from(t.at[0][1])); let l = t.at.len() - 1; let b = to(t.start + l, a.0, a.1); (f64::from(t.at[l][0]) - b.0).hypot(f64::from(t.at[l][1]) - b.1) }).collect();
        e.sort_by(f64::total_cmp);
        assert!(e[e.len() / 2] < 0.15 && e[e.len() * 9 / 10] < 0.5, "{:.3} {:.3}", e[e.len() / 2], e[e.len() * 9 / 10]);
    }
    #[test]
    fn a_sign_is_followed_with_its_perspective_behind_a_hand() {
        let q = [[90.0, 70.0], [230.0, 60.0], [240.0, 170.0], [80.0, 180.0]];
        let h = |f: usize| -> M3 { let t = f as f64; [[1.0 + 0.004 * t, 0.002 * t, 1.2 * t], [-0.003 * t, 1.0 + 0.002 * t, -0.5 * t], [6e-6 * t, -3e-6 * t, 1.0]] };
        let got = surface(40, &mut |f| { let i = inverse(&h(f)).unwrap(); let mut p = scene(320, 240, |x, y| { let r = through(&i, [x, y]); (r[0], r[1]) }); if f > 10 && f < 30 { let c = 60.0 + 8.0 * f as f64; for y in 0..240 { for x in 0..320 { if (x as f64 - c).abs() < 14.0 { p.v[y * 320 + x] = 0.9; } } } } for v in &mut p.v { *v = *v * (1.0 - 0.006 * f as f32) + 0.02; } p }, 0, q);
        for f in [5, 20, 39] { let (g, s) = got[f].unwrap_or_else(|| panic!("lost at {f}")); for c in q { let (a, b) = (through(&h(f), c), through(&g, c)); let e = (a[0] - b[0]).hypot(a[1] - b[1]); assert!(e < 0.25, "frame {f}: {e:.3} px, {s:.2}"); } }
    }
    #[test]
    fn a_chosen_point_comes_back_from_behind_a_post() {
        let r = point(50, &mut |f| { let mut p = scene(320, 200, |x, y| (x - 2.0 * f as f64, y)); if (12..40).contains(&f) { for y in 0..200 { for x in 150..166 { p.v[y * 320 + x] = 0.5; } } } p }, 0, [100.0, 97.0], 9);
        let l = r[49].unwrap_or_else(|| panic!("{:?}", r.iter().enumerate().skip(18).map(|(i, v)| v.map(|v| (i, ((v.0[0] - 100.0 - 2.0 * i as f32) * 10.0) as i32, (v.1 * 100.0) as i32))).collect::<Vec<_>>())).0;
        assert!((l[0] - 198.0).abs() < 0.2 && (l[1] - 97.0).abs() < 0.2, "{l:?}");
    }
}
