//! Recorded instruments: reads SFZ (the open text format sample libraries come in) and plays single notes.
//!
//! What makes recordings sound like players is done here: soft and loud recordings blend while a note swells,
//! repeated notes take different recordings, joined notes slide into each other, long notes are held by
//! going round inside the steady part of the recording.

use crate::{AudioError, Wav};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Region { pub file: PathBuf, pub low: i32, pub high: i32, pub key: f64, pub soft: i32, pub loud: i32, pub offset: usize, pub end: Option<usize>, pub tune: f64, pub release: Option<f64>, pub turn: i32, pub turns: i32, pub at: Option<(f64, f64)> }
pub struct Instrument { pub name: String, pub regions: Vec<Region>, kept: HashMap<PathBuf, Arc<Take>> }
/// One recording, ready to play: mono, level, where it begins and the loop inside its steady part.
struct Take { x: Vec<f32>, rate: f64, level: f64, start: usize, hold: Option<(usize, usize)> }

fn bad(m: String) -> AudioError { AudioError::new("instrument", m, "instruments are folders of .sfz files with their recordings; kin audio instruments lists them") }

/// C4 is 60. Sharps #, flats b.
pub fn pitch(s: &str) -> Option<i32> {
    if let Ok(n) = s.parse::<i32>() { return (0..=127).contains(&n).then_some(n); }
    let mut c = s.chars();
    let base = match c.next()?.to_ascii_uppercase() { 'C' => 0, 'D' => 2, 'E' => 4, 'F' => 5, 'G' => 7, 'A' => 9, 'B' => 11, _ => return None };
    let rest: String = c.collect();
    let (acc, oct) = if let Some(r) = rest.strip_prefix('#') { (1, r.to_string()) } else if let Some(r) = rest.strip_prefix('b') { (-1, r.to_string()) } else { (0, rest) };
    let n = base + acc + (oct.parse::<i32>().ok()? + 1) * 12;
    (0..=127).contains(&n).then_some(n)
}
pub fn name_of(n: i32) -> String { format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][n.rem_euclid(12) as usize], n.div_euclid(12) - 1) }

/// Split an SFZ text into headers with their settings. File names may hold blanks.
fn settings(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("");
        let mut rest = line.trim();
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix('<') { let e = r.find('>').unwrap_or(r.len()); out.push((r[..e].to_string(), vec![])); rest = r.get(e + 1..).unwrap_or("").trim_start(); continue; }
            let Some(eq) = rest.find('=') else { break };
            let key = rest[..eq].trim().to_string();
            let v = &rest[eq + 1..];
            // The value ends where the next `name=` or header starts.
            let mut end = v.len();
            let b = v.as_bytes();
            for (i, c) in v.char_indices() { if c == '<' { end = i; break; } if c == ' ' { let next = v[i + 1..].trim_start(); let n = next.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(next.len()); if n > 0 && next[n..].starts_with('=') { end = i; break; } } }
            debug_assert!(end <= b.len());
            if let Some(h) = out.last_mut() { h.1.push((key, v[..end].trim().to_string())); }
            rest = v[end..].trim_start();
        }
    }
    out
}

