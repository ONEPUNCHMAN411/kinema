//! A square of heights and what is measured on it.
use kinema_sim::par;
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Clone)]
pub struct Grid { pub n: usize, /// Metres between points.
    pub cell: f32, pub v: Vec<f32> }
impl Grid {
    pub fn new(n: usize, cell: f32, f: impl Fn(usize, usize) -> f32 + Sync) -> Grid { let mut v = vec![0.0; n * n]; par::chunks(&mut v, n, |y, r| for (x, o) in r.iter_mut().enumerate() { *o = f(x, y); }); Grid { n, cell, v } }
    /// Between points, at a place counted in cells.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let m = (self.n - 1) as f32; let (x, y) = (x.clamp(0.0, m), y.clamp(0.0, m)); let (i, j) = ((x as usize).min(self.n - 2), (y as usize).min(self.n - 2)); let (a, b) = (x - i as f32, y - j as f32); let k = j * self.n + i;
        (self.v[k] * (1.0 - a) + self.v[k + 1] * a) * (1.0 - b) + (self.v[k + self.n] * (1.0 - a) + self.v[k + self.n + 1] * a) * b
    }
    /// The same square with more points; `n` counts the new ones.
    pub fn finer(&self, n: usize) -> Grid { let k = (self.n - 1) as f32 / (n - 1) as f32; Grid::new(n, self.cell * k, |x, y| { let (px, py) = (x as f32 * k, y as f32 * k); let (i, j) = (px.floor(), py.floor()); let w = |t: f32| [-0.5 * t + t * t - 0.5 * t * t * t, 1.0 - 2.5 * t * t + 1.5 * t * t * t, 0.5 * t + 2.0 * t * t - 1.5 * t * t * t, -0.5 * t * t + 0.5 * t * t * t]; let (a, b) = (w(px - i), w(py - j)); let mut s = 0.0; for (q, b) in b.iter().enumerate() { for (p, a) in a.iter().enumerate() { s += a * b * self.at(i + p as f32 - 1.0, j + q as f32 - 1.0); } } s }) }
    /// Mean over a square of `r` cells each way, twice, which is close to round.
    pub fn blur(&self, r: usize) -> Grid {
        let mut g = self.clone(); let n = self.n; if r == 0 { return g; }
        for _ in 0..2 { for _ in 0..2 { let src = g.v.clone(); par::chunks(&mut g.v, n, |y, row| { let mut s = 0.0f64; let at = |x: isize| f64::from(src[y * n + x.clamp(0, n as isize - 1) as usize]); for x in -(r as isize)..=r as isize { s += at(x); } for (x, o) in row.iter_mut().enumerate() { *o = (s / (2 * r + 1) as f64) as f32; let x = x as isize; s += at(x + r as isize + 1) - at(x - r as isize); } }); g = g.turned(); } }
        g
    }
    fn turned(&self) -> Grid { let n = self.n; Grid::new(n, self.cell, |x, y| self.v[x * n + y]) }
    pub fn slope(&self, i: usize) -> f32 { let n = self.n; let (x, y) = (i % n, i / n); let a = self.v[y * n + (x + 1).min(n - 1)] - self.v[y * n + x.max(1) - 1]; let b = self.v[(y + 1).min(n - 1) * n + x] - self.v[(y.max(1) - 1) * n + x]; a.hypot(b) / (2.0 * self.cell) }
}

