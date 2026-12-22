//! Finds the distortion of a real lens from a picture: walls, door frames and shelves are straight in the
//! world, so the bend that makes their edges straight is the bend of the lens (the plumb-line method,
//! Brown 1971). The result fits the `lens` node: the same `k1` and `k2` flatten the footage and bend a
//! render to match it.

use crate::image::Image;

/// Straight radius to bent radius, 1 at the corner of the picture.
pub fn bend(v: f64, k1: f64, k2: f64) -> f64 { v * (1.0 + v * v * (k1 + v * v * k2)) }

/// Bent radius to straight radius.
pub fn unbend(d: f64, k1: f64, k2: f64) -> f64 {
    let mut v = d;
    for _ in 0..12 {
        let slope = 1.0 + v * v * (3.0 * k1 + 5.0 * v * v * k2);
        v -= (bend(v, k1, k2) - d) / if slope.abs() < 0.1 { 0.1 } else { slope };
    }
    v
}

#[derive(Debug, Clone)]
pub struct Solved {
    pub k1: f64,
    pub k2: f64,
    /// Edges used, and their total length in pixels.
    pub lines: usize,
    pub length: f64,
    /// How far edges stray from straight, root mean square in pixels, before and after.
    pub before: f64,
    pub after: f64,
}

type Line = Vec<[f64; 2]>;

/// Long smooth edges, as points from one end to the other, with positions finer than a pixel.
fn edges(img: &Image) -> Vec<Line> {
    let (w, h) = (img.w as i64, img.h as i64);
    let luma: Vec<f32> = (0..img.w * img.h).map(|i| { let p = img.at(i % img.w, i / img.w); (0.2126 * p[0].max(0.0) + 0.7152 * p[1].max(0.0) + 0.0722 * p[2].max(0.0)).sqrt() }).collect();
    let get = |x: i64, y: i64| luma[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize] as f64;
    // A small blur first: grain would break the chains.
    let k = [1.0, 4.0, 6.0, 4.0, 1.0];
    let soft: Vec<f64> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| { let mut s = 0.0; for (j, b) in k.iter().enumerate() { for (i, a) in k.iter().enumerate() { s += a * b * get(x + i as i64 - 2, y + j as i64 - 2); } } s / 256.0 }).collect();
    let at = |x: i64, y: i64| soft[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let grad: Vec<(f64, f64, f64)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| { let gx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1) - at(x - 1, y - 1) - 2.0 * at(x - 1, y) - at(x - 1, y + 1)) / 8.0; let gy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1) - at(x - 1, y - 1) - 2.0 * at(x, y - 1) - at(x + 1, y - 1)) / 8.0; (gx, gy, gx.hypot(gy)) }).collect();
    let g = |x: i64, y: i64| if x < 0 || y < 0 || x >= w || y >= h { (0.0, 0.0, 0.0) } else { grad[(y * w + x) as usize] };
    let mut all: Vec<f64> = grad.iter().map(|v| v.2).collect();
    all.sort_by(f64::total_cmp);
    let strong = all[(all.len() as f64 * 0.93) as usize].max(0.004);
    // Ridges of the slope, each with its exact place across the edge.
    let mut ridge = vec![None; (w * h) as usize];
    for y in 3..h - 3 { for x in 3..w - 3 {
        let (gx, gy, m) = g(x, y);
        if m < strong * 0.5 { continue; }
        let (sx, sy) = if gx.abs() > gy.abs() { (1, 0) } else { (0, 1) };
        let (a, b) = (g(x - sx, y - sy).2, g(x + sx, y + sy).2);
        if m < a || m <= b { continue; }
        let t = 0.5 * (a - b) / (a - 2.0 * m + b).min(-1e-12);
        ridge[(y * w + x) as usize] = Some(([x as f64 + sx as f64 * t + 0.5, y as f64 + sy as f64 * t + 0.5], [gx / m, gy / m], m));
    } }
    let mut used = vec![false; ridge.len()];
    let mut order: Vec<usize> = (0..ridge.len()).filter(|&i| ridge[i].is_some_and(|r| r.2 >= strong)).collect();
    order.sort_by(|a, b| ridge[*b].unwrap().2.total_cmp(&ridge[*a].unwrap().2));
    let mut out = Vec::new();
    for s in order {
        if used[s] { continue; }
        used[s] = true;
        let mut line: Line = vec![ridge[s].unwrap().0];
        for way in [1.0, -1.0] {
            let mut at = s;
            let mut arm: Line = Vec::new();
            loop {
                let (_, n, _) = ridge[at].unwrap();
                let (dx, dy) = (-n[1] * way, n[0] * way);
                let (x, y) = (at as i64 % w, at as i64 / w);
                let mut best = None;
                for j in -1..=1 { for i in -1..=1 { if (i, j) == (0, 0) { continue; }
                    let q = ((y + j) * w + x + i) as usize;
                    let Some((_, m, _)) = ridge[q] else { continue };
                    if used[q] || m[0] * n[0] + m[1] * n[1] < 0.94 { continue; }
                    let along = (i as f64 * dx + j as f64 * dy) / (i as f64).hypot(j as f64);
                    if along > 0.5 && best.is_none_or(|(b, _)| along > b) { best = Some((along, q)); }
                } }
                let Some((_, q)) = best else { break };
                used[q] = true;
                arm.push(ridge[q].unwrap().0);
                at = q;
            }
            if way > 0.0 { line.extend(arm); } else { arm.reverse(); arm.extend(line); line = arm; }
        }
        out.push(line);
    }
    out
}

