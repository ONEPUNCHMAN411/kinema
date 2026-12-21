//! The working image: premultiplied RGBA, scene-linear ACEScg, f32. And the operations on it.

use kinema_color::{space, Convert, Rgb, Space};

pub type Px = [f32; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Px>,
}

/// Threads for one operation; leaves two cores for the rest of the machine.
fn workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2).clamp(1, 16))
}

/// Order-keeping parallel map.
pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let size = items.len().div_ceil(workers()).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = items.chunks(size).map(|c| s.spawn(|| c.iter().map(&f).collect::<Vec<R>>())).collect();
        parts.into_iter().flat_map(|p| p.join().expect("worker")).collect()
    })
}

impl Image {
    pub fn new(w: usize, h: usize, fill: Px) -> Self {
        Image { w, h, px: vec![fill; w * h] }
    }

    /// Fill from `f(x, y)`, rows in parallel.
    pub fn build(w: usize, h: usize, f: impl Fn(usize, usize) -> Px + Sync) -> Self {
        let mut px = vec![[0.0; 4]; w * h];
        let rows = h.div_ceil(workers()).max(1);
        std::thread::scope(|s| {
            for (i, part) in px.chunks_mut(rows * w.max(1)).enumerate() {
                let f = &f;
                s.spawn(move || part.iter_mut().enumerate().for_each(|(k, p)| *p = f(k % w, i * rows + k / w)));
            }
        });
        Image { w, h, px }
    }

    pub fn map(&self, f: impl Fn(Px) -> Px + Sync) -> Self {
        Image::build(self.w, self.h, |x, y| f(self.at(x, y)))
    }

    pub fn at(&self, x: usize, y: usize) -> Px {
        self.px[y * self.w + x]
    }

    /// Transparent outside the picture.
    fn get(&self, x: i64, y: i64) -> Px {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 { [0.0; 4] } else { self.at(x as usize, y as usize) }
    }

    /// Catmull-Rom at a pixel-space position (pixel centres at .5), clamped to the local range so
    /// highlights do not ring.
    pub fn sample(&self, x: f64, y: f64) -> Px {
        let (fx, fy) = (x - 0.5, y - 0.5);
        if !(fx > -2.0 && fy > -2.0 && fx < self.w as f64 + 1.0 && fy < self.h as f64 + 1.0) {
            return [0.0; 4];
        }
        let (ix, iy) = (fx.floor() as i64, fy.floor() as i64);
        let weights = |t: f32| [t * (-0.5 + t * (1.0 - 0.5 * t)), 1.0 + t * t * (1.5 * t - 2.5), t * (0.5 + t * (2.0 - 1.5 * t)), t * t * (0.5 * t - 0.5)];
        let (wx, wy) = (weights((fx - ix as f64) as f32), weights((fy - iy as f64) as f32));
        let (mut sum, mut lo, mut hi) = ([0.0f32; 4], [f32::MAX; 4], [f32::MIN; 4]);
        for (j, &b) in wy.iter().enumerate() {
            for (i, &a) in wx.iter().enumerate() {
                let p = self.get(ix + i as i64 - 1, iy + j as i64 - 1);
                let near = (1..=2).contains(&i) && (1..=2).contains(&j);
                for c in 0..4 {
                    sum[c] += p[c] * a * b;
                    if near {
                        lo[c] = lo[c].min(p[c]);
                        hi[c] = hi[c].max(p[c]);
                    }
                }
            }
        }
        std::array::from_fn(|c| sum[c].clamp(lo[c], hi[c]))
    }

    /// Resample through `to_source`, which maps output positions to source positions. `area` is how
    /// many source pixels one output pixel covers along a side (above 1 when shrinking).
    pub fn warp(&self, w: usize, h: usize, area: f64, to_source: impl Fn(f64, f64) -> (f64, f64) + Sync) -> Image {
        let n = (area.ceil() as usize).clamp(1, 8);
        Image::build(w, h, |x, y| {
            let mut sum = [0.0f32; 4];
            for j in 0..n {
                for i in 0..n {
                    let at = |p: usize, k: usize| p as f64 + (k as f64 + 0.5) / n as f64;
                    let (u, v) = to_source(at(x, i), at(y, j));
                    let p = self.sample(u, v);
                    (0..4).for_each(|c| sum[c] += p[c]);
                }
            }
            sum.map(|v| v / (n * n) as f32)
        })
    }

    fn transpose(&self) -> Image {
        Image::build(self.h, self.w, |x, y| self.at(y, x))
    }