impl Instrument {
    pub fn open(path: &Path) -> Result<Instrument, AudioError> {
        let text = String::from_utf8_lossy(&std::fs::read(path).map_err(|e| bad(format!("{}: {e}", path.display())))?).into_owned();
        let dir = path.parent().unwrap_or(Path::new(""));
        let (mut control, mut global, mut group) = (HashMap::new(), HashMap::new(), HashMap::new());
        let mut regions = Vec::new();
        let mut chosen: Option<i32> = None;
        for (h, v) in settings(&text) {
            let m: HashMap<String, String> = v.into_iter().collect();
            match h.as_str() {
                "control" => control = m,
                "global" => { global = m; group = HashMap::new(); }
                "group" | "master" => group = m,
                "region" => {
                    let get = |k: &str| m.get(k).or_else(|| group.get(k)).or_else(|| global.get(k)).map(String::as_str);
                    let num = |k: &str| get(k).and_then(|v| v.parse::<f64>().ok());
                    let note = |k: &str| get(k).and_then(pitch);
                    // Releases and pedal noises are played by other rules; of switched groups the usual one.
                    if get("trigger").is_some_and(|t| t != "attack") || get("on_locc64").is_some() { continue; }
                    if let Some(s) = note("sw_last") { let d = chosen.get_or_insert_with(|| get("sw_default").and_then(pitch).unwrap_or(s)); if s != *d { continue; } }
                    let Some(file) = get("sample") else { continue };
                    let base = control.get("default_path").map_or("", String::as_str);
                    let file = dir.join(format!("{base}{file}").replace('\\', "/"));
                    let key = note("key");
                    let (low, high) = (note("lokey").or(key).unwrap_or(0), note("hikey").or(key).unwrap_or(127));
                    regions.push(Region { file, low, high, key: f64::from(note("pitch_keycenter").or(key).unwrap_or(60)), soft: num("lovel").unwrap_or(0.0) as i32, loud: num("hivel").unwrap_or(127.0) as i32, offset: num("offset").unwrap_or(0.0) as usize, end: num("end").filter(|e| *e > 0.0).map(|e| e as usize), tune: num("tune").unwrap_or(0.0) + 100.0 * num("transpose").unwrap_or(0.0), release: num("ampeg_release"), turn: num("seq_position").unwrap_or(1.0) as i32, turns: num("seq_length").unwrap_or(1.0) as i32, at: num("lorand").zip(num("hirand")) });
                }
                _ => {}
            }
        }
        if regions.is_empty() { return Err(bad(format!("{} has nothing to play", path.display()))); }
        Ok(Instrument { name: path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string(), regions, kept: HashMap::new() })
    }
    pub fn range(&self) -> (i32, i32) { (self.regions.iter().map(|r| r.low).min().unwrap_or(0), self.regions.iter().map(|r| r.high).max().unwrap_or(127)) }

    /// A key nobody recorded borrows its neighbour's recording, up to a fourth away.
    fn covered(&self, key: i32) -> i32 { (0..=5).flat_map(|d| [key - d, key + d]).find(|k| self.regions.iter().any(|r| r.low <= *k && *k <= r.high)).unwrap_or(key) }
    /// The recordings of one key from soft to loud; `n` counts the times it was played.
    fn layers(&self, key: i32, n: usize) -> Vec<&Region> {
        let key = self.covered(key);
        let mut near: Vec<&Region> = self.regions.iter().filter(|r| r.low <= key && key <= r.high).collect();
        if near.is_empty() { return vec![]; }
        near.sort_by_key(|r| (r.soft, r.turn));
        let mut out: Vec<&Region> = Vec::new();
        for r in &near {
            if out.iter().any(|o| o.soft == r.soft) { continue; }
            let same: Vec<&&Region> = near.iter().filter(|o| o.soft == r.soft).collect();
            out.push(same[n % same.len()]);
        }
        out
    }
    /// Load what a set of keys needs.
    pub fn prepare(&mut self, keys: &[i32], load: &(dyn Fn(&Path) -> Result<Wav, AudioError> + Sync)) -> Result<(), AudioError> {
        let keys: Vec<i32> = keys.iter().map(|k| self.covered(*k)).collect();
        let mut want: Vec<(PathBuf, usize, Option<usize>)> = Vec::new();
        for r in &self.regions { if keys.iter().any(|k| r.low <= *k && *k <= r.high) && !self.kept.contains_key(&r.file) && !want.iter().any(|w| w.0 == r.file) { want.push((r.file.clone(), r.offset, r.end)); } }
        let got: Vec<Result<Take, AudioError>> = kinema_sim::par::map(want.len(), |i| {
            let w = load(&want[i].0)?;
            let ch = w.channels.max(1) as usize;
            let mut x: Vec<f32> = w.samples.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
            if let Some(e) = want[i].2 { x.truncate(e); }
            x.drain(..want[i].1.min(x.len()));
            let rate = f64::from(w.sample_rate);
            let win = (0.05 * rate) as usize;
            let power: Vec<f64> = x.chunks(win.max(1)).map(|c| c.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / c.len() as f64).collect();
            let top = power.iter().copied().fold(1e-14, f64::max);
            // Level: the loudest third of a second, as one hears it.
            let level = (0..power.len()).map(|i| power[i..(i + 7).min(power.len())].iter().sum::<f64>() / 7.0).fold(1e-14, f64::max).sqrt();
            let start = x.iter().position(|v| f64::from(*v).powi(2) > top * 0.0016).unwrap_or(0).saturating_sub((0.004 * rate) as usize);
            Ok(Take { hold: hold(&x, &power, top, win, rate), x, rate, level, start })
        });
        for (w, t) in want.into_iter().zip(got) { self.kept.insert(w.0, Arc::new(t?)); }
        Ok(())
    }

