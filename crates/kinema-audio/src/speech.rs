//! Speech to text with a time for every word: the Whisper network (Radford and others 2022; open weights,
//! Apache 2.0) worked out on the processor, no graphics card and no other program needed.
//!
//! The weights are a folder with `model.safetensors`, `config.json`, `generation_config.json` and `vocab.json`.
//! Word times come from where the network listens while it writes each word (dynamic time warping over its
//! alignment heads), then move to the nearest quiet spot so a cut does not clip a sound.

use crate::{AudioError, Wav};
use kinema_sim::par;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const RATE: usize = 16_000;
const CHUNK: usize = 3000;

fn bad(m: String) -> AudioError { AudioError::new("speech-model", m, "kin audio transcribe fetches the weights with --fetch, or names their folder with --model") }

/// Rows times columns, by rows.
#[derive(Clone, Default)]
struct Mat { r: usize, c: usize, v: Vec<f32> }
impl Mat {
    fn new(r: usize, c: usize) -> Mat { Mat { r, c, v: vec![0.0; r * c] } }
    fn row(&self, i: usize) -> &[f32] { &self.v[i * self.c..(i + 1) * self.c] }
}
/// a times b (or b turned), split over the cores by rows of a.
fn mul(a: &Mat, b: &Mat, turned: bool) -> Mat {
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
fn softmax(x: &mut [f32]) { let m = x.iter().copied().fold(f32::MIN, f32::max); let mut s = 0.0; for v in x.iter_mut() { *v = (*v - m).exp(); s += *v; } for v in x { *v /= s; } }
fn gelu(x: &mut Mat) { let n = x.c * 8; par::chunks(&mut x.v, n, |_, o| for v in o { let z = f64::from(*v); *v = (0.5 * z * (1.0 + erf(z / std::f64::consts::SQRT_2))) as f32; }); }
/// Abramowitz and Stegun 7.1.26 is not enough for matching weights; this one is good to 1e-7 (W. J. Cody's form by Numerical Recipes).
fn erf(x: f64) -> f64 { let t = 1.0 / (1.0 + 0.5 * x.abs()); let y = t * (-x * x - 1.26551223 + t * (1.00002368 + t * (0.37409196 + t * (0.09678418 + t * (-0.18628806 + t * (0.27886807 + t * (-1.13520398 + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277))))))))).exp(); if x >= 0.0 { 1.0 - y } else { y - 1.0 } }

