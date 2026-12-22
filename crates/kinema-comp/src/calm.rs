//! Takes the grain out of a traced film without its pictures starting to swim. Each picture is first joined with its neighbours in time,
//! found again by the movement layer; then the network of the film renderer cleans it; then what is still restless from one picture to the
//! next is settled. Light is separated from the colour of things all the while, so fine pictures on them stay sharp.
use crate::exr::Exr;
use kinema_nn::{Conv, Lin, Map, Mat};
use kinema_sim::par;
use std::{collections::HashMap, sync::Arc};

type V3 = [f32; 3];
const TO_SRGB: [[f32; 3]; 3] = [[1.704_859, -0.621_715, -0.083_299], [-0.130_078, 1.140_734, -0.010_560], [-0.023_964, -0.128_976, 1.153_014]];
const TO_ACES: [[f32; 3]; 3] = [[0.613_097_4, 0.339_523_1, 0.047_379_5], [0.070_193_7, 0.916_353_9, 0.013_452_4], [0.020_615_6, 0.109_569_8, 0.869_814_6]];
fn turn(m: &[[f32; 3]; 3], v: V3) -> V3 { std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]) }
fn lum(v: V3) -> f32 { 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2] }

/// What cleaning needs of one frame.
pub struct Frame { pub w: usize, pub h: usize, light: Vec<V3>, plain: Vec<V3>, normal: Vec<V3>, z: Vec<f32>, motion: Vec<[f32; 2]>, noise: Vec<f32>, /** Light without the colour of things, and its mean and doubt around each place. */ bare: Vec<V3>, /** The colour of things, smoothed a little: tells one thing from another without its own grain. */ tint: Vec<V3>, soft: Vec<V3>, doubt: Vec<f32> }
impl Frame {
    /// From `kc render --exr beauty,albedo,normal,depth,motion,noise` of a FilmCanvas with clean={false}.
    pub fn read(e: &Exr) -> Result<Frame, String> {
        let (w, h) = (e.width, e.height); let ch = |n: &str| e.channels.get(n).ok_or_else(|| format!("the picture has no layer `{n}`; render it with --exr beauty,albedo,normal,depth,motion,noise and clean={{false}}")); let three = |a: &str, b: &str, c: &str| -> Result<Vec<V3>, String> { let (a, b, c) = (ch(a)?, ch(b)?, ch(c)?); Ok((0..w * h).map(|i| [a[i], b[i], c[i]]).collect()) }; let two = |a: &str, b: &str| -> Result<Vec<[f32; 2]>, String> { let (a, b) = (ch(a)?, ch(b)?); Ok((0..w * h).map(|i| [a[i], -b[i]]).collect()) };
        let light: Vec<V3> = three("R", "G", "B")?.into_iter().map(|v| turn(&TO_SRGB, v)).collect(); let plain: Vec<V3> = three("albedo.R", "albedo.G", "albedo.B")?.into_iter().map(|v| turn(&TO_SRGB, v).map(|x| x.clamp(0.0, 1.0))).collect(); let mut f = Frame { w, h, light, plain, normal: three("N.X", "N.Y", "N.Z")?, z: ch("Z")?.clone(), motion: two("motion.X", "motion.Y")?, noise: ch("noise.Y")?.clone(), bare: vec![], tint: vec![], soft: vec![], doubt: vec![] }; f.settle(); Ok(f)
    }
    fn settle(&mut self) {
        // A lone spark, much brighter than everything around it, is brought down to its surroundings.
        let (w, h) = (self.w, self.h); let l: Vec<f32> = self.light.iter().map(|v| lum(*v)).collect(); let near = |x: usize, y: usize, f: &mut dyn FnMut(usize)| for j in y.saturating_sub(1)..(y + 2).min(h) { for i in x.saturating_sub(1)..(x + 2).min(w) { if (i, j) != (x, y) { f(j * w + i); } } }; let mut light = std::mem::take(&mut self.light); for y in 0..h { for x in 0..w { let i = y * w + x; let (mut a, mut b) = (0.0f32, 0.0f32); near(x, y, &mut |k| { if l[k] > a { b = a; a = l[k]; } else if l[k] > b { b = l[k]; } }); let most = b * 2.0 + 1e-4; if l[i] > most && self.noise[i] > 0.25 * l[i] { let k = most / l[i]; light[i] = light[i].map(|v| v * k); self.noise[i] *= k; } } } self.light = light;
        self.tint = boxed3(&self.plain, w, h, 1);
        self.bare = self.light.iter().zip(&self.plain).map(|(l, a)| std::array::from_fn(|c| l[c] / a[c].max(0.02))).collect(); let v: Vec<f32> = self.noise.iter().zip(&self.plain).map(|(n, a)| (n / lum(*a).max(0.02)).powi(2)).collect(); self.soft = boxed3(&self.bare, w, h, 3); self.doubt = boxed(&v, w, h, 3).into_iter().map(|v| v / 49.0).collect();
    }
}
/// Catmull-Rom weights for a place between the second and third of four.
fn curve(t: f32) -> [f32; 4] { let (a, b) = (t * t, t * t * t); [-0.5 * b + a - 0.5 * t, 1.5 * b - 2.5 * a + 1.0, -1.5 * b + 2.0 * a + 0.5 * t, 0.5 * b - 0.5 * a] }
/// Mean over a square of 2r + 1.
fn boxed(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> { let pass = |v: &[f32], w: usize, h: usize| -> Vec<f32> { let mut o = vec![0.0; w * h]; par::chunks(&mut o, w, |y, row| { let s = &v[y * w..(y + 1) * w]; let mut sum = 0.0f64; let mut n = 0.0f64; for x in 0..r.min(w) { sum += f64::from(s[x]); n += 1.0; } for x in 0..w { if x + r < w { sum += f64::from(s[x + r]); n += 1.0; } if x > r { sum -= f64::from(s[x - r - 1]); n -= 1.0; } row[x] = (sum / n) as f32; } }); o }; let flip = |v: &[f32], w: usize, h: usize| -> Vec<f32> { let mut o = vec![0.0; w * h]; par::chunks(&mut o, h, |x, c| for (y, k) in c.iter_mut().enumerate() { *k = v[y * w + x]; }); o }; let a = pass(v, w, h); flip(&pass(&flip(&a, w, h), h, w), h, w) }

fn boxed3(v: &[V3], w: usize, h: usize, r: usize) -> Vec<V3> { let t: Vec<Vec<f32>> = (0..3).map(|c| boxed(&v.iter().map(|v| v[c]).collect::<Vec<_>>(), w, h, r)).collect(); (0..w * h).map(|i| [t[0][i], t[1][i], t[2][i]]).collect() }

pub struct Settings { /** Pictures before and after that help. */ pub reach: i64, /** Share of the grain left in. */ pub keep: f32, /** Off: only the network, for comparison. */ pub time: bool, /** Off: only the pictures in time, no network. */ pub network: bool }
impl Default for Settings { fn default() -> Self { Settings { reach: 2, keep: 0.0, time: true, network: true } } }
/// Cleans a run of frames; `load` gives a frame, or nothing where the film has none.
pub struct Calm<'a> { load: Box<dyn Fn(i64) -> Result<Option<Frame>, String> + 'a>, net: Net, s: Settings, raw: HashMap<i64, Option<Arc<Frame>>>, back: HashMap<i64, Arc<Vec<[f32; 2]>>>, clean: HashMap<i64, Arc<Vec<V3>>>, plain: HashMap<i64, Arc<Vec<V3>>> }
impl<'a> Calm<'a> {
    pub fn new(load: impl Fn(i64) -> Result<Option<Frame>, String> + 'a, s: Settings) -> Result<Calm<'a>, String> { Ok(Calm { load: Box::new(load), net: Net::open()?, s, raw: HashMap::new(), back: HashMap::new(), clean: HashMap::new(), plain: HashMap::new() }) }
    fn frame(&mut self, t: i64) -> Result<Option<Arc<Frame>>, String> { if let Some(f) = self.raw.get(&t) { return Ok(f.clone()); } let f = (self.load)(t)?.map(Arc::new); self.raw.insert(t, f.clone()); Ok(f) }
    /// For each place of frame `t`, how far away it was on the frame before: the movement layer read the other way round.
    fn before(&mut self, t: i64) -> Result<Arc<Vec<[f32; 2]>>, String> {
        if let Some(b) = self.back.get(&t) { return Ok(b.clone()); } let p = self.frame(t - 1)?.ok_or("a frame before is missing")?; let (w, h) = (p.w, p.h); let mut o = vec![[f32::NAN; 2]; w * h]; let mut near = vec![f32::MAX; w * h];
        for y in 0..h { for x in 0..w { let i = y * w + x; let m = p.motion[i]; let (tx, ty) = (x as f32 + m[0], y as f32 + m[1]); if !(tx > -1.0 && ty > -1.0 && tx < w as f32 && ty < h as f32) { continue; } let z = if p.z[i] > 0.0 { p.z[i] } else { 1e9 }; for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let (qx, qy) = (tx.floor() as i64 + a, ty.floor() as i64 + b); if qx < 0 || qy < 0 || qx >= w as i64 || qy >= h as i64 || (qx as f32 - tx).abs() > 0.75 || (qy as f32 - ty).abs() > 0.75 { continue; } let k = qy as usize * w + qx as usize; if z < near[k] { near[k] = z; o[k] = [-m[0], -m[1]]; } } } }
        let b = Arc::new(o); self.back.insert(t, b.clone()); Ok(b)
    }
    /// Where each place of frame `t` is on frame `s`; NaN where it cannot be known.
    fn way(&mut self, t: i64, s: i64) -> Result<Vec<[f32; 2]>, String> {
        let f = self.frame(t)?.ok_or("a frame is missing")?; let (w, h) = (f.w, f.h); let mut at: Vec<[f32; 2]> = (0..w * h).map(|i| [(i % w) as f32, (i / w) as f32]).collect(); let mut k = t; while k != s { let step: Arc<Vec<[f32; 2]>> = if s > t { Arc::new(self.frame(k)?.ok_or("a frame is missing")?.motion.clone()) } else { self.before(k)? }; par::chunks(&mut at, w, |_, row| for p in row { if p[0].is_nan() { continue; } let (x, y) = (p[0].round(), p[1].round()); if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 { *p = [f32::NAN; 2]; continue; } let m = step[y as usize * w + x as usize]; *p = [p[0] + m[0], p[1] + m[1]]; }); k += (s - t).signum(); } Ok(at)
    }
    /// Frame `t` with its neighbours laid over it. `of`: the light to lay over (without the colour of things); `doubt`: how much two pictures of the same place may differ.
    fn joined(&mut self, t: i64, own: &[V3], of: &HashMap<i64, Arc<Vec<V3>>>, strict: Option<f32>) -> Result<Vec<V3>, String> {
        let f = self.frame(t)?.ok_or("a frame is missing")?; let (w, h) = (f.w, f.h); let mut sum: Vec<[f32; 4]> = own.iter().map(|v| [v[0], v[1], v[2], 1.0]).collect(); let smooth = |v: &[V3]| boxed3(v, w, h, 1); let mine = strict.map(|_| smooth(own));
        let mut others: Vec<i64> = of.keys().copied().filter(|s| *s != t).collect(); others.sort_unstable(); for s in others { let g = self.frame(s)?.ok_or("a frame is missing")?; let way = self.way(t, s)?; let there = &of[&s]; let theirs = strict.map(|_| smooth(there));
            par::chunks(&mut sum, w, |y, row| for (x, o) in row.iter_mut().enumerate() {
                let p = way[y * w + x]; if p[0].is_nan() || p[0] < 0.0 || p[1] < 0.0 || p[0] > (w - 1) as f32 || p[1] > (h - 1) as f32 { continue; } let i = y * w + x; let (fx, fy) = (p[0].fract(), p[1].fract()); let (x0, y0) = (p[0] as usize, p[1] as usize); let mut c = [0.0f32; 3]; let (mut k, mut soft, mut doubt) = (0.0, [0.0f32; 3], 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let q = (y0 + dy).min(h - 1) * w + (x0 + dx).min(w - 1); let mut a = (if dx == 1 { fx } else { 1.0 - fx }) * (if dy == 1 { fy } else { 1.0 - fy }); if a < 1e-4 { continue; } let (n, m) = (f.normal[i], g.normal[q]); let turned = 1.0 - (n[0] * m[0] + n[1] * m[1] + n[2] * m[2]).min(1.0); let (b, d) = (f.tint[i], g.tint[q]); let other = (b[0] - d[0]).abs() + (b[1] - d[1]).abs() + (b[2] - d[2]).abs(); let far = if f.z[i] > 0.0 && g.z[q] > 0.0 { (f.z[i] / g.z[q]).ln().abs() } else if f.z[i] == g.z[q] { 0.0 } else { 9.0 }; a *= (-turned * 12.0 - (other * 6.0).powi(2) - (far * 5.0).powi(2)).exp(); if a < 1e-3 { continue; } for (o, v) in c.iter_mut().zip(there[q]) { *o += a * v; } k += a; let l = if let Some(l) = &theirs { l[q] } else { doubt += a * g.doubt[q]; g.soft[q] }; for (o, v) in soft.iter_mut().zip(l) { *o += a * v; } }
                // Where the place is surely there, it is read with a sharp curve through sixteen pixels: a straight mix of four would soften the film a little with every picture.
                if k > 0.85 && x0 > 0 && y0 > 0 && x0 + 2 < w && y0 + 2 < h { let (cx, cy) = (curve(fx), curve(fy)); let mut e = [0.0f32; 3]; for (j, b) in cy.iter().enumerate() { for (i, a) in cx.iter().enumerate() { let v = there[(y0 + j - 1) * w + x0 + i - 1]; for q in 0..3 { e[q] += a * b * v[q]; } } } let (lo, hi) = [0, 1, w, w + 1].iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(l, m), o| { let v = there[y0 * w + x0 + o]; (std::array::from_fn(|q| l[q].min(v[q])), std::array::from_fn(|q| m[q].max(v[q]))) }); for q in 0..3 { let room = 0.25 * (hi[q] - lo[q]); c[q] = e[q].clamp(lo[q] - room, hi[q] + room) * k; } }
                if k < 1e-3 { continue; } let (soft, doubt) = (soft.map(|v| v / k), doubt / k); let apart = |m: V3| (0..3).map(|q| (m[q] - soft[q]).abs()).fold(0.0f32, f32::max); let trust = match (strict, &mine) { (Some(s), Some(m)) => { let e = apart(m[i]) / (0.5 * (lum(m[i]) + lum(soft)) + 1e-3); (-(e / s).powi(2)).exp() } _ => { let e = apart(f.soft[i]).powi(2); let v = f.doubt[i] + doubt; (-(e - v).max(0.0) / (0.6 * v + (0.015 * (lum(f.soft[i]) + lum(soft))).powi(2) + 1e-9)).exp() } }; let a = k.min(1.0) * trust; for q in 0..3 { o[q] += a * c[q] / k; } o[3] += a;
            }); }
        Ok(sum.into_iter().map(|v| [v[0] / v[3], v[1] / v[3], v[2] / v[3]]).collect())
    }
    /// The colour of things, joined over time too: at few samples its edges are as restless as the light.
    fn coloured(&mut self, t: i64) -> Result<Arc<Vec<V3>>, String> { if let Some(p) = self.plain.get(&t) { return Ok(p.clone()); } let f = self.frame(t)?.ok_or_else(|| format!("frame {t} is missing"))?; let p = if self.s.time { let mut of = HashMap::new(); for s in self.around(t, self.s.reach.min(1))? { of.insert(s, Arc::new(self.frame(s)?.expect("there").plain.clone())); } Arc::new(self.joined(t, &f.plain, &of, Some(0.3))?) } else { Arc::new(f.plain.clone()) }; self.plain.insert(t, p.clone()); Ok(p) }
    fn around(&mut self, t: i64, r: i64) -> Result<Vec<i64>, String> { let mut o = vec![t]; for d in [-1, 1] { for k in 1..=r { if self.frame(t + d * k)?.is_none() { break; } o.push(t + d * k); } } Ok(o) }
    fn cleaned(&mut self, t: i64) -> Result<Arc<Vec<V3>>, String> {
        if let Some(c) = self.clean.get(&t) { return Ok(c.clone()); } let f = self.frame(t)?.ok_or_else(|| format!("frame {t} is missing"))?; let bare = if self.s.time { let mut of = HashMap::new(); for s in self.around(t, self.s.reach)? { of.insert(s, Arc::new(self.frame(s)?.expect("there").bare.clone())); } self.joined(t, &f.bare, &of, None)? } else { f.bare.clone() }; let plain = self.coloured(t)?; let light: Vec<V3> = bare.iter().zip(plain.iter()).map(|(l, a)| std::array::from_fn(|c| l[c] * a[c].max(0.02))).collect();
                let c = if self.s.network { self.net.clean(&light, &plain, &f.normal, f.w, f.h) } else { light.clone() }; let c = Arc::new(c.iter().zip(plain.iter()).map(|(l, a)| std::array::from_fn(|c| l[c] / a[c].max(0.02))).collect::<Vec<V3>>()); self.clean.insert(t, c.clone()); Ok(c)
    }
    /// Frame `t`, clean, in ACEScg.
    pub fn at(&mut self, t: i64) -> Result<Vec<V3>, String> {
        let own = self.cleaned(t)?; let f = self.frame(t)?.expect("there"); let done = if self.s.time && self.s.network { let mut of = HashMap::new(); for s in self.around(t, self.s.reach)? { of.insert(s, self.cleaned(s)?); } self.joined(t, &own, &of, Some(0.12))? } else { own.to_vec() };
        let plain = self.coloured(t)?; let old = t - 2 * self.s.reach; self.plain.retain(|k, _| *k > old); self.raw.retain(|k, _| *k > old); self.back.retain(|k, _| *k > old); self.clean.retain(|k, _| *k > old); let keep = self.s.keep; Ok((0..f.w * f.h).map(|i| { let v: V3 = std::array::from_fn(|c| { let v = done[i][c] * plain[i][c].max(0.02); v + (f.light[i][c] - v) * keep }); turn(&TO_ACES, v) }).collect())
    }
}

