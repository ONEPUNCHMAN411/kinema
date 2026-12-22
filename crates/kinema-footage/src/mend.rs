//! Taking things out of a picture. What was behind is looked for in other frames first, where the thing had
//! moved on; only what no frame ever shows is made up from the picture around it (PatchMatch, Barnes and others
//! 2009, coarse to fine as Wexler and others 2007). Light is matched at the seam.

use crate::lin::{through, Dice, M3};
use crate::{Colour, Plane};
use kinema_sim::par;

/// Make `fill` meet `base` around the hole: the difference at the rim is spread smoothly inside.
pub fn seam(base: &Colour, fill: &Colour, hole: &Plane) -> Colour {
    let (w, h) = (base.w(), base.h());
    // Known differences just outside the hole; inside they come from smaller and smaller pictures.
    let near = hole.blur(2.0);
    Colour { c: std::array::from_fn(|c| {
        let rim = Plane::build(w, h, |x, y| { let i = y * w + x; if hole.v[i] < 0.01 && near.v[i] > 0.002 { 1.0 } else { 0.0 } });
        let diff = Plane::build(w, h, |x, y| { let i = y * w + x; (base.c[c].v[i] - fill.c[c].v[i]) * rim.v[i] });
        let mut t = vec![(diff, rim)];
        while t[t.len() - 1].0.w.min(t[t.len() - 1].0.h) > 3 { let l = &t[t.len() - 1]; let n = (l.0.half(), l.1.half()); t.push(n); }
        let last = &t[t.len() - 1];
        let mut s = Plane::build(last.0.w, last.0.h, |x, y| { let i = y * last.0.w + x; last.0.v[i] / last.1.v[i].max(1e-6) });
        for (d, m) in t.iter().rev().skip(1) { let up = s.resized(d.w, d.h); s = Plane::build(d.w, d.h, |x, y| { let i = y * d.w + x; let k = (m.v[i] * 3.0).min(1.0); if k > 0.0 { d.v[i] / m.v[i].max(1e-6) * k + up.v[i] * (1.0 - k) } else { up.v[i] } }); for _ in 0..12 { let p = s.clone(); s = Plane::build(d.w, d.h, |x, y| { let i = y * d.w + x; if m.v[i] > 0.6 { return p.v[i]; } let (a, b) = (x as isize, y as isize); (p.at(a - 1, b) + p.at(a + 1, b) + p.at(a, b - 1) + p.at(a, b + 1)) / 4.0 }); } }
        Plane::build(w, h, |x, y| { let i = y * w + x; let k = hole.v[i]; (base.c[c].v[i] * (1.0 - k) + (fill.c[c].v[i] + s.v[i]) * k).clamp(0.0, 1.0) })
    }) }
}

/// Fill the hole from other frames. Each: its picture, its own hole, and the map from here to there.
/// Gives the picture and what is still missing.
pub fn from_others(here: &Colour, hole: &Plane, others: &[(&Colour, &Plane, M3)]) -> (Colour, Plane) {
    let (w, h) = (here.w(), here.h());
    // How the light of another frame differs, from the ground around the hole.
    let ring = { let b = hole.blur((w as f32 * 0.012).max(3.0)); Plane::build(w, h, |x, y| { let i = y * w + x; f32::from(u8::from(hole.v[i] < 0.01 && b.v[i] > 0.01)) }) };
    let light: Vec<[f32; 3]> = par::map(others.len(), |k| { let (c, m, t) = &others[k]; let (mut s, mut n) = ([0.0f32; 3], 0.0f32); for y in (0..h).step_by(2) { for x in (0..w).step_by(2) { if ring.v[y * w + x] > 0.0 { let q = through(t, [x as f64, y as f64]).map(|v| v as f32); if q[0] < 0.0 || q[1] < 0.0 || q[0] > w as f32 - 1.0 || q[1] > h as f32 - 1.0 || m.get(q[0], q[1]) > 0.01 { continue; } for (j, s) in s.iter_mut().enumerate() { *s += here.c[j].v[y * w + x] - c.c[j].get(q[0], q[1]); } n += 1.0; } } } s.map(|v| v / n.max(1.0)) });
    let rows: Vec<Vec<([f32; 3], f32)>> = par::map(h, |y| (0..w).map(|x| {
        let i = y * w + x;
        if hole.v[i] <= 0.0 { return ([here.c[0].v[i], here.c[1].v[i], here.c[2].v[i]], 0.0); }
        let mut got: Vec<[f32; 3]> = Vec::with_capacity(9);
        for ((c, m, t), l) in others.iter().zip(&light) {
            let q = through(t, [x as f64, y as f64]).map(|v| v as f32);
            if q[0] < 0.5 || q[1] < 0.5 || q[0] > w as f32 - 1.5 || q[1] > h as f32 - 1.5 || m.get(q[0], q[1]) > 0.003 { continue; }
            got.push(std::array::from_fn(|j| c.c[j].fine(q[0], q[1]) + l[j]));
            if got.len() >= 7 { break; }
        }
        if got.is_empty() { return ([0.0; 3], 1.0); }
        // The one most like the others: no ghost of a frame that was wrong.
        let best = (0..got.len()).min_by(|a, b| { let s = |k: usize| got.iter().map(|g| (0..3).map(|j| (g[j] - got[k][j]).abs()).sum::<f32>()).sum::<f32>(); s(*a).total_cmp(&s(*b)) }).expect("some");
        (got[best], 0.0)
    }).collect());
    let left = Plane { w, h, v: rows.iter().flatten().map(|r| r.1).collect() };
    let c = Colour { c: std::array::from_fn(|k| Plane { w, h, v: rows.iter().flatten().map(|r| r.0[k]).collect() }) };
    (c, left)
}

