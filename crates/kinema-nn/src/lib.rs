//! Small neural networks worked out on the processor, for the jobs where one is far better than a formula:
//! speech to text, depth from a picture, sharper enlarging. Reads open weights (safetensors, or the plain
//! numbers inside a PyTorch file) and needs no other runtime and no graphics card.

pub mod tflite;
use kinema_sim::par;
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Rows times columns, by rows.
#[derive(Clone, Default)]
pub struct Mat { pub r: usize, pub c: usize, pub v: Vec<f32> }
impl Mat {
    pub fn new(r: usize, c: usize) -> Mat { Mat { r, c, v: vec![0.0; r * c] } }
    pub fn row(&self, i: usize) -> &[f32] { &self.v[i * self.c..(i + 1) * self.c] }
}
/// a times b (or b turned), split over the cores by rows of a.
pub fn mul(a: &Mat, b: &Mat, turned: bool) -> Mat {
    let (inner, cols) = if turned { (b.c, b.r) } else { (b.r, b.c) };
    assert_eq!(a.c, inner);
    let mut out = Mat::new(a.r, cols);
    if a.r == 0 || cols == 0 { return out; }
    // A few rows against a wide matrix split by columns, many rows by rows.
    let jobs = par::cores().max(1);
    if a.r >= jobs {
        let step = a.r.div_ceil(jobs).max(4);
        par::chunks(&mut out.v, step * cols, |k, o| { let rows = o.len() / cols; unsafe { matrixmultiply::sgemm(rows, inner, cols, 1.0, a.v.as_ptr().add(k * step * a.c), a.c as isize, 1, b.v.as_ptr(), if turned { 1 } else { b.c as isize }, if turned { b.c as isize } else { 1 }, 0.0, o.as_mut_ptr(), cols as isize, 1) } });
    } else {
        let step = cols.div_ceil(jobs).max(64);
        let parts = par::map(cols.div_ceil(step), |k| { let n = step.min(cols - k * step); let mut o = vec![0.0f32; a.r * n]; unsafe { matrixmultiply::sgemm(a.r, inner, n, 1.0, a.v.as_ptr(), a.c as isize, 1, b.v.as_ptr().add(if turned { k * step * b.c } else { k * step }), if turned { 1 } else { b.c as isize }, if turned { b.c as isize } else { 1 }, 0.0, o.as_mut_ptr(), n as isize, 1) }; o });
        for (k, p) in parts.iter().enumerate() { let n = step.min(cols - k * step); for i in 0..a.r { out.v[i * cols + k * step..i * cols + k * step + n].copy_from_slice(&p[i * n..(i + 1) * n]); } }
    }
    out
}
pub fn softmax(x: &mut [f32]) { let m = x.iter().copied().fold(f32::MIN, f32::max); let mut s = 0.0; for v in x.iter_mut() { *v = (*v - m).exp(); s += *v; } for v in x { *v /= s; } }
pub fn gelu(x: &mut Mat) { let n = x.c * 8; par::chunks(&mut x.v, n, |_, o| for v in o { let z = f64::from(*v); *v = (0.5 * z * (1.0 + erf(z / std::f64::consts::SQRT_2))) as f32; }); }
/// Abramowitz and Stegun 7.1.26 is not enough for matching weights; this one is good to 1e-7 (W. J. Cody's form by Numerical Recipes).
pub fn erf(x: f64) -> f64 { let t = 1.0 / (1.0 + 0.5 * x.abs()); let y = t * (-x * x - 1.26551223 + t * (1.00002368 + t * (0.37409196 + t * (0.09678418 + t * (-0.18628806 + t * (0.27886807 + t * (-1.13520398 + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277))))))))).exp(); if x >= 0.0 { 1.0 - y } else { y - 1.0 } }