    fn blur_rows(&self, sigma: f64) -> Image {
        let w = self.w as i64;
        let mut out = self.clone();
        let rows = self.h.div_ceil(workers()).max(1);
        std::thread::scope(|s| {
            for (i, part) in out.px.chunks_mut(rows * self.w).enumerate() {
                s.spawn(move || {
                    for (k, line) in part.chunks_mut(self.w).enumerate() {
                        let y = i * rows + k;
                        let src = &self.px[y * self.w..(y + 1) * self.w];
                        if sigma < 12.0 {
                            let r = (sigma * 3.0).ceil() as i64;
                            let mut kernel: Vec<f32> = (-r..=r).map(|d| (-(d * d) as f64 / (2.0 * sigma * sigma)).exp() as f32).collect();
                            let total: f32 = kernel.iter().sum();
                            kernel.iter_mut().for_each(|v| *v /= total);
                            for (x, out) in line.iter_mut().enumerate() {
                                let mut sum = [0.0f32; 4];
                                for (d, &g) in kernel.iter().enumerate() {
                                    let p = src[(x as i64 + d as i64 - r).clamp(0, w - 1) as usize];
                                    (0..4).for_each(|c| sum[c] += p[c] * g);
                                }
                                *out = sum;
                            }
                        } else {
                            // Four box passes match a wide Gaussian closely at constant cost. The box is
                            // `r` whole pixels a side plus a fraction `e` of one more, chosen so the
                            // total variance is exactly sigma squared at any size.
                            let v = sigma * sigma / 4.0;
                            let r = ((12.0 * v + 1.0).sqrt() - 1.0) / 2.0;
                            let r = r.floor() as i64;
                            let k = r as f64;
                            let e = (2.0 * k + 1.0) * (v - k * (k + 1.0) / 3.0) / (2.0 * ((k + 1.0) * (k + 1.0) - v));
                            let width = 2.0 * k + 1.0 + 2.0 * e;
                            let mut a = src.to_vec();
                            for _ in 0..4 {
                                let mut sum = [0.0f64; 4];
                                (-r..=r).for_each(|d| (0..4).for_each(|c| sum[c] += f64::from(a[d.clamp(0, w - 1) as usize][c])));
                                for x in 0..w {
                                    let (p, q) = (a[(x - r - 1).max(0) as usize], a[(x + r + 1).min(w - 1) as usize]);
                                    line[x as usize] = std::array::from_fn(|c| ((sum[c] + e * (f64::from(p[c]) + f64::from(q[c]))) / width) as f32);
                                    let (add, sub) = (a[(x + r + 1).min(w - 1) as usize], a[(x - r).max(0) as usize]);
                                    (0..4).for_each(|c| sum[c] += f64::from(add[c]) - f64::from(sub[c]));
                                }
                                a.copy_from_slice(line);
                            }
                        }
                    }
                });
            }
        });
        out
    }

    /// Gaussian blur; edges repeat, so frame borders do not darken.
    pub fn blur(&self, sigma_x: f64, sigma_y: f64) -> Image {
        let a = if sigma_x > 0.05 { self.blur_rows(sigma_x) } else { self.clone() };
        if sigma_y > 0.05 { a.transpose().blur_rows(sigma_y).transpose() } else { a }
    }

    /// Change what the RGB numbers mean. Works on unpremultiplied colour, as encodings require.
    pub fn convert(&self, from: &'static Space, to: &'static Space) -> Image {
        if from.id == to.id {
            return self.clone();
        }
        let c = Convert::new(from, to);
        self.on_colour(|v| c.rgb(v))
    }

    /// Apply a colour function to unpremultiplied RGB, keeping alpha.
    pub fn on_colour(&self, f: impl Fn(Rgb) -> Rgb + Sync) -> Image {
        self.map(|p| {
            let a = p[3];
            // Light with no coverage (glow, fire) is already pure colour.
            let k = if a > 1e-6 { f64::from(a) } else { 1.0 };
            let v = f([f64::from(p[0]) / k, f64::from(p[1]) / k, f64::from(p[2]) / k]);
            [(v[0] * k) as f32, (v[1] * k) as f32, (v[2] * k) as f32, a]
        })
    }
}

/// Luminance of ACEScg.
pub fn luma(p: Px) -> f32 {
    0.272_228_72 * p[0] + 0.674_081_77 * p[1] + 0.053_689_52 * p[2]
}

