//! A score in short text, played by recorded instruments in a room.
//!
//!   {"tempo": 72, "parts": [
//!     {"play": "cellos", "how": "long", "notes": "D2:4 A2:4 | Bb2:4 F2:4", "loud": [[0, 0.2], [16, 0.7]]},
//!     {"play": "violins", "how": "short", "notes": "(D4:.5 F4:.5 A4:.5 F4:.5)x4"},
//!     {"play": "piano", "notes": "D3+A3+F4:2*0.6 -:2"}]}
//!
//! A note is pitch:beats, chords with +, a rest is -, `*0.6` sets the strength, (...)x4 repeats, | is for the eye.
//! Notes that touch in a long part are joined. The tempo may change: [[beat, bpm], ...]; it glides in between.
//! `marks` pins beats to seconds of the film, and the tempo bends to meet them.

use crate::players::{name_of, pitch, shelf, Instrument, PLAYERS};
use crate::stage::{self, Stage};
use crate::surround::Layout;
use crate::{chain, AudioError, Wav};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Score {
    #[serde(default)] pub title: String,
    /// Beats a minute, or [[beat, bpm], ...].
    pub tempo: Value,
    /// [[beat, second], ...]: these beats land on these moments of the film.
    #[serde(default)] pub marks: Vec<[f64; 2]>,
    pub parts: Vec<Part>,
    /// hall, studio, church, or a room as in `kin audio stage`.
    #[serde(default)] pub room: Value,
    #[serde(default = "stereo")] pub layout: String,
    #[serde(default = "m20")] pub loud: f64,
    #[serde(default = "tail")] pub tail: f64,
}
fn stereo() -> String { "stereo".into() } fn m20() -> f64 { -20.0 } fn tail() -> f64 { 3.0 }
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// A player from the list, or the name of an .sfz file.
    pub play: String,
    /// long, short, pluck, shiver, far, hit, roll.
    #[serde(default)] pub how: String,
    pub notes: Value,
    /// Strength over beats, 0 whisper to 1 full: [[0, 0.3], [16, 0.8]].
    #[serde(default)] pub loud: Value,
    /// dB up or down against the others.
    #[serde(default)] pub level: f64,
    #[serde(default)] pub at: Option<[f64; 3]>,
    /// Beat where the part begins.
    #[serde(default)] pub from: f64,
    /// Half steps up or down.
    #[serde(default)] pub shift: i32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note { pub beat: f64, pub long: f64, pub key: i32, pub force: f64 }

fn bad(m: String) -> AudioError { AudioError::new("score", m, "a note is D4:2 (pitch:beats), a chord D3+A3:4, a rest -:1, strength *0.6, repeats (...)x4") }