pub struct Lin { pub w: Mat, pub b: Vec<f32> }
impl Lin { pub fn go(&self, x: &Mat) -> Mat { let mut y = mul(x, &self.w, true); if !self.b.is_empty() { for r in y.v.chunks_exact_mut(self.b.len()) { for (a, b) in r.iter_mut().zip(&self.b) { *a += b; } } } y } }
pub struct Norm { pub w: Vec<f32>, pub b: Vec<f32>, pub least: f32 }
impl Norm { pub fn go(&self, x: &Mat) -> Mat { let mut y = x.clone(); let n = self.w.len(); for r in y.v.chunks_exact_mut(n) { let m = r.iter().sum::<f32>() / n as f32; let s = (r.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / n as f32 + self.least).sqrt(); for (k, v) in r.iter_mut().enumerate() { *v = (*v - m) / s * self.w[k] + self.b[k]; } } y } }
pub struct Attn { pub q: Lin, pub k: Lin, pub v: Lin, pub o: Lin, pub heads: usize }
impl Attn {
    /// `past`: keys and values already known. `after`: the row number of the first query, to hide what comes later.
    /// Gives the answer and, when asked, how much each query listened to each key, head by head.
    pub fn go(&self, x: &Mat, k: &Mat, v: &Mat, after: Option<usize>, tell: bool) -> (Mat, Vec<Mat>) {
        let q = self.q.go(x);
        let d = q.c / self.heads;
        let scale = 1.0 / (d as f32).sqrt();
        let parts = par::map(self.heads, |h| {
            let cut = |m: &Mat| { let mut o = Mat::new(m.r, d); for i in 0..m.r { o.v[i * d..(i + 1) * d].copy_from_slice(&m.row(i)[h * d..(h + 1) * d]); } o };
            let (q, k, v) = (cut(&q), cut(k), cut(v));
            let mut w = Mat::new(q.r, k.r);
            unsafe { matrixmultiply::sgemm(q.r, d, k.r, scale, q.v.as_ptr(), d as isize, 1, k.v.as_ptr(), 1, d as isize, 0.0, w.v.as_mut_ptr(), k.r as isize, 1) };
            for (i, r) in w.v.chunks_exact_mut(k.r).enumerate() { if let Some(a) = after { for v in r.iter_mut().skip(a + i + 1) { *v = f32::MIN; } } softmax(r); }
            let mut o = Mat::new(q.r, d);
            unsafe { matrixmultiply::sgemm(q.r, k.r, d, 1.0, w.v.as_ptr(), k.r as isize, 1, v.v.as_ptr(), d as isize, 1, 0.0, o.v.as_mut_ptr(), d as isize, 1) };
            (o, if tell { w } else { Mat::default() })
        });
        let mut all = Mat::new(q.r, q.c);
        for (h, (p, _)) in parts.iter().enumerate() { for i in 0..q.r { all.v[i * q.c + h * d..i * q.c + (h + 1) * d].copy_from_slice(p.row(i)); } }
        (self.o.go(&all), parts.into_iter().map(|p| p.1).collect())
    }
}

/// 16-bit floats.
pub fn half(h: u16) -> f32 { let (s, e, m) = (u32::from(h >> 15) << 31, u32::from(h >> 10 & 31), u32::from(h & 1023)); if e == 0 { let v = m as f32 / 16_777_216.0; if s != 0 { -v } else { v } } else if e == 31 { f32::from_bits(s | 0x7F80_0000 | m << 13) } else { f32::from_bits(s | (e + 112) << 23 | m << 13) } }

