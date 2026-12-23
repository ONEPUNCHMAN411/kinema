//! From particles to a smooth surface: a distance field around the particles (after Zhu and Bridson 2005),
//! and a mesh laid through it with surface nets, which need no tables and give even, rounded faces.

use crate::grid::Dim;
use crate::par;
use crate::shapes::{add, cross, mul, sub, unit, V3};

#[derive(Default, Clone)]
pub struct Mesh { pub points: Vec<V3>, pub normals: Vec<V3>, pub faces: Vec<u32>, /** Speed of the liquid at each point, for foam and blur. */ pub velocity: Vec<V3>, /** How much liquid lies behind each point, metres: what light has to cross. */ pub depth: Vec<f32> }

pub struct Field { pub d: Dim, pub low: V3, pub step: f32, pub v: Vec<f32>, /** Passes that take ripples out of the mesh. */ pub calm: usize }

/// Distance to the skin of the liquid, on a grid of its own. `space` is the usual distance between particles.
pub fn around(points: &[V3], low: V3, high: V3, step: f32, space: f32, smooth: usize) -> Field {
    let reach = space * 2.1;
    let n: [usize; 3] = std::array::from_fn(|k| ((high[k] - low[k]) / step).ceil() as usize + 1);
    let d = Dim { x: n[0], y: n[1], z: n[2] };
    let slab = d.slab();
    const B: usize = 8;
    let blocks = d.z.div_ceil(B);
    // Which particles matter to each block of layers.
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); blocks];
    for (i, p) in points.iter().enumerate() {
        let (a, b) = (((p[2] - reach - low[2]) / step).ceil().max(0.0) as usize, ((p[2] + reach - low[2]) / step).floor());
        if b < 0.0 { continue; }
        for k in a / B..=(b as usize).min(d.z - 1) / B { if k < blocks { lists[k].push(i as u32); } }
    }
    let mut v = vec![0.0f32; d.len()];
    let r = space * 0.92;
    par::chunks(&mut v, slab * B, |k, out| {
        let layers = out.len() / slab;
        let mut acc = vec![[0.0f32; 4]; out.len()];
        for &i in &lists[k] {
            let p = points[i as usize];
            let g: V3 = std::array::from_fn(|a| (p[a] - low[a]) / step);
            let w = reach / step;
            let lo = |a: usize| (g[a] - w).ceil().max(0.0) as usize;
            let hi = |a: usize, m: usize| ((g[a] + w).floor().max(-1.0) as isize).min(m as isize - 1);
            let z0 = lo(2).max(k * B);
            for z in z0 as isize..=hi(2, d.z).min((k * B + layers) as isize - 1) { let dz = z as f32 - g[2]; for y in lo(1) as isize..=hi(1, d.y) { let dy = y as f32 - g[1]; let q = dz * dz + dy * dy; if q > w * w { continue; } for x in lo(0) as isize..=hi(0, d.x) {
                let dx = x as f32 - g[0];
                let s = (q + dx * dx) / (w * w);
                if s >= 1.0 { continue; }
                let c = (1.0 - s).powi(3);
                let e = &mut acc[(z as usize - k * B) * slab + y as usize * d.x + x as usize];
                e[0] += c * p[0]; e[1] += c * p[1]; e[2] += c * p[2]; e[3] += c;
            } } }
        }
        for (j, o) in out.iter_mut().enumerate() {
            let a = acc[j];
            if a[3] < 1e-5 { *o = reach; continue; }
            let q = [low[0] + (j % d.x) as f32 * step, low[1] + (j / d.x % d.y) as f32 * step, low[2] + (k * B + j / slab) as f32 * step];
            let m = [a[0] / a[3], a[1] / a[3], a[2] / a[3]];
            let e = sub(q, m);
            // Few particles around: draw a smaller drop, so single ones do not become balls.
            let full = (a[3] * 1.6).min(1.0);
            *o = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt() - r * (0.55 + 0.45 * full);
        }
    });
    let mut f = Field { d, low, step, v, calm: 1 };
    for _ in 0..smooth { f.soften(); }
    f
}

