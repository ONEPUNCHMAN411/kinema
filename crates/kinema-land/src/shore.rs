//! Where land meets sea: cliffs on the headlands, sand in the bays, and swell that slows, turns and breaks.
use crate::{grid::{distance, Grid, AROUND}, noise::{fbm, smooth}, Spec};
use std::{cmp::Reverse, collections::BinaryHeap};

/// What a day at sea needs to know about the ground, cell by cell.
pub struct Shore { /// Seconds a wave takes to get here.
    pub arrival: Vec<f32>, /// Height of the swell here, against that far out, before it breaks.
    pub swell: Vec<f32>, /// Metres to the water's edge: more than 0 at sea, less than 0 on land.
    pub away: Vec<f32> }

const G: f32 = 9.81;
/// Waves per metre (times 2 pi) of a wave of this period in water this deep.
pub fn number(period: f32, deep: f32) -> f32 { let w = std::f32::consts::TAU / period; let k0 = w * w / G; let mut k = k0 / (k0 * deep.max(0.05)).tanh().sqrt(); for _ in 0..6 { let t = (k * deep).tanh(); let f = G * k * t - w * w; let d = G * t + G * k * deep * (1.0 - t * t); k -= f / d; } k }

pub fn beach(s: &Spec, g: &mut Grid, sand: &mut [f32]) {
    let n = g.n; let c = g.cell; let land = Grid::new(n, c, |x, y| if g.v[y * n + x] >= 0.0 { 1.0 } else { 0.0 }); let open = land.blur(((s.size * 0.035) / c) as usize); let first = distance(n, c, |i| g.v[i] < 0.0); let half = (n - 1) as f32 / 2.0;
    // More land than sea around means a bay, which keeps its sand; less means a headland, which is cut back.
    let bay = |i: usize| smooth(0.49, 0.62, open.v[i]); let cut = s.cliffs * (12.0 + 0.012 * s.size);
    let h0 = g.v.clone(); for i in 0..n * n { let (x, z) = (((i % n) as f32 - half) * c, ((i / n) as f32 - half) * c); let d = first.v[i]; if h0[i] < 0.0 { continue; } let far = cut * (1.0 - bay(i)) * (0.55 + 0.9 * (0.5 + fbm(x / 45.0, z / 45.0, 4, s.seed + 31))); if d < far { g.v[i] = h0[i].min(-0.3 + 1.1 * fbm(x / 9.0, z / 9.0, 3, s.seed + 32) - 0.02 * (far - d)); } }
    // Low ground the sea does not reach is a marsh, not sea.
    let mut wet = vec![false; n * n]; let mut go: Vec<usize> = (0..n * n).filter(|i| h0[*i] < 0.0).collect(); for i in &go { wet[*i] = true; } while let Some(i) = go.pop() { for k in 0..4 { if let Some(j) = crate::grid::next(n, i, k) { if !wet[j] && g.v[j] < 0.0 { wet[j] = true; go.push(j); } } } } for i in 0..n * n { if !wet[i] && g.v[i] < 0.4 { g.v[i] = 0.4 + 0.3 * h0[i].clamp(0.0, 1.0); } }
    // The bottom falls off as far as waves can move sand: depth grows with the distance to the power of two thirds (Dean 1977).
    let out = distance(n, c, |i| g.v[i] >= 0.0); let inn = distance(n, c, |i| g.v[i] < 0.0); let old = g.v.clone();
    for i in 0..n * n { let (x, z) = (((i % n) as f32 - half) * c, ((i / n) as f32 - half) * c); let b = bay(i);
        if old[i] < 0.0 { let d = out.v[i]; let soft = -0.11 * d.powf(0.667) - 0.004 * d; let rocky = -0.22 * d.powf(0.75) + 1.4 * (fbm(x / 14.0, z / 14.0, 4, s.seed + 33) - 0.1) * (1.0 - smooth(20.0, 160.0, d)); g.v[i] = (soft * b + rocky * (1.0 - b)).min(if d > 6.0 { -0.05 } else { 0.4 }); sand[i] = smooth(0.15, 0.6, b + 0.3 * smooth(4.0, 25.0, d) + 0.5 * smooth(30.0, 90.0, d)); }
        else { let d = inn.v[i]; let wide = (22.0 + 0.012 * s.size) * b * (0.7 + 0.8 * (0.5 + fbm(x / 120.0, z / 120.0, 2, s.seed + 35))); let up = 0.045 * d.min(28.0) + 0.02 * (d - 28.0).max(0.0) + smooth(wide * 0.55, wide, d) * 1.6 * (0.5 + 0.5 * fbm(x / 18.0, z / 18.0, 3, s.seed + 34)); let t = smooth(wide * 0.75, wide * 1.35, d); if wide > 3.0 { let h = up + (old[i] - up).max(0.0) * t; g.v[i] = h.min(old[i].max(up)); sand[i] = (1.0 - t) * smooth(3.0, 9.0, wide) * (1.0 - smooth(0.25, 0.5, (old[i] - up).max(0.0) * t / d.max(1.0))); } }
    }
}