/// A safetensors file, read piece by piece.
pub struct Weights { f: File, head: Value, start: u64, name: String, /** Put before every name. */ pub under: String }
impl Weights {
    pub fn open(p: &Path) -> Result<Weights, String> {
        let bad = |e: String| format!("{}: {e}", p.display());
        let mut f = File::open(p).map_err(|e| bad(e.to_string()))?;
        let mut n = [0u8; 8];
        f.read_exact(&mut n).map_err(|e| bad(e.to_string()))?;
        let n = u64::from_le_bytes(n);
        if n > 50_000_000 { return Err(bad("not a safetensors file".into())); }
        let mut h = vec![0u8; n as usize];
        f.read_exact(&mut h).map_err(|e| bad(e.to_string()))?;
        Ok(Weights { f, head: serde_json::from_slice(&h).map_err(|e| bad(e.to_string()))?, start: 8 + n, name: p.display().to_string(), under: String::new() })
    }
    pub fn has(&self, name: &str) -> bool { self.head.get(format!("{}{name}", self.under)).is_some() }
    /// The first size is the rows, everything else one row.
    pub fn get(&mut self, name: &str) -> Result<Mat, String> {
        let name = format!("{}{name}", self.under);
        let t = &self.head[&name];
        let o: Vec<u64> = t["data_offsets"].as_array().ok_or_else(|| format!("{} has no {name}", self.name))?.iter().filter_map(Value::as_u64).collect();
        let mut b = vec![0u8; (o[1] - o[0]) as usize];
        self.f.seek(SeekFrom::Start(self.start + o[0])).and_then(|_| self.f.read_exact(&mut b)).map_err(|e| format!("{name}: {e}"))?;
        let v: Vec<f32> = match t["dtype"].as_str() { Some("F32") => floats(&b), Some("F16") => b.as_chunks::<2>().0.iter().map(|c| half(u16::from_le_bytes([c[0], c[1]]))).collect(), d => return Err(format!("{name} is stored as {d:?}")) };
        let r = t["shape"].as_array().and_then(|s| s.first()).and_then(Value::as_u64).map_or(1, |v| v as usize);
        Ok(Mat { r, c: v.len() / r.max(1), v })
    }
    pub fn lin(&mut self, p: &str) -> Result<Lin, String> { let b = format!("{p}.bias"); Ok(Lin { w: self.get(&format!("{p}.weight"))?, b: if self.has(&b) { self.get(&b)?.v } else { vec![] } }) }
    pub fn norm(&mut self, p: &str, least: f32) -> Result<Norm, String> { Ok(Norm { w: self.get(&format!("{p}.weight"))?.v, b: self.get(&format!("{p}.bias"))?.v, least }) }
}
fn floats(b: &[u8]) -> Vec<f32> { b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }

/// The numbers in a PyTorch file, in the order they were saved, without running anything in it: such a file is a
/// zip with one stored entry a list (`<name>/data/0`, `1`, ...).
pub fn torch_lists(p: &Path) -> Result<Vec<Vec<f32>>, String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let bad = || format!("{} is not a PyTorch file with stored lists", p.display());
    let u16_ = |i: usize| b.get(i..i + 2).map(|c| u16::from_le_bytes([c[0], c[1]]) as usize);
    let u32_ = |i: usize| b.get(i..i + 4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize);
    let end = (0..b.len().saturating_sub(21)).rev().find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let (count, mut at) = (u16_(end + 10).ok_or_else(bad)?, u32_(end + 16).ok_or_else(bad)?);
    let mut out: Vec<(usize, Vec<f32>)> = Vec::new();
    for _ in 0..count {
        let g = |o: usize| u16_(at + o).ok_or_else(bad);
        let (how, n, e, c) = (g(10)?, g(28)?, g(30)?, g(32)?);
        let (size, local) = (u32_(at + 24).ok_or_else(bad)?, u32_(at + 42).ok_or_else(bad)?);
        let name = std::str::from_utf8(b.get(at + 46..at + 46 + n).ok_or_else(bad)?).map_err(|_| bad())?;
        if let Some(k) = name.rsplit_once("/data/").and_then(|(_, k)| k.parse::<usize>().ok()) {
            if how != 0 { return Err(bad()); }
            let from = local + 30 + u16_(local + 26).ok_or_else(bad)? + u16_(local + 28).ok_or_else(bad)?;
            out.push((k, floats(b.get(from..from + size).ok_or_else(bad)?)));
        }
        at += 46 + n + e + c;
    }
    if out.is_empty() { return Err(bad()); }
    out.sort_by_key(|o| o.0);
    Ok(out.into_iter().map(|o| o.1).collect())
}

/// Folder of a network: a path that holds `file`, or a name under ~/.kinema/models (KINEMA_MODELS).
pub fn find(name: &str, file: &str) -> Result<PathBuf, PathBuf> {
    if Path::new(name).join(file).is_file() { return Ok(PathBuf::from(name)); }
    let home = std::env::var("KINEMA_MODELS").map(PathBuf::from).or_else(|_| std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map(|h| Path::new(&h).join(".kinema/models"))).unwrap_or_else(|_| PathBuf::from(".kinema/models"));
    let d = home.join(name);
    if d.join(file).is_file() { Ok(d) } else { Err(d) }
}

