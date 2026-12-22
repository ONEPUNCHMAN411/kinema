//! The sound stage: things that sound, at their places in the scene, heard by the camera.
//!
//! Every thing has a place or a path in metres. The mix works out what the ears get: how loud (half as loud
//! a pressure at twice the way), how late (so a passing car changes pitch by itself), how dull (air takes the
//! treble), from which loudspeakers, whether a wall is in between, and what the room adds.
//! A thing sounds in one of three ways: a recording, layers that follow a number of the picture (speed,
//! engine load, rain), or hits (contacts from a simulation, footsteps) played from a kit of recordings.

use crate::chain::{self, db, gain, Biquad, Planes};
use crate::room::{response, Room, Shape};
use crate::surround::{ears, heard, Layout, Object, P3};
use crate::{AudioError, Wav};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const C: f64 = 343.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub seconds: f64,
    #[serde(default = "stereo")] pub layout: String,
    /// Loudness of the whole, LUFS: -14 web, -16 podcast, -23 TV, -27 cinema dialogue. Left out: as it comes.
    #[serde(default)] pub loud: Option<f64>,
    #[serde(default = "mone")] pub peak: f64,
    /// Where the ears are: a place, or [t, x, y, z, look x, look y, look z] over time.
    #[serde(default)] pub ear: Value,
    #[serde(default)] pub room: Option<Around>,
    #[serde(default)] pub things: Vec<Thing>,
    /// Music and wide ambience that has no place.
    #[serde(default)] pub beds: Vec<Bed>,
    /// Steps for the whole mix, before the loudness.
    #[serde(default)] pub chain: Value,
}
fn stereo() -> String { "stereo".into() } fn mone() -> f64 { -1.0 } fn one() -> f64 { 1.0 }

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Around { /** A recorded room. */ File { ir: String, #[serde(default = "fifth")] wet: f64 }, /** Worked out from walls. */ Made(Box<Room>) }
fn fifth() -> f64 { 0.2 }

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bed { pub file: String, #[serde(default = "m26")] pub level: f64, #[serde(default)] pub from: f64, #[serde(default)] pub to: Option<f64>, #[serde(default)] pub trim: f64, #[serde(default)] pub r#loop: bool, #[serde(default = "one")] pub fade_in: f64, #[serde(default = "one")] pub fade_out: f64, /** 0 only in front, 1 all around. */ #[serde(default)] pub around: f64, #[serde(default)] pub chain: Value }
fn m26() -> f64 { -26.0 }

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    pub name: String,
    /// A place [x, y, z] or a path [[t, x, y, z], ...], metres.
    #[serde(default)] pub at: Value,
    #[serde(default)] pub file: Option<String>,
    #[serde(default)] pub from: f64, #[serde(default)] pub to: Option<f64>, #[serde(default)] pub trim: f64, #[serde(default)] pub r#loop: bool,
    /// Loudness of the recording 1 m away, LUFS. A voice about -20, a car -5, thunder far above. null: as recorded.
    #[serde(default = "usual")] pub level: Option<f64>,
    /// Width of the thing in metres: a wide one does not shrink to a point close by.
    #[serde(default = "small")] pub size: f64,
    #[serde(default)] pub chain: Value,
    /// How much goes into the room, 1 as in nature.
    #[serde(default = "one")] pub send: f64,
    /// Share for the bass speaker.
    #[serde(default)] pub bass: f64,
    /// Numbers of the picture over time: {"speed": [[t, v], ...]}.
    #[serde(default)] pub by: BTreeMap<String, Vec<[f64; 2]>>,
    #[serde(default)] pub layers: Vec<Layer>,
    #[serde(default)] pub hits: Vec<Hit>,
    /// Recordings for hits by what they are made of: {"wood": ["a.wav", ...], "any": [...]}.
    #[serde(default)] pub kit: BTreeMap<String, Vec<String>>,
}
fn usual() -> Option<f64> { Some(-20.0) } fn small() -> f64 { 0.3 }

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub file: String, pub follow: String,
    /// Silent below the first number, full from the second to the third, silent again after the fourth.
    #[serde(default)] pub fade: Vec<f64>,
    /// The value at which the recording was made: it plays faster above and slower below. 0: pitch stays.
    #[serde(default)] pub pitch_at: f64,
    #[serde(default)] pub level: f64,
    /// The recording is a motor revving up or down, and the followed number is its speed: this many beats a turn
    /// (half the cylinders: 4 for a V8, 2 for four in a row), the number in turns a minute. Any speed comes out.
    #[serde(default)] pub beats: f64,
    /// Another number that also sets how loud this layer is, 0 to 1 (engine load).
    #[serde(default)] pub also: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hit { pub t: f64, #[serde(default)] pub at: Option<P3>, /** What meets what: a name in the kit. */ #[serde(default)] pub what: String, /** Speed of the blow, m/s. */ #[serde(default = "one")] pub speed: f64, /** Mass of the lighter one, kg. */ #[serde(default = "one")] pub mass: f64 }

type Load<'a> = dyn FnMut(&str) -> Result<Wav, AudioError> + 'a;
fn bad(m: String) -> AudioError { AudioError::new("audio-bad-stage", m, "see the skill `sound-stage`: {\"seconds\": 8, \"layout\": \"5.1\", \"things\": [{\"name\": \"car\", \"file\": \"car.wav\", \"at\": [[0, -20, 0, -4], [8, 20, 0, -4]]}]}") }

/// Numbers over time, read in between.
struct Track { rows: Vec<Vec<f64>> }
impl Track {
    fn new(v: &Value, width: usize, what: &str, rest: &[f64]) -> Result<Track, AudioError> {
        let row = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<f64>>());
        if v.is_null() { let mut r = vec![0.0]; r.extend(rest); return Ok(Track { rows: vec![r] }); }
        let list = v.as_array().ok_or_else(|| bad(format!("{what}: not a list")))?;
        let mut rows: Vec<Vec<f64>> = if list.first().is_some_and(Value::is_number) { let mut r = vec![0.0]; r.extend(row(v).expect("numbers")); vec![r] } else { list.iter().filter_map(row).collect() };
        for r in &mut rows { if r.len() == 4 && width == 6 { r.extend([0.0, 0.0, -1.0]); } if r.len() != width + 1 { return Err(bad(format!("{what}: a row has {} numbers, wanted time and {width} more", r.len()))); } }
        if rows.is_empty() || rows.windows(2).any(|w| w[1][0] < w[0][0]) { return Err(bad(format!("{what}: rows must go forward in time"))); }
        Ok(Track { rows })
    }
    fn at(&self, t: f64) -> Vec<f64> {
        let k = self.rows.partition_point(|r| r[0] <= t);
        if k == 0 { return self.rows[0][1..].to_vec(); }
        let a = &self.rows[k - 1];
        let Some(b) = self.rows.get(k) else { return a[1..].to_vec() };
        let f = (t - a[0]) / (b[0] - a[0]).max(1e-9);
        a[1..].iter().zip(&b[1..]).map(|(x, y)| x + (y - x) * f).collect()
    }
    fn place(&self, t: f64) -> P3 { let v = self.at(t); [v[0], v[1], v[2]] }
}

fn mono(w: &Wav, rate: f64) -> Vec<f64> { let w = crate::import::to_rate(w, rate as u32); let p = chain::planes(&w); let n = p.len() as f64; (0..p.first().map_or(0, Vec::len)).map(|i| p.iter().map(|c| c[i]).sum::<f64>() / n).collect() }
/// Set to a loudness: the whole of a long sound, the loudest part of a short one.
fn level(x: &mut [f64], rate: f64, lufs: f64) -> f64 { let w = chain::wav(&vec![x.to_vec()], rate); let now = if x.len() as f64 > 3.0 * rate { crate::integrated_lufs(&w) } else { crate::master::loudest_window_lufs(x, rate, 0.4) }; let g = now.map_or(0.0, |n| gain(lufs - n)); for v in x { *v *= g; } g }
/// A piece that can go round without a seam: its end is laid over its start.
fn round(x: &[f64], rate: f64) -> Vec<f64> { let f = ((0.35 * rate) as usize).min(x.len() / 3); let n = x.len() - f; let mut y = x[..n].to_vec(); for i in 0..f { let a = (i as f64 + 0.5) / f as f64 * std::f64::consts::FRAC_PI_2; y[i] = y[i] * a.sin() + x[n + i] * a.cos(); } y }
/// Between samples: a smooth curve through four of them.
#[inline(always)]
fn read(x: &[f64], p: f64, wrap: bool) -> f64 {
    let i = p.floor();
    let f = p - i;
    let i = i as i64;
    let n = x.len() as i64;
    let g = |k: i64| if wrap { x[(k.rem_euclid(n)) as usize] } else if k >= 0 && k < n { x[k as usize] } else { 0.0 };
    let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
    b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
}

/// What a thing itself gives off, 1 m away, over the whole film.
fn voice(th: &Thing, n: usize, rate: f64, load: &mut Load, notes: &mut Vec<String>) -> Result<Vec<f64>, AudioError> {
    let mut out = vec![0.0; n];
    if let Some(f) = &th.file {
        let mut x = mono(&load(f)?, rate);
        x.drain(..((th.trim * rate) as usize).min(x.len()));
        if th.r#loop && x.len() > 1000 { x = round(&x, rate); }
        if !x.is_empty() {
            if let Some(l) = th.level { level(&mut x, rate, l); }
            let (a, b) = ((th.from * rate) as usize, th.to.map_or(n, |t| ((t * rate) as usize).min(n)));
            let b = if th.r#loop { b } else { b.min(a + x.len()) };
            let edge = (0.005 * rate) as usize;
            for i in a..b { let k = (i - a).min(b - 1 - i); out[i] = x[(i - a) % x.len()] * (k as f64 / edge as f64).min(1.0); }
        }
    }
    for l in &th.layers {
        let by = th.by.get(&l.follow).ok_or_else(|| bad(format!("{}: a layer follows `{}`, but `by` has {}", th.name, l.follow, if th.by.is_empty() { "nothing".into() } else { th.by.keys().cloned().collect::<Vec<_>>().join(", ") })))?;
        let also = match &l.also { Some(k) => Some(th.by.get(k).ok_or_else(|| bad(format!("{}: `also` names `{k}`, which `by` does not have", th.name)))?), None => None };
        if !l.fade.is_empty() && l.fade.len() != 4 { return Err(bad(format!("{}: `fade` takes four numbers: silent, full, full, silent", th.name))); }
        let track = |rows: &Vec<[f64; 2]>| Track { rows: rows.iter().map(|r| r.to_vec()).collect() };
        let (by, also) = (track(by), also.map(track));
        if by.rows.is_empty() { continue; }
        let mut x = mono(&load(&l.file)?, rate);
        if x.len() < rate as usize / 4 { notes.push(format!("{}: {} is too short to loop", th.name, l.file)); continue; }
        level(&mut x, rate, th.level.unwrap_or(-20.0) + l.level);
        if l.beats > 0.0 {
            let e = crate::revs::Engine::new(&x, rate);
            let Some((lo, hi)) = e.span() else { notes.push(format!("{}: no beat of a motor is heard in {}", th.name, l.file)); continue };
            let turn = |b: f64| (b * 60.0 / l.beats / 10.0).round() * 10.0;
            notes.push(format!("{}: {} holds {} to {} turns a minute", th.name, l.file, turn(lo), turn(hi)));
            let y = e.run(n, &|t| by.at(t)[0] / 60.0 * l.beats);
            let mut g = 0.0;
            for (i, (o, v)) in out.iter_mut().zip(y).enumerate() { if i % 64 == 0 { g = also.as_ref().map_or(1.0, |a| a.at(i as f64 / rate)[0].clamp(0.0, 1.0)); } *o += v * g; }
            continue;
        }
        let x = round(&x, rate);
        let (mut p, mut g) = (0.0, 0.0);
        let (mut g0, mut speed) = (0.0, 1.0);
        for (i, o) in out.iter_mut().enumerate() {
            if i % 64 == 0 {
                let v = by.at(i as f64 / rate)[0];
                let f = &l.fade;
                let up = |a: f64, b: f64| if b <= a { f64::from(u8::from(v >= a)) } else { ((v - a) / (b - a)).clamp(0.0, 1.0) };
                g = if f.is_empty() { 1.0 } else { (up(f[0], f[1]).min(1.0 - up(f[2], f[3])) * std::f64::consts::FRAC_PI_2).sin() };
                if let Some(a) = &also { g *= a.at(i as f64 / rate)[0].clamp(0.0, 1.0); }
                if l.pitch_at > 0.0 { speed = (v / l.pitch_at).clamp(0.45, 2.2); }
                if i == 0 { g0 = g; }
            }
            g0 += (g - g0) * 0.002;
            p += speed;
            if p >= x.len() as f64 { p -= x.len() as f64; }
            if g0 > 1e-5 { *o += read(&x, p, true) * g0; }
        }
    }
    let steps = if th.chain.is_null() { vec![] } else { chain::steps(&th.chain)? };
    if !steps.is_empty() { let (mut y, _) = chain::run(vec![out], rate, &steps, load)?; out = y.swap_remove(0); out.resize(n, 0.0); }
    Ok(out)
}

/// Hits that come at the same moment melt into the hardest one; a kit is never played twice in a row the same way.
fn thin(hits: &[Hit]) -> Vec<(Hit, f64)> {
    let e = |h: &Hit| 0.5 * h.mass.max(1e-5) * h.speed * h.speed;
    let mut all: Vec<&Hit> = hits.iter().collect();
    all.sort_by(|a, b| e(b).total_cmp(&e(a)));
    let mut out: Vec<(Hit, f64)> = Vec::new();
    for h in all { match out.iter_mut().filter(|(k, _)| k.what == h.what && (k.t - h.t).abs() < 0.03).nth(2) { Some(k) => k.1 += e(h), None => out.push((h.clone(), e(h))) } if out.len() >= 600 { break; } }
    out.sort_by(|a, b| a.0.t.total_cmp(&b.0.t));
    out
}

/// One way from a thing to the ears, added to the mix.
struct Way { delay: f64, gain: Vec<f64>, dull: f64, shade: [f64; 2] }
struct Ears<'a> { layout: Layout, path: &'a Track, room: Option<&'a Shape> }
impl Ears<'_> {
    fn way(&self, at: P3, t: f64, size: f64) -> (Way, f64) {
        let v = self.path.at(t);
        let (ear, look) = ([v[0], v[1], v[2]], [v[3], v[4], v[5]]);
        let (az, el, d) = heard(at, ear, look);
        // A thing with width fills the view when it is close.
        let spread = (size / (2.0 * d.max(0.05))).atan() / std::f64::consts::PI;
        let hidden = self.room.is_some_and(|r| r.blocked(ear, at));
        let near = d.max(size * 0.5).max(0.25);
        // Air: 3 dB at this pitch over this way. Round a corner only the low part bends.
        let dull = (3.0 / (1.64e-9 * near)).sqrt().min(if hidden { 900.0 } else { 20_000.0 });
        let g = 1.0 / near * if hidden { 0.35 } else { 1.0 };
        let (gain, shade, extra) = if self.layout == Layout::Headphones { let e = ears(az, el); let both = spread * 2.0; (vec![g * 0.7; 2], [e[0].1 * (1.0 - both) + both, e[1].1 * (1.0 - both) + both], Some([e[0].0, e[1].0])) } else { (self.layout.gains(az, el, spread).iter().map(|v| v * g).collect(), [1.0; 2], None) };
        let mut w = Way { delay: near / C, gain, dull, shade };
        // Delays of the two ears travel in the gains list for headphones.
        if let Some(e) = extra { w.gain.extend(e); }
        (w, d)
    }
}