/// Read the short text.
pub fn notes(text: &str) -> Result<Vec<Note>, AudioError> {
    fn run(t: &[String], i: &mut usize, beat: &mut f64, out: &mut Vec<Note>, deep: usize) -> Result<(), AudioError> {
        let mut last = 1.0;
        while *i < t.len() {
            let w = &t[*i];
            *i += 1;
            if w == "|" { continue; }
            if w == "(" {
                let start = *i;
                let mut end = start;
                let mut times = 1;
                let mut n = 0;
                loop {
                    let mut k = start;
                    run(t, &mut k, beat, out, deep + 1)?;
                    end = end.max(k);
                    if n == 0 { times = t.get(end - 1).and_then(|c| c.strip_prefix(")x")).map_or(Ok(1), |c| c.parse::<usize>().map_err(|_| bad(format!("repeat \"{c}\""))))?; if times > 400 { return Err(bad(format!("{times} repeats"))); } }
                    n += 1;
                    if n >= times { break; }
                }
                *i = end;
                continue;
            }
            if w.starts_with(')') { if deep == 0 { return Err(bad("a ) without its (".into())); } return Ok(()); }
            let (body, force) = match w.split_once('*') { Some((a, f)) => (a, f.parse::<f64>().map_err(|_| bad(format!("strength in \"{w}\"")))?), None => (w.as_str(), -1.0) };
            let (p, long) = match body.split_once(':') { Some((p, l)) => { let l = match l.split_once('/') { Some((a, b)) => a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).map(|(a, b)| a / b), None => l.parse::<f64>().ok() }.filter(|l| *l > 0.0).ok_or_else(|| bad(format!("length in \"{w}\"")))?; (p, l) } None => (body, last) };
            last = long;
            if p != "-" { for k in p.split('+') { out.push(Note { beat: *beat, long, key: pitch(k).ok_or_else(|| bad(format!("\"{k}\" in \"{w}\" is not a pitch")))?, force }); } }
            *beat += long;
        }
        if deep > 0 { Err(bad("a ( without its )".into())) } else { Ok(()) }
    }
    let spaced = text.replace('(', " ( ").replace('|', " | ");
    let mut t: Vec<String> = Vec::new();
    for w in spaced.split_whitespace() { match w.find(')') { Some(i) if i > 0 => { t.push(w[..i].into()); t.push(w[i..].into()); } _ => t.push(w.into()) } }
    let mut out = Vec::new();
    run(&t, &mut 0, &mut 0.0, &mut out, 0)?;
    Ok(out)
}

/// Beats to seconds.
pub struct Clock { rows: Vec<(f64, f64)> }
impl Clock {
    pub fn new(tempo: &Value, marks: &[[f64; 2]], end: f64) -> Result<Clock, AudioError> {
        let list: Vec<(f64, f64)> = match tempo { Value::Number(n) => vec![(0.0, n.as_f64().unwrap_or(0.0))], Value::Array(a) => a.iter().filter_map(|r| Some((r[0].as_f64()?, r[1].as_f64()?))).collect(), _ => vec![] };
        if list.is_empty() || list.iter().any(|r| !(r.1 >= 20.0 && r.1 <= 320.0)) || list.windows(2).any(|w| w[1].0 <= w[0].0) { return Err(bad("tempo is beats a minute, 20 to 320, or [[beat, bpm], ...] going forward".into())); }
        let bpm = |b: f64| { let k = list.partition_point(|r| r.0 <= b); if k == 0 { list[0].1 } else if k == list.len() { list[k - 1].1 } else { let (a, c) = (list[k - 1], list[k]); a.1 + (c.1 - a.1) * (b - a.0) / (c.0 - a.0) } };
        let step = 0.125;
        let n = (end / step).ceil() as usize + 2;
        let mut rows = Vec::with_capacity(n);
        let mut t = 0.0;
        for i in 0..n { let b = i as f64 * step; rows.push((b, t)); t += step * 60.0 / bpm(b + step / 2.0); }
        let plain = Clock { rows };
        if marks.is_empty() { return Ok(plain); }
        if marks.windows(2).any(|w| w[1][0] <= w[0][0] || w[1][1] <= w[0][1]) { return Err(bad("marks go forward in beats and seconds".into())); }
        // Stretch each stretch between marks; how much is reported, because 15 % is heard.
        let anchor: Vec<(f64, f64)> = marks.iter().map(|m| (plain.at(m[0]), m[1])).collect();
        let warp = |t: f64| { let k = anchor.partition_point(|a| a.0 <= t); if k == 0 { anchor[0].1 - (anchor[0].0 - t) } else if k == anchor.len() { anchor[k - 1].1 + t - anchor[k - 1].0 } else { let (a, b) = (anchor[k - 1], anchor[k]); a.1 + (t - a.0) * (b.1 - a.1) / (b.0 - a.0) } };
        Ok(Clock { rows: plain.rows.iter().map(|(b, t)| (*b, warp(*t))).collect() })
    }
    pub fn at(&self, beat: f64) -> f64 { let k = ((beat / 0.125) as usize).min(self.rows.len() - 2); let (a, b) = (self.rows[k], self.rows[k + 1]); a.1 + (b.1 - a.1) * (beat - a.0) / (b.0 - a.0) }
}

