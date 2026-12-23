//! Lip sync: which sound is said when, and what the face does for it.
//!
//! Words with times (from `transcribe`, or a script) become sounds through the CMU dictionary, or by spelling when a word
//! is not in it. The recording then says where each sound begins: a search over all ways to divide the phrase keeps the
//! one that fits what is heard (closures, hiss, hum, open vowels) and how long sounds usually last. Mouth shapes blend
//! into each other by how strongly each sound insists on its own (Cohen and Massaro 1993); lips that must meet, meet.
use crate::speech::Word;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

pub struct Sounds { words: HashMap<String, Vec<String>> }
impl Sounds {
    /// The dictionary: a word and its sounds on each line. Without the file, words are read by their spelling.
    pub fn open(file: &Path) -> Sounds { let mut words = HashMap::new(); if let Ok(t) = std::fs::read_to_string(file) { for l in t.lines() { let l = l.split('#').next().unwrap_or(""); let mut w = l.split_ascii_whitespace(); if let Some(k) = w.next() { if !k.contains('(') { words.insert(k.to_string(), w.map(|s| s.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()).collect()); } } } } Sounds { words } }
    pub fn known(&self) -> usize { self.words.len() }
    pub fn of(&self, word: &str) -> Vec<String> {
        let w: String = word.to_lowercase().replace('’', "'").chars().filter(|c| c.is_alphanumeric() || *c == '\'').collect(); let w = w.trim_matches('\''); if w.is_empty() { return vec![]; } if let Some(p) = self.words.get(w) { return p.clone(); }
        if w.chars().all(|c| c.is_ascii_digit()) { return number(w).iter().flat_map(|x| self.of(x)).collect(); }
        for (end, add) in [("'s", "Z"), ("s", "Z"), ("ed", "D"), ("ing", "IH NG"), ("ly", "L IY")] { if let Some(stem) = w.strip_suffix(end) { if let Some(p) = self.words.get(stem) { let mut p = p.clone(); p.extend(add.split(' ').map(str::to_string)); return p; } } }
        spell(w)
    }
}
fn number(d: &str) -> Vec<String> {
    const ONE: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"]; const TEN: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    fn say(n: u64, o: &mut Vec<String>) { let mut put = |s: &str| o.push(s.into()); match n { 0..=19 => put(ONE[n as usize]), 20..=99 => { put(TEN[(n / 10) as usize]); if !n.is_multiple_of(10) { put(ONE[(n % 10) as usize]); } } 100..=999 => { put(ONE[(n / 100) as usize]); put("hundred"); if !n.is_multiple_of(100) { say(n % 100, o); } } 1100..=1999 | 2010..=2099 => { say(n / 100, o); if !n.is_multiple_of(100) { say(n % 100, o); } else { o.push("hundred".into()); } } 1000..=999_999 => { say(n / 1000, o); o.push("thousand".into()); if !n.is_multiple_of(1000) { say(n % 1000, o); } } _ => { say(n / 1_000_000, o); o.push("million".into()); if !n.is_multiple_of(1_000_000) { say(n % 1_000_000, o); } } } }
    let mut o = vec![]; match d.parse::<u64>() { Ok(n) if n < 1_000_000_000 => say(n, &mut o), _ => for c in d.bytes() { o.push(ONE[usize::from(c - b'0')].into()); } } o
}
/// Sounds by spelling: longest match first. Good enough for lips.
fn spell(w: &str) -> Vec<String> {
    const RULES: [(&str, &str); 72] = [("tion", "SH AH N"), ("sion", "ZH AH N"), ("ough", "AO"), ("augh", "AO"), ("eigh", "EY"), ("tch", "CH"), ("igh", "AY"), ("dge", "JH"), ("sch", "S K"), ("ch", "CH"), ("sh", "SH"), ("th", "TH"), ("ph", "F"), ("wh", "W"), ("ck", "K"), ("ng", "NG"), ("qu", "K W"), ("kn", "N"), ("wr", "R"), ("gh", "G"), ("ee", "IY"), ("ea", "IY"), ("ie", "IY"), ("ei", "EY"), ("ai", "EY"), ("ay", "EY"), ("ey", "IY"), ("oo", "UW"), ("ou", "AW"), ("ow", "OW"), ("oa", "OW"), ("oi", "OY"), ("oy", "OY"), ("au", "AO"), ("aw", "AO"), ("ew", "UW"), ("ue", "UW"), ("ar", "AA R"), ("er", "ER"), ("ir", "ER"), ("ur", "ER"), ("or", "AO R"), ("a", "AE"), ("b", "B"), ("c", "K"), ("d", "D"), ("e", "EH"), ("f", "F"), ("g", "G"), ("h", "HH"), ("i", "IH"), ("j", "JH"), ("k", "K"), ("l", "L"), ("m", "M"), ("n", "N"), ("o", "AA"), ("p", "P"), ("q", "K"), ("r", "R"), ("s", "S"), ("t", "T"), ("u", "AH"), ("v", "V"), ("w", "W"), ("x", "K S"), ("y", "Y"), ("z", "Z"), ("é", "EY"), ("ü", "UW"), ("ö", "ER"), ("ñ", "N Y")];
    let mut o: Vec<String> = vec![]; let mut r = w; while !r.is_empty() {
        // A last e is silent and makes the vowel before it long; doubled letters sound once; a last y is a vowel.
        if r == "e" && o.len() > 1 { let n = o.len(); if let Some(v) = o.get(n - 2).map(String::as_str) { let long = match v { "AE" => "EY", "IH" => "AY", "AA" => "OW", "AH" => "UW", v => v }.to_string(); o[n - 2] = long; } break; } if r == "y" { o.push("IY".into()); break; }
        if let Some((k, s)) = RULES.iter().find(|(k, _)| r.starts_with(k)) { let c = k.chars().next(); r = &r[k.len()..]; if k.len() == 1 && r.starts_with(|x| Some(x) == c) { r = &r[1..]; } o.extend(s.split(' ').map(str::to_string)); } else { r = &r[r.chars().next().map_or(1, char::len_utf8)..]; } } o
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Rest, Stop, Hiss, Breath, Hum, Glide, Vowel }
/// Kind, usual length in seconds, how open the vowel is.
fn about(p: &str) -> (Kind, f64, f64) {
    match p { "" => (Kind::Rest, 0.12, 0.0), "P" | "T" | "K" => (Kind::Stop, 0.085, 0.0), "B" | "D" | "G" => (Kind::Stop, 0.065, 0.0), "S" | "SH" | "CH" => (Kind::Hiss, 0.115, 0.0), "Z" | "ZH" | "JH" => (Kind::Hiss, 0.08, 0.0), "F" | "TH" | "HH" => (Kind::Breath, 0.085, 0.0), "V" | "DH" => (Kind::Breath, 0.055, 0.0), "M" | "N" | "NG" => (Kind::Hum, 0.07, 0.0), "L" | "R" | "W" | "Y" => (Kind::Glide, 0.065, 0.3),
        "AA" | "AO" | "AE" | "AW" | "AY" => (Kind::Vowel, 0.14, 1.0), "EY" | "OW" | "OY" => (Kind::Vowel, 0.135, 0.6), "EH" => (Kind::Vowel, 0.09, 0.7), "AH" => (Kind::Vowel, 0.065, 0.55), "IY" | "UW" => (Kind::Vowel, 0.11, 0.0), "ER" => (Kind::Vowel, 0.1, 0.3), _ => (Kind::Vowel, 0.075, 0.25) }
}
const HOP: f64 = 0.005;
/// What is heard every 5 ms: loudness against the speaker's own, share of hiss, share of hum, openness.
struct Heard { v: Vec<[f64; 4]> }
fn hear(x: &[f64], rate: f64) -> Heard {
    // Four bands by simple filters, then their energy in short windows.
    let band = |lo: f64, hi: f64| -> Vec<f64> { let (mut a, mut b, mut c, mut d) = (0.0, 0.0, 0.0, 0.0); let (kl, kh) = ((-std::f64::consts::TAU * lo / rate).exp(), 1.0 - (-std::f64::consts::TAU * hi.min(rate * 0.49) / rate).exp()); x.iter().map(|s| { let h1 = s - a; a = s + (a - s) * kl; let h2 = h1 - b; b = h1 + (b - h1) * kl; c += (h2 - c) * kh; d += (c - d) * kh; d }).collect() };
    let bands = [band(80.0, 320.0), band(380.0, 620.0), band(700.0, 1300.0), band(3200.0, 9000.0)]; let n = (x.len() as f64 / rate / HOP) as usize + 1; let half = (0.008 * rate) as usize;
    let e: Vec<[f64; 4]> = (0..n).map(|i| { let c = (i as f64 * HOP * rate) as usize; let (a, b) = (c.saturating_sub(half), (c + half).min(x.len())); std::array::from_fn(|k| bands[k][a.min(b)..b].iter().map(|v| v * v).sum::<f64>() / (b - a.min(b)).max(1) as f64 + 1e-12) }).collect();
    let mut all: Vec<f64> = e.iter().map(|b| 10.0 * (b[0] + b[1] + b[2] + b[3]).log10()).collect(); let raw = all.clone(); all.sort_by(f64::total_cmp); let top = all.get(all.len() * 95 / 100).copied().unwrap_or(0.0); let floor = all.get(all.len() * 5 / 100).copied().unwrap_or(-60.0).min(top - 20.0);
    Heard { v: e.iter().zip(&raw).map(|(b, l)| { let s = b[0] + b[1] + b[2] + b[3]; [((l - floor) / (top - floor)).clamp(0.0, 1.0), b[3] / s, b[0] / s, (0.5 + 0.25 * (b[2] / b[1]).ln()).clamp(0.0, 1.0)] }).collect() }
}
/// How badly a moment fits a sound; `t` is how far through the sound it is.
fn miss(h: &[f64; 4], kind: Kind, open: f64, t: f64) -> f64 {
    let [l, hiss, hum, wide] = *h; let sq = |x: f64, s: f64| (x / s) * (x / s); let over = |x: f64, m: f64| (x - m).max(0.0); let under = |x: f64, m: f64| (m - x).max(0.0);
    match kind { Kind::Rest => sq(over(l, 0.12), 0.14), Kind::Stop => if t < 0.6 { sq(over(l, 0.35), 0.2) } else { sq(under(hiss, 0.08), 0.15) * 0.4 }, Kind::Hiss => sq(under(hiss, 0.55), 0.22) + sq(under(l, 0.3), 0.3) * 0.4, Kind::Breath => sq(over(l, 0.6), 0.22) + sq(under(hiss, 0.1), 0.25) * 0.4, Kind::Hum => sq(under(hum, 0.5), 0.25) + sq(over(hiss, 0.1), 0.15) + sq(l - 0.6, 0.35) * 0.5, Kind::Glide => sq(under(l, 0.5), 0.25) + sq(over(hiss, 0.15), 0.2), Kind::Vowel => sq(under(l, 0.68), 0.18) + sq(over(hiss, 0.12), 0.18) + sq(wide - (0.25 + 0.5 * open), 0.4) * 0.5 }
}