/// Edges break where they cross another line or pass behind something thin. Pieces that plainly continue
/// each other become one: a long edge shows the bend far better than its parts.
fn join(mut lines: Vec<Line>) -> Vec<Line> {
    let dir = |l: &Line, end: bool| { let n = l.len(); let k = (n - 1).min(14); let (a, b) = if end { (l[n - 1 - k], l[n - 1]) } else { (l[k], l[0]) }; let (x, y) = (b[0] - a[0], b[1] - a[1]); let m = x.hypot(y).max(1e-9); (b, [x / m, y / m]) };
    lines.retain(|l| l.len() >= 14);
    lines.sort_by_key(|l| std::cmp::Reverse(l.len()));
    let mut i = 0;
    while i < lines.len() {
        let mut grew = false;
        for end in [true, false] {
            let (p, d) = dir(&lines[i], end);
            let mut best: Option<(f64, usize, bool)> = None;
            for (j, l) in lines.iter().enumerate() {
                if j == i { continue; }
                for other in [true, false] {
                    let (q, e) = dir(l, other);
                    let (x, y) = (q[0] - p[0], q[1] - p[1]);
                    let (along, across) = (x * d[0] + y * d[1], (x * d[1] - y * d[0]).abs());
                    if !(0.0..=26.0).contains(&along) || across > 0.6 + along * 0.05 || d[0] * e[0] + d[1] * e[1] > -0.996 { continue; }
                    if best.is_none_or(|b| along + across * 8.0 < b.0) { best = Some((along + across * 8.0, j, other)); }
                }
            }
            if let Some((_, j, other)) = best {
                let mut l = lines[j].clone();
                // `other` is the end that touches: it must come first when added behind, last when added in front.
                if other == end { l.reverse(); }
                if end { lines[i].extend(l); } else { l.extend(std::mem::take(&mut lines[i])); lines[i] = l; }
                lines.remove(j);
                if j < i { i -= 1; }
                grew = true;
                break;
            }
        }
        if !grew { i += 1; }
    }
    lines
}

/// Root mean square distance of points from their best line, in pixels.
fn stray(line: &[[f64; 2]]) -> f64 {
    let n = line.len() as f64;
    let (mx, my) = line.iter().fold((0.0, 0.0), |s, p| (s.0 + p[0] / n, s.1 + p[1] / n));
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    for p in line { let (x, y) = (p[0] - mx, p[1] - my); a += x * x; b += x * y; c += y * y; }
    let small = (a + c) / 2.0 - (((a - c) / 2.0).powi(2) + b * b).sqrt();
    (small.max(0.0) / n).sqrt()
}