    /// Play one note into `out`. `force` gives the strength 0 to 1 at a second of the note.
    #[allow(clippy::too_many_arguments)]
    pub fn play(&self, out: &mut [f64], rate: f64, at: f64, long: f64, key: i32, n: usize, joined: bool, once: bool, cents: f64, force: &dyn Fn(f64) -> f64) -> bool {
        let l = self.layers(key, n);
        let takes: Vec<(&Region, &Take)> = l.iter().filter_map(|r| self.kept.get(&r.file).map(|t| (*r, &**t))).collect();
        if takes.is_empty() { return false; }
        let count = takes.len();
        for (i, (r, t)) in takes.iter().enumerate() {
            let step = 2f64.powf((f64::from(key) - r.key) / 12.0 + (r.tune + cents) / 1200.0) * t.rate / rate;
            let first = t.start as f64 + if joined { 0.07 * t.rate } else { 0.0 };
            let whole = (t.x.len() as f64 - first) / step / rate;
            let sound = if once { whole } else { long };
            let fall = if once { 0.03 } else { r.release.unwrap_or(0.35).clamp(0.12, 1.2) };
            let total = sound + fall;
            let from = (at * rate).round() as i64;
            let mut p = first;
            let rise = if joined { 0.06 } else { 0.002 };
            let mut share = 0.0;
            for k in 0..(total * rate) as i64 {
                let s = k as f64 / rate;
                if k % 64 == 0 {
                    // Between the soft and the loud recording, by strength.
                    let f = force(s.min(sound)).clamp(0.0, 1.0);
                    let place = f * (count as f64 - 1.0);
                    let d = (place - i as f64).abs();
                    let mix = if once { f64::from(u8::from(place.round() as usize == i)) } else if d < 1.0 { (d * std::f64::consts::FRAC_PI_2).cos() } else { 0.0 };
                    // From very soft to very loud is some 30 dB for a player.
                    share = mix * 10f64.powf((-30.0 + 30.0 * f) / 20.0) * 0.1 / t.level;
                }
                let i0 = p as usize;
                if i0 + 2 >= t.x.len() { break; }
                if share > 0.0 {
                    let g = |q: f64| -> f64 { let i = q as usize; if i + 2 >= t.x.len() { return 0.0; } let f = q - i as f64; let (a, b, c, d) = (f64::from(t.x[i.saturating_sub(1)]), f64::from(t.x[i]), f64::from(t.x[i + 1]), f64::from(t.x[i + 2])); b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a))) };
                    let mut v = g(p);
                    // Near the end of the loop its beginning comes in.
                    if let (Some((a, b)), false) = (t.hold, once) { let lap = ((b - a) as f64 * 0.35).min(0.4 * t.rate); let left = b as f64 - p; if left < lap && sound > whole * 0.85 { let w = (1.0 - left / lap).clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2; v = v * w.cos() + g(p - (b - a) as f64) * w.sin(); } }
                    let e = (s / rise).min(1.0) * if s > sound { ((1.0 - (s - sound) / fall).max(0.0)).powi(2) } else { 1.0 };
                    let q = from + k;
                    if q >= 0 { if let Some(o) = out.get_mut(q as usize) { *o += v * share * e; } }
                }
                p += step;
                if let (Some((a, b)), false) = (t.hold, once) { if p >= b as f64 && sound > whole * 0.85 { p -= (b - a) as f64; } }
            }
        }
        true
    }
}

