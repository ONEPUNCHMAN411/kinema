//! Dominant colours and background class for one segment, measured in OKLab.
//!
//! The k-means is deterministic: centres start farthest-first from the first pixel, so the
//! same frames always give the same palette.

use kinema_doc::Rgba;
use kinema_palette::from_oklch;

/// The measured palette of a segment.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// Dominant colours with their share of the sampled pixels, largest first.
    pub colors: Vec<(Rgba, f64)>,
    /// `white`, `black` or `mid`, from the median relative luminance of the frame border.
    pub background: &'static str,
    /// The most chromatic colour with a share of at least 2%.
    pub accent: Option<Rgba>,
}

/// Build a palette from interior pixels (sampled) and border pixels (all of them).
pub fn palette(pixels: &[[u8; 3]], border: &[[u8; 3]], k: usize) -> Palette {
    let colors = dominant(pixels, k);
    let accent = accent(&colors);
    Palette {
        colors,
        background: background(border),
        accent,
    }
}

/// Euclidean distance in OKLab, the usual reading of deltaE for these purposes.
pub fn delta_e(a: Rgba, b: Rgba) -> f64 {
    d2(&lab(a), &lab(b)).sqrt()
}

fn rgba(p: [u8; 3]) -> Rgba {
    Rgba {
        r: p[0],
        g: p[1],
        b: p[2],
        a: 255,
    }
}

fn lab(c: Rgba) -> [f64; 3] {
    let (l, a, b) = c.oklab();
    [l, a, b]
}

fn d2(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    (0..3).map(|d| (a[d] - b[d]).powi(2)).sum()
}

fn nearest(p: &[f64; 3], centres: &[[f64; 3]]) -> usize {
    centres
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| d2(p, a).total_cmp(&d2(p, b)))
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// Up to `k` dominant colours of `pixels` in OKLab, largest share first.
pub fn dominant(pixels: &[[u8; 3]], k: usize) -> Vec<(Rgba, f64)> {
    if pixels.is_empty() || k == 0 {
        return Vec::new();
    }
    let pts: Vec<[f64; 3]> = pixels.iter().map(|&p| lab(rgba(p))).collect();
    let want = k.min(pts.len());
    let mut centres = vec![pts[0]];
    while centres.len() < want {
        let far = pts
            .iter()
            .max_by(|a, b| {
                let da = centres.iter().map(|c| d2(a, c)).fold(f64::MAX, f64::min);
                let db = centres.iter().map(|c| d2(b, c)).fold(f64::MAX, f64::min);
                da.total_cmp(&db)
            })
            .copied()
            .unwrap_or(pts[0]);
        centres.push(far);
    }
    for _ in 0..12 {
        let mut sums = vec![[0.0f64; 3]; centres.len()];
        let mut counts = vec![0usize; centres.len()];
        for p in &pts {
            let c = nearest(p, &centres);
            counts[c] += 1;
            for d in 0..3 {
                sums[c][d] += p[d];
            }
        }
        for c in 0..centres.len() {
            if counts[c] > 0 {
                for d in 0..3 {
                    centres[c][d] = sums[c][d] / counts[c] as f64;
                }
            }
        }
    }
    let mut counts = vec![0usize; centres.len()];
    for p in &pts {
        counts[nearest(p, &centres)] += 1;
    }
    let total = pts.len() as f64;
    let mut out: Vec<(Rgba, f64)> = centres
        .iter()
        .zip(&counts)
        .filter(|(_, n)| **n > 0)
        .map(|(c, n)| (to_rgb(*c), *n as f64 / total))
        .collect();
    out.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0.to_hex().cmp(&b.0.to_hex()))
    });
    out
}

fn to_rgb(c: [f64; 3]) -> Rgba {
    from_oklch(c[0], c[1].hypot(c[2]), c[2].atan2(c[1]).to_degrees())
}

fn accent(colors: &[(Rgba, f64)]) -> Option<Rgba> {
    colors
        .iter()
        .filter(|(_, s)| *s >= 0.02)
        .map(|(c, _)| *c)
        .max_by(|a, b| a.oklab_chroma().total_cmp(&b.oklab_chroma()))
}

fn background(border: &[[u8; 3]]) -> &'static str {
    if border.is_empty() {
        return "mid";
    }
    let mut ys: Vec<f64> = border
        .iter()
        .map(|&p| rgba(p).relative_luminance())
        .collect();
    ys.sort_by(f64::total_cmp);
    let y = ys[ys.len() / 2];
    if y >= 0.7 {
        "white"
    } else if y <= 0.08 {
        "black"
    } else {
        "mid"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_colours_split_by_share() {
        let mut px = vec![[255u8, 255, 255]; 30];
        px.extend(vec![[200u8, 30, 30]; 10]);
        let d = dominant(&px, 2);
        assert_eq!(d.len(), 2);
        assert!((d[0].1 - 0.75).abs() < 1e-9, "{d:?}");
        assert!((d[1].1 - 0.25).abs() < 1e-9, "{d:?}");
    }

    #[test]
    fn the_accent_is_the_chromatic_colour_not_the_ground() {
        let mut px = vec![[250u8, 250, 250]; 40];
        px.extend(vec![[20u8, 90, 230]; 10]);
        let p = palette(&px, &[[250, 250, 250]; 8], 3);
        assert_eq!(p.background, "white");
        let accent = p.accent.expect("a blue accent");
        assert!(accent.b > accent.r, "{accent:?}");
    }

    #[test]
    fn background_classes() {
        assert_eq!(background(&[[0, 0, 0]; 4]), "black");
        assert_eq!(background(&[[255, 255, 255]; 4]), "white");
        assert_eq!(background(&[[128, 128, 128]; 4]), "mid");
        assert_eq!(background(&[]), "mid");
    }

    #[test]
    fn delta_e_is_zero_for_equal_colours_and_grows_with_difference() {
        let a = Rgba {
            r: 10,
            g: 20,
            b: 30,
            a: 255,
        };
        assert!(delta_e(a, a) < 1e-12);
        let b = Rgba {
            r: 240,
            g: 20,
            b: 30,
            a: 255,
        };
        assert!(delta_e(a, b) > 0.1);
    }

    #[test]
    fn empty_input_gives_no_colours() {
        assert!(dominant(&[], 5).is_empty());
    }
}
