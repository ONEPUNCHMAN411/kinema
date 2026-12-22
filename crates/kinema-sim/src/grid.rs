//! The pressure solver shared by liquids and gas: a staggered grid, and conjugate gradients sped up by a
//! multigrid cycle (after McAdams, Sifakis and Teran 2010). Work grows with the number of cells, not faster.

use crate::par;

pub const AIR: u8 = 0;
pub const WET: u8 = 1;
pub const WALL: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dim { pub x: usize, pub y: usize, pub z: usize }

impl Dim {
    pub fn len(self) -> usize { self.x * self.y * self.z }
    pub fn is_empty(self) -> bool { self.len() == 0 }
    pub fn slab(self) -> usize { self.x * self.y }
    pub fn at(self, x: usize, y: usize, z: usize) -> usize { (z * self.y + y) * self.x + x }
}

struct Level { d: Dim, kind: Vec<u8>, x: Vec<f32>, b: Vec<f32>, r: Vec<f32> }

pub struct Pressure { levels: Vec<Level>, pub cycles: usize }

/// Number of open sides and the sum of the wet neighbours: the seven-point stencil with walls left out.
#[inline(always)]
fn around(d: Dim, kind: &[u8], v: &[f32], i: usize, x: usize, y: usize, z: usize) -> (f32, f32) {
    let (mut n, mut s) = (0.0, 0.0);
    let mut side = |inside: bool, j: usize| { if !inside { return; } match kind[j] { WET => { n += 1.0; s += v[j]; } AIR => n += 1.0, _ => {} } };
    side(x > 0, i.wrapping_sub(1)); side(x + 1 < d.x, i + 1);
    side(y > 0, i.wrapping_sub(d.x)); side(y + 1 < d.y, i + d.x);
    side(z > 0, i.wrapping_sub(d.slab())); side(z + 1 < d.z, i + d.slab());
    (n, s)
}

impl Level {
    /// Red cells then black: neighbours of one colour are all of the other, so the order inside a colour is free.
    fn smooth(&mut self, times: usize, black_first: bool) {
        let d = self.d;
        let slab = d.slab();
        for _ in 0..times { for c in 0..2 {
            let color = if black_first { 1 - c } else { c };
            let (kind, b) = (&self.kind, &self.b);
            let old = SharedSlice(self.x.as_mut_ptr(), self.x.len());
            par::run_for(d.len(), d.z.div_ceil(4), |k| { for z in k * 4..(k * 4 + 4).min(d.z) { for y in 0..d.y {
                let mut x = (y + z + color) & 1;
                while x < d.x {
                    let i = z * slab + y * d.x + x;
                    if kind[i] == WET {
                        // SAFETY: cells of one colour only read cells of the other, and each is written once.
                        let v = unsafe { old.all() };
                        let (n, s) = around(d, kind, v, i, x, y, z);
                        if n > 0.0 { unsafe { old.set(i, (b[i] + s) / n) } }
                    }
                    x += 2;
                }
            } } });
        } }
    }
    fn residual(&mut self) {
        let d = self.d;
        let (kind, x_, b) = (&self.kind, &self.x, &self.b);
        par::chunks(&mut self.r, d.slab(), |z, r| { for y in 0..d.y { for x in 0..d.x { let i = d.at(x, y, z); r[y * d.x + x] = if kind[i] == WET { let (n, s) = around(d, kind, x_, i, x, y, z); b[i] - n * x_[i] + s } else { 0.0 }; } } });
    }
}

/// A slice several workers write to, at places that never overlap.
pub struct SharedSlice<T>(pub *mut T, pub usize);
// SAFETY: users promise disjoint writes; see each use.
unsafe impl<T: Send> Sync for SharedSlice<T> {}
impl<T: Copy> SharedSlice<T> {
    /// # Safety
    /// No other worker may write `i` at the same time.
    pub unsafe fn set(&self, i: usize, v: T) { debug_assert!(i < self.1); *self.0.add(i) = v; }
    /// # Safety
    /// Values another worker is writing must not be read.
    pub unsafe fn all(&self) -> &[T] { std::slice::from_raw_parts(self.0, self.1) }
}

