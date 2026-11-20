//! Global camera motion by block matching on luma thumbnails.
//!
//! Four blocks are matched independently over a small integer search window. Their
//! vectors are fitted to a translation plus a radial scale (zoom) about the frame centre.
//! A small residual means the whole frame moved coherently, which is what a camera does
//! and what a graphic does not.

/// Global motion between two frames, in thumbnail pixels per frame pair.
///
/// `dx`, `dy` are the content displacement (content at `p` in the previous frame appears at
/// `p + (dx, dy)` in the current one). `zoom` is the relative scale change per pixel of
/// radius, so `zoom > 0` means content expands. `residual` is the mean vector error left
/// after the fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub dx: f64,
    pub dy: f64,
    pub zoom: f64,
    pub residual: f64,
}

const SEARCH: isize = 6;

/// Estimate global motion from two `w` x `h` luma planes. Frames too small for the search
/// window report no motion.
pub fn estimate(prev: &[u8], cur: &[u8], w: usize, h: usize) -> Motion {
    let still = Motion {
        dx: 0.0,
        dy: 0.0,
        zoom: 0.0,
        residual: 0.0,
    };
    if w < 64 || h < 48 || prev.len() != w * h || cur.len() != w * h {
        return still;
    }
    let (wi, hi) = (w as isize, h as isize);
    let (bw, bh) = (wi / 4, hi / 3);
    let centres = [
        (w / 4, h / 4),
        (3 * w / 4, h / 4),
        (w / 4, 3 * h / 4),
        (3 * w / 4, 3 * h / 4),
    ];
    // (radius x, radius y, vector x, vector y) per block, radii about the frame centre.
    let mut samples: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(4);
    for (cx, cy) in centres {
        let x0 = cx as isize - bw / 2;
        let y0 = cy as isize - bh / 2;
        if x0 - SEARCH < 0 || y0 - SEARCH < 0 || x0 + bw + SEARCH > wi || y0 + bh + SEARCH > hi {
            return still;
        }
        // Lowest cost wins; on a tie the smaller vector wins, so flat blocks report zero.
        let mut best = (u64::MAX, i32::MAX, 0isize, 0isize);
        for vy in -SEARCH..=SEARCH {
            for vx in -SEARCH..=SEARCH {
                let mut cost = 0u64;
                for y in 0..bh {
                    for x in 0..bw {
                        let p = prev[((y0 + y) * wi + x0 + x) as usize] as i64;
                        let q = cur[((y0 + y + vy) * wi + x0 + x + vx) as usize] as i64;
                        cost += (p - q).unsigned_abs();
                    }
                }
                let mag = (vx.abs() + vy.abs()) as i32;
                if (cost, mag) < (best.0, best.1) {
                    best = (cost, mag, vx, vy);
                }
            }
        }
        samples.push((
            (x0 + bw / 2 - wi / 2) as f64,
            (y0 + bh / 2 - hi / 2) as f64,
            best.2 as f64,
            best.3 as f64,
        ));
    }
    let n = samples.len() as f64;
    let tx = samples.iter().map(|s| s.2).sum::<f64>() / n;
    let ty = samples.iter().map(|s| s.3).sum::<f64>() / n;
    let num: f64 = samples.iter().map(|s| s.2 * s.0 + s.3 * s.1).sum();
    let den: f64 = samples.iter().map(|s| s.0 * s.0 + s.1 * s.1).sum();
    let zoom = if den > 0.0 { num / den } else { 0.0 };
    let residual = samples
        .iter()
        .map(|s| (s.2 - tx - zoom * s.0).hypot(s.3 - ty - zoom * s.1))
        .sum::<f64>()
        / n;
    Motion {
        dx: tx,
        dy: ty,
        zoom,
        residual,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2D pseudo-random texture, shifted right by `shift` pixels.
    fn plane(w: usize, h: usize, shift: i64) -> Vec<u8> {
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let cx = (x - shift).div_euclid(4);
                let cy = y.div_euclid(4);
                let mut v =
                    (cx as u32).wrapping_mul(0x9E37_79B1) ^ (cy as u32).wrapping_mul(0x85EB_CA77);
                v ^= v >> 15;
                v = v.wrapping_mul(0x2C1B_3C6D);
                out.push((v >> 8) as u8);
            }
        }
        out
    }

    #[test]
    fn a_pan_is_found_as_a_coherent_translation() {
        let m = estimate(&plane(160, 90, 0), &plane(160, 90, 2), 160, 90);
        assert!((m.dx - 2.0).abs() < 1e-9, "{m:?}");
        assert!(m.dy.abs() < 1e-9, "{m:?}");
        assert!(m.residual < 1e-9, "{m:?}");
        assert!(m.zoom.abs() < 1e-9, "{m:?}");
    }

    #[test]
    fn identical_frames_have_no_motion() {
        let p = plane(160, 90, 0);
        assert_eq!(estimate(&p, &p, 160, 90).dx, 0.0);
    }

    #[test]
    fn tiny_frames_report_no_motion_rather_than_guessing() {
        let p = vec![7u8; 16 * 16];
        assert_eq!(estimate(&p, &p, 16, 16).dx, 0.0);
    }
}