/// Layers of a picture, one after the other.
#[derive(Clone, Default)]
pub struct Map { pub n: usize, pub h: usize, pub w: usize, pub v: Vec<f32> }
impl Map {
    pub fn new(n: usize, h: usize, w: usize) -> Map { Map { n, h, w, v: vec![0.0; n * h * w] } }
    pub fn layer(&self, k: usize) -> &[f32] { &self.v[k * self.h * self.w..(k + 1) * self.h * self.w] }
    pub fn relu(mut self) -> Map { for v in &mut self.v { *v = v.max(0.0); } self }
    pub fn plus(mut self, o: &Map) -> Map { for (a, b) in self.v.iter_mut().zip(&o.v) { *a += b; } self }
    /// Between pixels in a straight line; corners stay corners.
    pub fn stretch(&self, h: usize, w: usize) -> Map {
        if (h, w) == (self.h, self.w) { return self.clone(); }
        let (ky, kx) = (if h > 1 { (self.h - 1) as f32 / (h - 1) as f32 } else { 0.0 }, if w > 1 { (self.w - 1) as f32 / (w - 1) as f32 } else { 0.0 });
        let mut o = Map::new(self.n, h, w);
        par::chunks(&mut o.v, h * w, |k, o| { let s = self.layer(k); for y in 0..h { let fy = y as f32 * ky; let a = (fy as usize).min(self.h - 1); let b = (a + 1).min(self.h - 1); let v = fy - a as f32; for x in 0..w { let fx = x as f32 * kx; let c = (fx as usize).min(self.w - 1); let d = (c + 1).min(self.w - 1); let u = fx - c as f32; let t = s[a * self.w + c] * (1.0 - u) + s[a * self.w + d] * u; let q = s[b * self.w + c] * (1.0 - u) + s[b * self.w + d] * u; o[y * w + x] = t * (1.0 - v) + q * v; } } });
        o
    }
}