#[derive(Clone, Debug)]
pub struct Said { pub sound: String, pub from: f64, pub to: f64, pub word: usize }
/// Finds when each sound of the words is said. `x` is one channel.
pub fn align(x: &[f64], rate: f64, words: &[Word], dict: &Sounds) -> Vec<Said> {
    let heard = hear(x, rate); let end = heard.v.len(); let mut out = vec![]; let mut a = 0;
    while a < words.len() { // A phrase runs to the next pause.
        let mut b = a + 1; while b < words.len() && words[b].from - words[b - 1].to < 2.5 && words[b].to - words[a].from < 14.0 { b += 1; }
        let mut seq: Vec<(String, usize, Option<f64>)> = vec![(String::new(), a, None)]; for i in a..b { for (k, p) in dict.of(&words[i].text).into_iter().enumerate() { seq.push((p, i, (k == 0).then_some(words[i].from))); } if i + 1 < b { seq.push((String::new(), i, None)); } } seq.push((String::new(), b - 1, None)); if seq.len() < 3 { a = b; continue; }
        let f0 = ((words[a].from - 0.3).max(if a > 0 { words[a - 1].to } else { 0.0 }) / HOP) as usize; let f1 = (((words[b - 1].to + 0.3).min(if b < words.len() { words[b].from.max(words[b - 1].to) } else { f64::MAX }) / HOP) as usize).min(end); let n = f1.saturating_sub(f0); let m = seq.len(); if n < m { a = b; continue; }
        let info: Vec<_> = seq.iter().map(|s| about(&s.0)).collect();
        // The speaker's own pace.
        let usual: f64 = info.iter().filter(|i| i.0 != Kind::Rest).map(|i| i.1).sum(); let voiced = heard.v[f0..f1].iter().filter(|h| h[0] > 0.3).count(); let pace = (voiced as f64 * HOP / usual.max(0.05)).clamp(0.55, 1.8); let long = 90usize.min(n); let mut best = vec![f64::MAX; (m + 1) * (n + 1)]; let mut from = vec![0u32; (m + 1) * (n + 1)]; best[0] = 0.0; let w = n + 1;
        for j in 0..m { let (kind, len, open) = info[j]; let len = len * pace; for t in 0..n { let base = best[j * w + t]; if base == f64::MAX { continue; } let start = (f0 + t) as f64 * HOP; let mut c = base + seq[j].2.map_or(0.0, |at| (((start - at).abs() - 0.04).max(0.0) / 0.3).min(5.0)); let most = if kind == Kind::Rest { n } else { long }; let least = if kind == Kind::Rest { 1 } else { 4 };
            if kind == Kind::Rest { let q = (j + 1) * w + t; if c < best[q] { best[q] = c; from[q] = t as u32; } }
            for d in 1..=most.min(n - t) { let i = f0 + t + d - 1; let part = (d as f64 - 0.5) * HOP / len; c += miss(&heard.v[i], kind, open, part.min(1.0)).min(6.0) * 0.16; if d < least { continue; } let r = (d as f64 * HOP / len).ln() / 0.45; let total = c + if kind == Kind::Rest { 0.0 } else { 0.5 * r * r }; let q = (j + 1) * w + t + d; if total < best[q] { best[q] = total; from[q] = t as u32; } } } }
        let mut t = n; let mut cuts = vec![n; m + 1]; for j in (0..m).rev() { t = from[(j + 1) * w + t] as usize; cuts[j] = t; }
        for j in 0..m { out.push(Said { sound: seq[j].0.clone(), from: (f0 + cuts[j]) as f64 * HOP, to: (f0 + cuts[j + 1]) as f64 * HOP, word: seq[j].1 }); } a = b;
    }
    out
}

