//! Rivers and lakes on finished ground: where they run, how wide and deep they are, and the beds they lie in.
use crate::{grid::{flow, next, Grid}, noise::{fbm, smooth}, Spec};
use kinema_sim::par;

#[derive(Clone, Copy)]
pub struct Point { /// Metres from the middle of the square; z is south.
    pub x: f32, pub z: f32, /// Height of the water.
    pub level: f32, pub wide: f32, pub deep: f32, /// Metres a second.
    pub speed: f32, /// Cubic metres a second.
    pub flow: f32, /// In a lake or the sea: the river itself is not drawn there.
    pub drowned: bool }
pub struct River { pub points: Vec<Point>, /// The river it runs into.
    pub into: Option<usize> }
pub struct Lake { pub level: f32, pub area: f32, pub deepest: f32 }
pub struct Water { pub rivers: Vec<River>, pub lakes: Vec<Lake>, pub lake_of: Vec<u8>, pub area: Vec<f32> }

const YEAR: f32 = 3.156e7;
/// Width and depth of a river that carries `q` cubic metres a second (Moody and Troutman 2002).
pub fn bed(q: f32) -> (f32, f32) { (7.2 * q.powf(0.5), 0.27 * q.powf(0.39)) }

pub fn water(s: &Spec, sea: bool, g: &mut Grid) -> Water {
    let n = g.n; let cell = g.cell; let drains = s.drains.clone(); let out = move |g: &Grid, i: usize| { let (x, y) = (i % n, i / n); if sea { return g.v[i] < 0.0; } let d = drains.as_bytes(); (y == 0 && d.contains(&b'n')) || (y == n - 1 && d.contains(&b's')) || (x == n - 1 && d.contains(&b'e')) || (x == 0 && d.contains(&b'w')) };
    let mut lake_of = vec![0u8; n * n]; let mut lakes: Vec<Lake> = Vec::new(); let mut f = flow(g, |i| out(g, i), s.seed + 7);
    for (i, v) in g.v.iter_mut().enumerate() { if f.full[i] > *v { *v = f.full[i]; } } // Small hollows are full of gravel.
    // A lake: something, a slide or an old glacier, has closed a valley. The best place floods much ground with little wall.
    for k in 0..s.lakes.min(200) {
        let mut busy: Vec<usize> = (0..n * n).filter(|i| f.area[*i] > s.size * s.size * 0.02 && f.area[*i] < s.size * s.size * 0.5 && !out(g, *i) && lake_of[*i] == 0).collect(); if busy.is_empty() { break; } busy.sort_by_key(|i| crate::noise::hash(*i as i32, k as i32, s.seed + 71)); busy.truncate(160); let mut kids: Vec<Vec<u32>> = vec![vec![]; n * n]; for (i, t) in f.to.iter().enumerate() { if *t as usize != i { kids[*t as usize].push(i as u32); } }
        let flood = |g: &Grid, at: usize, level: f32| { let mut v = vec![at]; let mut a = 0; while a < v.len() { for c in &kids[v[a]] { let c = *c as usize; if g.v[c] < level && lake_of[c] == 0 { v.push(c); } } a += 1; if v.len() > n * n / 12 { break; } } v };
        let gr = &*g; let best = par::map(busy.len() * 3, |j| { let at = busy[j / 3]; let up = s.height * [0.02, 0.035, 0.055][j % 3]; let v = flood(gr, at, gr.v[at] + up); let share = v.len() as f32 / (n * n) as f32; (if share > 0.05 { 0.0 } else { share / (up / s.height + 0.02) * smooth(0.0, 0.006, share) }, j) }).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap(); if best.0 <= 0.0 { break; }
        let at = busy[best.1 / 3]; let level = g.v[at] + s.height * [0.02, 0.035, 0.055][best.1 % 3]; let v = flood(g, at, level); let id = lakes.len() as u8 + 1; for i in &v { lake_of[*i] = id; }
        // The wall: ground next to the water that is lower than it is lifted over it, and falls away behind.
        let away = crate::grid::distance(n, cell, |i| lake_of[i] == id); let reach = s.height * 0.12 + 4.0 * cell; let spill = at; par::chunks(&mut g.v, n, |y, row| for (x, o) in row.iter_mut().enumerate() { let i = y * n + x; let d = away.v[i]; if d > 0.0 && d < reach * 3.0 && *o < level + 3.0 && lake_of[i] == 0 { let (dx, dy) = ((x as f32 - (spill % n) as f32) * cell, (y as f32 - (spill / n) as f32) * cell); let gap = smooth(cell * 2.0, cell * 6.0, dx.hypot(dy)); let top = level + gap * (1.5 + 1.0 * fbm(x as f32 * cell / 30.0, y as f32 * cell / 30.0, 3, 8)) - (d / reach).powf(1.3) * reach * 0.75; *o = o.max(top); } });
        lakes.push(Lake { level, area: v.len() as f32 * cell * cell, deepest: v.iter().map(|i| level - g.v[*i]).fold(0.0, f32::max) });
        let keep = lake_of.clone(); let mut h = g.clone(); for (i, l) in keep.iter().enumerate() { if *l > 0 { h.v[i] = lakes[*l as usize - 1].level; } } f = flow(&h, |i| out(&h, i), s.seed + 7); for (i, v) in g.v.iter_mut().enumerate() { if keep[i] == 0 && f.full[i] > h.v[i] { *v = f.full[i]; } }
    }
    // Rivers, the largest first; each ends where it meets one that is there.
    let least = (s.narrowest / 7.2).powi(2) * YEAR / s.rain.max(1e-3); let mut up = vec![u32::MAX; n * n]; for i in f.order.iter().rev() { let i = *i as usize; let t = f.to[i] as usize; if t != i && (up[t] == u32::MAX || f.area[up[t] as usize] < f.area[i]) { up[t] = i as u32; } }
    let mut heads: Vec<usize> = Vec::new(); let mut mouth: Vec<usize> = (0..n * n).filter(|i| f.area[*i] >= least && f.to[*i] as usize != *i && !(sea && g.v[*i] < 0.0)).filter(|i| { let t = f.to[*i] as usize; f.to[t] as usize == t || up[t] as usize != *i }).collect(); mouth.sort_by(|a, b| f.area[*b].total_cmp(&f.area[*a])); let mut of = vec![usize::MAX; n * n]; let mut rivers: Vec<River> = Vec::new(); let half = (n - 1) as f32 / 2.0;
    for m in mouth.into_iter().take(4000) {
        let mut path = vec![m]; while let Some(u) = Some(up[*path.last().unwrap()]).filter(|u| *u != u32::MAX && f.area[*u as usize] >= least) { path.push(u as usize); } if (path.len() as f32) * cell < 12.0 * s.narrowest.max(cell) { continue; } heads.push(*path.last().unwrap()); path.reverse(); let end = f.to[m] as usize; path.push(end); let into = (of[end] != usize::MAX).then(|| of[end]); let id = rivers.len(); for i in &path[..path.len() - 1] { of[*i] = id; }
        let mut p: Vec<[f32; 3]> = path.iter().map(|i| [((i % n) as f32 - half) * cell, ((i / n) as f32 - half) * cell, f.area[*i]]).collect();
        // Steps of the grid out, bends in: a river on flat ground winds, eleven widths from bend to bend.
        for _ in 0..6 { let q = p.clone(); for k in 1..p.len() - 1 { for c in 0..2 { p[k][c] = (q[k - 1][c] + 2.0 * q[k][c] + q[k + 1][c]) / 4.0; } } }
        let q = p.clone(); let mut far = 0.0; for k in 1..p.len() - 1 { let (a, b) = (q[k - 1], q[k + 1]); let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-3); far += l / 2.0; let w = bed(q[k][2] * s.rain / YEAR).0.max(s.narrowest); let i = path[k]; let fall = (g.v[path[k.saturating_sub(12)]] - g.v[path[(k + 12).min(path.len() - 1)]]) / (24.0 * cell); let ends = smooth(0.0, 20.0, k.min(p.len() - 1 - k) as f32); let side = ((far / (11.0 * w)) * std::f32::consts::TAU + 2.0 * fbm(far / (40.0 * w), id as f32, 2, s.seed)).sin() * 1.6 * w * (1.0 - smooth(0.004, 0.03, fall)) * ends; if lake_of[i] == 0 { p[k][0] -= (b[1] - a[1]) / l * side; p[k][1] += (b[0] - a[0]) / l * side; } }
        let mut points: Vec<Point> = Vec::with_capacity(p.len()); let at = |g: &Grid, x: f32, z: f32| g.at(x / cell + half, z / cell + half);
        for (k, v) in p.iter().enumerate() { let flow = v[2] * s.rain / YEAR; let (w, d) = bed(flow); let start = smooth(0.0, 12.0, k as f32) * 0.7 + 0.3; let l = lake_of[path[k]]; let g0 = at(g, v[0], v[1]).min(g.v[path[k]] + 0.5 * cell); let drowned = l > 0 || (sea && g.v[path[k]] < 0.0); points.push(Point { x: v[0], z: v[1], level: if l > 0 { lakes[l as usize - 1].level } else { g0 }, wide: w.max(s.narrowest) * start, deep: d.max(0.12) * start, speed: 0.0, flow, drowned }); }
        // Water never rises on its way, and its slope is even over a few widths.
        for k in 1..points.len() { points[k].level = points[k].level.min(points[k - 1].level); }
        for _ in 0..4 { let q: Vec<f32> = points.iter().map(|p| p.level).collect(); for k in 1..points.len() - 1 { if !points[k].drowned { points[k].level = (q[k - 1] + q[k] * 2.0 + q[k + 1]) / 4.0; } } } if sea { for p in &mut points { p.level = p.level.max(0.02); } }
        for k in 1..points.len() { points[k].level = points[k].level.min(points[k - 1].level); }
        for k in 0..points.len() { let (a, b) = (points[k.saturating_sub(3)], points[(k + 3).min(points.len() - 1)]); let fall = ((a.level - b.level) / (a.x - b.x).hypot(a.z - b.z).max(1e-3)).max(1e-4); points[k].speed = (points[k].deep.powf(2.0 / 3.0) * fall.sqrt() / 0.045).min(6.0); }
        rivers.push(River { points, into });
    }
    // Where one river joins another it ends at that one's height.
    for r in 0..rivers.len() { if let Some(t) = rivers[r].into { let e = *rivers[r].points.last().unwrap(); if let Some(q) = rivers[t].points.iter().min_by(|a, b| (a.x - e.x).hypot(a.z - e.z).total_cmp(&(b.x - e.x).hypot(b.z - e.z))).copied() { let m = rivers[r].points.len(); let p = &mut rivers[r].points; p[m - 1].x = q.x; p[m - 1].z = q.z; let low = q.level; for v in p.iter_mut() { v.level = v.level.max(low); } p[m - 1].level = low; } } }
    // Beds: the river's own, banks a little over the water, and on gentle ground a flat floor that floods have left.
    let mut near = vec![(f32::MAX, 0f32); n * n];
    for r in &rivers { for w in r.points.windows(2) { if w[0].drowned && w[1].drowned { continue; } let (a, b) = (w[0], w[1]); let l = (b.x - a.x).hypot(b.z - a.z); let fall = ((a.level - b.level) / l.max(0.1)).max(0.0); let floor = a.wide * (0.9 + 5.0 * (1.0 - smooth(0.01, 0.09, fall))); let reach = (floor + a.wide).max(3.0 * cell); let (x0, x1) = (((a.x.min(b.x) - reach) / cell + half).floor().max(0.0) as usize, ((a.x.max(b.x) + reach) / cell + half).ceil().min((n - 1) as f32).max(0.0) as usize); let (y0, y1) = (((a.z.min(b.z) - reach) / cell + half).floor().max(0.0) as usize, ((a.z.max(b.z) + reach) / cell + half).ceil().min((n - 1) as f32).max(0.0) as usize);
        for y in y0..=y1 { for x in x0..=x1 { let (px, pz) = ((x as f32 - half) * cell, (y as f32 - half) * cell); let t = (((px - a.x) * (b.x - a.x) + (pz - a.z) * (b.z - a.z)) / (l * l).max(1e-6)).clamp(0.0, 1.0); let d = (px - a.x - t * (b.x - a.x)).hypot(pz - a.z - t * (b.z - a.z)); let i = y * n + x; let half_w = (a.wide * 0.5).max(0.75 * cell); let level = a.level + t * (b.level - a.level); if d > reach || lake_of[i] > 0 { continue; } let h0 = g.v[i]; let h = if d < half_w { level - a.deep * (1.0 - (d / half_w).powi(2)) } else { let q = smooth(half_w, reach, d); let bank = level + a.deep * 0.35 + (d - half_w) * 0.04; bank + (h0.max(bank) - bank) * q * q }; let score = d / half_w; if score < near[i].0 { near[i] = (score, h); } } } } }
    for (i, (d, h)) in near.iter().enumerate() { if *d < f32::MAX && !(sea && g.v[i] < 0.0) { g.v[i] = *h; } }
    let _ = (heads, next as fn(usize, usize, usize) -> Option<usize>); Water { rivers, lakes, lake_of, area: f.area }
}