/// Lengths and directions of a cloud of points: eigenvalues of a symmetric 3x3, largest first, by Jacobi turns.
fn axes(mut a: [[f32; 3]; 3]) -> (V3, [V3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0f32]];
    for _ in 0..6 { for (p, q) in [(0, 1), (0, 2), (1, 2)] {
        if a[p][q].abs() < 1e-20 { continue; }
        let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt());
        let c = 1.0 / (t * t + 1.0).sqrt(); let s = t * c;
        for k in 0..3 { let (x, y) = (a[k][p], a[k][q]); a[k][p] = c * x - s * y; a[k][q] = s * x + c * y; }
        for k in 0..3 { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y; }
        for r in &mut v { let (x, y) = (r[p], r[q]); r[p] = c * x - s * y; r[q] = s * x + c * y; }
    } }
    let mut o = [0, 1, 2];
    o.sort_by(|i, j| a[*j][*j].total_cmp(&a[*i][*i]));
    (o.map(|i| a[i][i].max(0.0)), o.map(|i| [v[0][i], v[1][i], v[2][i]]))
}

/// The skin of a splash (after Yu and Turk 2013): every particle is stretched along the sheet or thread it is
/// part of, so sheets come out smooth and thin, not as rows of bumps. `deep` marks particles far inside, which
/// need no look at their neighbours. Also says which particles are on their own: those are drops, not skin.
pub fn skin(points: &[V3], deep: &[bool], low: V3, high: V3, step: f32, space: f32) -> (Field, Vec<bool>) {
    let reach = space * 4.0;
    // Particles by buckets as wide as the reach.
    let n: [usize; 3] = std::array::from_fn(|k| ((high[k] - low[k]) / reach).ceil() as usize + 1);
    let of = |p: V3| -> [usize; 3] { std::array::from_fn(|k| (((p[k] - low[k]) / reach).max(0.0) as usize).min(n[k] - 1)) };
    let at = |c: [usize; 3]| (c[2] * n[1] + c[1]) * n[0] + c[0];
    let mut first = vec![0u32; n[0] * n[1] * n[2] + 1];
    for p in points { first[at(of(*p)) + 1] += 1; }
    for i in 1..first.len() { first[i] += first[i - 1]; }
    let mut next = first.clone();
    let mut sorted = vec![0u32; points.len()];
    for (i, p) in points.iter().enumerate() { let c = at(of(*p)); sorted[next[c] as usize] = i as u32; next[c] += 1; }
    let near: Vec<V3> = sorted.iter().map(|i| points[*i as usize]).collect();

    // Each one's middle, and what turns a distance into a share of its own size: rows of a 3x3, then its peak.
    let support = space * 2.5;
    let mut form = vec![([0.0f32; 3], [[0.0f32; 3]; 3], 0.0f32, 0.0f32, false); points.len()];
    let full = 0.15 * reach * reach;
    par::chunks(&mut form, 2048, |k, o| for (j, f) in o.iter_mut().enumerate() {
        let i = k * 2048 + j;
        let p = points[i];
        let round = |s: f32| (p, [[1.0 / (support * s), 0.0, 0.0], [0.0, 1.0 / (support * s), 0.0], [0.0, 0.0, 1.0 / (support * s)]], 1.0 / (s * s * s), s, false);
        if deep[i] { *f = round(1.0); continue; }
        let c = of(p);
        let (mut w, mut m, mut count) = (0.0f32, [0.0f32; 3], 0);
        let mut cov = [[0.0f32; 3]; 3];
        for z in c[2].saturating_sub(1)..(c[2] + 2).min(n[2]) { for y in c[1].saturating_sub(1)..(c[1] + 2).min(n[1]) { let (a, b) = (at([c[0].saturating_sub(1), y, z]), at([(c[0] + 1).min(n[0] - 1), y, z])); for q in &near[first[a] as usize..first[b + 1] as usize] {
            let e = sub(*q, p);
            let l = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt() / reach;
            if l >= 1.0 { continue; }
            let g = 1.0 - l * l * l;
            w += g; count += 1;
            for r in 0..3 { m[r] += g * e[r]; for t in 0..3 { cov[r][t] += g * e[r] * e[t]; } }
        } } }
        let mean = mul(m, 1.0 / w);
        if count < 14 { *f = round(0.8); f.4 = true; f.0 = add(p, mul(mean, 0.4)); continue; }
        for r in 0..3 { for t in 0..3 { cov[r][t] = cov[r][t] / w - mean[r] * mean[t]; } }
        let (l, v) = axes(cov);
        let s0 = (l[0] / full).sqrt().clamp(0.6, 1.2);
        let s: V3 = std::array::from_fn(|r| (l[r] / full).sqrt().clamp((s0 * 0.28).max(0.27), 1.2));
        let mut g = [[0.0f32; 3]; 3];
        for (r, row) in g.iter_mut().enumerate() { for (t, e) in row.iter_mut().enumerate() { for a in 0..3 { *e += v[a][r] * v[a][t] / (s[a] * support); } } }
        *f = (add(p, mul(mean, 0.95)), g, 1.0 / (s[0] * s[1] * s[2]), s[0], false);
    });

    let nn: [usize; 3] = std::array::from_fn(|k| ((high[k] - low[k]) / step).ceil() as usize + 1);
    let d = Dim { x: nn[0], y: nn[1], z: nn[2] };
    let slab = d.slab();
    const B: usize = 8;
    let blocks = d.z.div_ceil(B);
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); blocks];
    for (i, f) in form.iter().enumerate() { let r = support * f.3; let a = ((f.0[2] - r - low[2]) / step).ceil().max(0.0) as usize; let b = ((f.0[2] + r - low[2]) / step).floor(); if b < 0.0 { continue; } for l in &mut lists[(a / B).min(blocks)..=((b as usize).min(d.z - 1) / B)] { l.push(i as u32); } }
    // So that liquid at rest fills its space exactly once: a particle's own volume times the kernel's peak.
    let peak = space.powi(3) * 315.0 / (64.0 * std::f32::consts::PI * support.powi(3));
    let mut v = vec![0.0f32; d.len()];
    par::chunks(&mut v, slab * B, |k, out| {
        let layers = out.len() / slab;
        for &i in &lists[k] {
            let (p, g, tall, wide, _) = form[i as usize];
            let c: V3 = std::array::from_fn(|a| (p[a] - low[a]) / step);
            let w = support * wide / step;
            let lo = |a: usize| (c[a] - w).ceil().max(0.0) as usize;
            let hi = |a: usize| ((c[a] + w).floor().max(-1.0) as isize).min(nn[a] as isize - 1);
            for z in lo(2).max(k * B) as isize..=hi(2).min((k * B + layers) as isize - 1) { for y in lo(1) as isize..=hi(1) { for x in lo(0) as isize..=hi(0) {
                let e = [(x as f32 - c[0]) * step, (y as f32 - c[1]) * step, (z as f32 - c[2]) * step];
                let q: f32 = g.iter().map(|r| { let s = r[0] * e[0] + r[1] * e[1] + r[2] * e[2]; s * s }).sum();
                if q < 1.0 { let h = 1.0 - q; out[(z as usize - k * B) * slab + y as usize * d.x + x as usize] += peak * tall * h * h * h; }
            } } }
        }
        // Half full is the skin; scaled so the numbers near it are about metres.
        for o in out.iter_mut() { *o = (0.5 - *o).max(-1.0) * 2.0 * space; }
    });
    let f = Field { d, low, step, v, calm: 1 };
    let mut alone = vec![false; points.len()];
    par::chunks(&mut alone, 8192, |k, o| for (j, a) in o.iter_mut().enumerate() { let i = k * 8192 + j; *a = form[i].4 && f.at(points[i]) > 0.0; });
    (f, alone)
}

