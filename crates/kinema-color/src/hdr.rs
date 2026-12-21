//! Fitting scene light into an HDR display's range: the BT.2390 tone curve.

use crate::{nits_to_pq, pq_to_nits, Rgb, DIFFUSE_WHITE_NITS};

/// Roll highlights off to `peak_nits`. Linear in, linear out (1.0 = diffuse white, 203 cd/m2).
/// Everything below the knee (about 300 cd/m2 on a 1000 cd/m2 display) is untouched. The brightest
/// channel sets one gain for all three, so highlights keep their hue instead of drifting.
pub fn roll_off(v: Rgb, peak_nits: f64) -> Rgb {
    let top = v[0].max(v[1]).max(v[2]);
    if top <= 0.0 {
        return v;
    }
    let max = nits_to_pq(peak_nits);
    let knee = 1.5 * max - 0.5;
    let e = nits_to_pq(top * DIFFUSE_WHITE_NITS);
    if e <= knee || knee >= 1.0 {
        return v;
    }
    let t = (e - knee) / (1.0 - knee);
    let (t2, t3) = (t * t, t * t * t);
    let p = (2.0 * t3 - 3.0 * t2 + 1.0) * knee + (t3 - 2.0 * t2 + t) * (1.0 - knee) + (3.0 * t2 - 2.0 * t3) * max;
    let gain = pq_to_nits(p) / DIFFUSE_WHITE_NITS / top;
    v.map(|c| c * gain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midtones_are_untouched_and_highlights_land_on_the_peak() {
        assert_eq!(roll_off([1.0, 0.5, 0.2], 1000.0), [1.0, 0.5, 0.2]);
        let sun = roll_off([50_000.0; 3], 1000.0);
        assert!((sun[0] * DIFFUSE_WHITE_NITS - 1000.0).abs() < 0.5, "{sun:?}");
        let mut last = 0.0;
        for i in 0..4000 {
            let y = roll_off([1.01f64.powi(i / 4) * 0.01; 3], 1000.0)[0];
            assert!(y >= last - 1e-9);
            last = y;
        }
        let c = roll_off([20.0, 5.0, 1.0], 1000.0);
        assert!((c[1] / c[0] - 0.25).abs() < 1e-9);
    }
}