/// The words with the times found in the sound: a recogniser's own may slide over a pause.
pub fn retime(words: &[Word], said: &[Said]) -> Vec<Word> { words.iter().enumerate().map(|(i, w)| { let mut l = said.iter().filter(|s| s.word == i && !s.sound.is_empty()); let Some(a) = l.next() else { return w.clone() }; let b = l.next_back().unwrap_or(a); Word { from: a.from, to: b.to, ..w.clone() } }).collect() }

/// The shapes a mouth in speech uses.
pub const SHAPES: [&str; 13] = ["jawOpen", "mouthFunnel", "mouthPucker", "mouthStretchLeft", "mouthStretchRight", "mouthPressLeft", "mouthPressRight", "mouthRollLower", "mouthLowerDownLeft", "mouthLowerDownRight", "mouthUpperUpLeft", "mouthUpperUpRight", "mouthShrugUpper"];
/// jaw, funnel, pucker, stretch, press, roll of the lower lip, lower lip down, upper lip up, shrug; then how strongly it insists.
fn mouth(p: &str) -> ([f64; 9], f64) {
    match p {
        "" => ([0.0; 9], 0.35), "P" | "B" | "M" => ([0.0, 0.0, 0.08, 0.0, 0.55, 0.12, 0.0, 0.0, 0.0], 1.0), "F" | "V" => ([0.06, 0.0, 0.0, 0.1, 0.0, 0.6, 0.0, 0.32, 0.0], 1.0),
        "S" | "Z" => ([0.05, 0.05, 0.0, 0.3, 0.0, 0.0, 0.35, 0.2, 0.0], 1.0), "SH" | "ZH" | "CH" | "JH" => ([0.08, 0.6, 0.25, 0.0, 0.0, 0.0, 0.3, 0.25, 0.0], 1.4), "T" | "D" | "N" => ([0.1, 0.0, 0.0, 0.14, 0.0, 0.0, 0.22, 0.12, 0.0], 0.45), "TH" | "DH" => ([0.14, 0.0, 0.0, 0.1, 0.0, 0.0, 0.3, 0.15, 0.0], 0.8), "K" | "G" | "NG" | "HH" => ([0.17, 0.0, 0.0, 0.08, 0.0, 0.0, 0.15, 0.1, 0.0], 0.3), "L" => ([0.18, 0.0, 0.0, 0.1, 0.0, 0.0, 0.2, 0.12, 0.0], 0.5), "R" => ([0.12, 0.35, 0.28, 0.0, 0.0, 0.0, 0.15, 0.1, 0.0], 0.9), "W" => ([0.08, 0.3, 0.75, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.7), "Y" => ([0.08, 0.0, 0.0, 0.35, 0.0, 0.0, 0.15, 0.1, 0.0], 0.7),
        "AA" => ([0.5, 0.0, 0.0, 0.05, 0.0, 0.0, 0.12, 0.2, 0.0], 1.1), "AO" => ([0.42, 0.42, 0.12, 0.0, 0.0, 0.0, 0.05, 0.1, 0.0], 1.2), "AE" => ([0.42, 0.0, 0.0, 0.3, 0.0, 0.0, 0.18, 0.3, 0.0], 1.1), "AH" => ([0.27, 0.0, 0.0, 0.06, 0.0, 0.0, 0.2, 0.08, 0.0], 0.7), "EH" => ([0.3, 0.0, 0.0, 0.25, 0.0, 0.0, 0.16, 0.22, 0.0], 0.95), "IH" => ([0.19, 0.0, 0.0, 0.24, 0.0, 0.0, 0.22, 0.12, 0.0], 0.75), "IY" => ([0.12, 0.0, 0.0, 0.5, 0.0, 0.0, 0.3, 0.18, 0.0], 1.1), "UW" => ([0.13, 0.35, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.5), "UH" => ([0.18, 0.4, 0.3, 0.0, 0.0, 0.0, 0.1, 0.0, 0.0], 1.0), "ER" => ([0.18, 0.42, 0.25, 0.0, 0.0, 0.0, 0.2, 0.08, 0.0], 1.0), _ => ([0.2, 0.0, 0.0, 0.1, 0.0, 0.0, 0.15, 0.1, 0.0], 0.6),
    }
}
/// Vowels that move from one place to another.
fn halves(p: &str) -> Option<(&'static str, &'static str)> { Some(match p { "AY" => ("AA", "IY"), "AW" => ("AE", "UW"), "OY" => ("AO", "IY"), "EY" => ("EH", "IY"), "OW" => ("AO", "UW"), _ => return None }) }
/// The face over time: a row of `SHAPES` for every frame.
pub fn faces(said: &[Said], x: &[f64], rate: f64, fps: f64, length: f64) -> Vec<Vec<f64>> {
    let heard = hear(x, rate); struct Pull { at: f64, half: f64, m: [f64; 9], s: f64, meet: bool }
    let mut l: Vec<Pull> = vec![]; for s in said { let (mid, half) = ((s.from + s.to) / 2.0, (s.to - s.from) / 2.0); let loud = { let (a, b) = ((s.from / HOP) as usize, ((s.to / HOP) as usize + 1).min(heard.v.len())); heard.v.get(a..b).map_or(0.6, |v| v.iter().map(|h| h[0]).fold(0.0, f64::max)) }; let mut put = |p: &str, at: f64, half: f64| { let (mut m, w) = mouth(p); if about(p).0 == Kind::Vowel { let k = 0.55 + 0.6 * loud; m[0] *= k; m[6] *= k; } l.push(Pull { at, half, m, s: w, meet: matches!(p, "P" | "B" | "M" | "F" | "V") }); }; if let Some((a, b)) = halves(&s.sound) { put(a, mid - half * 0.4, half * 0.6); put(b, mid + half * 0.65, half * 0.35); } else { put(&s.sound, mid, half); } }
    let frames = (length * fps).ceil() as usize + 1; let mut from = 0;
    (0..frames).map(|i| { let t = i as f64 / fps; let mut sum = [0.0; 9]; let mut all = 0.05; while from < l.len() && l[from].at + l[from].half < t - 0.5 { from += 1; } let mut meet: Option<(f64, [f64; 9])> = None;
        for p in l[from..].iter().take_while(|p| p.at - p.half < t + 0.5) { let gap = (t - p.at).abs() - p.half * 0.5; let away = gap.max(0.0); // Lips prepare earlier than they let go.
            let reach = if t < p.at { 0.075 } else { 0.06 }; let w = p.s * (-(away / reach).powf(1.3)).exp(); all += w; for (s, m) in sum.iter_mut().zip(p.m) { *s += w * m; } if p.meet { let k = (1.0 - (away - 0.008).max(0.0) / 0.045).clamp(0.0, 1.0); let k = k * k * (3.0 - 2.0 * k); if meet.as_ref().is_none_or(|q| q.0 < k) { meet = Some((k, p.m)); } } }
        let mut o = sum.map(|s| s / all); if let Some((k, m)) = meet { for (a, b) in o.iter_mut().zip(m) { *a += (b - *a) * k; } } let [j, f, p, s, pr, r, d, u, sh] = o; [j, f, p, s, s, pr, pr, r, d, d, u, u, sh].iter().map(|v| (v * 1000.0).round() / 1000.0).collect() }).collect()
}
pub fn track(said: &[Said], x: &[f64], rate: f64, fps: f64, words: &[Word]) -> Value { let r = |v: f64| (v * 1000.0).round() / 1000.0; let length = x.len() as f64 / rate; json!({"kind": "lips", "fps": fps, "length": r(length), "shapes": SHAPES, "frames": faces(said, x, rate, fps, length), "sounds": said.iter().filter(|s| !s.sound.is_empty()).map(|s| json!([s.sound, r(s.from), r(s.to)])).collect::<Vec<_>>(), "words": crate::speech::to_json(words)}) }

#[cfg(test)]
mod tests {
    use super::*;
    fn dict() -> Sounds { let l = "sea S IY1\nmap M AE1 P\nshoe SH UW1\n"; let f = std::env::temp_dir().join("kinema-lips.dict"); std::fs::write(&f, l).expect("written"); Sounds::open(&f) }
    #[test] fn words_become_sounds() { let d = dict(); assert_eq!(d.of("Map,"), ["M", "AE", "P"]); assert_eq!(d.of("maps"), ["M", "AE", "P", "Z"]); assert_eq!(spell("shine"), ["SH", "AY", "N"]); assert_eq!(number("1984"), ["nineteen", "eighty", "four"]); assert_eq!(number("205"), ["two", "hundred", "five"]); }
    /// "sea map" made of hiss, hum and tone at known times.
    fn made() -> (Vec<f64>, f64) { let rate = 16000.0; let mut r = 1u32; let mut last = 0.0; let x = (0..(1.2 * rate) as usize).map(|i| { let t = i as f64 / rate; r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); let w = f64::from(r) / 2_147_483_648.0 - 1.0; let h = w - last; last = w; let tone = |f: f64| (std::f64::consts::TAU * f * t).sin(); match t { t if (0.2..0.34).contains(&t) => 0.12 * h, t if (0.34..0.5).contains(&t) => 0.25 * tone(280.0) + 0.05 * tone(2300.0), t if (0.5..0.6).contains(&t) => 0.12 * tone(180.0), t if (0.6..0.78).contains(&t) => 0.2 * tone(800.0) + 0.1 * tone(500.0), _ => 0.0005 * w } }).collect(); (x, rate) }
    #[test] fn sounds_are_found_where_they_are() { let (x, rate) = made(); let w = |t: &str, a, b| Word { text: t.into(), from: a, to: b, sure: 1.0 }; let words = [w("sea", 0.23, 0.47), w("map", 0.47, 0.86)]; let s = align(&x, rate, &words, &dict()); let got: Vec<(String, f64)> = s.iter().filter(|s| !s.sound.is_empty()).map(|s| (s.sound.clone(), s.from)).collect(); println!("[lips] {got:?}"); for (g, (n, t)) in got.iter().zip([("S", 0.2), ("IY", 0.34), ("M", 0.5), ("AE", 0.6), ("P", 0.78)]) { assert_eq!(g.0, n); assert!((g.1 - t).abs() < 0.03, "{n} at {} not {t}", g.1); }
        let f = faces(&s, &x, rate, 60.0, 1.2); let at = |t: f64| &f[(t * 60.0) as usize]; assert!(at(0.55)[0] < 0.04 && at(0.55)[5] > 0.4, "lips meet for m: {:?}", at(0.55)); assert!(at(0.69)[0] > 0.3, "open for a: {:?}", at(0.69)); assert!(at(0.42)[3] > 0.3, "wide for ee"); let jump = f.windows(2).flat_map(|w| w[0].iter().zip(&w[1]).map(|(a, b)| (a - b).abs()).collect::<Vec<_>>()).fold(0.0, f64::max); assert!(jump < 0.32, "no jumps: {jump}"); }
}