struct Lin { w: Mat, b: Vec<f32> }
impl Lin { fn go(&self, x: &Mat) -> Mat { let mut y = mul(x, &self.w, true); if !self.b.is_empty() { for r in y.v.chunks_exact_mut(self.b.len()) { for (a, b) in r.iter_mut().zip(&self.b) { *a += b; } } } y } }
struct Norm { w: Vec<f32>, b: Vec<f32> }
impl Norm { fn go(&self, x: &Mat) -> Mat { let mut y = x.clone(); let n = self.w.len(); for r in y.v.chunks_exact_mut(n) { let m = r.iter().sum::<f32>() / n as f32; let s = (r.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / n as f32 + 1e-5).sqrt(); for (k, v) in r.iter_mut().enumerate() { *v = (*v - m) / s * self.w[k] + self.b[k]; } } y } }
struct Attn { q: Lin, k: Lin, v: Lin, o: Lin, heads: usize }
impl Attn {
    /// `past`: keys and values already known. `after`: the row number of the first query, to hide what comes later.
    /// Gives the answer and, when asked, how much each query listened to each key, head by head.
    fn go(&self, x: &Mat, k: &Mat, v: &Mat, after: Option<usize>, tell: bool) -> (Mat, Vec<Mat>) {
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
struct Block { n1: Norm, own: Attn, cross: Option<(Norm, Attn)>, n2: Norm, up: Lin, down: Lin }
impl Block { fn feed(&self, x: &mut Mat) { let mut h = self.up.go(&self.n2.go(x)); gelu(&mut h); let y = self.down.go(&h); for (a, b) in x.v.iter_mut().zip(y.v) { *a += b; } } }

pub struct Speech {
    c1: (Vec<f32>, Vec<f32>), c2: (Vec<f32>, Vec<f32>), mels: usize, dim: usize, place: Mat, enc: Vec<Block>, end: Norm,
    words: Mat, at: Mat, dec: Vec<Block>, last: Norm,
    vocab: Vec<String>, quiet: Vec<usize>, first_quiet: Vec<usize>, heads: Vec<(usize, usize)>, t: Tokens, languages: HashMap<String, usize>,
}
#[derive(Clone, Copy)]
struct Tokens { start: usize, end: usize, write: usize, nothing: usize, no_times: usize, time0: usize }
struct Heard { cross: Vec<(Mat, Mat)> }
struct Memory { own: Vec<(Mat, Mat)>, n: usize }

#[derive(Clone, Debug, PartialEq)]
pub struct Word { pub text: String, pub from: f64, pub to: f64, pub sure: f64 }

impl Speech {
    pub fn open(dir: &Path) -> Result<Speech, AudioError> {
        let text = |n: &str| -> Result<Value, AudioError> { let p = dir.join(n); serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| bad(format!("{}: {e}", p.display())))?).map_err(|e| bad(format!("{}: {e}", p.display()))) };
        let (config, gen, vocab) = (text("config.json")?, text("generation_config.json")?, text("vocab.json")?);
        let added = text("added_tokens.json").unwrap_or(Value::Null);
        let p = dir.join("model.safetensors");
        let mut f = File::open(&p).map_err(|e| bad(format!("{}: {e}", p.display())))?;
        let mut n = [0u8; 8];
        f.read_exact(&mut n).map_err(|e| bad(e.to_string()))?;
        let n = u64::from_le_bytes(n);
        if n > 50_000_000 { return Err(bad(format!("{} is not a safetensors file", p.display()))); }
        let mut h = vec![0u8; n as usize];
        f.read_exact(&mut h).map_err(|e| bad(e.to_string()))?;
        let head: Value = serde_json::from_slice(&h).map_err(|e| bad(e.to_string()))?;
        let mut get = |name: &str| -> Result<Mat, AudioError> {
            let t = &head[format!("model.{name}")];
            let o: Vec<u64> = t["data_offsets"].as_array().ok_or_else(|| bad(format!("the weights have no {name}")))?.iter().filter_map(Value::as_u64).collect();
            let mut b = vec![0u8; (o[1] - o[0]) as usize];
            f.seek(SeekFrom::Start(8 + n + o[0])).and_then(|_| f.read_exact(&mut b)).map_err(|e| bad(e.to_string()))?;
            let v: Vec<f32> = match t["dtype"].as_str() { Some("F32") => b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(), Some("F16") => b.chunks_exact(2).map(|c| half(u16::from_le_bytes([c[0], c[1]]))).collect(), d => return Err(bad(format!("{name} is stored as {d:?}"))) };
            let s: Vec<usize> = t["shape"].as_array().map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect()).unwrap_or_default();
            let r = s.first().copied().unwrap_or(1);
            Ok(Mat { r, c: v.len() / r.max(1), v })
        };
        let num = |k: &str| config[k].as_u64().map(|v| v as usize).ok_or_else(|| bad(format!("config.json has no {k}")));
        let attn = |get: &mut dyn FnMut(&str) -> Result<Mat, AudioError>, p: String, heads: usize| -> Result<Attn, AudioError> { let mut l = |n: &str, b: bool| -> Result<Lin, AudioError> { Ok(Lin { w: get(&format!("{p}.{n}.weight"))?, b: if b { get(&format!("{p}.{n}.bias"))?.v } else { vec![] } }) }; Ok(Attn { q: l("q_proj", true)?, k: l("k_proj", false)?, v: l("v_proj", true)?, o: l("out_proj", true)?, heads }) };
        fn norm(get: &mut dyn FnMut(&str) -> Result<Mat, AudioError>, p: String) -> Result<Norm, AudioError> { Ok(Norm { w: get(&format!("{p}.weight"))?.v, b: get(&format!("{p}.bias"))?.v }) }
        fn lin(get: &mut dyn FnMut(&str) -> Result<Mat, AudioError>, p: String) -> Result<Lin, AudioError> { Ok(Lin { w: get(&format!("{p}.weight"))?, b: get(&format!("{p}.bias"))?.v }) }
        let stack = |get: &mut dyn FnMut(&str) -> Result<Mat, AudioError>, side: &str, layers: usize, heads: usize, cross: bool| -> Result<Vec<Block>, AudioError> {
            (0..layers).map(|i| { let p = format!("{side}.layers.{i}"); Ok(Block { n1: norm(get, format!("{p}.self_attn_layer_norm"))?, own: attn(get, format!("{p}.self_attn"), heads)?, cross: if cross { Some((norm(get, format!("{p}.encoder_attn_layer_norm"))?, attn(get, format!("{p}.encoder_attn"), heads)?)) } else { None }, n2: norm(get, format!("{p}.final_layer_norm"))?, up: lin(get, format!("{p}.fc1"))?, down: lin(get, format!("{p}.fc2"))? }) }).collect()
        };
        let enc = stack(&mut get, "encoder", num("encoder_layers")?, num("encoder_attention_heads")?, false)?;
        let dec = stack(&mut get, "decoder", num("decoder_layers")?, num("decoder_attention_heads")?, true)?;
        let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect::<Vec<_>>()).unwrap_or_default();
        let id = |s: &str| added.get(s).or_else(|| vocab.get(s)).and_then(Value::as_u64).map(|v| v as usize);
        let end = id("<|endoftext|>").or_else(|| config["eos_token_id"].as_u64().map(|v| v as usize)).ok_or_else(|| bad("no end token".into()))?;
        let need = |s: &str| id(s).ok_or_else(|| bad(format!("the vocabulary has no {s}")));
        let no_times = need("<|notimestamps|>")?;
        let t = Tokens { start: need("<|startoftranscript|>")?, end, write: need("<|transcribe|>")?, nothing: id("<|nospeech|>").or_else(|| id("<|nocaptions|>")).unwrap_or(no_times - 1), no_times, time0: no_times + 1 };
        let mut by = vec![String::new(); t.start.max(end) + 1];
        if let Some(o) = vocab.as_object() { for (k, v) in o { if let Some(i) = v.as_u64() { if let Some(s) = by.get_mut(i as usize) { *s = k.clone(); } } } }
        let dl = num("decoder_layers")?;
        let mut heads: Vec<(usize, usize)> = gen["alignment_heads"].as_array().map(|a| a.iter().filter_map(|p| Some((p[0].as_u64()? as usize, p[1].as_u64()? as usize))).collect()).unwrap_or_default();
        if heads.is_empty() { heads = (dl / 2..dl).flat_map(|l| (0..dec[l].own.heads).map(move |h| (l, h))).collect(); }
        let languages = gen["lang_to_id"].as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.trim_matches(|c| c == '<' || c == '|' || c == '>').to_string(), v.as_u64()? as usize))).collect()).unwrap_or_default();
        Ok(Speech { c1: (get("encoder.conv1.weight")?.v, get("encoder.conv1.bias")?.v), c2: (get("encoder.conv2.weight")?.v, get("encoder.conv2.bias")?.v), mels: num("num_mel_bins")?, dim: num("d_model")?, place: get("encoder.embed_positions.weight")?, enc, end: norm(&mut get, "encoder.layer_norm".into())?, words: get("decoder.embed_tokens.weight")?, at: get("decoder.embed_positions.weight")?, dec, last: norm(&mut get, "decoder.layer_norm".into())?, vocab: by, quiet: list(&gen["suppress_tokens"]), first_quiet: list(&gen["begin_suppress_tokens"]), heads, t, languages })
    }

    fn listen(&self, mel: &Mat) -> Heard {
        let conv = |x: &Mat, w: &(Vec<f32>, Vec<f32>), stride: usize| -> Mat {
            // As a table of windows times weights, 3 frames wide.
            let (n, c, o) = (x.r.div_ceil(stride), x.c, w.1.len());
            let mut win = Mat::new(n, c * 3);
            for i in 0..n { for k in 0..3 { let j = (i * stride + k) as isize - 1; if j >= 0 && (j as usize) < x.r { for (a, v) in x.row(j as usize).iter().enumerate() { win.v[i * c * 3 + a * 3 + k] = *v; } } } }
            let mut y = Lin { w: Mat { r: o, c: c * 3, v: w.0.clone() }, b: w.1.clone() }.go(&win);
            gelu(&mut y);
            y
        };
        let mut x = conv(&conv(mel, &self.c1, 1), &self.c2, 2);
        for (a, b) in x.v.iter_mut().zip(&self.place.v) { *a += b; }
        for b in &self.enc { let n = b.n1.go(&x); let (k, v) = (b.own.k.go(&n), b.own.v.go(&n)); let (y, _) = b.own.go(&n, &k, &v, None, false); for (a, b) in x.v.iter_mut().zip(y.v) { *a += b; } b.feed(&mut x); }
        let x = self.end.go(&x);
        Heard { cross: self.dec.iter().map(|b| { let a = &b.cross.as_ref().expect("a decoder listens").1; (a.k.go(&x), a.v.go(&x)) }).collect() }
    }
    fn fresh(&self) -> Memory { Memory { own: self.dec.iter().map(|_| (Mat::new(0, self.dim), Mat::new(0, self.dim))).collect(), n: 0 } }
    /// Read tokens and say how likely each word of the vocabulary comes next, after the last (or after every) token.
    fn write(&self, tokens: &[usize], h: &Heard, m: &mut Memory, all: bool, look: bool) -> (Mat, HashMap<(usize, usize), Mat>) {
        let mut x = Mat::new(tokens.len(), self.dim);
        for (i, t) in tokens.iter().enumerate() { for ((o, a), b) in x.v[i * self.dim..].iter_mut().zip(self.words.row(*t)).zip(self.at.row(m.n + i)) { *o = a + b; } }
        let mut seen = HashMap::new();
        for (l, b) in self.dec.iter().enumerate() {
            let n = b.n1.go(&x);
            let (k, v) = (b.own.k.go(&n), b.own.v.go(&n));
            let past = &mut m.own[l];
            past.0.v.extend(k.v); past.0.r += k.r; past.1.v.extend(v.v); past.1.r += v.r;
            let (y, _) = b.own.go(&n, &past.0, &past.1, Some(m.n), false);
            for (a, b) in x.v.iter_mut().zip(y.v) { *a += b; }
            let (cn, c) = b.cross.as_ref().expect("a decoder listens");
            let want = look && self.heads.iter().any(|q| q.0 == l);
            let (y, w) = c.go(&cn.go(&x), &h.cross[l].0, &h.cross[l].1, None, want);
            for (a, b) in x.v.iter_mut().zip(y.v) { *a += b; }
            if want { for (k, w) in w.into_iter().enumerate() { if self.heads.contains(&(l, k)) { seen.insert((l, k), w); } } }
            b.feed(&mut x);
        }
        m.n += tokens.len();
        let x = self.last.go(&x);
        let x = if all { x } else { Mat { r: 1, c: x.c, v: x.row(x.r - 1).to_vec() } };
        (mul(&x, &self.words, true), seen)
    }
    /// A letter table hides bytes as printable signs (GPT-2's way).
    fn letters(&self, tokens: &[usize]) -> Vec<u8> {
        let mut back = HashMap::new();
        let mut n = 0;
        for b in 0..=255u32 { let plain = (33..=126).contains(&b) || (161..=172).contains(&b) || (174..=255).contains(&b); let c = if plain { b } else { n += 1; 255 + n }; back.insert(char::from_u32(c).expect("in range"), b as u8); }
        tokens.iter().filter(|t| **t < self.t.end.min(self.t.start)).flat_map(|t| self.vocab[*t].chars()).filter_map(|c| back.get(&c).copied()).collect()
    }
    fn text(&self, tokens: &[usize]) -> String { String::from_utf8_lossy(&self.letters(tokens)).into_owned() }

    fn prompt(&self, h: &Heard, language: Option<&str>, times: bool) -> Result<(Vec<usize>, Option<String>), AudioError> {
        let mut p = vec![self.t.start];
        let mut said = None;
        if !self.languages.is_empty() {
            let l = match language { Some(l) => *self.languages.get(l).ok_or_else(|| AudioError::new("speech-language", format!("the model does not know the language \"{l}\""), "two letters: en, es, de, hi, te, fr ..."))?, None => { let (g, _) = self.write(&[self.t.start], h, &mut self.fresh(), false, false); *self.languages.values().max_by(|a, b| g.v[**a].total_cmp(&g.v[**b])).expect("languages") } };
            said = self.languages.iter().find(|(_, v)| **v == l).map(|(k, _)| k.clone());
            p.extend([l, self.t.write]);
        }
        if !times { p.push(self.t.no_times); }
        Ok((p, said))
    }

    /// One half minute: what was said, with times in between, how sure, and whether anybody spoke at all.
    fn piece(&self, h: &Heard, prompt: &[usize], end_at: usize, heat: f64, seed: &mut u64) -> (Vec<usize>, f64, f64) {
        let mut m = self.fresh();
        let (first, _) = self.write(prompt, h, &mut m, true, false);
        let sot = first.row(0).to_vec();
        let silent = { let mut p = sot; softmax(&mut p); f64::from(p[self.t.nothing]) };
        let mut g = first.row(first.r - 1).to_vec();
        let mut out: Vec<usize> = Vec::new();
        let mut sum = 0.0;
        let (t0, end) = (self.t.time0, self.t.end);
        while out.len() < 224 {
            for q in &self.quiet { g[*q] = f32::MIN; }
            for q in [self.t.no_times, self.t.start, self.t.nothing, self.t.write] { g[q] = f32::MIN; }
            if out.is_empty() { for q in &self.first_quiet { g[*q] = f32::MIN; } for v in &mut g[..t0] { *v = f32::MIN; } for v in &mut g[t0 + 51..] { *v = f32::MIN; } }
            // Times come in pairs, never go back, and are written when they are likelier than all words together.
            let last = out.last().is_some_and(|t| *t >= t0);
            let two = out.len() < 2 || out[out.len() - 2] >= t0;
            if last && !out.is_empty() { if two { for v in &mut g[t0..] { *v = f32::MIN; } } else { for v in &mut g[..end] { *v = f32::MIN; } } }
            if let Some(t) = out.iter().rev().find(|t| **t >= t0) { let from = if last && !two { *t } else { *t + 1 }; for v in &mut g[t0..from.min(t0 + 1501)] { *v = f32::MIN; } }
            let mut p = g.clone();
            softmax(&mut p);
            let (words, times) = (p[..t0].iter().copied().fold(0.0, f32::max), p[t0..].iter().sum::<f32>());
            if times > words { for v in &mut p[..t0] { *v = 0.0; } }
            let pick = if heat <= 0.0 { (0..p.len()).max_by(|a, b| p[*a].total_cmp(&p[*b])).expect("words") } else {
                let w: Vec<f64> = p.iter().map(|v| f64::from(*v).powf(1.0 / heat)).collect();
                *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17;
                let mut r = (*seed >> 11) as f64 / (1u64 << 53) as f64 * w.iter().sum::<f64>();
                w.iter().position(|v| { r -= v; r <= 0.0 }).unwrap_or(end)
            };
            sum += f64::from(p[pick].max(1e-10)).ln();
            if pick == end { break; }
            out.push(pick);
            if pick >= t0 && (pick - t0) * 2 >= end_at { break; }
            g = self.write(&[pick], h, &mut m, false, false).0.v;
        }
        let n = out.len() as f64 + 1.0;
        (out, sum / n, silent)
    }

    /// When each token was heard, in frames of 20 ms.
    fn align(&self, h: &Heard, prompt: &[usize], text: &[usize], frames: usize) -> (Vec<f64>, Vec<f64>) {
        let mut all = prompt.to_vec();
        if all.last() != Some(&self.t.no_times) { all.push(self.t.no_times); }
        let skip = all.len();
        all.extend(text);
        all.push(self.t.end);
        let (g, seen) = self.write(&all, h, &mut self.fresh(), true, true);
        let sure: Vec<f64> = text.iter().enumerate().map(|(i, t)| { let mut p = g.row(skip - 1 + i)[..self.t.end].to_vec(); softmax(&mut p); f64::from(p[(*t).min(p.len() - 1)]) }).collect();
        let (rows, cols) = (all.len() - skip + 1, (frames / 2).clamp(1, 1500));
        let mut cost = vec![0.0f32; rows * cols];
        for w in seen.values() {
            let mut m = Mat::new(all.len(), cols);
            for i in 0..all.len() { let r = &w.row(i)[..cols]; for j in 0..cols { let mut s: Vec<f32> = (0..7).map(|k| { let q = j as isize + k - 3; let q = if q < 0 { -q } else { q } as usize; r[if q >= cols { (2 * cols).saturating_sub(q + 2).min(cols - 1) } else { q }] }).collect(); s.sort_by(f32::total_cmp); m.v[i * cols + j] = s[3]; } }
            for j in 0..cols { let mean = (0..all.len()).map(|i| m.v[i * cols + j]).sum::<f32>() / all.len() as f32; let sd = ((0..all.len()).map(|i| (m.v[i * cols + j] - mean).powi(2)).sum::<f32>() / all.len() as f32).sqrt().max(1e-9); for i in 0..rows { cost[i * cols + j] -= (m.v[(skip - 1 + i) * cols + j] - mean) / sd / seen.len() as f32; } }
        }
        // Cheapest way through the table: tokens forward, time forward.
        let mut best = vec![f32::MAX; rows * cols];
        let mut came = vec![0u8; rows * cols];
        for i in 0..rows { for j in 0..cols { let c = cost[i * cols + j]; if i == 0 && j == 0 { best[0] = c; continue; } let a = if i > 0 && j > 0 { best[(i - 1) * cols + j - 1] } else { f32::MAX }; let b = if i > 0 { best[(i - 1) * cols + j] } else { f32::MAX }; let d = if j > 0 { best[i * cols + j - 1] } else { f32::MAX }; let (v, k) = if a <= b && a <= d { (a, 0) } else if b <= d { (b, 1) } else { (d, 2) }; best[i * cols + j] = v + c; came[i * cols + j] = k; } }
        let mut first = vec![0.0; rows];
        let (mut i, mut j) = (rows - 1, cols - 1);
        loop { first[i] = j as f64; if i == 0 && j == 0 { break; } match came[i * cols + j] { 0 => { i -= 1; j -= 1; } 1 => i -= 1, _ => j -= 1 } }
        // Row k is the step that writes token k: it starts when that token is heard.
        (first, sure)
    }

    /// Everything that is said in a recording.
    pub fn transcribe(&self, w: &Wav, language: Option<&str>) -> Result<(Vec<Word>, Value), AudioError> {
        let x = crate::import::to_rate(w, RATE as u32);
        let ch = x.channels.max(1) as usize;
        let x: Vec<f32> = x.samples.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
        let total = x.len().div_ceil(160);
        let mel = mel(&x, self.mels);
        let loud = level(&x);
        let mut out: Vec<Word> = Vec::new();
        let mut spoken = None;
        let mut at = 0;
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut tries = 0;
        while at < total {
            let size = CHUNK.min(total - at);
            // Nothing louder than the room itself: go on without asking, or silence gets words put in its mouth.
            let here = &loud[(at / 2).min(loud.len() - 1)..((at + size) / 2).min(loud.len()).max((at / 2).min(loud.len() - 1) + 1)];
            if here.iter().copied().fold(-99.0, f32::max) < -58.0 { at += size; continue; }
            let mut m = Mat::new(CHUNK, self.mels);
            // The floor is 80 dB under the loudest of this half minute.
            let top = mel.v[at * self.mels..(at + size) * self.mels].iter().copied().fold(f32::MIN, f32::max);
            let low = (-10.0f32).max(top - 8.0);
            for (i, o) in m.v.iter_mut().enumerate() { let v = if i < size * self.mels { mel.v[at * self.mels + i] } else { -10.0 }; *o = (v.max(low) + 4.0) / 4.0; }
            let h = self.listen(&m);
            let (prompt, lang) = self.prompt(&h, language, true)?;
            spoken = spoken.or(lang);
            let mut best: Option<(Vec<usize>, f64, f64)> = None;
            for heat in [0.0, 0.2, 0.4, 0.6, 0.8] {
                let r = self.piece(&h, &prompt, size, heat, &mut seed);
                tries += 1;
                let words: Vec<usize> = r.0.iter().copied().filter(|t| *t < self.t.end).collect();
                // Going round in circles, or guessing: once more with a little chance in it.
                let fine = r.1 > -1.0 && !circles(&words);
                if best.as_ref().map_or(true, |b| r.1 > b.1 || fine) { best = Some(r); }
                if fine { break; }
            }
            let (tokens, sure, silent) = best.expect("at least one try");
            if silent > 0.6 && sure < -1.0 { at += size; continue; }
            let t0 = self.t.time0;
            // Go on after the last finished sentence.
            let ends: Vec<usize> = (1..tokens.len()).filter(|i| tokens[*i] >= t0 && tokens[*i - 1] >= t0).collect();
            let (keep, step) = match ends.last() { Some(e) if tokens.last().is_some_and(|t| *t >= t0) || size == CHUNK => (*e, (tokens[*e - 1] - t0) * 2), _ => (tokens.len(), size) };
            let (keep, step) = if tokens.last().is_some_and(|t| *t >= t0) && !tokens.len().checked_sub(2).is_some_and(|i| tokens[i] >= t0) { (tokens.len(), size) } else { (keep, step.max(100).min(size)) };
            let words: Vec<usize> = tokens[..keep].iter().copied().filter(|t| *t < self.t.end).collect();
            if !words.is_empty() {
                let (first, sure) = self.align(&h, &prompt, &words, size);
                let mut i = 0;
                let from = at as f64 / 100.0;
                let mut new: Vec<Word> = Vec::new();
                while i < words.len() {
                    // A word is all tokens up to the next blank; half letters stay together.
                    let mut e = i + 1;
                    while e < words.len() && !(self.vocab[words[e]].starts_with('\u{120}') && String::from_utf8(self.letters(&words[i..e])).is_ok()) { e += 1; }
                    let text = self.text(&words[i..e]).trim().to_string();
                    if !text.is_empty() { new.push(Word { text, from: from + first[i] * 0.02, to: from + first[e] * 0.02, sure: sure[i..e].iter().sum::<f64>() / (e - i) as f64 }); }
                    i = e;
                }
                settle(&mut new, &loud, total as f64 / 100.0);
                out.extend(new);
            }
            at += step;
        }
        Ok((out, json!({"seconds": x.len() as f64 / RATE as f64, "language": spoken.unwrap_or_else(|| "en".into()), "tries": tries})))
    }
}