/// Work out `k1` and `k2` for a picture. `squeeze` as in the `lens` node.
pub fn solve(img: &Image, squeeze: f64) -> Result<Solved, String> {
    let (cx, cy) = (img.w as f64 / 2.0, img.h as f64 / 2.0);
    let r = cx.hypot(cy);
    let least = r * 2.0 * 0.09;
    let mut lines: Vec<Line> = join(edges(img)).into_iter().filter(|l| (l[0][0] - l[l.len() - 1][0]).hypot(l[0][1] - l[l.len() - 1][1]) > least).collect();
    lines.sort_by_key(|l| std::cmp::Reverse(l.len()));
    lines.truncate(400);
    // Every third point is plenty, and lines are bent smoothly: a wobbly edge is a face or a tree.
    let lines: Vec<Line> = lines.into_iter().map(|l| l.into_iter().step_by(3).collect()).collect();
    if lines.len() < 4 { return Err(format!("found only {} long edges; use a picture with walls, windows, shelves or a printed grid that reach towards the corners", lines.len())); }
    let flat = |l: &Line, k1: f64, k2: f64| -> Line { l.iter().map(|p| { let (u, v) = ((p[0] - cx) / r, (p[1] - cy) / r * squeeze); let d = u.hypot(v); if d < 1e-9 { return *p; } let k = unbend(d, k1, k2) / d; [cx + u * k * r, cy + v * k * r / squeeze] }).collect() };
    // Flattening can also make things straight by shrinking them, so distances count relative to the size of each line.
    let cost = |k1: f64, k2: f64, keep: &[bool]| -> f64 { let (mut s, mut n) = (0.0, 0.0); for (l, on) in lines.iter().zip(keep) { if !on { continue; } let f = flat(l, k1, k2); let len = |q: &Line| (q[0][0] - q[q.len() - 1][0]).hypot(q[0][1] - q[q.len() - 1][1]); let e = stray(&f) * len(l) / len(&f).max(1.0); let w = l.len() as f64; s += w * (e * e / (1.0 + e * e / 4.0)); n += w; } (s / f64::max(n, 1.0)).sqrt() };
    let mut keep = vec![true; lines.len()];
    let mut best = (0.0, 0.0);
    for round in 0..3 {
        let mut b = (f64::MAX, best.0, best.1);
        if round == 0 { for i in -30..=30 { let k = i as f64 * 0.012; let c = cost(k, 0.0, &keep); if c < b.0 { b = (c, k, 0.0); } } } else { b.0 = cost(b.1, b.2, &keep); }
        let mut step = (0.01, 0.01);
        while step.0 > 1e-5 {
            let mut moved = false;
            for (d1, d2) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                let (a, c) = (b.1 + d1 * step.0, b.2 + d2 * step.1);
                let v = cost(a, c, &keep);
                if v < b.0 - 1e-9 { b = (v, a, c); moved = true; }
            }
            if !moved { step = (step.0 * 0.5, step.1 * 0.5); }
        }
        best = (b.1, b.2);
        // Drop edges that stay bent when the others are straight: those were never straight.
        let left: Vec<f64> = lines.iter().map(|l| stray(&flat(l, best.0, best.1))).collect();
        let mut s = left.clone();
        s.sort_by(f64::total_cmp);
        let limit = (s[s.len() / 2] * 3.0).max(0.25);
        keep = left.iter().map(|e| *e <= limit).collect();
    }
    let total = |k1: f64, k2: f64| { let (mut s, mut n) = (0.0, 0.0); for (l, on) in lines.iter().zip(&keep) { if *on { let e = stray(&flat(l, k1, k2)); s += e * e * l.len() as f64; n += l.len() as f64; } } (s / f64::max(n, 1.0)).sqrt() };
    Ok(Solved { k1: best.0, k2: best.1, lines: keep.iter().filter(|k| **k).count(), length: lines.iter().zip(&keep).filter(|(_, k)| **k).map(|(l, _)| l.len() as f64 * 3.0).sum(), before: total(0.0, 0.0), after: total(best.0, best.1) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room: straight edges in many directions, bent by a lens, with grain.
    fn room(k1: f64, k2: f64) -> Image {
        let (w, h) = (960usize, 540usize);
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = cx.hypot(cy);
        Image::build(w, h, |x, y| {
            let mut s = 0.0;
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (u, v) = ((x as f64 - 0.5 + dx - cx) / r, (y as f64 - 0.5 + dy - cy) / r);
                let d = u.hypot(v).max(1e-9);
                let k = unbend(d, k1, k2) / d;
                let (u, v) = (u * k, v * k);
                let (a, b) = (u * 5.0 + v * 0.35, v * 6.0 - u * 0.5);
                s += if ((a + 40.0).floor() + (b + 40.0).floor()) as i64 % 2 == 0 { 0.7 } else { 0.18 };
            }
            let n = (((x as f64 * 12.9898 + y as f64 * 78.233).sin() * 43758.5453).fract() * 0.02) as f32;
            let v = (s / 4.0) as f32 + n;
            [v, v, v, 1.0]
        })
    }

    #[test]
    fn finds_the_lens_of_a_bent_room() {
        for (k1, k2) in [(-0.12, 0.02), (0.05, 0.0), (0.0, 0.0), (-0.05, 0.015)] {
            let s = solve(&room(k1, k2), 1.0).unwrap();
            // What matters is where points land: compare the bend at the edges of the picture, in pixels.
            let worst = (1..=10).map(|i| { let v = i as f64 / 10.0; (bend(v, k1, k2) - bend(v, s.k1, s.k2)).abs() * 550.0 }).fold(0.0, f64::max);
            println!("true {k1} {k2}: found {:.4} {:.4}, {} lines, stray {:.2} -> {:.2} px, worst {worst:.2} px", s.k1, s.k2, s.lines, s.before, s.after);
            assert!(worst < 2.0, "off by {worst} px");
            assert!(s.after < 0.3);
        }
    }

    #[test]
    fn says_so_when_there_is_nothing_straight() {
        let blank = Image::build(320, 180, |x, _| [x as f32 / 320.0, 0.2, 0.2, 1.0]);
        assert!(solve(&blank, 1.0).unwrap_err().contains("long edges"));
    }
}