// The network of film/denoise.ts, worked out on the processor: Intel Open Image Denoise's "rt_hdr_alb_nrm" (Apache 2.0).
const WEIGHTS: &str = include_str!("../../../packages/compose/src/three/film/denoiseWeights.ts");
struct Net { layers: HashMap<String, Conv> }
const TOP: f32 = 65504.0; const CURVE: [f32; 11] = [1.412_837_7e3, 1.645_931_7, 0.431_385, -2.941_396e-3, 0.192_653_25, 6.260_261e-3, 0.998_620_15, 1.579_457_6e-6, 3.220_876e-2, 2.231_517e-3, 0.370_974_75];
fn squeeze(y: f32) -> f32 { let [a, b, c, d, e, f, g, y0, y1, ..] = CURVE; if y <= y0 { a * y } else if y <= y1 { b * y.powf(c) + d } else { e * (y + f).ln() + g } }
fn open(x: f32) -> f32 { let [a, b, c, d, e, f, g, _, _, x0, x1] = CURVE; if x <= x0 { x / a } else if x <= x1 { ((x - d) / b).max(0.0).powf(1.0 / c) } else { ((x - g) / e).exp() - f } }
impl Net {
    fn open() -> Result<Net, String> {
        let bad = || "the weights of the cleaning network are damaged".to_string(); let from = WEIGHTS.find("DENOISE_WEIGHTS").ok_or_else(bad)?; let mut bits = 0u32; let mut n = 0; let mut z = Vec::with_capacity(WEIGHTS.len() * 3 / 4); let text = &WEIGHTS[from + WEIGHTS[from..].find('=').ok_or_else(bad)? + 1..]; for c in text.bytes() { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue }; bits = bits << 6 | u32::from(v); n += 6; if n >= 8 { n -= 8; z.push((bits >> n) as u8); } }
        let f = miniz_oxide::inflate::decompress_to_vec_zlib(&z).map_err(|_| bad())?; let u = |p: usize, k: usize| -> Result<usize, String> { f.get(p..p + k).map(|b| b.iter().rev().fold(0usize, |a, x| a << 8 | usize::from(*x))).ok_or_else(bad) }; if u(0, 2)? != 0x41d7 { return Err(bad()); } let mut p = u(4, 8)?; let count = u(p, 4)?; p += 4; let mut raw: HashMap<String, (Vec<usize>, usize)> = HashMap::new();
        for _ in 0..count { let l = u(p, 2)?; p += 2; let name = String::from_utf8(f.get(p..p + l).ok_or_else(bad)?.to_vec()).map_err(|_| bad())?; p += l; let nd = u(p, 1)?; p += 1; let dims = (0..nd).map(|k| u(p + k * 4, 4)).collect::<Result<Vec<_>, _>>()?; p += nd * 5 + 1; raw.insert(name, (dims, u(p, 8)?)); p += 8; }
        let halves = |at: usize, n: usize| -> Result<Vec<f32>, String> { Ok(f.get(at..at + n * 2).ok_or_else(bad)?.as_chunks::<2>().0.iter().map(|b| kinema_nn::half(u16::from_le_bytes(*b))).collect()) }; let mut layers = HashMap::new(); for (name, (d, at)) in &raw { let Some(n) = name.strip_suffix(".weight") else { continue }; let (o, c) = (d[0], d[1]); let b = raw.get(&format!("{n}.bias")).ok_or_else(bad)?; layers.insert(n.to_string(), Conv::new(Lin { w: Mat { r: o, c: c * 9, v: halves(*at, o * c * 9)? }, b: halves(b.1, o)? }, 3, 1, 1)); } if layers.len() < 14 { return Err(bad()); } Ok(Net { layers })
    }
    fn go(&self, x: &Map) -> Map {
        let c = |n: &str, x: &Map| self.layers[n].go(x, false).relu(); let pool = |x: Map| -> Map { let (w, h) = (x.w / 2, x.h / 2); let mut o = Map::new(x.n, h, w); let v = &x; par::chunks(&mut o.v, w * h, |k, l| { let s = v.layer(k); for y in 0..h { for i in 0..w { let a = 2 * y * v.w + 2 * i; l[y * w + i] = s[a].max(s[a + 1]).max(s[a + v.w]).max(s[a + v.w + 1]); } } }); o };
        let up = |a: &Map, b: &Map| -> Map { let mut o = Map::new(a.n + b.n, b.h, b.w); let n = b.w * b.h; par::chunks(&mut o.v, n, |k, l| if k < a.n { let s = a.layer(k); for y in 0..b.h { for x in 0..b.w { l[y * b.w + x] = s[y / 2 * a.w + x / 2]; } } } else { l.copy_from_slice(b.layer(k - a.n)); }); o };
        let p1 = pool(c("enc_conv1", &c("enc_conv0", x))); let p2 = pool(c("enc_conv2", &p1)); let p3 = pool(c("enc_conv3", &p2)); let p4 = pool(c("enc_conv4", &p3)); let t = c("enc_conv5b", &c("enc_conv5a", &p4)); let t = c("dec_conv4b", &c("dec_conv4a", &up(&t, &p3))); let t = c("dec_conv3b", &c("dec_conv3a", &up(&t, &p2))); let t = c("dec_conv2b", &c("dec_conv2a", &up(&t, &p1))); self.layers["dec_conv0"].go(&c("dec_conv1b", &c("dec_conv1a", &up(&t, x))), false)
    }
    fn clean(&self, light: &[V3], plain: &[V3], normal: &[V3], w: usize, h: usize) -> Vec<V3> {
        // Brightness is brought to what the network knows, by the mean of the logarithm over blocks.
        let (mut logs, mut some) = (0.0f64, 0.0f64); for y in (0..h).step_by(16) { for x in (0..w).step_by(16) { let (mut s, mut n) = (0.0f32, 0.0f32); for j in (y..(y + 16).min(h)).step_by(2) { for i in (x..(x + 16).min(w)).step_by(2) { s += lum(light[j * w + i]); n += 1.0; } } if s / n > 1e-8 { logs += f64::from(s / n).log2(); some += 1.0; } } } let scale = if some > 0.0 { (0.18 / (logs / some).exp2()) as f32 } else { 1.0 }; let top = squeeze(TOP);
        let mut out = vec![[0.0f32; 3]; w * h]; const EDGE: usize = 64; const MOST: usize = 1024; let cut = |n: usize| -> Vec<(usize, usize)> { if n <= MOST { vec![(0, n)] } else { (0..n).step_by(MOST - 2 * EDGE).map(|a| (a, (a + MOST - 2 * EDGE).min(n))).collect() } };
        for (y0, y1) in cut(h) { for (x0, x1) in cut(w) { let (ax, ay, bx, by) = (x0.saturating_sub(EDGE), y0.saturating_sub(EDGE), (x1 + EDGE).min(w), (y1 + EDGE).min(h)); let (tw, th) = ((bx - ax).div_ceil(16) * 16, (by - ay).div_ceil(16) * 16); let mut m = Map::new(9, th, tw); par::chunks(&mut m.v, tw * th, |k, l| for y in 0..th { for x in 0..tw { let sx = if ax + x < bx { ax + x } else { (2 * bx - 1 - ax - x).max(ax) }; let sy = if ay + y < by { ay + y } else { (2 * by - 1 - ay - y).max(ay) }; let i = sy * w + sx; l[y * tw + x] = match k { 0..3 => squeeze((light[i][k].max(0.0) * scale).min(TOP)) / top, 3..6 => plain[i][k - 3].clamp(0.0, 1.0), _ => (normal[i][k - 6] * 0.5 + 0.5).clamp(0.0, 1.0) }; } }); let r = self.go(&m); for y in y0..y1 { for x in x0..x1 { let i = (y - ay) * tw + x - ax; out[y * w + x] = std::array::from_fn(|c| open(r.layer(c)[i].max(0.0) * top) / scale); } } } } out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A wall with a fine pattern sliding by 1.5 pixels a frame, in soft light, with grain of its own in every frame.
    fn film(t: i64, grain: f32) -> Frame {
        let (w, h) = (128, 96); let mut s = (t as u64 + 7).wrapping_mul(0x9E37_79B9_7F4A_7C15); let mut rnd = move || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 40) as f32 / (1 << 24) as f32 - 0.5 }; let at = |x: f32, y: usize| { let u = x - 1.5 * t as f32; let k = 0.45 + 0.3 * (u * 0.9).sin() * (y as f32 * 0.7).cos(); (0.4 + 0.2 * (y as f32 / 96.0), k) }; let n = w * h; let mut f = Frame { w, h, light: vec![], plain: vec![], normal: vec![[0.0, 0.0, 1.0]; n], z: vec![5.0; n], motion: vec![[1.5, 0.0]; n], noise: vec![grain * 0.29 * 0.2; n], bare: vec![], tint: vec![], soft: vec![], doubt: vec![] };
        for i in 0..n { let (l, k) = at((i % w) as f32, i / w); let g = 1.0 + grain * rnd() * 2.0; f.light.push([l * k * g; 3]); f.plain.push([k; 3]); } f.settle(); f
    }
    fn off(a: &[V3], b: &[V3]) -> f64 { (a.iter().zip(b).map(|(a, b)| f64::from(lum(*a) - lum(*b)).powi(2)).sum::<f64>() / a.len() as f64).sqrt() }
    #[test]
    fn neighbours_in_time_make_a_film_calmer_and_truer() {
        let truth: Vec<Vec<V3>> = (0..6).map(|t| film(t, 0.0).light.iter().map(|v| turn(&TO_ACES, *v)).collect()).collect(); let run = |time: bool, network: bool| -> (f64, f64) { let mut c = Calm::new(|t| Ok((0..6).contains(&t).then(|| film(t, 0.5))), Settings { time, network, ..Settings::default() }).unwrap(); let o: Vec<Vec<V3>> = (0..6).map(|t| c.at(t).unwrap()).collect(); let e = (0..6).map(|t| off(&o[t], &truth[t])).sum::<f64>() / 6.0; /* slow swimming, what is left after smoothing over 11 pixels */ let still = (1..6).map(|t| { let d = |t: usize| -> Vec<V3> { boxed3(&o[t].iter().zip(&truth[t]).map(|(a, b)| std::array::from_fn(|k| a[k] - b[k])).collect::<Vec<V3>>(), 128, 96, 5) }; off(&d(t), &d(t - 1)) }).sum::<f64>() / 5.0; (e, still) };
        let (raw, joined, alone, both) = (run(false, false), run(true, false), run(false, true), run(true, true)); assert!(joined.0 < raw.0 * 0.68, "{raw:?} {joined:?}"); assert!(both.0 < alone.0 && both.1 < alone.1 * 0.7, "{alone:?} {both:?}");
    }
    #[test]
    fn a_missing_layer_is_named() { let mut e = Exr { width: 2, height: 2, ..Exr::default() }; for c in ["R", "G", "B"] { e.channels.insert(c.into(), vec![0.0; 4]); } assert!(Frame::read(&e).err().unwrap().contains("albedo.R")); }
}