/// The same few words again and again.
fn circles(t: &[usize]) -> bool { (1..=12).any(|n| t.len() >= n * 5 && t.len() > 14 && (n..n * 5).all(|i| t[t.len() - 1 - i] == t[t.len() - 1 - i + n])) }

/// Loudness every 20 ms, dB.
fn level(x: &[f32]) -> Vec<f32> { x.chunks(320).map(|c| 10.0 * (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).max(1e-10).log10()).collect() }

/// Move the edges of words to where the voice really begins and ends.
fn settle(w: &mut [Word], loud: &[f32], end: f64) {
    if w.is_empty() { return; }
    let mut s = loud.to_vec();
    s.sort_by(f32::total_cmp);
    let floor = s[s.len() / 20].max(-70.0);
    let high = s[s.len() * 95 / 100];
    let still = floor + 0.28 * (high - floor);
    let at = |t: f64| loud.get(((t * 50.0) as usize).min(loud.len() - 1)).copied().unwrap_or(-99.0);
    // A real pause between two words is where one ends and the next begins, wherever the network drew the line.
    for i in 1..w.len() {
        let (lo, hi) = (w[i - 1].from + 0.06, w[i].to - 0.06);
        if w[i].from - w[i - 1].to > 0.3 { continue; }
        let mut best = (0.0, 0.0);
        let mut from: Option<f64> = None;
        let mut t = lo;
        while t <= hi + 0.02 { if t <= hi && at(t) < still { from.get_or_insert(t); } else if let Some(f) = from.take() { if t - f > best.1 - best.0 { best = (f, t); } } t += 0.02; }
        if best.1 - best.0 >= 0.12 { w[i - 1].to = best.0; w[i].from = best.1; }
    }
    for i in 0..w.len() {
        // Silence in front of a word belongs to nobody.
        let stop = w[i].to;
        while w[i].from + 0.06 < stop && at(w[i].from + 0.01) < still { w[i].from += 0.02; }
        while w[i].to - 0.06 > w[i].from && at(w[i].to - 0.01) < still { w[i].to -= 0.02; }
        w[i].to = w[i].to.min(end);
        // Two words that touch: the quietest moment near the border divides them.
        if i > 0 && w[i].from - w[i - 1].to < 0.03 {
            let b = w[i].from;
            let (lo, hi) = ((w[i - 1].from + 0.04).max(b - 0.08), (w[i].to - 0.04).min(b + 0.08));
            let mut best = (at(b), b);
            let mut t = lo;
            while t <= hi { let v = at(t) + (t - b).abs() as f32 * 20.0; if v < best.0 { best = (v, t); } t += 0.02; }
            w[i - 1].to = best.1; w[i].from = best.1;
        }
    }
}

