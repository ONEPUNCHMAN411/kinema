//! Convolution: a sound as it would be in a recorded or computed room.

use crate::chain::Planes;
use crate::dsp::fft;

/// Multiply two sounds packed as the real and imaginary part of one transform.
fn both(a: &(Vec<f64>, Vec<f64>), b: &(Vec<f64>, Vec<f64>)) -> (Vec<f64>, Vec<f64>) { (0..a.0.len()).map(|i| (a.0[i] * b.0[i] - a.1[i] * b.1[i], a.0[i] * b.1[i] + a.1[i] * b.0[i])).unzip() }
/// Backwards transform by swapping the parts.
fn back(mut x: (Vec<f64>, Vec<f64>)) -> (Vec<f64>, Vec<f64>) { let n = x.0.len() as f64; fft(&mut x.1, &mut x.0); for v in x.0.iter_mut().chain(&mut x.1) { *v /= n; } x }

pub fn convolve(x: &[f64], ir: &[f64]) -> Vec<f64> {
    if x.is_empty() || ir.is_empty() { return vec![]; }
    let total = x.len() + ir.len() - 1;
    let n = (ir.len() * 2).max(4096).next_power_of_two().min(total.next_power_of_two().max(4096));
    let step = n - ir.len() + 1;
    let mut h = (ir.to_vec(), vec![0.0; n]);
    h.0.resize(n, 0.0);
    fft(&mut h.0, &mut h.1);
    let mut out = vec![0.0; total];
    // Both sounds are real, so two blocks travel in one transform.
    for (k, pair) in x.chunks(step * 2).enumerate() {
        let (a, b) = pair.split_at(step.min(pair.len()));
        let mut f = (a.to_vec(), b.to_vec());
        f.0.resize(n, 0.0);
        f.1.resize(n, 0.0);
        fft(&mut f.0, &mut f.1);
        let (re, im) = back(both(&f, &h));
        for (part, at) in [(re, 2 * k * step), (im, (2 * k + 1) * step)] { for (i, v) in part.iter().enumerate() { if let Some(o) = out.get_mut(at + i) { *o += v; } } }
    }
    out
}

/// Every channel of a sound through a room. One channel in fills all channels of the room.
pub fn through(x: &Planes, ir: &Planes) -> Planes {
    let pairs: Vec<(usize, usize)> = (0..ir.len().max(x.len())).map(|c| (c.min(x.len() - 1), c.min(ir.len() - 1))).collect();
    kinema_sim::par::map(pairs.len(), |i| convolve(&x[pairs[i].0], &ir[pairs[i].1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_as_adding_every_echo_by_hand() {
        let r = |i: usize| ((i * 7919 + 13) % 1009) as f64 / 504.5 - 1.0;
        let (x, h): (Vec<f64>, Vec<f64>) = ((0..9000).map(r).collect(), (0..1300).map(|i| r(i + 77) * (-(i as f64) / 300.0).exp()).collect());
        let y = convolve(&x, &h);
        assert_eq!(y.len(), 10299);
        for n in [0usize, 1, 700, 4095, 4096, 8999, 10298] { let want: f64 = (0..h.len()).filter(|k| n >= *k && n - k < x.len()).map(|k| h[k] * x[n - k]).sum(); assert!((y[n] - want).abs() < 1e-8, "{n}: {} {want}", y[n]); }
    }
}