/// A convolution with a square window. `alone`: do not spread it over the cores (the caller already does).
pub struct Conv { pub w: Mat, pub b: Vec<f32>, pub size: usize, pub step: usize, pub pad: usize }
impl Conv {
    pub fn new(l: Lin, size: usize, step: usize, pad: usize) -> Conv { Conv { w: l.w, b: l.b, size, step, pad } }
    pub fn go(&self, x: &Map, alone: bool) -> Map {
        let (k, out) = (self.size, self.w.r);
        let (h, w) = ((x.h + 2 * self.pad - k) / self.step + 1, (x.w + 2 * self.pad - k) / self.step + 1);
        let mut o = Map::new(out, h, w);
        let rows = if alone { (4096 / w).clamp(1, h) } else { h.div_ceil(par::cores() * 2).max(1) };
        let band = |b: usize| -> Vec<f32> {
            let (y0, y1) = (b * rows, ((b + 1) * rows).min(h));
            let n = (y1 - y0) * w;
            // Every window as a column.
            let mut c = vec![0.0f32; x.n * k * k * n];
            for l in 0..x.n { let s = x.layer(l); for j in 0..k { for i in 0..k { let d = &mut c[((l * k + j) * k + i) * n..][..n]; for y in y0..y1 { let sy = (y * self.step + j) as isize - self.pad as isize; if sy < 0 || sy >= x.h as isize { continue; } let r = &s[sy as usize * x.w..(sy as usize + 1) * x.w]; let d = &mut d[(y - y0) * w..(y - y0 + 1) * w]; if self.step == 1 { let off = i as isize - self.pad as isize; let from = (-off).max(0) as usize; let to = ((x.w as isize - off).min(w as isize)).max(0) as usize; if to > from { d[from..to].copy_from_slice(&r[(from as isize + off) as usize..(to as isize + off) as usize]); } } else { for (q, v) in d.iter_mut().enumerate() { let sx = (q * self.step + i) as isize - self.pad as isize; if sx >= 0 && sx < x.w as isize { *v = r[sx as usize]; } } } } } } }
            let mut r = vec![0.0f32; out * n];
            unsafe { matrixmultiply::sgemm(out, x.n * k * k, n, 1.0, self.w.v.as_ptr(), (x.n * k * k) as isize, 1, c.as_ptr(), n as isize, 1, 0.0, r.as_mut_ptr(), n as isize, 1) };
            if !self.b.is_empty() { for (l, b) in r.chunks_exact_mut(n).zip(&self.b) { for v in l { *v += b; } } }
            r
        };
        let bands = h.div_ceil(rows);
        let got: Vec<Vec<f32>> = if alone { (0..bands).map(band).collect() } else { par::map(bands, band) };
        for (b, r) in got.iter().enumerate() { let (y0, n) = (b * rows, r.len() / out); for l in 0..out { o.v[(l * h + y0) * w..][..n].copy_from_slice(&r[l * n..(l + 1) * n]); } }
        o
    }
    /// The other way round: every pixel becomes `step` by `step` pixels (window as large as the step).
    pub fn grow(&self, x: &Map) -> Map {
        let k = self.size;
        let out = self.w.c / (k * k);
        let mut o = Map::new(out, x.h * k, x.w * k);
        let (h, w) = (x.h, x.w);
        par::chunks(&mut o.v, h * k * w * k, |l, o| { for from in 0..x.n { let s = x.layer(from); let m = &self.w.row(from)[l * k * k..(l + 1) * k * k]; for y in 0..h { for px in 0..w { let v = s[y * w + px]; for j in 0..k { for i in 0..k { o[(y * k + j) * w * k + px * k + i] += v * m[j * k + i]; } } } } } if let Some(b) = self.b.get(l) { for v in o { *v += b; } } });
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn products_agree_with_sums() {
        let f = |n: usize| (0..n).map(|i| ((i * 37 + 11) % 101) as f32 / 50.0 - 1.0).collect::<Vec<_>>();
        for (r, k, c) in [(3usize, 5usize, 700usize), (90, 40, 7), (1, 64, 300)] {
            let a = Mat { r, c: k, v: f(r * k) };
            let b = Mat { r: k, c, v: f(k * c) };
            let t = Mat { r: c, c: k, v: (0..c * k).map(|i| b.v[(i % k) * c + i / k]).collect() };
            for y in [mul(&a, &b, false), mul(&a, &t, true)] { for (i, j) in [(0, 0), (r - 1, c - 1), (r / 2, c / 3)] { let w: f32 = (0..k).map(|q| a.v[i * k + q] * b.v[q * c + j]).sum(); assert!((y.v[i * c + j] - w).abs() < 1e-3); } }
        }
        assert!((erf(0.5) - 0.520_499_877_8).abs() < 2e-7 && (half(0x3C00) - 1.0).abs() < 1e-9 && (half(0xC100) + 2.5).abs() < 1e-9);
    }
    #[test]
    fn a_window_moves_as_it_should() {
        let x = Map { n: 2, h: 5, w: 6, v: (0..60).map(|i| ((i * 13) % 17) as f32 / 5.0).collect() };
        let w = Mat { r: 3, c: 18, v: (0..54).map(|i| ((i * 7) % 11) as f32 / 6.0 - 0.8).collect() };
        for (step, alone) in [(1usize, false), (1, true), (2, false)] {
            let c = Conv { w: w.clone(), b: vec![0.5, -0.25, 0.0], size: 3, step, pad: 1 };
            let y = c.go(&x, alone);
            for (o, j, i) in [(0usize, 0usize, 0usize), (2, y.h - 1, y.w - 1), (1, 1, 2)] {
                let mut s = c.b[o];
                for l in 0..2 { for b in 0..3 { for a in 0..3 { let (p, q) = ((j * step + b) as isize - 1, (i * step + a) as isize - 1); if p >= 0 && q >= 0 && p < 5 && q < 6 { s += x.v[(l * 5 + p as usize) * 6 + q as usize] * w.v[o * 18 + (l * 3 + b) * 3 + a]; } } } }
                assert!((y.v[(o * y.h + j) * y.w + i] - s).abs() < 1e-4, "{step} {o} {j} {i}");
            }
        }
        let g = Conv { w: Mat { r: 2, c: 4, v: vec![1.0, 2.0, 3.0, 4.0, 0.0, 0.0, 0.0, 1.0] }, b: vec![], size: 2, step: 2, pad: 0 }.grow(&x);
        assert_eq!((g.n, g.h, g.w), (1, 10, 12));
        assert!((g.v[13] - (x.v[0] * 4.0 + x.v[30])).abs() < 1e-5);
        assert!((x.stretch(9, 11).v[0] - x.v[0]).abs() < 1e-6 && (x.stretch(9, 11).v[98] - x.v[29]).abs() < 1e-5);
    }
}
