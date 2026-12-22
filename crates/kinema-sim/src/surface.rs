//! From particles to a smooth surface: a distance field around the particles (after Zhu and Bridson 2005),
//! and a mesh laid through it with surface nets, which need no tables and give even, rounded faces.

use crate::grid::Dim;
use crate::par;
use crate::shapes::{add, cross, mul, sub, unit, V3};

#[derive(Default, Clone)]
pub struct Mesh { pub points: Vec<V3>, pub normals: Vec<V3>, pub faces: Vec<u32>, /** Speed of the liquid at each point, for foam and blur. */ pub velocity: Vec<V3>, /** How much liquid lies behind each point, metres: what light has to cross. */ pub depth: Vec<f32> }

pub struct Field { pub d: Dim, pub low: V3, pub step: f32, pub v: Vec<f32> }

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
    let mut f = Field { d, low, step, v };
    for _ in 0..smooth { f.soften(); }
    f
}

impl Field {
    /// Evens out bumps. Thin sheets are kept: the result may not move further out than half a cell.
    fn soften(&mut self) {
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
        for _ in 0..3 { let mut s: Vec<(f32, f32)> = depth.iter().map(|d| (*d, 1.0)).collect(); for f in m.faces.chunks_exact(3) { for k in 0..3 { let (a, b) = (f[k] as usize, f[(k + 1) % 3] as usize); s[a].0 += depth[b]; s[a].1 += 1.0; } } for (d, (v, n)) in depth.iter_mut().zip(s) { *d = v / n; } }
        m.depth = depth;
        // Surface nets leave a little wobble from the grid; two gentle passes take it out without shrinking.
        for w in [0.45f32, -0.47] { m.relax(w); }
        m
    }
}

impl Mesh {
    fn relax(&mut self, w: f32) {
        let mut sum = vec![([0.0f32; 3], 0.0f32); self.points.len()];
        for f in self.faces.chunks_exact(3) { for k in 0..3 { let (a, b) = (f[k] as usize, f[(k + 1) % 3] as usize); let (p, q) = (self.points[a], self.points[b]); sum[a].0 = add(sum[a].0, q); sum[a].1 += 1.0; sum[b].0 = add(sum[b].0, p); sum[b].1 += 1.0; } }
        for (p, (s, n)) in self.points.iter_mut().zip(sum) { if n > 0.0 { *p = add(*p, mul(sub(mul(s, 1.0 / n), *p), w)); } }
    }
    pub fn volume(&self) -> f32 { self.faces.chunks_exact(3).map(|f| { let [a, b, c] = [f[0], f[1], f[2]].map(|i| self.points[i as usize]); (a[0] * cross(b, c)[0] + a[1] * cross(b, c)[1] + a[2] * cross(b, c)[2]) / 6.0 }).sum() }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for f in m.faces.chunks_exact(3) { for k in 0..3 { let (a, b) = (f[k], f[(k + 1) % 3]); *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1; } }
        assert!(edges.values().all(|n| *n == 2), "the skin has holes");
        for (q, n) in m.points.iter().zip(&m.normals) { assert!(q[0] * n[0] + q[1] * n[1] + q[2] * n[2] > 0.8); }
    }
}