impl Pressure {
    pub fn new(d: Dim) -> Self {
        let mut levels = Vec::new();
        let mut q = d;
        loop {
            levels.push(Level { d: q, kind: vec![AIR; q.len()], x: vec![0.0; q.len()], b: vec![0.0; q.len()], r: vec![0.0; q.len()] });
            if q.x.min(q.y).min(q.z) <= 4 || levels.len() > 7 { break; }
            q = Dim { x: q.x.div_ceil(2), y: q.y.div_ceil(2), z: q.z.div_ceil(2) };
        }
        Pressure { levels, cycles: 0 }
    }

    fn coarsen(&mut self, kind: &[u8]) {
        self.levels[0].kind.copy_from_slice(kind);
        for l in 1..self.levels.len() {
            let (a, b) = self.levels.split_at_mut(l);
            let (f, c) = (&a[l - 1], &mut b[0]);
            let (fd, cd) = (f.d, c.d);
            par::chunks(&mut c.kind, cd.slab(), |z, out| { for y in 0..cd.y { for x in 0..cd.x {
                let (mut air, mut wet) = (false, false);
                for k in 0..8 { let (i, j, m) = (x * 2 + (k & 1), y * 2 + (k >> 1 & 1), z * 2 + (k >> 2)); if i < fd.x && j < fd.y && m < fd.z { match f.kind[fd.at(i, j, m)] { AIR => air = true, WET => wet = true, _ => {} } } }
                out[y * cd.x + x] = if air { AIR } else if wet { WET } else { WALL };
            } } });
        }
    }

    /// One V-cycle: roughly solves the first level's system for `b`, result in `x`.
    fn cycle(&mut self) {
        let last = self.levels.len() - 1;
        for l in 0..last {
            self.levels[l].x.fill(0.0);
            self.levels[l].smooth(2, false);
            self.levels[l].residual();
            let (a, b) = self.levels.split_at_mut(l + 1);
            let (f, c) = (&a[l], &mut b[0]);
            let (fd, cd, kind) = (f.d, c.d, &c.kind);
            // Four times the mean: the same flow through cells twice as large.
            par::chunks(&mut c.b, cd.slab(), |z, out| { for y in 0..cd.y { for x in 0..cd.x { let q = y * cd.x + x; if kind[z * cd.slab() + q] != WET { out[q] = 0.0; continue; } let mut s = 0.0; for k in 0..8 { let (i, j, m) = (x * 2 + (k & 1), y * 2 + (k >> 1 & 1), z * 2 + (k >> 2)); if i < fd.x && j < fd.y && m < fd.z { s += f.r[fd.at(i, j, m)]; } } out[q] = s * 0.5; } } });
        }
        self.levels[last].x.fill(0.0);
        self.levels[last].smooth(24, false);
        self.levels[last].smooth(24, true);
        for l in (0..last).rev() {
            let (a, b) = self.levels.split_at_mut(l + 1);
            let (f, c) = (&mut a[l], &b[0]);
            let (fd, cd, kind) = (f.d, c.d, &f.kind);
            par::chunks(&mut f.x, fd.slab(), |z, out| { for y in 0..fd.y { for x in 0..fd.x { let q = y * fd.x + x; if kind[z * fd.slab() + q] == WET { out[q] += c.x[cd.at(x / 2, y / 2, z / 2)]; } } } });
            f.smooth(2, true);
        }
    }