pub fn working() -> &'static Space {
    space("acescg").expect("the working space exists")
}

/// How two layers combine; `a` is on top.
pub const MODES: &[&str] = &["over", "under", "atop", "in", "out", "plus", "multiply", "screen", "max", "min", "difference", "minus", "overlay", "softlight"];

pub fn merge(mode: &str, a: Px, b: Px) -> Option<Px> {
    let (aa, ba) = (a[3], b[3]);
    let each = |f: &dyn Fn(f32, f32) -> f32| -> Px { std::array::from_fn(|c| f(a[c], b[c])) };
    // Blends that need colour, not light: B(cb, cs) inside the overlap, both layers outside it.
    let blend = |f: &dyn Fn(f32, f32) -> f32| -> Px {
        let un = |v: f32, k: f32| if k > 1e-6 { v / k } else { 0.0 };
        std::array::from_fn(|c| {
            if c == 3 { aa + ba - aa * ba } else { a[c] * (1.0 - ba) + b[c] * (1.0 - aa) + aa * ba * f(un(b[c], ba), un(a[c], aa)) }
        })
    };
    let alpha_union = |mut p: Px| {
        p[3] = aa + ba - aa * ba;
        p
    };
    Some(match mode {
        "over" => each(&|x, y| x + y * (1.0 - aa)),
        "under" => each(&|x, y| x * (1.0 - ba) + y),
        "atop" => each(&|x, y| x * ba + y * (1.0 - aa)),
        "in" => a.map(|v| v * ba),
        "out" => a.map(|v| v * (1.0 - ba)),
        "plus" => alpha_union(each(&|x, y| x + y)),
        "minus" => alpha_union(each(&|x, y| y - x)),
        "max" => each(&f32::max),
        "min" => each(&f32::min),
        "difference" => alpha_union(each(&|x, y| (x - y).abs())),
        "multiply" => blend(&|x, y| x * y),
        // Screen only means something up to white; above it, keep the brighter light.
        "screen" => blend(&|x, y| if x <= 1.0 && y <= 1.0 { x + y - x * y } else { x.max(y) }),
        "overlay" => blend(&|x, y| if x <= 0.5 { 2.0 * x * y } else if x <= 1.0 && y <= 1.0 { 1.0 - 2.0 * (1.0 - x) * (1.0 - y) } else { x.max(y) }),
        "softlight" => blend(&|x, y| x.max(0.0).powf(2f32.powf(2.0 * (0.5 - y)))),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_total_light_and_matches_across_methods() {
        let mut a = Image::new(201, 201, [0.0; 4]);
        a.px[100 * 201 + 100] = [1000.0, 0.0, 0.0, 1.0];
        for s in [2.0, 11.9, 12.1, 17.0] {
            let b = a.blur(s, s);
            let sum: f64 = b.px.iter().map(|p| f64::from(p[0])).sum();
            assert!((sum - 1000.0).abs() < 1.0, "{s}: {sum}");
            let peak = f64::from(b.at(100, 100)[0]);
            let want = 1000.0 / (2.0 * std::f64::consts::PI * s * s);
            assert!((peak / want - 1.0).abs() < 0.09, "{s}: {peak} {want}");
        }
    }

    #[test]
    fn sampling_at_pixel_centres_is_exact() {
        let a = Image::build(9, 7, |x, y| [x as f32, y as f32, 5.0, 1.0]);
        assert_eq!(a.sample(3.5, 4.5), a.at(3, 4));
        assert_eq!(a.warp(9, 7, 1.0, |x, y| (x, y)), a);
    }

    #[test]
    fn over_is_associative_and_every_mode_exists() {
        let (a, b, c) = ([0.2, 0.1, 0.0, 0.3], [0.1, 0.4, 0.2, 0.6], [0.9, 0.5, 2.0, 1.0]);
        let o = |x, y| merge("over", x, y).unwrap();
        let (l, r) = (o(o(a, b), c), o(a, o(b, c)));
        (0..4).for_each(|i| assert!((l[i] - r[i]).abs() < 1e-6));
        MODES.iter().for_each(|m| assert!(merge(m, a, b).is_some(), "{m}"));
        // Blend modes leave the backdrop alone where the top layer is empty.
        for m in ["over", "plus", "multiply", "screen", "overlay", "softlight"] {
            let p = merge(m, [0.0; 4], b).unwrap();
            (0..4).for_each(|i| assert!((p[i] - b[i]).abs() < 1e-6, "{m}"));
        }
    }
}