impl Field {
    /// Evens out bumps. Thin sheets are kept: the result may not move further out than half a cell.
    pub fn soften(&mut self) {
        let d = self.d;
        for axis in 0..3 {
            let old = self.v.clone();
            let s = [1, d.x, d.slab()][axis];
            let keep = self.step * 0.35;
            par::chunks(&mut self.v, d.slab(), |z, o| for (j, v) in o.iter_mut().enumerate() {
                let i = z * d.slab() + j;
                let c = [j % d.x, j / d.x, z][axis];
                let m = [d.x, d.y, d.z][axis];
                let (a, b) = (if c > 0 { old[i - s] } else { old[i] }, if c + 1 < m { old[i + s] } else { old[i] });
                *v = (a * 0.25 + old[i] * 0.5 + b * 0.25).min(old[i] + keep);
            });
        }
    }
    pub fn at(&self, p: V3) -> f32 {
        let g: V3 = std::array::from_fn(|k| ((p[k] - self.low[k]) / self.step).clamp(0.0, [self.d.x, self.d.y, self.d.z][k] as f32 - 1.001));
        let i = g.map(|v| v as usize);
        let f: V3 = std::array::from_fn(|k| g[k] - i[k] as f32);
        let q = |x: usize, y: usize, z: usize| self.v[self.d.at(i[0] + x, i[1] + y, i[2] + z)];
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        l(l(l(q(0, 0, 0), q(1, 0, 0), f[0]), l(q(0, 1, 0), q(1, 1, 0), f[0]), f[1]), l(l(q(0, 0, 1), q(1, 0, 1), f[0]), l(q(0, 1, 1), q(1, 1, 1), f[0]), f[1]), f[2])
    }