/// Where a recording is steady enough to go round in: after the start, before it dies away, where the two
/// ends of the loop look most alike.
fn hold(x: &[f32], power: &[f64], top: f64, win: usize, rate: f64) -> Option<(usize, usize)> {
    let steady: Vec<usize> = (0..power.len()).filter(|i| power[*i] > top * 0.08).collect();
    let (a, b) = (*steady.first()?, *steady.last()?);
    let (from, to) = (a + ((b - a) * 3) / 10, a + ((b - a) * 92) / 100);
    if (to.saturating_sub(from)) * win < (0.7 * rate) as usize { return None; }
    // Dying sounds (piano, harp, bells) are never held.
    let q = |i: usize| power[i..(i + 6).min(power.len())].iter().sum::<f64>();
    if q(to.saturating_sub(6)) < q(from) * 0.12 { return None; }
    let end = (to * win).min(x.len().saturating_sub(2));
    let n = (0.03 * rate) as usize;
    let tail = &x[end - n..end];
    let mut best = (f32::MIN, from * win);
    let mut s = from * win;
    while s < from * win + (0.05 * rate) as usize { if s >= n { let h = &x[s - n..s]; let d: f32 = h.iter().zip(tail).map(|(a, b)| a * b).sum(); if d > best.0 { best = (d, s); } } s += 2; }
    Some((best.1, end))
}

/// Usual names for the free VSCO 2 and VCSL orchestras: who, how, file, seat in metres from the listener.
pub const PLAYERS: [(&str, &[(&str, &str)], [f64; 3], f64); 24] = [
    ("violins", &[("long", "ViolinEnsSusVib"), ("short", "ViolinEnsSpic"), ("pluck", "ViolinEnsPizz"), ("shiver", "ViolinEnsTrem")], [-4.0, 0.0, -4.0], 3.5),
    ("violin", &[("long", "SViolinVib"), ("short", "SViolinSpic"), ("pluck", "SViolinPizz"), ("shiver", "SViolinTrem")], [-1.8, 0.0, -3.0], 0.5),
    ("violas", &[("long", "ViolaEnsSusVib"), ("short", "ViolaEnsSpic"), ("pluck", "ViolaEnsPizz"), ("shiver", "ViolaEnsTrem")], [1.5, 0.0, -5.0], 3.0),
    ("cellos", &[("long", "CelloEnsSusVib"), ("short", "CelloEnsSpic"), ("pluck", "CelloEnsPizz"), ("shiver", "CelloEnsTrem")], [4.0, 0.0, -4.2], 3.0),
    ("basses", &[("long", "ContrabassSusVB"), ("short", "ContrabassSpic"), ("pluck", "ContrabassPizz"), ("shiver", "ContrabassTrem")], [5.8, 0.0, -6.0], 2.5),
    ("flute", &[("long", "FluteSusVib"), ("short", "FluteStac")], [-1.6, 0.3, -7.0], 0.5),
    ("piccolo", &[("long", "PiccoloSus"), ("short", "PiccoloStac")], [-2.4, 0.3, -7.0], 0.4),
    ("oboe", &[("long", "OboeSusVib"), ("short", "OboeStac")], [0.6, 0.3, -7.0], 0.5),
    ("clarinet", &[("long", "ClarinetSus"), ("short", "ClarinetStac")], [-1.2, 0.5, -8.2], 0.5),
    ("bassoon", &[("long", "BassoonSus"), ("short", "BassoonStac")], [1.0, 0.5, -8.2], 0.6),
    ("horns", &[("long", "FHornSus"), ("short", "FHornStac"), ("far", "FHornMute")], [-3.8, 0.6, -9.0], 2.0),
    ("trumpet", &[("long", "TrumpetSus"), ("short", "TrumpetStac"), ("far", "TrumpetStraightMuteSus")], [1.4, 0.6, -10.0], 0.8),
    ("trombone", &[("long", "TromboneSus"), ("short", "TromboneStac")], [3.2, 0.6, -10.0], 1.0),
    ("tuba", &[("long", "TubaSus"), ("short", "TubaStac")], [4.8, 0.6, -9.6], 1.0),
    ("timpani", &[("hit", "Timpani"), ("roll", "TimpaniRolls")], [-1.5, 0.8, -11.0], 1.5),
    ("bass_drum", &[("hit", "Bass Drum 1")], [-4.5, 0.8, -11.0], 1.2),
    ("snare", &[("hit", "Snare Drum, Modern 1")], [-3.2, 0.8, -11.0], 0.5),
    ("harp", &[("long", "Harp")], [-5.6, 0.0, -6.0], 1.0),
    ("piano", &[("long", "UprightPiano")], [-4.6, 0.0, -3.0], 1.4),
    ("glockenspiel", &[("long", "Glockenspiel")], [-5.0, 0.5, -8.5], 0.6),
    ("marimba", &[("long", "Marimba")], [-5.4, 0.5, -9.6], 1.6),
    ("bells", &[("long", "TubularBells")], [-5.8, 0.6, -10.5], 0.8),
    ("organ", &[("long", "OrganLoud"), ("far", "OrganQuiet")], [0.0, 3.0, -14.0], 5.0),
    ("frame_drum", &[("hit", "Frame Drum")], [-3.8, 0.4, -9.8], 0.8),
];

