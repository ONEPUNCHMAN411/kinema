//! One channel of a picture, and three of them.

use kinema_sim::par;

#[derive(Clone, Debug, Default)]
pub struct Plane { pub w: usize, pub h: usize, pub v: Vec<f32> }
impl Plane {
    pub fn new(w: usize, h: usize) -> Plane { Plane { w, h, v: vec![0.0; w * h] } }
    pub fn build(w: usize, h: usize, f: impl Fn(usize, usize) -> f32 + Sync) -> Plane { let mut p = Plane::new(w, h); if w > 0 { par::chunks(&mut p.v, w * 8, |k, o| for (i, v) in o.iter_mut().enumerate() { *v = f(i % w, k * 8 + i / w); }); } p }
    #[inline(always)]
    pub fn at(&self, x: isize, y: isize) -> f32 { self.v[y.clamp(0, self.h as isize - 1) as usize * self.w + x.clamp(0, self.w as isize - 1) as usize] }
    /// Between pixels; the edge goes on outside.
    #[inline(always)]
    pub fn get(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x.clamp(0.0, self.w as f32 - 1.001), y.clamp(0.0, self.h as f32 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (f, g) = (x - i as f32, y - j as f32);
        let a = j * self.w + i;
        let b = if j + 1 < self.h { a + self.w } else { a };
        let r = usize::from(i + 1 < self.w);
        let t = self.v[a] + (self.v[a + r] - self.v[a]) * f;
        let u = self.v[b] + (self.v[b + r] - self.v[b]) * f;
        t + (u - t) * g
    }
    /// Sharper than `get`: a curve through 4 by 4 pixels.
    pub fn fine(&self, x: f32, y: f32) -> f32 {
        let (i, j) = (x.floor(), y.floor());
        let w = |f: f32| [((-0.5 * f + 1.0) * f - 0.5) * f, (1.5 * f - 2.5) * f * f + 1.0, ((-1.5 * f + 2.0) * f + 0.5) * f, (0.5 * f - 0.5) * f * f];
        let (a, b) = (w(x - i), w(y - j));
        let mut s = 0.0;
        for (r, wy) in b.iter().enumerate() { let mut t = 0.0; for (c, wx) in a.iter().enumerate() { t += wx * self.at(i as isize + c as isize - 1, j as isize + r as isize - 1); } s += wy * t; }
        s
    }
    pub fn half(&self) -> Plane {
        let (w, h) = (self.w.div_ceil(2).max(1), self.h.div_ceil(2).max(1));
        const K: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
        let t = Plane::build(w, self.h, |x, y| (0..5).map(|k| K[k] * self.at(2 * x as isize + k as isize - 2, y as isize)).sum());
        Plane::build(w, h, |x, y| (0..5).map(|k| K[k] * t.at(x as isize, 2 * y as isize + k as isize - 2)).sum())
    }
    pub fn resized(&self, w: usize, h: usize) -> Plane { let (a, b) = (self.w as f32 / w as f32, self.h as f32 / h as f32); let s = if a > 1.01 { self.blur(0.45 * (a * a - 1.0).max(0.0).sqrt()) } else { self.clone() }; Plane::build(w, h, |x, y| s.get((x as f32 + 0.5) * a - 0.5, (y as f32 + 0.5) * b - 0.5)) }
    pub fn blur(&self, sigma: f32) -> Plane {
        if sigma < 0.2 { return self.clone(); }
        let r = (sigma * 2.8).ceil() as isize;
        let k: Vec<f32> = { let v: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect(); let s: f32 = v.iter().sum(); v.iter().map(|x| x / s).collect() };
        let t = Plane::build(self.w, self.h, |x, y| (-r..=r).map(|i| k[(i + r) as usize] * self.at(x as isize + i, y as isize)).sum());
        Plane::build(self.w, self.h, |x, y| (-r..=r).map(|i| k[(i + r) as usize] * t.at(x as isize, y as isize + i)).sum())
    }
    /// The picture and smaller and smaller ones, down to about 24 pixels.
    pub fn tower(&self, most: usize) -> Vec<Plane> { let mut out = vec![self.clone()]; while out.len() < most { let l = &out[out.len() - 1]; if l.w.min(l.h) < 48 { break; } let n = l.half(); out.push(n); } out }
    /// Slope in x and y (Scharr).
    pub fn slopes(&self) -> (Plane, Plane) {
        let g = |x: isize, y: isize| self.at(x, y);
        (Plane::build(self.w, self.h, |x, y| { let (x, y) = (x as isize, y as isize); (3.0 * (g(x + 1, y - 1) - g(x - 1, y - 1)) + 10.0 * (g(x + 1, y) - g(x - 1, y)) + 3.0 * (g(x + 1, y + 1) - g(x - 1, y + 1))) / 32.0 }),
         Plane::build(self.w, self.h, |x, y| { let (x, y) = (x as isize, y as isize); (3.0 * (g(x - 1, y + 1) - g(x - 1, y - 1)) + 10.0 * (g(x, y + 1) - g(x, y - 1)) + 3.0 * (g(x + 1, y + 1) - g(x + 1, y - 1))) / 32.0 }))
    }
}

/// Red, green, blue as displayed.
#[derive(Clone, Debug, Default)]
pub struct Colour { pub c: [Plane; 3] }
impl Colour {
    pub fn from_rgba(w: usize, h: usize, px: &[u8]) -> Colour { Colour { c: std::array::from_fn(|k| Plane { w, h, v: px.as_chunks::<4>().0.iter().map(|p| f32::from(p[k]) / 255.0).collect() }) } }
    pub fn w(&self) -> usize { self.c[0].w }
    pub fn h(&self) -> usize { self.c[0].h }
    pub fn grey(&self) -> Plane { Plane { w: self.w(), h: self.h(), v: (0..self.c[0].v.len()).map(|i| 0.299 * self.c[0].v[i] + 0.587 * self.c[1].v[i] + 0.114 * self.c[2].v[i]).collect() } }
    pub fn map(&self, f: impl Fn(&Plane) -> Plane) -> Colour { Colour { c: std::array::from_fn(|k| f(&self.c[k])) } }
    pub fn build(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Colour { let rows: Vec<Vec<[f32; 3]>> = par::map(h, |y| (0..w).map(|x| f(x, y)).collect()); Colour { c: std::array::from_fn(|k| Plane { w, h, v: rows.iter().flatten().map(|p| p[k]).collect() }) } }
}