/// How long the swell takes to every place, and how high it is there: slower over shallow ground, so it turns towards the beach.
pub fn swell(s: &Spec, g: &Grid) -> Shore {
    let n = g.n; let c = g.cell; let half = (n - 1) as f32 / 2.0; let w = std::f32::consts::TAU / s.swell.period; let speed: Vec<f32> = g.v.iter().map(|h| if *h < -0.05 { w / number(s.swell.period, -h) } else if *h < 5.0 { 2.5 } else { 0.0 }).collect(); let deep = w / number(s.swell.period, 1e4); let a = s.swell.from.to_radians(); let dir = [-a.sin(), -a.cos()];
    let mut t = vec![f32::MAX; n * n]; let mut done = vec![false; n * n]; let mut heap = BinaryHeap::new(); let key = |t: f32, i: usize| Reverse(((((t + 1e4) * 4096.0) as u64) << 32) | i as u64);
    // It comes in over the edges that face it.
    for k in 0..n { for (x, y, nx, ny) in [(k, 0, 0.0, 1.0f32), (k, n - 1, 0.0, -1.0), (0, k, 1.0f32, 0.0), (n - 1, k, -1.0, 0.0)] { let i = y * n + x; if speed[i] > 0.0 && dir[0] * nx + dir[1] * ny > 0.02 { let v = ((x as f32 - half) * c * dir[0] + (y as f32 - half) * c * dir[1]) / deep; if v < t[i] { t[i] = v; heap.push(key(v, i)); } } } }
    let mut order = Vec::with_capacity(n * n);
    while let Some(Reverse(k)) = heap.pop() { let i = (k & 0xFFFF_FFFF) as usize; if done[i] { continue; } done[i] = true; order.push(i as u32); let (x, y) = (i % n, i / n);
        for q in &AROUND[..4] { let (a, b) = (x as i32 + q.0, y as i32 + q.1); if a < 0 || b < 0 || a >= n as i32 || b >= n as i32 { continue; } let (a, b) = (a as usize, b as usize); let j = b * n + a; if done[j] || speed[j] <= 0.0 { continue; }
            let side = |p: Option<usize>, q: Option<usize>| [p, q].into_iter().flatten().filter(|m| done[*m]).map(|m| t[m]).fold(f32::MAX, f32::min); let u = side((a > 0).then(|| j - 1), (a + 1 < n).then(|| j + 1)); let v = side((b > 0).then(|| j - n), (b + 1 < n).then(|| j + n)); let h = c / speed[j]; let (lo, hi) = (u.min(v), u.max(v)); let r = if hi - lo >= h { lo + h } else { let e = hi - lo; (lo + hi + (2.0 * h * h - e * e).sqrt()) / 2.0 }; if r < t[j] { t[j] = r; heap.push(key(r, j)); } } }
    // Energy goes along with the waves and spreads where they fan out: behind a headland they are small.
    let top = order.last().map_or(0.0, |i| t[*i as usize]); let mut arrival = Grid { n, cell: c, v: t.iter().map(|v| if *v == f32::MAX { top } else { *v }).collect() }; let soft = arrival.blur(1); for i in 0..n * n { if speed[i] > 0.0 { arrival.v[i] = arrival.v[i] * 0.4 + soft.v[i] * 0.6; } }
    let sm = arrival.blur((12.0 / c).ceil() as usize); let to = |i: usize| -> [f32; 2] { let (x, y) = (i % n, i / n); let v = &sm.v; let a = v[y * n + (x + 1).min(n - 1)] - v[y * n + x.max(1) - 1]; let b = v[(y + 1).min(n - 1) * n + x] - v[(y.max(1) - 1) * n + x]; let l = a.hypot(b).max(1e-9); [a / l, b / l] };
    let group = |i: usize| { if g.v[i] >= -0.05 { return 0.7; } let d = (-g.v[i]).max(0.05); let k = w / speed[i]; speed[i] * 0.5 * (1.0 + 2.0 * k * d / (2.0 * k * d).min(60.0).sinh()) }; let mut e = vec![0f32; n * n];
    for i in &order { let i = *i as usize; let (x, y) = (i % n, i / n); let d = to(i); let (bx, by) = (x as f32 - d[0], y as f32 - d[1]); if bx < 0.0 || by < 0.0 || bx > (n - 1) as f32 || by > (n - 1) as f32 { e[i] = 1.0; continue; } let (p, q) = ((bx as usize).min(n - 2), (by as usize).min(n - 2)); let (fx, fy) = (bx - p as f32, by - q as f32); let mut sum = 0.0; let mut ws = 0.0; for (m, wt) in [(q * n + p, (1.0 - fx) * (1.0 - fy)), (q * n + p + 1, fx * (1.0 - fy)), ((q + 1) * n + p, (1.0 - fx) * fy), ((q + 1) * n + p + 1, fx * fy)] { if e[m] > 0.0 { sum += e[m] * wt; ws += wt; } } if ws <= 0.0 { e[i] = if order.len() > n && t[i] < t[order[n / 2] as usize] { 1.0 } else { 0.05 }; continue; }
        let r = (6.0 / c).ceil().max(1.0) as usize; let (l, rr, u, dn) = (to(y * n + x.saturating_sub(r)), to(y * n + (x + r).min(n - 1)), to(y.saturating_sub(r) * n + x), to((y + r).min(n - 1) * n + x)); let div = ((rr[0] - l[0]) + (dn[1] - u[1])) / (2 * r) as f32; let shade = 0.55 + 0.45 * ws; e[i] = (sum / ws * (1.0 - div.clamp(-0.2, 0.5)) * shade.max(0.9)).clamp(0.02, 4.0); }
    let c0 = deep * 0.5; let e = Grid { n, cell: c, v: e }.blur((8.0 / c).ceil() as usize); let swell: Vec<f32> = (0..n * n).map(|i| if speed[i] > 0.0 { (e.v[i] * c0 / if g.v[i] < -0.05 { group(i).max(0.7) } else { 0.7 }).sqrt().min(2.0) } else { 0.0 }).collect();
    let (o, l) = (distance(n, c, |i| g.v[i] >= 0.0), distance(n, c, |i| g.v[i] < 0.0)); Shore { arrival: arrival.v, swell, away: (0..n * n).map(|i| if g.v[i] < 0.0 { o.v[i] } else { -l.v[i] }).collect() }
}