/// Make up the inside of a hole from the rest of the picture.
///
/// At the smallest size it is filled from the rim inwards; every step up copies real detail from where the
/// step below had looked. Besides its colour each spot remembers how much fine pattern was there, so stripes
/// that vanish in a small picture are still looked for (after Newson and others, 2014).
pub fn invent(c: &Colour, hole: &Plane, seed: u64) -> Colour {
    const R: isize = 3;
    type P = [f32; 5];
    let (fw, fh) = (c.w(), c.h());
    let full: Vec<bool> = hole.v.iter().map(|v| *v > 0.003).collect();
    if full.iter().all(|v| !*v) { return c.clone(); }
    // Fine pattern: how strongly the picture changes across and down, over a neighbourhood, known parts only.
    let g = c.grey();
    let (gx, gy) = g.slopes();
    let keep = Plane { w: fw, h: fh, v: { let near = Plane { w: fw, h: fh, v: full.iter().map(|v| f32::from(u8::from(*v))).collect() }.blur(1.0); near.v.iter().map(|v| f32::from(u8::from(*v < 0.004))).collect() } };
    let wide = |p: &Plane| { let q = Plane { w: fw, h: fh, v: p.v.iter().zip(&keep.v).map(|(a, k)| a.abs() * k).collect() }.blur(7.0); let k = keep.blur(7.0); Plane { w: fw, h: fh, v: q.v.iter().zip(&k.v).map(|(a, k)| a / k.max(1e-3)).collect() } };
    let (tx, ty) = (wide(&gx), wide(&gy));
    struct Level { w: usize, h: usize, px: Vec<P>, m: Vec<bool> }
    let mut tower = vec![Level { w: fw, h: fh, px: (0..fw * fh).map(|i| [c.c[0].v[i], c.c[1].v[i], c.c[2].v[i], tx.v[i] * 3.0, ty.v[i] * 3.0]).collect(), m: full }];
    loop {
        let l = &tower[tower.len() - 1];
        let (w, h) = (l.w, l.h);
        // Stop when no spot of the hole is further than a patch from the rim.
        let deep = { let mut d: Vec<u16> = l.m.iter().map(|m| if *m { u16::MAX } else { 0 }).collect(); for y in 0..h { for x in 0..w { let i = y * w + x; if x > 0 { d[i] = d[i].min(d[i - 1].saturating_add(1)); } if y > 0 { d[i] = d[i].min(d[i - w].saturating_add(1)); } } } for y in (0..h).rev() { for x in (0..w).rev() { let i = y * w + x; if x + 1 < w { d[i] = d[i].min(d[i + 1].saturating_add(1)); } if y + 1 < h { d[i] = d[i].min(d[i + w].saturating_add(1)); } } } d.into_iter().max().unwrap_or(0) };
        if w.min(h) < 36 || deep <= 3 || tower.len() > 7 { break; }
        let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
        let k = Plane { w, h, v: l.m.iter().map(|v| f32::from(u8::from(!*v))).collect() };
        let kh = k.half();
        let mut px = vec![[0.0f32; 5]; nw * nh];
        for ch in 0..5 { let q = Plane { w, h, v: l.px.iter().zip(&k.v).map(|(a, b)| a[ch] * b).collect() }.half(); for (o, (a, b)) in px.iter_mut().zip(q.v.iter().zip(&kh.v)) { o[ch] = a / b.max(1e-4); } }
        let m = kh.v.iter().map(|v| *v < 0.5).collect();
        tower.push(Level { w: nw, h: nh, px, m });
    }
    let mut near: Option<(usize, Vec<[i32; 2]>)> = None;
    let mut done: Vec<P> = vec![];
    for (l, lv) in tower.iter().enumerate().rev() {
        let (w, h, m) = (lv.w, lv.h, &lv.m);
        let mut img = lv.px.clone();
        let holes: Vec<usize> = (0..w * h).filter(|i| m[*i]).collect();
        let mut sum = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h { for x in 0..w { sum[(y + 1) * (w + 1) + x + 1] = u32::from(m[y * w + x]) + sum[y * (w + 1) + x + 1] + sum[(y + 1) * (w + 1) + x] - sum[y * (w + 1) + x]; } }
        // Whole patches free of the hole can be copied from.
        let free = |x: isize, y: isize| x >= R && y >= R && x + R < w as isize && y + R < h as isize && { let (a, b, c, d) = ((x - R) as usize, (y - R) as usize, (x + R + 1) as usize, (y + R + 1) as usize); sum[d * (w + 1) + c] + sum[b * (w + 1) + a] == sum[b * (w + 1) + c] + sum[d * (w + 1) + a] };
        let pool: Vec<[i32; 2]> = (0..h as isize).flat_map(|y| (0..w as isize).map(move |x| (x, y))).filter(|(x, y)| free(*x, *y)).map(|(x, y)| [x as i32, y as i32]).collect();
        if pool.is_empty() { continue; }
        let mut dice = Dice((seed ^ (l as u64 * 7919 + 1)) | 1);
        let want: Vec<usize> = { let mut t = vec![false; w * h]; for i in &holes { let (x, y) = ((i % w) as isize, (i / w) as isize); for b in -R..=R { for a in -R..=R { let (p, q) = (x + a, y + b); if p >= 0 && q >= 0 && p < w as isize && q < h as isize { t[q as usize * w + p as usize] = true; } } } } (0..w * h).filter(|i| t[*i]).collect() };
        let mut nnf = vec![[0i32; 2]; w * h];
        // What patches differ by; `sure` leaves out what is not filled yet.
        let cost = |img: &[P], i: usize, s: [i32; 2], stop: f32, sure: Option<&[bool]>| -> f32 { let (x, y) = ((i % w) as isize, (i / w) as isize); let (mut e, mut n) = (0.0, 0.0); for b in -R..=R { for a in -R..=R { let (p, q) = (x + a, y + b); if p < 0 || q < 0 || p >= w as isize || q >= h as isize { continue; } let k = q as usize * w + p as usize; if sure.is_some_and(|s| !s[k]) { continue; } let u = &img[k]; let v = &img[(s[1] as isize + b) as usize * w + (s[0] as isize + a) as usize]; let mut d = 0.0; for c in 0..5 { d += (u[c] - v[c]).powi(2); } e += d; n += 1.0; } if sure.is_none() && e > stop { return f32::MAX; } } if sure.is_some() { e / f32::max(n, 1.0) * 49.0 } else { e } };
        // Each missing pixel: what the patches over it say, the best fitting loudest.
        let paint = |img: &mut Vec<P>, nnf: &[[i32; 2]], sharp: bool| {
            let c = par::map(want.len(), |j| cost(img, want[j], nnf[want[j]], f32::MAX, None));
            let mut fit = vec![0.0f32; w * h];
            for (i, c) in want.iter().zip(&c) { fit[*i] = *c; }
            let sigma = { let mut s = c; let k = s.len() * 3 / 4; s.select_nth_unstable_by(k, f32::total_cmp); s[k].max(1e-4) };
            let src = &*img;
            let new: Vec<P> = par::map(holes.len(), |j| {
                let i = holes[j];
                let (x, y) = ((i % w) as isize, (i / w) as isize);
                let (mut s, mut n, mut top) = ([0.0f32; 5], 0.0f32, (-1.0f32, [0.0f32; 5]));
                for b in -R..=R { for a in -R..=R { let (p, q) = (x + a, y + b); if p < 0 || q < 0 || p >= w as isize || q >= h as isize { continue; } let k = q as usize * w + p as usize; let c = nnf[k]; if c == [0, 0] { continue; } let v = src[(c[1] as isize - b) as usize * w + (c[0] as isize - a) as usize]; let m = (-fit[k] / (2.0 * sigma)).exp() * (1.0 - 0.1 * (a * a + b * b) as f32 / 2.0).max(0.08) + 1e-6; for t in 0..5 { s[t] += v[t] * m; } n += m; if m > top.0 { top = (m, v); } } }
                if sharp { top.1 } else { s.map(|v| v / n.max(1e-9)) }
            });
            for (i, v) in holes.iter().zip(new) { img[*i] = v; }
        };
        match &near {
            None => {
                // Smallest size: ring by ring, every candidate tried.
                let mut sure: Vec<bool> = m.iter().map(|v| !*v).collect();
                let mut left: Vec<usize> = holes.clone();
                while !left.is_empty() {
                    let ring: Vec<usize> = left.iter().copied().filter(|i| { let (x, y) = (i % w, i / w); (x > 0 && sure[i - 1]) || (x + 1 < w && sure[i + 1]) || (y > 0 && sure[i - w]) || (y + 1 < h && sure[i + w]) }).collect();
                    if ring.is_empty() { break; }
                    let got: Vec<[i32; 2]> = par::map(ring.len(), |j| *pool.iter().min_by(|a, b| cost(&img, ring[j], **a, f32::MAX, Some(&sure)).total_cmp(&cost(&img, ring[j], **b, f32::MAX, Some(&sure)))).expect("a pool"));
                    for (i, s) in ring.iter().zip(got) { nnf[*i] = s; img[*i] = img[s[1] as usize * w + s[0] as usize]; }
                    for i in &ring { sure[*i] = true; }
                    left.retain(|i| !sure[*i]);
                }
                let got: Vec<[i32; 2]> = par::map(want.len(), |j| *pool.iter().min_by(|a, b| cost(&img, want[j], **a, f32::MAX, None).total_cmp(&cost(&img, want[j], **b, f32::MAX, None))).expect("a pool"));
                for (i, s) in want.iter().zip(got) { nnf[*i] = s; }
            }
            Some((pw, p)) => {
                let ph = p.len() / pw;
                for i in &want { let (x, y) = (i % w, i / w); let q = p[(y / 2).min(ph - 1) * pw + (x / 2).min(pw - 1)]; let c = [q[0] * 2 + (x % 2) as i32, q[1] * 2 + (y % 2) as i32]; nnf[*i] = if q != [0, 0] && free(c[0] as isize, c[1] as isize) { c } else { pool[dice.below(pool.len())] }; }
                // Real detail from there, not the small picture made large.
                for i in &holes { let c = nnf[*i]; img[*i] = lv.px[c[1] as usize * w + c[0] as usize]; }
            }
        }
        let rounds = if l == 0 { 3 } else { 5 + 3 * l };
        for round in 0..rounds {
            let bands = par::cores().clamp(1, 16);
            for sweep in 0..if l == 0 { 3 } else { 5 } {
                // Every core takes a share of the spots; borders between shares are read from the last sweep.
                let old = nnf.clone();
                let per = want.len().div_ceil(bands).max(1);
                let new: Vec<Vec<[i32; 2]>> = par::map(want.len().div_ceil(per), |k| {
                    let mut mine = old.clone();
                    let mut d = Dice((seed ^ ((k as u64 + 1) * 104_729) ^ ((round * 31 + sweep) as u64 * 1_299_709)) | 1);
                    let part = &want[k * per..((k + 1) * per).min(want.len())];
                    let back = sweep % 2 == 1;
                    for j in 0..part.len() {
                        let i = part[if back { part.len() - 1 - j } else { j }];
                        let mut b = mine[i];
                        let mut e = cost(&img, i, b, f32::MAX, None);
                        let (x, y) = ((i % w) as isize, (i / w) as isize);
                        let o: [(isize, isize); 2] = if back { [(1, 0), (0, 1)] } else { [(-1, 0), (0, -1)] };
                        for (dx, dy) in o { let (p, q) = (x + dx, y + dy); if p < 0 || q < 0 || p >= w as isize || q >= h as isize { continue; } let n = mine[q as usize * w + p as usize]; let c = [n[0] - dx as i32, n[1] - dy as i32]; if n != [0, 0] && free(c[0] as isize, c[1] as isize) { let v = cost(&img, i, c, e, None); if v < e { e = v; b = c; } } }
                        let mut r = w.max(h) as f64;
                        while r > 1.0 { let c = [b[0] + ((d.next() * 2.0 - 1.0) * r) as i32, b[1] + ((d.next() * 2.0 - 1.0) * r) as i32]; if free(c[0] as isize, c[1] as isize) { let v = cost(&img, i, c, e, None); if v < e { e = v; b = c; } } r *= 0.5; }
                        mine[i] = b;
                    }
                    part.iter().map(|i| mine[*i]).collect()
                });
                for (i, v) in want.iter().zip(new.into_iter().flatten()) { nnf[*i] = v; }
            }
            // The last time one patch decides, so nothing is blurred.
            paint(&mut img, &nnf, l == 0 && round + 1 == rounds);
        }
        near = Some((w, nnf));
        done = img;
    }
    if done.len() != fw * fh { return c.clone(); }
    Colour { c: std::array::from_fn(|k| Plane { w: fw, h: fh, v: done.iter().map(|p| p[k]).collect() }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::tests::scene;
    fn colour(p: Plane) -> Colour { Colour { c: [Plane { v: p.v.iter().map(|v| v * 0.9).collect(), ..p.clone() }, p.clone(), Plane { v: p.v.iter().map(|v| 0.1 + v * 0.7).collect(), ..p }] } }
    fn hole(w: usize, h: usize, f: impl Fn(f32, f32) -> f32 + Sync) -> Plane { Plane::build(w, h, |x, y| f(x as f32, y as f32).clamp(0.0, 1.0)) }
    #[test]
    fn what_was_behind_is_found_in_other_frames() {
        // The camera moves 3 px a frame, a ball crosses the other way.
        let real = |f: usize| colour(scene(320, 200, |x, y| (x + 3.0 * f as f64, y)));
        // Half covered pixels at the rim belong to the hole: it is drawn 2 px wider than the ball.
        let ball = |f: usize, r: f32| hole(320, 200, move |x, y| r - (x - 160.0 - 7.0 * (f as f32 - 6.0)).hypot(y - 100.0));
        let seen: Vec<(Colour, Plane)> = (0..13).map(|f| { let (r, m, wide) = (real(f), ball(f, 22.0), ball(f, 24.5)); let dim = 1.0 - 0.01 * f as f32; (Colour { c: std::array::from_fn(|k| Plane { w: 320, h: 200, v: r.c[k].v.iter().zip(&m.v).map(|(a, b)| (a * (1.0 - b) + b) * dim).collect() }) }, wide) }).collect();
        let others: Vec<(&Colour, &Plane, M3)> = [5usize, 7, 4, 8, 2, 10, 0, 12].iter().map(|k| (&seen[*k].0, &seen[*k].1, [[1.0, 0.0, 3.0 * (6.0 - *k as f64)], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])).collect();
        let (c, left) = from_others(&seen[6].0, &seen[6].1, &others);
        assert!(left.v.iter().all(|v| *v == 0.0));
        let out = seam(&seen[6].0, &c, &seen[6].1);
        let want = real(6);
        let mut e = 0.0f32;
        for i in 0..320 * 200 { if seen[6].1.v[i] > 0.0 { e = e.max((out.c[1].v[i] - want.c[1].v[i] * 0.94).abs()); } }
        assert!(e < 0.03, "{e}");
    }
    #[test]
    fn made_up_ground_follows_its_pattern() {
        // Bricks: the hole must get rows of bricks, in line.
        let brick = |x: usize, y: usize| -> f32 { let r = y / 12; let u = (x + if r % 2 == 1 { 12 } else { 0 }) % 24; if y % 12 < 2 || u < 2 { 0.75 } else { 0.35 + 0.08 * ((x / 24 * 7 + r * 13) % 5) as f32 / 5.0 } };
        let c = colour(Plane::build(240, 160, brick));
        let m = hole(240, 160, |x, y| 24.0 - (x - 120.0).hypot(y - 80.0));
        let got = invent(&c, &m, 5);
        let mut s = 0.0;
        let mut n = 0.0;
        for y in 0..160 { for x in 0..240 { if m.v[y * 240 + x] > 0.5 { s += f32::from(u8::from((got.c[1].v[y * 240 + x] > 0.55) == (brick(x, y) > 0.55))); n += 1.0; } } }
        assert!(s / n > 0.9, "{}", s / n);
    }
}