fn over(v: &Value, usual: f64) -> impl Fn(f64) -> f64 { let r: Vec<(f64, f64)> = match v { Value::Number(n) => vec![(0.0, n.as_f64().unwrap_or(usual))], Value::Array(a) => a.iter().filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?))).collect(), _ => vec![(0.0, usual)] }; move |b| { let k = r.partition_point(|p| p.0 <= b); if r.is_empty() { usual } else if k == 0 { r[0].1 } else if k == r.len() { r[k - 1].1 } else { let (a, c) = (r[k - 1], r[k]); a.1 + (c.1 - a.1) * (b - a.0) / (c.0 - a.0) } } }

type Load<'a> = dyn Fn(&Path) -> Result<Wav, AudioError> + Sync + 'a;
pub struct Done { pub mix: chain::Planes, pub report: Value, pub parts: Vec<(String, Vec<f64>)>, pub midi: Vec<u8> }

pub fn play(s: &Score, dirs: &[PathBuf], rate: f64, load: &Load) -> Result<Done, AudioError> {
    let all = shelf(dirs);
    let mut read: Vec<Vec<Note>> = Vec::new();
    for p in &s.parts {
        let mut n = match &p.notes { Value::String(t) => notes(t)?, Value::Array(a) => a.iter().map(|r| Some(Note { beat: r[0].as_f64()?, long: r[1].as_f64()?, key: r[2].as_i64().map(|k| k as i32).or_else(|| r[2].as_str().and_then(pitch))?, force: r[3].as_f64().unwrap_or(-1.0) })).collect::<Option<Vec<_>>>().ok_or_else(|| bad("notes as rows are [beat, beats, pitch, strength]".into()))?, _ => return Err(bad("notes is text or rows".into())) };
        for k in &mut n { k.beat += p.from; k.key += p.shift; }
        n.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        read.push(n);
    }
    let end = read.iter().flatten().map(|n| n.beat + n.long).fold(0.0, f64::max);
    if end <= 0.0 { return Err(bad("there are no notes".into())); }
    let clock = Clock::new(&s.tempo, &s.marks, end)?;
    let seconds = clock.at(end) + s.tail.max(0.5);
    let len = (seconds * rate) as usize;
    let mut notes_out = Vec::new();
    let mut parts = Vec::new();
    let mut things = Vec::new();
    let mut said = Vec::new();
    let mut players: HashMap<PathBuf, Instrument> = HashMap::new();
    for (pi, (p, n)) in s.parts.iter().zip(&read).enumerate() {
        let known = PLAYERS.iter().find(|k| k.0 == p.play);
        let how = if p.how.is_empty() { known.map_or("long", |k| k.1[0].0) } else { p.how.as_str() };
        let file = match known { Some(k) => k.1.iter().find(|h| h.0 == how).map(|h| h.1).ok_or_else(|| bad(format!("{} cannot play \"{how}\": {}", p.play, k.1.iter().map(|h| h.0).collect::<Vec<_>>().join(", "))))?, None => p.play.as_str() };
        let path = all.get(file).ok_or_else(|| AudioError::new("instrument-missing", format!("the instrument \"{file}\" is not on this machine"), "kin audio instruments --fetch gets the free orchestra (public domain, 3 GB), --dir names a folder of .sfz files"))?;
        if !players.contains_key(path) { players.insert(path.clone(), Instrument::open(path)?); }
        let ins = players.get_mut(path).expect("just there");
        let mut keys: Vec<i32> = n.iter().map(|n| n.key).collect();
        keys.sort_unstable();
        keys.dedup();
        ins.prepare(&keys, load)?;
        let once = matches!(how, "short" | "pluck" | "hit");
        let strength = over(&p.loud, 0.55);
        let salt = pi as u64 * 7919 + 17;
        let r = |k: u64| (crate::containers::splitmix64(salt.wrapping_mul(1_000_003).wrapping_add(k)) >> 40) as f64 / (1u64 << 24) as f64 - 0.5;
        let (lo, hi) = ins.range();
        let outside: Vec<String> = keys.iter().filter(|k| **k < lo - 5 || **k > hi + 5).map(|k| name_of(*k)).collect();
        if !outside.is_empty() { notes_out.push(format!("{}: {} is outside what was recorded ({} to {}) and stays silent", p.play, outside.join(" "), name_of(lo), name_of(hi))); }
        // Long parts one voice after the other; every core takes some notes.
        let counts: Vec<usize> = { let mut c: HashMap<i32, usize> = HashMap::new(); n.iter().map(|n| { let e = c.entry(n.key).or_insert(0); *e += 1; *e - 1 }).collect() };
        let ins = &*ins;
        let jobs = 24usize;
        let sums = kinema_sim::par::map(jobs, |j| {
            let mut o: Vec<f64> = Vec::new();
            for (i, k) in n.iter().enumerate().skip(j).step_by(jobs) {
                if o.is_empty() { o = vec![0.0; len]; }
                // Nobody plays exactly on the beat, or twice the same.
                let late = r(i as u64 * 3) * if once { 0.014 } else { 0.022 };
                let (a, b) = (clock.at(k.beat), clock.at(k.beat + k.long));
                let joined = !once && n.iter().any(|q| q.key != k.key && (q.beat + q.long - k.beat).abs() < 1e-6 && (q.key - k.key).abs() <= 12);
                let next = !once && n.iter().any(|q| (k.beat + k.long - q.beat).abs() < 1e-6);
                let wide = 0.05 * r(i as u64 * 3 + 1);
                let force = |t: f64| { let f = (t / (b - a).max(1e-6)).clamp(0.0, 1.0); (strength(k.beat + k.long * f) * if k.force >= 0.0 { k.force / 0.55 } else { 1.0 } + wide).clamp(0.0, 1.0) };
                ins.play(&mut o, rate, (a + late).max(0.0), (b - a) + if next { 0.05 } else { -0.03_f64.min((b - a) * 0.1) }, k.key, counts[i], joined, once, r(i as u64 * 3 + 2) * 6.0, &force);
            }
            o
        });
        let mut x = vec![0.0; len];
        for o in sums { for (a, b) in x.iter_mut().zip(o) { *a += b; } }
        let g = chain::gain(p.level);
        for v in &mut x { *v *= g; }
        let name = format!("{} {}", pi + 1, p.play);
        let (seat, size) = known.map_or(([0.0, 0.0, -5.0], 1.0), |k| (k.2, k.3));
        things.push(json!({"name": name, "file": name, "at": p.at.unwrap_or(seat), "size": size, "level": null}));
        let peak = x.iter().fold(0.0f64, |a, b| a.max(b.abs()));
        said.push(json!({"part": name, "how": how, "notes": n.len(), "from": keys.first().map(|k| name_of(*k)), "to": keys.last().map(|k| name_of(*k)), "peak_db": chain::db(peak).round()}));
        parts.push((name, x));
    }
    let room = match s.room.as_str() { None if !s.room.is_null() => s.room.clone(), Some("studio") => json!({"box": {"size": [16, 7, 18], "low": [-8, -1.2, -14], "made_of": {"floor": "parquet", "ceiling": "ceiling_tiles", "walls": "wood"}}, "rays": 12000, "seconds": 2}), Some("church") => json!({"box": {"size": [16, 18, 48], "low": [-8, -1.2, -34], "made_of": {"floor": "marble", "walls": "rock", "ceiling": "hall_walls"}}, "rays": 12000, "seconds": 6}), None | Some("hall") => json!({"box": {"size": [22, 15, 38], "low": [-11, -1.2, -17], "made_of": {"floor": "seats", "ceiling": "hall_walls", "walls": "hall_walls"}}, "rays": 12000, "seconds": 4}), Some(r) => return Err(bad(format!("room \"{r}\": hall, studio or church"))) };
    Layout::parse(&s.layout).ok_or_else(|| bad(format!("layout \"{}\"", s.layout)))?;
    let st: Stage = serde_json::from_value(json!({"seconds": seconds, "layout": s.layout, "loud": s.loud, "ear": [0, 0.6, 1.5], "room": room, "things": things})).map_err(|e| bad(e.to_string()))?;
    let kept: BTreeMap<&str, &Vec<f64>> = parts.iter().map(|p| (p.0.as_str(), &p.1)).collect();
    let done = stage::render(&st, rate, &mut |f| kept.get(f).map(|x| chain::wav(&vec![(*x).clone()], rate)).ok_or_else(|| bad(f.into())))?;
    let bend = s.marks.windows(2).filter_map(|m| { let plain = Clock::new(&s.tempo, &[], end).ok()?; let k = (m[1][1] - m[0][1]) / (plain.at(m[1][0]) - plain.at(m[0][0])); ((k - 1.0).abs() > 0.08).then(|| format!("between beats {} and {} the tempo bends by {:.0} %: move a bar line or change the number of bars", m[0][0], m[1][0], (1.0 / k - 1.0) * 100.0)) });
    notes_out.extend(bend);
    let report = json!({"title": s.title, "seconds": (seconds * 100.0).round() / 100.0, "beats": end, "parts": said, "clashes": clashes(&s.parts, &read), "stage": done.report, "notes": notes_out});
    Ok(Done { midi: midi(&s.parts, &read, &clock), mix: done.mix, report, parts })
}