pub struct Done { pub mix: Planes, pub report: Value, pub objects: Vec<(Object, Vec<f64>)>, pub bed: Planes }

pub fn render(s: &Stage, rate: f64, load: &mut Load) -> Result<Done, AudioError> {
    let layout = Layout::parse(&s.layout).ok_or_else(|| bad(format!("layout \"{}\": use mono, stereo, headphones, 5.1, 7.1 or 7.1.4", s.layout)))?;
    if !(s.seconds > 0.0 && s.seconds <= 4.0 * 3600.0) { return Err(bad("`seconds` must be above 0".into())); }
    let n = (s.seconds * rate).round() as usize;
    let ch = layout.channels();
    let path = Track::new(&s.ear, 6, "ear", &[0.0, 0.0, 0.0, 0.0, 0.0, -1.0])?;
    let mut mix: Planes = vec![vec![0.0; n]; ch];
    let mut notes = Vec::new();
    let mut said = Vec::new();
    let mut objects = Vec::new();
    // For the object master: everything that is not an object.
    let mut bed: Planes = vec![vec![0.0; n]; 6];
    let shape = match &s.room { Some(Around::Made(r)) => Some((Shape::new(r).map_err(bad)?, r)), _ => None };
    let given = match &s.room { Some(Around::File { ir, wet }) => Some((chain::planes(&crate::import::to_rate(&load(ir)?, rate as u32)), *wet)), _ => None };
    let ears_at = Ears { layout, path: &path, room: shape.as_ref().map(|s| &s.0) };
    let mut rooms: Vec<(P3, Vec<f64>)> = Vec::new();
    // What goes into the room, gathered by place: things less than 3 m apart share the answer of the room.
    let mut into = |at: P3, x: &[f64], send: f64, from: usize| {
        if send <= 0.0 || (shape.is_none() && given.is_none()) { return; }
        let near = |p: &P3| (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f64>().sqrt();
        let best = (0..rooms.len()).min_by(|a, b| near(&rooms[*a].0).total_cmp(&near(&rooms[*b].0)));
        let k = match best { Some(k) if given.is_some() || near(&rooms[k].0) < 3.0 || rooms.len() >= 6 => k, _ => { rooms.push((at, vec![0.0; n])); rooms.len() - 1 } };
        for (i, v) in x.iter().enumerate() { if let Some(o) = rooms[k].1.get_mut(from + i) { *o += v * send; } }
    };
    for th in &s.things {
        let place = Track::new(&th.at, 3, &format!("{}: `at`", th.name), &[0.0, 0.0, -2.0])?;
        let x = voice(th, n, rate, load, &mut notes)?;
        let sounding = x.iter().any(|v| v.abs() > 1e-6);
        let mut nearest = f64::MAX;
        let mut top = 0.0f64;
        if sounding {
            // How things stand every 128 samples, with a straight line in between.
            const STEP: usize = 128;
            let marks: Vec<(Way, f64)> = kinema_sim::par::map(n / STEP + 2, |k| { let t = (k * STEP) as f64 / rate;
                // What is heard now left when the thing was somewhere else.
                let v = path.at(t);
                let mut left = t;
                for _ in 0..6 { let p = place.place(left); left = t - ((p[0] - v[0]).powi(2) + (p[1] - v[1]).powi(2) + (p[2] - v[2]).powi(2)).sqrt() / C; }
                ears_at.way(place.place(left), t, th.size) });
            nearest = marks.iter().map(|m| m.1).fold(f64::MAX, f64::min);
            let parts: Vec<Vec<f64>> = kinema_sim::par::map(ch, |c| {
                if layout.bass() == Some(c) { return vec![]; }
                let mut y = vec![0.0; n];
                let (mut low, mut shade) = (0.0, 0.0);
                let head = layout == Layout::Headphones;
                for (i, o) in y.iter_mut().enumerate() {
                    let (k, f) = (i / STEP, (i % STEP) as f64 / STEP as f64);
                    let (a, b) = (&marks[k].0, &marks[k + 1].0);
                    let l = |a: f64, b: f64| a + (b - a) * f;
                    let g = l(a.gain[c], b.gain[c]);
                    let late = l(a.delay, b.delay) + if head { l(a.gain[2 + c], b.gain[2 + c]) } else { 0.0 };
                    let v = read(&x, i as f64 - late * rate, false);
                    low += (v - low) * (1.0 - (-2.0 * std::f64::consts::PI * l(a.dull, b.dull) / rate).exp());
                    let mut v = low;
                    if head { shade += (v - shade) * (1.0 - (-2.0 * std::f64::consts::PI * 624.0 / rate).exp()); v = shade + (v - shade) * l(a.shade[c], b.shade[c]); }
                    *o = v * g;
                }
                y
            });
            for (m, p) in mix.iter_mut().zip(&parts) { for (a, b) in m.iter_mut().zip(p) { *a += b; top = top.max(b.abs()); } }
            if let (Some(b), true) = (layout.bass(), th.bass > 0.0) { let mut y: Vec<f64> = (0..n).map(|i| { let (k, f) = (i / STEP, (i % STEP) as f64 / STEP as f64); let w = |m: &Way| m.gain.iter().map(|v| v * v).sum::<f64>().sqrt(); read(&x, i as f64 - (marks[k].0.delay * (1.0 - f) + marks[k + 1].0.delay * f) * rate, false) * (w(&marks[k].0) * (1.0 - f) + w(&marks[k + 1].0) * f) * th.bass }).collect(); for _ in 0..2 { Biquad::low_pass(rate, 90.0, 0.7).run(&mut y); } for (a, v) in mix[b].iter_mut().zip(&y) { *a += v; } }
            let mid = place.place((th.from + th.to.unwrap_or(s.seconds)) / 2.0);
            into(mid, &x, th.send, 0);
            // For the object master: the sound with its loudness, lateness and air, and the direction apart.
            let mut own = vec![0.0; n];
            let mut low = 0.0;
            for (i, o) in own.iter_mut().enumerate() { let (k, f) = (i / STEP, (i % STEP) as f64 / STEP as f64); let w = |m: &(Way, f64)| 1.0 / m.1.max(th.size * 0.5).max(0.25); let v = read(&x, i as f64 - (marks[k].0.delay * (1.0 - f) + marks[k + 1].0.delay * f) * rate, false); low += (v - low) * (1.0 - (-2.0 * std::f64::consts::PI * marks[k].0.dull / rate).exp()); *o = low * (w(&marks[k]) * (1.0 - f) + w(&marks[k + 1]) * f); }
            let rows = (0..=(s.seconds * 10.0) as usize).map(|k| { let t = k as f64 / 10.0; let v = path.at(t); let (az, el, d) = heard(place.place(t), [v[0], v[1], v[2]], [v[3], v[4], v[5]]); [t, az, el, (d / 10.0).clamp(0.3, 1.0)] }).fold(Vec::<[f64; 4]>::new(), |mut v, r| { if v.last().map_or(true, |l| (l[1] - r[1]).abs() + (l[2] - r[2]).abs() > 1.0 || (l[3] - r[3]).abs() > 0.05) { v.push(r); } v });
            objects.push((Object { name: th.name.clone(), path: rows }, own));
        }
        let mut played = 0;
        if !th.hits.is_empty() {
            if th.kit.values().all(Vec::is_empty) { return Err(bad(format!("{}: hits need a `kit` of recordings: kin audio kit <folder>", th.name))); }
            let mut sounds: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
            let mut last: BTreeMap<String, usize> = BTreeMap::new();
            for (h, energy) in thin(&th.hits) {
                let Some(key) = [h.what.as_str(), "any"].into_iter().find(|k| th.kit.get(*k).is_some_and(|v| !v.is_empty())).map(str::to_string) else { let m = format!("{}: the kit has nothing for \"{}\"", th.name, h.what); if !notes.contains(&m) { notes.push(m); } continue; };
                if !sounds.contains_key(&key) { let mut v = Vec::new(); for f in &th.kit[&key] { let mut x = mono(&load(f)?, rate); let peak = x.iter().fold(0.0f64, |a, b| a.max(b.abs())); let lead = x.iter().position(|v| v.abs() > peak * 0.05).unwrap_or(0).saturating_sub(48); x.drain(..lead); level(&mut x, rate, 0.0); v.push(x); } sounds.insert(key.clone(), v); }
                let set = &sounds[&key];
                let salt = (h.t * 48000.0) as u64 ^ (h.mass * 1000.0) as u64;
                let r = |k: u64| (crate::containers::splitmix64(salt.wrapping_add(k * 7919)) >> 40) as f64 / (1u64 << 24) as f64;
                let mut pick = (r(1) * set.len() as f64) as usize % set.len();
                if set.len() > 1 && last.get(&key) == Some(&pick) { pick = (pick + 1) % set.len(); }
                last.insert(key.clone(), pick);
                // Loud as its energy (1 J at `level`), deep as its mass, bright as its speed.
                let loud = th.level.unwrap_or(-20.0) + 10.0 * energy.max(1e-7).log10().clamp(-5.0, 3.5);
                let pitch = (1.0 / h.mass.max(1e-3)).powf(0.09).clamp(0.72, 1.45) * (0.96 + 0.08 * r(2));
                let bright = (2200.0 * (1.0 + h.speed).powf(1.4)).clamp(1500.0, 19_000.0);
                let src = &set[pick];
                let mut y: Vec<f64> = (0..(src.len() as f64 / pitch) as usize).map(|i| read(src, i as f64 * pitch, false)).collect();
                // A pebble has no boom, whatever the library put under it: the lighter, the higher it begins.
                for _ in 0..2 { Biquad::high_pass(rate, (150.0 * h.mass.max(1e-3).powf(-0.34)).clamp(28.0, 900.0), 0.6).run(&mut y); }
                level(&mut y, rate, loud);
                if bright < 18_000.0 { Biquad::low_pass(rate, bright, 0.6).run(&mut y); }
                let at = h.at.unwrap_or_else(|| place.place(h.t));
                let (w, d) = ears_at.way(at, h.t, th.size);
                nearest = nearest.min(d);
                into(at, &y, th.send, (h.t.max(0.0) * rate) as usize);
                Biquad::low_pass(rate, w.dull.min(rate * 0.45), 0.7).run(&mut y);
                let head = layout == Layout::Headphones;
                for c in 0..ch {
                    if layout.bass() == Some(c) { if th.bass > 0.0 && energy > 5.0 { let mut b = y.clone(); for _ in 0..2 { Biquad::low_pass(rate, 90.0, 0.7).run(&mut b); } let q = w.gain.iter().map(|v| v * v).sum::<f64>().sqrt() * th.bass; let s0 = ((h.t + w.delay) * rate) as usize; for (i, v) in b.iter().enumerate() { if let Some(o) = mix[c].get_mut(s0 + i) { *o += v * q; } } } continue; }
                    if w.gain[c] < 1e-6 { continue; }
                    let start = ((h.t.max(0.0) + w.delay + if head { w.gain[2 + c] } else { 0.0 }) * rate).round() as usize;
                    let mut sh = 0.0;
                    let k = 1.0 - (-2.0 * std::f64::consts::PI * 624.0 / rate).exp();
                    for (i, v) in y.iter().enumerate() { let v = if head { sh += (v - sh) * k; sh + (v - sh) * w.shade[c] } else { *v }; if let Some(o) = mix[c].get_mut(start + i) { *o += v * w.gain[c]; top = top.max((v * w.gain[c]).abs()); if layout == Layout::Five { bed[c][start + i] += v * w.gain[c]; } } }
                }
                played += 1;
            }
        }
        if !sounding && played == 0 { notes.push(format!("{}: makes no sound", th.name)); }
        said.push(json!({"name": th.name, "nearest_m": (nearest * 10.0).round() / 10.0, "peak_db": (db(top) * 10.0).round() / 10.0, "hits": if th.hits.is_empty() { Value::Null } else { json!({"given": th.hits.len(), "played": played}) }}));
    }
    // The room answers.
    let mut rooms_said = Vec::new();
    let mid = path.at(s.seconds / 2.0);
    let (ear, look) = ([mid[0], mid[1], mid[2]], [mid[3], mid[4], mid[5]]);
    for (at, x) in &rooms {
        let make = |l: Layout| match (&shape, &given) { (Some((sh, r)), _) => { let (ir, n) = response(sh, *at, ear, look, l, r.rays, r.seconds, rate); (ir, n, 1.0) } (_, Some((ir, wet))) => (ir.clone(), json!("a recorded room"), *wet), _ => unreachable!("rooms only with a room") };
        let (ir, note, wet) = make(layout);
        let y = crate::convolve::through(&vec![x.clone()], &ir);
        let to: Vec<usize> = if y.len() == ch { (0..ch).collect() } else { (0..ch).filter(|c| layout.bass() != Some(*c)).collect() };
        for (k, c) in to.iter().enumerate() { let s = &y[k % y.len()]; let q = if y.len() == ch { wet } else { wet * (2.0 / to.len() as f64).sqrt().min(1.0) }; for (a, b) in mix[*c].iter_mut().zip(s) { *a += b * q; } }
        if layout == Layout::Five { for (k, c) in to.iter().enumerate() { let s = &y[k % y.len()]; for (a, b) in bed[*c].iter_mut().zip(s) { *a += b * wet; } } }
        rooms_said.push(note);
    }
    for b in &s.beds {
        let w = crate::import::to_rate(&load(&b.file)?, rate as u32);
        let mut p = chain::planes(&w);
        if !b.chain.is_null() { p = chain::run(p, rate, &chain::steps(&b.chain)?, load)?.0; }
        for c in &mut p { c.drain(..((b.trim * rate) as usize).min(c.len())); if b.r#loop && c.len() > 1000 { *c = round(c, rate); } }
        let m = chain::wav(&p, rate);
        let g = crate::integrated_lufs(&m).or_else(|| crate::momentary_lufs(&m)).map_or(0.0, |l| gain(b.level - l));
        let a = (b.from * rate) as usize;
        let len = p.iter().map(Vec::len).min().unwrap_or(0);
        if len == 0 { continue; }
        let e = b.to.map_or(n, |t| ((t * rate) as usize).min(n)).min(if b.r#loop { n } else { a + len });
        let fade = |i: usize| { let q = |s: f64, k: usize| if s <= 0.0 { 1.0 } else { (k as f64 / (s * rate)).min(1.0) }; (q(b.fade_in, i - a).min(q(b.fade_out, e - 1 - i)) * std::f64::consts::FRAC_PI_2).sin() };
        let around = b.around.clamp(0.0, 1.0);
        for c in 0..ch {
            let Some(Some((az, el))) = layout.speakers().get(c).copied() else { continue };
            let side = p[if ch == 1 || az >= 0.0 { 0 } else { p.len() - 1 }].as_slice();
            // In front left and right play it; the others only as far as it is meant to surround.
            let front = ch <= 2 || (az.abs() - 30.0).abs() < 1.0 && el == 0.0;
            let q = if front { (1.0 - 0.5 * around).sqrt() } else if az == 0.0 { 0.0 } else { (0.5 * around / (ch as f64 - 4.0).max(1.0) * 2.0).sqrt() };
            // The back comes a little later, so the front keeps the direction.
            let late = if front { 0 } else { (0.012 * rate) as usize };
            for i in a..e { let j = i - a; let v = if j >= late { side[(j - late) % len] } else { 0.0 } * g * q * fade(i); mix[c][i] += v; if layout == Layout::Five { bed[c][i] += v; } }
        }
    }
    let mut did = Vec::new();
    if !s.chain.is_null() { let (y, d) = chain::run(mix, rate, &chain::steps(&s.chain)?, load)?; mix = y; did = d; }
    for c in &mut mix { c.resize(n, 0.0); }
    if let Some(l) = s.loud { let w = chain::wav(&mix, rate); if let Some(now) = crate::integrated_lufs(&w).or_else(|| crate::momentary_lufs(&w)) { let g = gain(l - now); for v in mix.iter_mut().flatten() { *v *= g; } for v in objects.iter_mut().flat_map(|o: &mut (Object, Vec<f64>)| o.1.iter_mut()).chain(bed.iter_mut().flatten()) { *v *= g; } } }
    let (w, held) = crate::master::limit_peaks(&chain::wav(&mix, rate), s.peak);
    let folded = down(&chain::planes(&w), layout);
    let r1 = |v: Option<f64>| v.map(|v| (v * 10.0).round() / 10.0);
    let two = chain::wav(&folded, rate);
    let report = json!({"layout": layout.name(), "channels": ch, "seconds": s.seconds, "lufs": r1(crate::integrated_lufs(&w)), "limiter_took_db": (held.abs() * 10.0).round() / 10.0, "folded_to_stereo_lufs": r1(crate::integrated_lufs(&two)), "things": said, "rooms": rooms_said, "chain": did, "notes": notes});
    Ok(Done { mix: chain::planes(&w), report, objects, bed })
}

/// Down to two loudspeakers, as players do it (ITU-R BS.775): what most people will hear.
pub fn down(x: &Planes, layout: Layout) -> Planes {
    if x.len() < 6 { return x.clone(); }
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let n = x[0].len();
    let mut out = vec![vec![0.0; n]; 2];
    for (c, s) in layout.speakers().iter().enumerate() { let Some((az, _)) = s else { continue }; let (l, r) = if *az == 0.0 { (q, q) } else { let g = if (az.abs() - 30.0).abs() < 1.0 { 1.0 } else { q }; if *az > 0.0 { (g, 0.0) } else { (0.0, g) } }; for i in 0..n { out[0][i] += x[c][i] * l; out[1][i] += x[c][i] * r; } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    const R: f64 = 48000.0;
    fn tone(hz: f64, s: f64) -> Wav { chain::wav(&vec![(0..(s * R) as usize).map(|i| 0.3 * (2.0 * PI * hz * i as f64 / R).sin()).collect()], R) }
    fn click() -> Wav { let mut v = vec![0.0; 9600]; v[100] = 0.9; for i in 101..4000 { v[i] = 0.5 * (-(i as f64) / 500.0).exp() * (i as f64 * 0.3).sin(); } chain::wav(&vec![v], R) }
    fn go(j: Value) -> Done { let s: Stage = serde_json::from_value(j).unwrap(); render(&s, R, &mut |f| Ok(if f.starts_with("click") { click() } else { tone(440.0, 4.0) })).unwrap() }
    fn power(x: &[f64], a: f64, b: f64) -> f64 { let s = &x[(a * R) as usize..(b * R) as usize]; s.iter().map(|v| v * v).sum::<f64>() / s.len() as f64 }

    #[test]
    fn twice_as_far_is_six_decibels_less_and_from_the_right_side() {
        let one = |x: f64, z: f64| go(json!({"seconds": 1, "layout": "5.1", "peak": 0, "things": [{"name": "a", "file": "tone", "at": [x, 0, z], "level": -20, "size": 0.01}]}));
        let all = |d: &Done| d.mix.iter().map(|c| power(c, 0.4, 0.9)).sum::<f64>();
        let (near, far) = (all(&one(0.0, -2.0)), all(&one(0.0, -4.0)));
        assert!((10.0 * (near / far).log10() - 6.02).abs() < 0.05, "{near} {far}");
        let right = one(30.0, 0.0);
        assert!(power(&right.mix[5], 0.4, 0.9) + power(&right.mix[1], 0.4, 0.9) > 0.99 * all(&right));
        assert!(power(&one(0.0, -3.0).mix[2], 0.4, 0.9) > 0.9 * all(&one(0.0, -3.0)));
    }
    #[test]
    fn a_passing_thing_changes_pitch_by_itself() {
        // 30 m/s past the camera: 440 Hz comes as 440 / (1 - 30/343) = 482 and leaves as 405.
        let d = go(json!({"seconds": 8, "layout": "mono", "things": [{"name": "car", "file": "tone", "loop": true, "at": [[0, -120, 0, -2], [8, 120, 0, -2]]}]}));
        let pitch = |a: f64, b: f64| { let s = &d.mix[0][(a * R) as usize..(b * R) as usize]; s.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64 / (b - a) };
        assert!((pitch(1.0, 2.5) - 482.2).abs() < 2.5, "{}", pitch(1.0, 2.5));
        assert!((pitch(5.5, 7.0) - 404.6).abs() < 2.5, "{}", pitch(5.5, 7.0));
    }
    #[test]
    fn hits_land_on_time_and_hard_ones_are_louder() {
        let d = go(json!({"seconds": 3, "layout": "stereo", "things": [{"name": "stones", "at": [0, 0, -3.43], "level": -30, "kit": {"any": ["click1", "click2"]}, "hits": [{"t": 0.5, "speed": 1, "mass": 1}, {"t": 1.5, "speed": 3, "mass": 1}, {"t": 1.5, "speed": 0.1, "mass": 0.01}]}]}));
        // 3.43 m away: a hundredth of a second later.
        let first = d.mix[0].iter().position(|v| v.abs() > 1e-4).unwrap() as f64 / R;
        assert!((first - 0.51).abs() < 0.003, "{first}");
        let loud = |a: f64| 10.0 * power(&d.mix[0], a, a + 0.1).log10();
        assert!((loud(1.505) - loud(0.505) - 9.5).abs() < 2.0, "{} {}", loud(0.505), loud(1.505));
        assert_eq!(d.report["things"][0]["hits"]["played"], 3);
    }
    #[test]
    fn layers_follow_a_number() {
        let d = go(json!({"seconds": 4, "layout": "mono", "things": [{"name": "motor", "at": [0, 0, -1], "by": {"speed": [[0, 0], [1, 0], [2, 10], [4, 10]]}, "layers": [{"file": "tone", "follow": "speed", "fade": [2, 8, 90, 99], "pitch_at": 5}]}]}));
        assert!(power(&d.mix[0], 0.1, 0.9) < 1e-9 && power(&d.mix[0], 2.5, 3.5) > 1e-4);
        let s = &d.mix[0][(2.5 * R) as usize..(3.5 * R) as usize];
        let hz = s.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((878..=882).contains(&hz), "{hz}");
        let e = render(&serde_json::from_value(json!({"seconds": 1, "things": [{"name": "m", "by": {"load": []}, "layers": [{"file": "x", "follow": "speed"}]}]})).unwrap(), R, &mut |_| Ok(tone(1.0, 1.0))).err().unwrap();
        assert!(e.message.contains("speed") && e.message.contains("load"));
    }
    #[test]
    fn a_wall_in_between_makes_it_dull_and_the_room_rings_on() {
        let j = |x: f64| json!({"seconds": 2, "layout": "stereo", "room": {"box": {"size": [10, 4, 10], "low": [-5, 0, -5], "made_of": "brick"}, "rays": 6000, "seconds": 2}, "ear": [0, 1.5, 0], "things": [{"name": "a", "file": "click", "at": [x, 1.5, -2], "level": -20, "send": if x > 5.0 { 0.0 } else { 1.0 }}]});
        let d = go(j(1.0));
        assert!(power(&d.mix[0], 0.6, 0.8) > 1e-9, "{}", power(&d.mix[0], 0.6, 0.8));
        assert!(d.report["rooms"][0]["fades_60db_in_s"][2].as_f64().unwrap() > 0.5);
        let out = go(j(8.0));
        assert!(power(&out.mix[1], 0.0, 0.5) < 0.05 * power(&d.mix[1], 0.0, 0.5));
    }
    #[test]
    fn loudness_and_peak_are_kept() {
        let d = go(json!({"seconds": 4, "layout": "7.1.4", "loud": -23, "things": [{"name": "a", "file": "tone", "at": [[0, -4, 3, -2], [4, 4, 0, 2]]}], "beds": [{"file": "tone", "level": -30, "around": 1}]}));
        assert!((d.report["lufs"].as_f64().unwrap() + 23.0).abs() < 0.2, "{}", d.report);
        assert!(d.mix.len() == 12 && d.mix[3].iter().all(|v| *v == 0.0) && power(&d.mix[8], 1.0, 3.0) > 0.0);
    }
}