pub const AROUND: [(i32, i32); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
pub fn next(n: usize, i: usize, k: usize) -> Option<usize> { let (x, y) = ((i % n) as i32 + AROUND[k].0, (i / n) as i32 + AROUND[k].1); (x >= 0 && y >= 0 && x < n as i32 && y < n as i32).then(|| y as usize * n + x as usize) }

/// Metres to the nearest marked cell, from every cell (exact; Felzenszwalb and Huttenlocher 2012).
pub fn distance(n: usize, cell: f32, mark: impl Fn(usize) -> bool + Sync) -> Grid {
    let mut g = Grid::new(n, cell, |x, y| if mark(y * n + x) { 0.0 } else { 1e12 });
    for _ in 0..2 {
        par::chunks(&mut g.v, n, |_, row| {
            let f = row.to_vec(); let (mut v, mut z, mut k) = (vec![0usize; n], vec![0f32; n + 1], 0usize); z[0] = f32::MIN; z[1] = f32::MAX;
            let cut = |q: usize, p: usize| ((f64::from(f[q]) + (q * q) as f64 - f64::from(f[p]) - (p * p) as f64) / (2.0 * (q as f64 - p as f64))) as f32;
            for q in 1..n { let mut s = cut(q, v[k]); while s <= z[k] && k > 0 { k -= 1; s = cut(q, v[k]); } k += 1; v[k] = q; z[k] = s; z[k + 1] = f32::MAX; }
            k = 0; for (q, o) in row.iter_mut().enumerate() { while z[k + 1] < q as f32 { k += 1; } let d = q as f32 - v[k] as f32; *o = d * d + f[v[k]]; }
        });
        g = g.turned();
    }
    for v in &mut g.v { *v = v.sqrt() * cell; } g
}

/// Where water goes: for every cell the one it flows to (itself at an outlet), all cells with a cell always after the one it flows
/// to, and the square metres that drain through each.
pub struct Flow { pub to: Vec<u32>, pub order: Vec<u32>, pub area: Vec<f32>, /// Height water stands at: above the ground in a hollow.
    pub full: Vec<f32> }

/// Water runs to a lower neighbour drawn by lot, steeper ones more often: rivers then do not follow the grid. Hollows fill and spill
/// over their lowest edge (Barnes and others 2014).
pub fn flow(g: &Grid, out: impl Fn(usize) -> bool, seed: u32) -> Flow {
    let n = g.n; let m = n * n; let mut to = vec![u32::MAX; m]; let mut order = Vec::with_capacity(m); let mut full = g.v.clone(); let mut heap = BinaryHeap::with_capacity(n * 8); let mut pit = std::collections::VecDeque::new();
    let key = |h: f32, i: usize| { let b = h.to_bits(); let b = if b >> 31 == 1 { !b } else { b | 0x8000_0000 }; Reverse((u64::from(b) << 32) | i as u64) };
    for i in 0..m { if out(i) { to[i] = i as u32; heap.push(key(g.v[i], i)); } }
    let mut lots = vec![(0usize, 0f32); 8];
    loop {
        let i = match pit.pop_front() { Some(i) => i, None => match heap.pop() { Some(Reverse(k)) => (k & 0xFFFF_FFFF) as usize, None => break } };
        if full[i] <= g.v[i] && to[i] != i as u32 {
            let (mut c, mut sum) = (0, 0.0f32); for k in 0..8 { if let Some(j) = next(n, i, k) { let d = if k < 4 { 1.0 } else { std::f32::consts::SQRT_2 }; let s = (g.v[i] - g.v[j]) / d; if s > 0.0 && full[j] <= g.v[i] && to[j] != u32::MAX && to[j] != i as u32 { lots[c] = (j, s * s); sum += s * s; c += 1; } } }
            if c > 0 { let mut r = crate::noise::unit((i % n) as i32, (i / n) as i32, seed) * sum; for (j, s) in &lots[..c] { to[i] = *j as u32; r -= s; if r <= 0.0 { break; } } }
        }
        order.push(i as u32);
        for k in 0..8 { if let Some(j) = next(n, i, k) { if to[j] == u32::MAX { to[j] = i as u32; if g.v[j] <= full[i] { full[j] = full[i]; pit.push_back(j); } else { heap.push(key(g.v[j], j)); } } } }
    }
    let mut area = vec![g.cell * g.cell; m]; for i in order.iter().rev() { let i = *i as usize; let t = to[i] as usize; if t != i { area[t] += area[i]; } }
    Flow { to, order, area, full }
}
