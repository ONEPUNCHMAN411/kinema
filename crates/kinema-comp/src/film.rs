//! Film stock: scene light through a camera negative and a print, or through slide film, by what the layers do.
//!
//! Three layers see overlapping colours, answer along a curve with a toe and a shoulder, and hold each other
//! back a little, which is where film gets its colour. The print is made from the negative the same way. The
//! numbers are shaped by hand after the slopes and ranges manufacturers publish for such stocks; they are not
//! a measured profile of any product.

use crate::image::{luma, Image};
use kinema_color::Rgb;

pub struct Stock {
    pub id: &'static str, pub about: &'static str,
    /// Slope of each layer's straight part, where toe and shoulder begin (log10 light, 18 % grey is 0), softness.
    slope: Rgb, toe: Rgb, shoulder: Rgb, soft: f64,
    /// How much layers hold each other back: more is more colour.
    hold: f64,
    /// Straight to a positive, without a print.
    slide: bool,
    /// Black and white: how it sees red, green, blue.
    grey: Option<Rgb>,
    pub halo: f64, pub grain: f64, pub grain_size: f64,
}
pub const STOCKS: [Stock; 6] = [
    Stock { id: "negative_500t", about: "fast tungsten negative, printed: long shoulder, soft shadows, visible grain, red halos", slope: [0.55, 0.56, 0.60], toe: [-1.55, -1.5, -1.42], shoulder: [2.25, 2.3, 2.2], soft: 0.28, hold: 0.16, slide: false, grey: None, halo: 0.05, grain: 0.42, grain_size: 1.5 },
    Stock { id: "negative_250d", about: "daylight negative, printed: clean colour, wide range", slope: [0.56, 0.57, 0.60], toe: [-1.45, -1.42, -1.38], shoulder: [2.2, 2.25, 2.2], soft: 0.25, hold: 0.19, slide: false, grey: None, halo: 0.03, grain: 0.3, grain_size: 1.3 },
    Stock { id: "negative_50d", about: "slow daylight negative, printed: almost no grain, crisp", slope: [0.59, 0.60, 0.62], toe: [-1.3, -1.3, -1.28], shoulder: [2.05, 2.1, 2.05], soft: 0.22, hold: 0.22, slide: false, grey: None, halo: 0.02, grain: 0.17, grain_size: 1.1 },
    Stock { id: "slide_100", about: "slide film: strong contrast and colour, narrow range, deep blue skies", slope: [1.62, 1.66, 1.72], toe: [-0.98, -0.96, -0.94], shoulder: [0.78, 0.78, 0.76], soft: 0.17, hold: 0.24, slide: true, grey: None, halo: 0.02, grain: 0.22, grain_size: 1.2 },
    Stock { id: "bw_400", about: "fast black and white negative, printed: strong grain", slope: [0.62; 3], toe: [-1.3; 3], shoulder: [2.0; 3], soft: 0.26, hold: 0.0, slide: false, grey: Some([0.34, 0.41, 0.25]), halo: 0.04, grain: 0.55, grain_size: 1.7 },
    Stock { id: "bw_ortho", about: "old black and white that cannot see red: dark lips, bright skies", slope: [0.66; 3], toe: [-1.15; 3], shoulder: [1.8; 3], soft: 0.24, hold: 0.0, slide: false, grey: Some([0.02, 0.44, 0.54]), halo: 0.07, grain: 0.6, grain_size: 1.9 },
];

/// The bend at the toe and at the shoulder.
fn soft(u: f64, k: f64) -> f64 { let v = u / k; if v > 40.0 { u } else { k * v.exp().ln_1p() } }
const SEE: [Rgb; 3] = [[0.88, 0.10, 0.02], [0.07, 0.83, 0.10], [0.02, 0.08, 0.90]];
/// Real dyes also take a little of the colours they should let through.
const DYE: [Rgb; 3] = [[0.93, 0.06, 0.01], [0.06, 0.87, 0.07], [0.01, 0.10, 0.89]];