    /// Surface nets: one point in every cell the surface crosses, one face across every edge it crosses.
    pub fn mesh(&self) -> Mesh {
        let d = self.d;
        let slab = d.slab();
        if d.x < 2 || d.y < 2 || d.z < 2 { return Mesh::default(); }
        // Points, layer by layer, then numbered in order.
        let layers: Vec<Vec<(u32, V3)>> = par::map(d.z - 1, |z| {
            let mut out = Vec::new();
            for y in 0..d.y - 1 { for x in 0..d.x - 1 {
                let i = d.at(x, y, z);
                let c = [self.v[i], self.v[i + 1], self.v[i + d.x], self.v[i + d.x + 1], self.v[i + slab], self.v[i + slab + 1], self.v[i + slab + d.x], self.v[i + slab + d.x + 1]];
                let inside = c.iter().filter(|v| **v < 0.0).count();
                if inside == 0 || inside == 8 { continue; }
                let (mut s, mut n) = ([0.0f32; 3], 0.0);
                for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                    if (c[a] < 0.0) == (c[b] < 0.0) { continue; }
                    let t = c[a] / (c[a] - c[b]);
                    for (k, v) in s.iter_mut().enumerate() { let (p, q) = ((a >> k & 1) as f32, (b >> k & 1) as f32); *v += p + (q - p) * t; }
                    n += 1.0;
                }
                out.push((((y * d.x) + x) as u32, [self.low[0] + (x as f32 + s[0] / n) * self.step, self.low[1] + (y as f32 + s[1] / n) * self.step, self.low[2] + (z as f32 + s[2] / n) * self.step]));
            } }
            out
        });
        let mut first = Vec::with_capacity(layers.len());
        let mut total = 0u32;
        for l in &layers { first.push(total); total += l.len() as u32; }
        let find = |z: usize, cell: usize| -> Option<u32> { layers[z].binary_search_by_key(&(cell as u32), |p| p.0).ok().map(|k| first[z] + k as u32) };
        let faces: Vec<Vec<u32>> = par::map(d.z - 1, |z| {
            let mut out = Vec::new();
            for (cell, _) in &layers[z] {
                let (x, y) = (*cell as usize % d.x, *cell as usize / d.x);
                let i = d.at(x, y, z);
                let a = self.v[i] < 0.0;
                let mut quad = |other: usize, cells: [Option<u32>; 4]| {
                    let b = self.v[other] < 0.0;
                    if a == b { return; }
                    let [Some(p), Some(q), Some(r), Some(s)] = cells else { return };
                    if a { out.extend([p, q, r, p, r, s]); } else { out.extend([p, r, q, p, s, r]); }
                };
                let c = *cell as usize;
                if y > 0 && z > 0 { quad(i + 1, [find(z - 1, c - d.x), find(z - 1, c), find(z, c), find(z, c - d.x)]); }
                if x > 0 && z > 0 { quad(i + d.x, [find(z - 1, c - 1), find(z, c - 1), find(z, c), find(z - 1, c)]); }
                if x > 0 && y > 0 { quad(i + slab, [find(z, c - d.x - 1), find(z, c - d.x), find(z, c), find(z, c - 1)]); }
            }
            out
        });
        let mut m = Mesh { points: layers.into_iter().flatten().map(|p| p.1).collect(), faces: faces.into_iter().flatten().collect(), ..Mesh::default() };
        let h = self.step;
        m.normals = m.points.iter().map(|p| unit(std::array::from_fn(|k| { let (mut a, mut b) = (*p, *p); a[k] += h; b[k] -= h; self.at(a) - self.at(b) }))).collect();
        // Straight in from the skin until the liquid ends again.
        let mut depth = vec![0.0f32; m.points.len()];
        par::chunks(&mut depth, 2048, |k, o| for (j, v) in o.iter_mut().enumerate() { let (p, n) = (m.points[k * 2048 + j], m.normals[k * 2048 + j]); let mut t = 1.5 * h; while t < 96.0 * h && self.at(sub(p, mul(n, t))) < 0.0 { t += if t < 12.0 * h { h } else { 3.0 * h }; } *v = t; });
        // A smooth change of depth looks like liquid; jumps look like cracks.
        for _ in 0..3 { let mut s: Vec<(f32, f32)> = depth.iter().map(|d| (*d, 1.0)).collect(); for f in m.faces.as_chunks::<3>().0 { for k in 0..3 { let (a, b) = (f[k] as usize, f[(k + 1) % 3] as usize); s[a].0 += depth[b]; s[a].1 += 1.0; } } for (d, (v, n)) in depth.iter_mut().zip(s) { *d = v / n; } }
        m.depth = depth;
        // Surface nets leave a little wobble from the grid; two gentle passes take it out without shrinking.
        m.relax(self.calm.max(1), 8 * self.calm);
        // Which way it faces comes from the smoothed skin itself: taken from the field it would keep every bump.
        m.normals = m.facing();
        m
    }
}