/// Half steps and tritones that are held against each other for a beat or more: meant, or a slip of the pen?
fn clashes(p: &[Part], all: &[Vec<Note>]) -> Vec<Value> {
    let mut n: Vec<(usize, Note)> = all.iter().enumerate().flat_map(|(i, v)| v.iter().map(move |n| (i, *n))).filter(|(_, n)| n.long >= 1.0).collect();
    n.sort_by(|a, b| a.1.beat.total_cmp(&b.1.beat));
    let mut out = Vec::new();
    for (i, (a, x)) in n.iter().enumerate() { for (b, y) in &n[i + 1..] { if y.beat >= x.beat + x.long { break; } let both = (x.beat + x.long).min(y.beat + y.long) - y.beat; let d = (x.key - y.key).abs(); if both >= 1.0 && (d == 1 || d == 13) { out.push(json!({"beat": y.beat, "beats": both, "what": format!("{} {} against {} {}", p[*a].play, name_of(x.key), p[*b].play, name_of(y.key))})); if out.len() >= 24 { return out; } } } }
    out
}

/// The same score as a standard MIDI file, for any other program.
fn midi(p: &[Part], all: &[Vec<Note>], c: &Clock) -> Vec<u8> {
    const T: f64 = 480.0;
    let var = |v: u32, o: &mut Vec<u8>| { let mut b = vec![(v & 127) as u8]; let mut r = v >> 7; while r > 0 { b.push((r & 127) as u8 | 128); r >>= 7; } b.reverse(); o.extend(b); };
    let track = |mut e: Vec<(u32, Vec<u8>)>| { e.sort_by(|a, b| a.0.cmp(&b.0)); let mut o = Vec::new(); let mut t = 0; for (at, d) in e { var(at - t, &mut o); t = at; o.extend(d); } o.extend([0, 0xFF, 0x2F, 0]); let mut r = b"MTrk".to_vec(); r.extend((o.len() as u32).to_be_bytes()); r.extend(o); r };
    let mut out = b"MThd\0\0\0\x06\0\x01".to_vec();
    out.extend((p.len() as u16 + 1).to_be_bytes());
    out.extend((T as u16).to_be_bytes());
    let mut tempo = Vec::new();
    let mut last = 0u32;
    for w in c.rows.windows(2) { let us = ((w[1].1 - w[0].1) / (w[1].0 - w[0].0) * 1e6).round() as u32; if us.abs_diff(last) > last / 500 { let b = us.to_be_bytes(); tempo.push(((w[0].0 * T) as u32, vec![0xFF, 0x51, 3, b[1], b[2], b[3]])); last = us; } }
    out.extend(track(tempo));
    for (i, (p, n)) in p.iter().zip(all).enumerate() {
        let ch = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15][i % 15];
        let mut name = vec![0xFF, 3, p.play.len().min(100) as u8];
        name.extend(p.play.bytes().take(100));
        let mut e = vec![(0, name)];
        let s = over(&p.loud, 0.55);
        for n in n { let k = n.key.clamp(0, 127) as u8; let v = ((if n.force >= 0.0 { n.force } else { s(n.beat) }) * 126.0).clamp(1.0, 126.0) as u8; e.push(((n.beat * T) as u32, vec![0x90 | ch, k, v])); e.push((((n.beat + n.long) * T) as u32 - 1, vec![0x80 | ch, k, 0])); }
        out.extend(track(e));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_short_text_is_read() {
        let n = notes("D4:2 F4 | (A4:.5 -:.5 C5+E5:1*0.8)x2 G4:3/2").unwrap();
        assert_eq!(n.len(), 9);
        assert_eq!(n[1], Note { beat: 2.0, long: 2.0, key: 65, force: -1.0 });
        assert_eq!((n[3].beat, n[3].key, n[3].force), (5.0, 72, 0.8));
        assert_eq!((n[5].beat, n[5].key), (6.0, 69));
        assert_eq!((n[8].beat, n[8].long), (8.0, 1.5));
        assert_eq!(notes("((C4:1)x2 D4:1)x3").unwrap().len(), 9);
        for (t, w) in [("H4:1", "H4"), ("C4:x", "length"), ("(C4:1", "without"), ("C4:1)", "without")] { assert!(notes(t).unwrap_err().message.contains(w), "{t}: {}", notes(t).unwrap_err().message); }
    }
    #[test]
    fn beats_land_on_the_film() {
        let c = Clock::new(&json!(60), &[], 16.0).unwrap();
        assert!((c.at(7.3) - 7.3).abs() < 1e-9);
        let c = Clock::new(&json!([[0, 60], [8, 120]]), &[], 16.0).unwrap();
        // Gliding from 60 to 120: 8 * ln 2 seconds.
        assert!((c.at(8.0) - 8.0 * 2f64.ln()).abs() < 0.002, "{}", c.at(8.0));
        let c = Clock::new(&json!(100), &[[0.0, 0.5], [16.0, 10.0], [32.0, 21.0]], 40.0).unwrap();
        for (b, t) in [(0.0, 0.5), (16.0, 10.0), (32.0, 21.0)] { assert!((c.at(b) - t).abs() < 1e-6); }
    }
    #[test]
    fn slips_are_found() { let p: Vec<Part> = serde_json::from_value(json!([{"play": "cellos", "notes": "D3:4"}, {"play": "violas", "notes": "-:1 Eb3:3"}])).unwrap(); let n: Vec<Vec<Note>> = p.iter().map(|p| notes(p.notes.as_str().unwrap()).unwrap()).collect(); let c = clashes(&p, &n); assert_eq!(c.len(), 1); assert_eq!(c[0]["beats"], 3.0); let m = midi(&p, &n, &Clock::new(&json!(90), &[], 4.0).unwrap()); assert!(m.starts_with(b"MThd") && m.windows(4).filter(|w| *w == b"MTrk").count() == 3); }
}