fn half(h: u16) -> f32 { let (s, e, m) = (u32::from(h >> 15) << 31, u32::from(h >> 10 & 31), u32::from(h & 1023)); if e == 0 { let v = m as f32 / 16_777_216.0; if s != 0 { -v } else { v } } else if e == 31 { f32::from_bits(s | 0x7F80_0000 | m << 13) } else { f32::from_bits(s | (e + 112) << 23 | m << 13) } }

/// Loudness by pitch as the ear spaces it, log10, one row every 10 ms.
fn mel(x: &[f32], bands: usize) -> Mat {
    let bank = bank(bands);
    let table: Vec<(f32, f32)> = (0..400).map(|i| { let a = std::f64::consts::TAU * i as f64 / 400.0; (a.cos() as f32, a.sin() as f32) }).collect();
    let win: Vec<f32> = (0..400).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / 400.0).cos()) as f32).collect();
    let n = x.len().div_ceil(160).max(1);
    let mut out = Mat::new(n, bands);
    let at = |i: isize| -> f32 { let l = x.len() as isize; let i = if i < 0 { -i } else if i >= l { 2 * l - 2 - i } else { i }; if i >= 0 && i < l { x[i as usize] } else { 0.0 } };
    par::chunks(&mut out.v, bands * 16, |k, o| for (j, r) in o.chunks_exact_mut(bands).enumerate() {
        let c = ((k * 16 + j) * 160) as isize - 200;
        let f: Vec<f32> = (0..400).map(|i| at(c + i as isize) * win[i]).collect();
        // Real sound: fold the halves first, then 201 pitches by hand (400 is no power of two).
        let p: Vec<f32> = (0..=200).map(|b| { let (mut re, mut im) = (0.0f32, 0.0f32); let mut q = 0; for v in &f { re += v * table[q].0; im += v * table[q].1; q += b; if q >= 400 { q -= 400; } } re * re + im * im }).collect();
        for (b, o) in r.iter_mut().enumerate() { *o = bank[b].iter().map(|(i, w)| p[*i] * w).sum::<f32>().max(1e-10).log10(); }
    });
    out
}
/// Slaney's mel triangles, each with the same area.
fn bank(bands: usize) -> Vec<Vec<(usize, f32)>> {
    let to = |f: f64| if f < 1000.0 { f * 3.0 / 200.0 } else { 15.0 + (f / 1000.0).ln() / (6.4f64.ln() / 27.0) };
    let back = |m: f64| if m < 15.0 { m * 200.0 / 3.0 } else { 1000.0 * ((m - 15.0) * 6.4f64.ln() / 27.0).exp() };
    let e: Vec<f64> = (0..bands + 2).map(|i| back(to(8000.0) * i as f64 / (bands + 1) as f64)).collect();
    (0..bands).map(|b| (0..=200).filter_map(|i| { let f = i as f64 * 40.0; let w = ((f - e[b]) / (e[b + 1] - e[b])).min((e[b + 2] - f) / (e[b + 2] - e[b + 1])); (w > 0.0).then(|| (i, (w * 2.0 / (e[b + 2] - e[b])) as f32)) }).collect()).collect()
}

pub fn to_json(w: &[Word]) -> Value { let r = |v: f64| (v * 1000.0).round() / 1000.0; Value::Array(w.iter().map(|w| json!({"text": w.text, "from": r(w.from), "to": r(w.to), "sure": (w.sure * 100.0).round() / 100.0})).collect()) }
pub fn from_json(v: &Value) -> Option<Vec<Word>> { v.get("words").unwrap_or(v).as_array()?.iter().map(|w| Some(Word { text: w["text"].as_str()?.to_string(), from: w["from"].as_f64()?, to: w["to"].as_f64()?, sure: w["sure"].as_f64().unwrap_or(1.0) })).collect() }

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
    fn a_tone_lands_in_its_band() { let x: Vec<f32> = (0..16000).map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 16000.0).sin()).collect(); let m = mel(&x, 80); let r = m.row(50); let b = (0..80).max_by(|a, b| r[*a].total_cmp(&r[*b])).unwrap(); assert!((25..=28).contains(&b), "{b}"); }
    #[test]
    fn loops_are_noticed() { assert!(circles(&[1, 2, 3, 4, 5, 9, 8, 9, 8, 9, 8, 9, 8, 9, 8, 9, 8])); assert!(!circles(&(0..60).collect::<Vec<_>>())); }
}