/// All .sfz files below some folders, by name.
pub fn shelf(dirs: &[PathBuf]) -> HashMap<String, PathBuf> {
    let mut out = HashMap::new();
    let mut todo: Vec<PathBuf> = dirs.to_vec();
    while let Some(d) = todo.pop() { let Ok(r) = std::fs::read_dir(&d) else { continue }; for e in r.flatten() { let p = e.path(); if p.is_dir() { todo.push(p); } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sfz")) { if let Some(n) = p.file_stem().and_then(|s| s.to_str()) { out.entry(n.to_string()).or_insert(p); } } } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_numbers() { assert_eq!(pitch("C4"), Some(60)); assert_eq!(pitch("Bb3"), Some(58)); assert_eq!(pitch("f#2"), Some(42)); assert_eq!(pitch("H2"), None); assert_eq!(name_of(58), "A#3"); }
    #[test]
    fn settings_with_blanks_in_file_names() {
        let s = settings("<control>\ndefault_path=Strings\\Cello Section\\\n<group> seq_length=2 // two\n<region> sample=low A 1.wav lokey=a2 hikey=60 <region>\nsample=b.wav");
        assert_eq!(s[0].1[0].1, "Strings\\Cello Section\\");
        assert_eq!(s[2].1, [("sample".into(), "low A 1.wav".into()), ("lokey".into(), "a2".into()), ("hikey".into(), "60".into())]);
        assert_eq!(s.len(), 4);
    }
    #[test]
    fn a_short_recording_holds_a_long_note_in_tune() {
        let dir = std::env::temp_dir().join(format!("kinema-sfz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.sfz"), "<global> ampeg_release=0.2 <region> sample=a.wav lokey=48 hikey=72 pitch_keycenter=60 hivel=60 <region> sample=b.wav lokey=48 hikey=72 pitch_keycenter=60 lovel=61").unwrap();
        let mut i = Instrument::open(&dir.join("t.sfz")).unwrap();
        let load = |_: &Path| Ok(crate::chain::wav(&vec![(0..88200).map(|i| 0.2 * (std::f64::consts::TAU * 261.63 * i as f64 / 44100.0).sin() * (i as f64 / 2000.0).min(1.0)).collect()], 44100.0));
        i.prepare(&[67], &load).unwrap();
        let mut out = vec![0.0; 48000 * 8];
        assert!(i.play(&mut out, 48000.0, 0.5, 6.0, 67, 0, false, false, 0.0, &|t| 0.3 + 0.1 * t));
        let p = |a: usize| (out[a..a + 4800].iter().map(|v| v * v).sum::<f64>() / 4800.0).sqrt();
        assert!(p(1000) < 1e-9 && p(48000 * 7) < 1e-9);
        let z = out[48000..48000 * 6].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 / 5.0;
        assert!((z - 392.0).abs() < 2.5, "{z}");
        // Louder as asked: 0.5 in strength is 15 dB.
        let rise = 20.0 * (p(48000 * 6) / p(48000)).log10();
        assert!((rise - 15.0).abs() < 2.5, "{rise}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