    /// Solve for the pressure `p` that removes the inflow `b` of every wet cell. `open(i, axis, up)` gives the weight of
    /// a face to an air cell: above 1 where the surface lies nearer than the cell's centre.
    pub fn solve(&mut self, kind: &[u8], b: &[f32], extra: &[f32], p: &mut [f32], accuracy: f64, most: usize) -> f64 {
        let d = self.levels[0].d;
        let slab = d.slab();
        self.coarsen(kind);
        let dot = |a: &[f32], b: &[f32]| par::sum(d.z, |z| { let mut s = 0.0; for i in z * slab..(z + 1) * slab { s += f64::from(a[i]) * f64::from(b[i]); } s });
        let apply = |v: &[f32], out: &mut Vec<f32>| par::chunks(out, slab, |z, o| { for y in 0..d.y { for x in 0..d.x { let i = d.at(x, y, z); o[y * d.x + x] = if kind[i] == WET { let (n, s) = around(d, kind, v, i, x, y, z); (n + extra[i]) * v[i] - s } else { 0.0 }; } } });
        let mut r: Vec<f32> = b.to_vec();
        for i in 0..r.len() { if kind[i] != WET { r[i] = 0.0; p[i] = 0.0; } }
        // A closed box has no fixed pressure; take the mean out so a solution exists.
        let closed = !kind.contains(&AIR);
        let flat = |v: &mut [f32]| if closed { let n = kind.iter().filter(|k| **k == WET).count().max(1); let m = v.iter().zip(kind).filter(|(_, k)| **k == WET).map(|(x, _)| f64::from(*x)).sum::<f64>() / n as f64; for (x, k) in v.iter_mut().zip(kind) { if *k == WET { *x -= m as f32; } } };
        flat(&mut r);
        let start = dot(&r, &r).sqrt();
        p.fill(0.0);
        self.cycles = 0;
        if start < 1e-12 { return 0.0; }
        let mut z = vec![0.0; r.len()];
        let mut q = vec![0.0; r.len()];
        self.levels[0].b.copy_from_slice(&r);
        self.cycle();
        z.copy_from_slice(&self.levels[0].x);
        flat(&mut z);
        let mut s = z.clone();
        let mut rz = dot(&r, &z);
        let mut left = 1.0;
        for _ in 0..most {
            apply(&s, &mut q);
            let sq = dot(&s, &q);
            if sq.abs() < 1e-30 { break; }
            let a = (rz / sq) as f32;
            par::chunks(p, slab, |k, o| for (i, v) in o.iter_mut().enumerate() { *v += a * s[k * slab + i]; });
            par::chunks(&mut r, slab, |k, o| for (i, v) in o.iter_mut().enumerate() { *v -= a * q[k * slab + i]; });
            self.cycles += 1;
            left = dot(&r, &r).sqrt() / start;
            if left < accuracy { break; }
            self.levels[0].b.copy_from_slice(&r);
            self.cycle();
            z.copy_from_slice(&self.levels[0].x);
            flat(&mut z);
            let now = dot(&r, &z);
            let beta = (now / rz) as f32;
            rz = now;
            par::chunks(&mut s, slab, |k, o| for (i, v) in o.iter_mut().enumerate() { *v = z[k * slab + i] + beta * *v; });
        }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_is_solved_in_few_cycles_whatever_the_size() {
        for n in [24usize, 48, 96] {
            let d = Dim { x: n, y: n, z: n / 2 };
            let mut kind = vec![WET; d.len()];
            // Air on top, a pillar in the middle.
            for z in 0..d.z { for y in 0..d.y { for x in 0..d.x { let i = d.at(x, y, z); if y > n * 2 / 3 { kind[i] = AIR; } else if x.abs_diff(n / 2) < n / 10 && z.abs_diff(d.z / 2) < n / 10 { kind[i] = WALL; } } } }
            let b: Vec<f32> = (0..d.len()).map(|i| if kind[i] == WET { ((i as f64 * 12.9898).sin() * 43758.5453).fract() as f32 } else { 0.0 }).collect();
            let extra = vec![0.0; d.len()];
            let mut p = vec![0.0; d.len()];
            let mut s = Pressure::new(d);
            let left = s.solve(&kind, &b, &extra, &mut p, 1e-5, 60);
            println!("{n}: {} cycles, error {left:.1e}", s.cycles);
            assert!(left < 1e-5 && s.cycles < 25);
        }
    }

    #[test]
    fn still_water_presses_with_its_weight() {
        let d = Dim { x: 16, y: 32, z: 16 };
        let kind: Vec<u8> = (0..d.len()).map(|i| if i / d.x % d.y < 20 { WET } else { AIR }).collect();
        // Gravity pulls every face down by 1; the floor stops the lowest: only the bottom row feels an inflow.
        let b: Vec<f32> = (0..d.len()).map(|i| match i / d.x % d.y { 0 => 1.0, _ => 0.0 }).collect();
        let mut p = vec![0.0; d.len()];
        Pressure::new(d).solve(&kind, &b, &vec![0.0; d.len()], &mut p, 1e-7, 60);
        for y in 0..20 { assert!((p[d.at(8, y, 8)] - (20 - y) as f32).abs() < 1e-3, "{y}: {}", p[d.at(8, y, 8)]); }
    }
}
