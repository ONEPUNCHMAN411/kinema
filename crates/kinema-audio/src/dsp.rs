//! Shared signal-processing primitives: an FFT, a window, and a magnitude spectrum.
//!
//! Everything here is deterministic and allocation-light so the analysis modules built on
//! it (`hear`, `fingerprint`, `mix`) agree with each other bit for bit.

use std::f64::consts::PI;

/// In-place radix-2 FFT. `re` and `im` must have the same power-of-two length.
pub fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    assert!(
        n.is_power_of_two() && im.len() == n,
        "fft length must be a power of two"
    );
    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f64, 0.0f64);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

/// Periodic Hann window of length `n`.
pub fn hann(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos())
        .collect()
}

/// Magnitude spectrum of one windowed frame: `n/2 + 1` bins from DC to Nyquist, scaled so
/// a full-scale sine centred on a bin reads about 1.0. `frame` is zero-padded or truncated
/// to `n`, which must be a power of two.
pub fn magnitude_spectrum(frame: &[f64], n: usize) -> Vec<f64> {
    let w = hann(n);
    let mut re: Vec<f64> = (0..n)
        .map(|i| frame.get(i).copied().unwrap_or(0.0) * w[i])
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    // A unit sine under a Hann window peaks at n/4, so 4/n normalises it to 1.0.
    let scale = 4.0 / n as f64;
    (0..=n / 2)
        .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt() * scale)
        .collect()
}

/// Frequency in Hz of bin `k` for an `n`-point transform at `rate`.
pub fn bin_hz(k: usize, n: usize, rate: f64) -> f64 {
    k as f64 * rate / n as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_lands_in_its_bin_at_unit_magnitude() {
        let n = 1024;
        let k = 64; // exactly on a bin
        let frame: Vec<f64> = (0..n)
            .map(|i| (2.0 * PI * k as f64 * i as f64 / n as f64).sin())
            .collect();
        let m = magnitude_spectrum(&frame, n);
        let peak = m
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();
        assert_eq!(peak.0, k);
        assert!((peak.1 - 1.0).abs() < 0.02, "magnitude {}", peak.1);
    }

    #[test]
    fn parseval_holds_for_the_raw_transform() {
        let n = 256;
        let x: Vec<f64> = (0..n).map(|i| ((i * 7 % 13) as f64) - 6.0).collect();
        let time: f64 = x.iter().map(|v| v * v).sum();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        fft(&mut re, &mut im);
        let freq: f64 = re.iter().zip(&im).map(|(a, b)| a * a + b * b).sum::<f64>() / n as f64;
        assert!((time - freq).abs() < 1e-6 * time, "{time} vs {freq}");
    }
}