impl Mesh {
    /// Which way each point faces: the mean of the faces around it, by area.
    fn facing(&self) -> Vec<V3> {
        let mut n = vec![[0.0f32; 3]; self.points.len()];
        for f in self.faces.as_chunks::<3>().0 { let [a, b, c] = [f[0], f[1], f[2]].map(|i| self.points[i as usize]); let e = cross(sub(b, a), sub(c, a)); for i in f { n[*i as usize] = add(n[*i as usize], e); } }
        n.into_iter().map(|v| if v == [0.0; 3] { [0.0, 1.0, 0.0] } else { unit(v) }).collect()
    }
    /// Takes out bumps without shrinking (Taubin 1995): `all` passes everywhere, `more` where the skin is nearly
    /// flat, so calm water is glassy while drops, threads and crests stay sharp.
    fn relax(&mut self, all: usize, more: usize) {
        let n = self.points.len();
        let mut first = vec![0u32; n + 1];
        for i in &self.faces { first[*i as usize + 1] += 1; }
        for i in 1..=n { first[i] += first[i - 1]; }
        let mut next = first.clone();
        let mut near = vec![0u32; self.faces.len()];
        // Each face gives each of its points the one that follows: once round a closed skin that is all neighbours.
        for f in self.faces.as_chunks::<3>().0 { for k in 0..3 { let i = f[k] as usize; near[next[i] as usize] = f[(k + 1) % 3]; next[i] += 1; } }
        let mean = |v: &[V3], i: usize| -> V3 { let r = &near[first[i] as usize..first[i + 1] as usize]; if r.is_empty() { return v[i]; } mul(r.iter().fold([0.0; 3], |a, j| add(a, v[*j as usize])), 1.0 / r.len() as f32) };
        let pass = |p: &mut Vec<V3>, w: f32, calm: Option<&[f32]>| { let old = p.clone(); par::chunks(p, 8192, |k, o| for (j, v) in o.iter_mut().enumerate() { let i = k * 8192 + j; let w = w * calm.map_or(1.0, |c| c[i]); if w != 0.0 { *v = add(*v, mul(sub(mean(&old, i), *v), w)); } }); };
        let mut p = std::mem::take(&mut self.points);
        for _ in 0..all { pass(&mut p, 0.5, None); pass(&mut p, -0.53, None); }
        if more > 0 {
            self.points = p;
            let facing = self.facing();
            p = std::mem::take(&mut self.points);
            // How much the skin turns within a few points.
            let mut wide = facing.clone();
            for _ in 0..6 { pass(&mut wide, 1.0, None); }
            let mut calm: Vec<V3> = facing.iter().zip(&wide).map(|(a, b)| { let d = sub(*a, unit(*b)); let t = ((0.55 - (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()) / 0.3).clamp(0.0, 1.0); [t * t * (3.0 - 2.0 * t), 0.0, 0.0] }).collect();
            for _ in 0..5 { pass(&mut calm, 1.0, None); }
            let calm: Vec<f32> = calm.iter().map(|c| ((c[0] - 0.5) * 2.0).clamp(0.0, 1.0)).collect();
            for _ in 0..more { pass(&mut p, 0.5, Some(&calm)); pass(&mut p, -0.53, Some(&calm)); }
        }
        self.points = p;
    }
    pub fn volume(&self) -> f32 { self.faces.as_chunks::<3>().0.iter().map(|f| { let [a, b, c] = [f[0], f[1], f[2]].map(|i| self.points[i as usize]); (a[0] * cross(b, c)[0] + a[1] * cross(b, c)[1] + a[2] * cross(b, c)[2]) / 6.0 }).sum() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thin_sheet_comes_out_flat_and_a_lone_drop_is_a_drop() {
        // One layer of shaken particles 5 cm apart, and one particle far off.
        let s = 0.05;
        let mut p = Vec::new();
        for x in 0..40 { for y in 0..40 { let r = |k: usize| crate::liquid::hash((x * 40 + y) as u32 * 3 + k as u32) - 0.5; p.push([(x as f32 + 0.5 * r(0)) * s, 0.35 * r(1) * s, (y as f32 + 0.5 * r(2)) * s]); } }
        p.push([1.0, 0.5, 1.0]);
        let deep = vec![false; p.len()];
        let (f, alone) = skin(&p, &deep, [-0.3; 3], [2.3, 0.8, 2.3], 0.025, s);
        // The far one, and at most the corners of the sheet, which have few neighbours.
        assert!(alone[1600] && alone.iter().filter(|a| **a).count() <= 5);
        let m = f.mesh();
        let mid: Vec<&V3> = m.points.iter().filter(|q| q[0] > 0.3 && q[0] < 1.6 && q[2] > 0.3 && q[2] < 1.6 && q[1] > 0.0).collect();
        let mean = mid.iter().map(|q| q[1]).sum::<f32>() / mid.len() as f32;
        let rough = (mid.iter().map(|q| (q[1] - mean).powi(2)).sum::<f32>() / mid.len() as f32).sqrt();
        println!("sheet {:.1} mm thick, uneven by {:.2} mm", mean * 2000.0, rough * 1000.0);
        assert!(mean < 0.6 * s && rough < 0.08 * s);
    }

    #[test]
    fn a_ball_of_particles_becomes_a_closed_ball() {
        let s = 0.05;
        let mut p = Vec::new();
        for x in -24..24 { for y in -24..24 { for z in -24..24 { let q = [x as f32 * s, y as f32 * s, z as f32 * s]; if q.iter().map(|v| v * v).sum::<f32>() < 1.0 { p.push(q); } } } }
        let m = around(&p, [-1.3; 3], [1.3; 3], 0.05, s, 1).mesh();
        let want = 4.0 / 3.0 * std::f32::consts::PI;
        println!("volume {:.3} of {want:.3}, {} faces", m.volume(), m.faces.len() / 3);
        assert!((m.volume() / want - 1.0).abs() < 0.1);
        let mut edges = std::collections::HashMap::new();
        for f in m.faces.as_chunks::<3>().0 { for k in 0..3 { let (a, b) = (f[k], f[(k + 1) % 3]); *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1; } }
        assert!(edges.values().all(|n| *n == 2), "the skin has holes");
        for (q, n) in m.points.iter().zip(&m.normals) { assert!(q[0] * n[0] + q[1] * n[1] + q[2] * n[2] > 0.8); }
    }
}