/// Scene light (linear, 0.18 grey) to screen light (linear, 1 white). `push`: stops of extra development.
pub fn develop(s: &Stock, push: f64) -> impl Fn(Rgb) -> Rgb + Sync + '_ {
    let g = 1.0 + 0.13 * push;
    let layer = move |x: f64, k: usize| g * s.slope[k] * (soft(x - s.toe[k], s.soft) - soft(x - s.shoulder[k], s.soft * 1.4));
    let mid: Rgb = std::array::from_fn(|k| layer(0.0, k));
    // Print stock: steep, black at a density of about 3.6.
    let paper = |x: f64| 2.75 * (soft(x + 0.36, 0.13) - soft(x - 0.98, 0.16));
    let floor = paper(-3.0);
    let grey = 0.98;
    let first = { let (mut a, mut b) = (-1.0, 1.0); for _ in 0..50 { let m = (a + b) / 2.0; if paper(m) - floor < grey { a = m; } else { b = m; } } (a + b) / 2.0 };
    move |v: Rgb| {
        let v = match s.grey { Some(w) => [v[0] * w[0] + v[1] * w[1] + v[2] * w[2]; 3], None => SEE.map(|m| m[0] * v[0] + m[1] * v[1] + m[2] * v[2]) };
        let x = v.map(|c| (c.max(1e-7) / 0.18).log10());
        let d: Rgb = std::array::from_fn(|k| layer(x[k], k) - mid[k]);
        let mean = (d[0] + d[1] + d[2]) / 3.0;
        let d = d.map(|c| c + s.hold * (c - mean));
        let p = if s.slide { d.map(|c| (grey - c).clamp(-0.02, 3.7)) } else { d.map(|c| paper(first - c) - floor) };
        let q = if s.grey.is_some() { p } else { DYE.map(|m| m[0] * p[0] + m[1] * p[1] + m[2] * p[2]) };
        q.map(|c| 10f64.powf(-c).clamp(0.0, 1.0))
    }
}

/// Light that went through the layers, bounced off the back of the film and lit the red layer from behind.
pub fn halo(i: &Image, strength: f64) -> Image {
    if strength <= 0.0 { return i.clone(); }
    let w = i.w as f64;
    let hot = i.map(|p| { let y = luma(p); let k = ((y - 0.6) / 1.4).clamp(0.0, 1.0); let m = 12.0f32; [p[0].min(m) * k, p[1].min(m) * k, p[2].min(m) * k, 0.0] });
    let (a, b) = (hot.blur(w * 0.0022, w * 0.0022), hot.blur(w * 0.009, w * 0.009));
    let s = strength as f32;
    Image::build(i.w, i.h, |x, y| { let (p, a, b) = (i.at(x, y), a.at(x, y), b.at(x, y)); let e = |c: usize| 0.65 * a[c] + 0.35 * b[c]; let l = e(0) * 0.5 + e(1) * 0.4 + e(2) * 0.1; [p[0] + s * l * 1.6, p[1] + s * l * 0.42, p[2] + s * l * 0.08, p[3]] })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stocks_behave_like_film() {
        for s in &STOCKS {
            let f = develop(s, 0.0);
            let g = f([0.18; 3]);
            // Grey stays grey, at the usual projection density of about 1.
            assert!((g[0] - g[1]).abs() < 1e-6 && (0.09..0.13).contains(&g[1]), "{} {g:?}", s.id);
            // Every stop more is brighter; white and black are never quite reached at once.
            let v: Vec<f64> = (-8..=7).map(|k| f([0.18 * f64::from(k).exp2(); 3])[1]).collect();
            assert!(v.windows(2).all(|w| w[1] >= w[0] - 1e-9) && v[0] < 0.005 && v[15] > 0.8, "{} {v:?}", s.id);
            // Contrast around grey: more than the scene, 1.3 to 1.9.
            let c = (f([0.18 * 1.1; 3])[1] / f([0.18 / 1.1; 3])[1]).ln() / (1.21f64).ln();
            assert!((1.25..2.0).contains(&c), "{} {c}", s.id);
        }
        // A negative holds highlights a slide has long lost.
        let (n, s) = (develop(&STOCKS[1], 0.0), develop(&STOCKS[3], 0.0));
        let hold = |f: &dyn Fn(Rgb) -> Rgb| f([0.18 * 32.0; 3])[1] - f([0.18 * 8.0; 3])[1];
        assert!(hold(&n) > hold(&s) * 1.5, "{} {}", hold(&n), hold(&s));
        // Red stays red, and black and white is black and white.
        let r = n([0.5, 0.06, 0.05]);
        assert!(r[0] > r[1] * 2.5 && r[1] < 0.2, "{r:?}");
        let b = develop(&STOCKS[5], 0.0)([0.5, 0.05, 0.05]);
        assert!(b[0] == b[2] && b[0] < 0.06, "{b:?}");
        assert!(develop(&STOCKS[0], 2.0)([0.03; 3])[1] < develop(&STOCKS[0], 0.0)([0.03; 3])[1]);
    }
}
