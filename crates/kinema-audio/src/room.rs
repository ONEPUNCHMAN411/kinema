//! How a room sounds, worked out from its shape and what it is made of: rays of sound bounce through the
//! scene and leave energy at the ear, by time, pitch and direction. First echoes from large flat walls are
//! placed exactly (mirrored sources); everything after is dense noise with the measured decay.

use crate::chain::Planes;
use crate::dsp::fft;
use crate::surround::{heard, Layout, P3};
use kinema_sim::bvh;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// Middle of the bands, Hz.
pub const BANDS: [f64; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
/// Lost in air, dB per kilometre at 20 degrees and half humid air (ISO 9613-1).
const AIR: [f64; 7] = [0.45, 1.3, 2.7, 4.7, 9.9, 29.7, 105.0];
const C: f64 = 343.0;

/// Share of sound a surface swallows in each band, and how much of the rest it scatters. From the usual
/// published tables of measured coefficients (Vorlaender, Auralization, 2008; Cox and D'Antonio).
pub const STUFF: [(&str, [f64; 6], f64); 25] = [
    // A concert hall is never smooth: boxes, statues and coffers throw sound every way.
    ("hall_walls", [0.10, 0.08, 0.06, 0.05, 0.05, 0.06], 0.55),
    ("concrete", [0.01, 0.01, 0.02, 0.02, 0.02, 0.03], 0.1), ("brick", [0.02, 0.03, 0.03, 0.04, 0.05, 0.07], 0.2), ("plaster", [0.02, 0.02, 0.03, 0.03, 0.04, 0.05], 0.05), ("drywall", [0.29, 0.10, 0.05, 0.04, 0.07, 0.09], 0.05),
    ("wood", [0.15, 0.11, 0.10, 0.07, 0.06, 0.07], 0.1), ("parquet", [0.04, 0.04, 0.07, 0.06, 0.06, 0.07], 0.05), ("carpet", [0.02, 0.06, 0.14, 0.37, 0.60, 0.65], 0.2), ("curtain", [0.14, 0.35, 0.55, 0.72, 0.70, 0.65], 0.4),
    ("window", [0.35, 0.25, 0.18, 0.12, 0.07, 0.04], 0.03), ("glass", [0.18, 0.06, 0.04, 0.03, 0.02, 0.02], 0.03), ("tiles", [0.01, 0.01, 0.01, 0.01, 0.02, 0.02], 0.05), ("marble", [0.01, 0.01, 0.01, 0.01, 0.02, 0.02], 0.05),
    ("ceiling_tiles", [0.50, 0.70, 0.60, 0.70, 0.70, 0.50], 0.2), ("seats", [0.49, 0.66, 0.80, 0.88, 0.82, 0.70], 0.6), ("people", [0.60, 0.74, 0.88, 0.96, 0.93, 0.85], 0.7), ("water", [0.008, 0.008, 0.013, 0.015, 0.02, 0.025], 0.1),
    ("grass", [0.11, 0.26, 0.60, 0.69, 0.92, 0.99], 0.5), ("soil", [0.15, 0.25, 0.40, 0.55, 0.60, 0.60], 0.5), ("snow", [0.45, 0.75, 0.90, 0.95, 0.95, 0.95], 0.5), ("metal", [0.05, 0.05, 0.05, 0.05, 0.05, 0.05], 0.1),
    ("rock", [0.02, 0.03, 0.04, 0.05, 0.07, 0.08], 0.6), ("books", [0.25, 0.30, 0.30, 0.30, 0.30, 0.30], 0.6), ("foam", [0.25, 0.50, 0.85, 0.95, 0.90, 0.90], 0.3), ("open", [1.0; 6], 0.0),
];
fn stuff(name: &str) -> Option<([f64; 7], f64)> { STUFF.iter().find(|s| s.0 == name).map(|s| (std::array::from_fn(|k| s.1[k.min(5)].min(1.0)), s.2)) }

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesh { pub points: Vec<f32>, pub faces: Vec<u32>, /** Which of `made_of` each face is. */ #[serde(default)] pub stuff: Vec<u32>, #[serde(default)] pub made_of: Vec<String> }
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shoebox { pub size: P3, /** One name for all, or floor, ceiling, left, right, front, back and walls. */ #[serde(default)] pub made_of: Value, #[serde(default)] pub low: Option<P3> }
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    #[serde(default)] pub r#box: Option<Shoebox>,
    #[serde(default)] pub mesh: Option<Mesh>,
    #[serde(default = "plenty")] pub rays: usize,
    /// Longest echo kept, seconds.
    #[serde(default = "eight")] pub seconds: f64,
}
fn plenty() -> usize { 30_000 } fn eight() -> f64 { 8.0 }

pub struct Shape { tree: bvh::Tree, tris: Vec<[P3; 3]>, n: Vec<P3>, plane: Vec<u32>, planes: Vec<(P3, f64, bool)>, soak: Vec<([f64; 7], f64)>, of: Vec<u32>, pub area: f64, pub volume: f64 }

fn sub(a: P3, b: P3) -> P3 { std::array::from_fn(|k| a[k] - b[k]) }
fn add(a: P3, b: P3, s: f64) -> P3 { std::array::from_fn(|k| a[k] + b[k] * s) }
fn dot(a: P3, b: P3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: P3, b: P3) -> P3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn unit(a: P3) -> P3 { let l = dot(a, a).sqrt().max(1e-12); a.map(|v| v / l) }

impl Shape {
    pub fn new(room: &Room) -> Result<Shape, String> {
        let mesh = match (&room.mesh, &room.r#box) {
            (Some(m), _) => m.clone(),
            (None, Some(b)) => {
                let lo = b.low.unwrap_or([-b.size[0] / 2.0, 0.0, -b.size[2] / 2.0]);
                let hi = add(lo, b.size, 1.0);
                let mut m = Mesh { points: vec![], faces: vec![], stuff: vec![], made_of: vec![] };
                for i in 0..8 { for k in 0..3 { m.points.push(if i >> k & 1 == 1 { hi[k] } else { lo[k] } as f32); } }
                let named = |n: &str| -> String { b.made_of.as_str().map(str::to_string).or_else(|| b.made_of.get(n).or_else(|| b.made_of.get("walls")).and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| "plaster".into()) };
                // Front is ahead of the camera, -z.
                for (n, q) in [("floor", [0, 1, 5, 4]), ("ceiling", [2, 6, 7, 3]), ("left", [0, 4, 6, 2]), ("right", [1, 3, 7, 5]), ("front", [0, 2, 3, 1]), ("back", [4, 5, 7, 6])] { let s = m.made_of.len() as u32; m.made_of.push(named(n)); m.faces.extend([q[0], q[1], q[2], q[0], q[2], q[3]]); m.stuff.extend([s, s]); }
                m
            }
            _ => return Err("a room needs a `box` {size, made_of} or a `mesh` from the scene".into()),
        };
        let mut soak = Vec::new();
        for n in &mesh.made_of { soak.push(stuff(n).ok_or_else(|| format!("\"{n}\" is not a surface I know: {}", STUFF.map(|s| s.0).join(", ")))?); }
        if soak.is_empty() { soak.push(stuff("plaster").expect("known")); }
        let p = |i: u32| -> P3 { std::array::from_fn(|k| f64::from(mesh.points[i as usize * 3 + k])) };
        if mesh.faces.iter().any(|i| *i as usize * 3 + 2 >= mesh.points.len()) { return Err("the mesh has faces with points that do not exist".into()); }
        let (mut tris, mut n, mut of, mut area, mut volume) = (vec![], vec![], vec![], 0.0, 0.0);
        let mut groups: BTreeMap<[i64; 4], u32> = BTreeMap::new();
        let (mut plane, mut planes, mut wide): (Vec<u32>, Vec<(P3, f64, bool)>, Vec<f64>) = (vec![], vec![], vec![]);
        for (i, f) in mesh.faces.chunks_exact(3).enumerate() {
            let t = [p(f[0]), p(f[1]), p(f[2])];
            let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let a = dot(c, c).sqrt() / 2.0;
            if a < 1e-9 { continue; }
            let mut u = unit(c);
            volume += dot(t[0], cross(t[1], t[2])) / 6.0;
            area += a;
            if u[0] + u[1] * 1.01 + u[2] * 1.03 < 0.0 { u = u.map(|v| -v); }
            let d = dot(u, t[0]);
            let key = [(u[0] * 50.0).round() as i64, (u[1] * 50.0).round() as i64, (u[2] * 50.0).round() as i64, (d * 20.0).round() as i64];
            let id = *groups.entry(key).or_insert_with(|| { planes.push((u, d, false)); wide.push(0.0); planes.len() as u32 - 1 });
            wide[id as usize] += a;
            plane.push(id); tris.push(t); n.push(u); of.push(mesh.stuff.get(i).copied().unwrap_or(0).min(soak.len() as u32 - 1));
        }
        if tris.is_empty() { return Err("the room has no walls".into()); }
        // Only large flat walls throw clear single echoes.
        for (p, w) in planes.iter_mut().zip(&wide) { p.2 = *w > (0.01 * area).max(0.5); }
        let boxes: Vec<bvh::Bounds> = tris.iter().map(|t| t.iter().fold(bvh::Bounds::NONE, |b, q| b.point(q.map(|v| v as f32)))).collect();
        Ok(Shape { tree: bvh::build(&boxes, 4), tris, n, plane, planes, soak, of, area, volume: volume.abs() })
    }
    /// First wall along a ray: distance and triangle.
    pub fn hit(&self, o: P3, d: P3, far: f64) -> Option<(f64, usize)> {
        let inv = d.map(|v| 1.0 / if v.abs() < 1e-12 { 1e-12 } else { v });
        let mut best = (far, usize::MAX);
        let mut todo = [0u32; 64];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let k = &self.tree.nodes[todo[n] as usize];
            let (mut a, mut b) = (1e-6f64, best.0);
            for i in 0..3 { let (p, q) = ((f64::from(k.lo[i]) - 1e-5 - o[i]) * inv[i], (f64::from(k.hi[i]) + 1e-5 - o[i]) * inv[i]); a = a.max(p.min(q)); b = b.min(p.max(q)); }
            if a > b { continue; }
            if k.n == 0 { if n + 2 <= 64 { todo[n] = k.a; todo[n + 1] = k.a + 1; n += 2; } continue; }
            for i in k.a..k.a + k.n {
                let i = self.tree.order[i as usize] as usize;
                let t = &self.tris[i];
                let (e, f) = (sub(t[1], t[0]), sub(t[2], t[0]));
                let p = cross(d, f);
                let det = dot(e, p);
                if det.abs() < 1e-14 { continue; }
                let s = sub(o, t[0]);
                let u = dot(s, p) / det;
                if !(-1e-9..=1.0 + 1e-9).contains(&u) { continue; }
                let q = cross(s, e);
                let v = dot(d, q) / det;
                if v < -1e-9 || u + v > 1.0 + 1e-9 { continue; }
                let r = dot(f, q) / det;
                if r > 1e-5 && r < best.0 { best = (r, i); }
            }
        }
        (best.1 != usize::MAX).then_some(best)
    }
    /// Is there a wall between two places?
    pub fn blocked(&self, a: P3, b: P3) -> bool { let d = sub(b, a); let l = dot(d, d).sqrt(); l > 1e-6 && self.hit(a, d.map(|v| v / l), l - 1e-3).is_some() }
    /// Time for the sound to fall by 60 dB by Eyring's formula, band by band: what to expect in an even room.
    pub fn eyring(&self) -> [f64; 7] {
        let mut a = [0.0; 7];
        for (t, o) in self.tris.iter().zip(&self.of) { let c = cross(sub(t[1], t[0]), sub(t[2], t[0])); let s = dot(c, c).sqrt() / 2.0; for k in 0..7 { a[k] += s * self.soak[*o as usize].0[k]; } }
        std::array::from_fn(|k| { let m = (a[k] / self.area).min(0.999); 0.161 * self.volume / (-self.area * (1.0 - m).ln() + 4.0 * AIR[k] / 1000.0 / 4.343 * self.volume) })
    }
}

fn rng(s: &mut u64) -> f64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; (*s >> 11) as f64 / (1u64 << 53) as f64 }

const BIN: f64 = 0.002;
struct Echo { at: f64, power: [f64; 7], az: f64, el: f64 }

/// The room's answer to a clap at `from`, heard at `ear`: one channel a loudspeaker. The direct sound is left out
/// (the mixer moves that one itself); a clap at 1 m without any room would have height 1.
pub fn response(room: &Shape, from: P3, ear: P3, look: P3, layout: Layout, rays: usize, longest: f64, rate: f64) -> (Planes, Value) {
    let ch = layout.channels();
    let bins = (longest / BIN) as usize + 1;
    // A listening ball that fits the room.
    let radius = (0.06 * room.volume.cbrt()).clamp(0.25, 1.2);
    let ball = 4.0 / 3.0 * PI * radius.powi(3);
    const PARTS: usize = 96;
    let per = rays.div_ceil(PARTS);
    let runs = kinema_sim::par::map(PARTS, |part| {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(part as u64 + 1) | 1;
        for _ in 0..8 { rng(&mut seed); }
        let mut sum = vec![0.0f32; bins * 7 * ch];
        let mut paths: std::collections::BTreeSet<Vec<u32>> = Default::default();
        let mut count = 0u64;
        for r in 0..per {
            // Even directions, turned a little so parts do not repeat each other.
            let i = (r * PARTS + part) as f64 + rng(&mut seed);
            let z = 1.0 - 2.0 * i / (per * PARTS) as f64;
            let a = i * PI * (3.0 - 5f64.sqrt());
            let s = (1.0 - z * z).max(0.0).sqrt();
            let mut d = [s * a.cos(), z, s * a.sin()];
            let mut o = from;
            let mut e = [1.0f64 / (per * PARTS) as f64; 7];
            let mut gone = 0.0;
            let mut walls: Option<Vec<u32>> = Some(vec![]);
            let mut last = usize::MAX;
            for bounce in 0..400 {
                let Some((t, i)) = room.hit(o, d, 1e6) else { break };
                // Through the ball around the ear on the way?
                let to = sub(ear, o);
                let near = dot(to, d);
                let off = dot(to, to) - near * near;
                if off < radius * radius && bounce > 0 {
                    let half = (radius * radius - off).sqrt();
                    let (p, q) = ((near - half).max(0.0), (near + half).min(t));
                    if q > p {
                        let exact = walls.as_ref().is_some_and(|w| w.len() <= 4);
                        if exact { if let Some(w) = &walls { paths.insert(w.clone()); } } else {
                            let at = gone + near.clamp(p, q);
                            let b = (at / C / BIN) as usize;
                            if b < bins {
                                let (az, el, _) = heard(sub(ear, d), ear, look);
                                let g = layout.gains(az, el, 0.12);
                                for k in 0..7 { let v = e[k] * (q - p) / ball * 4.0 * PI * 10f64.powf(-AIR[k] * at / 10_000.0); for (c, g) in g.iter().enumerate() { sum[(b * 7 + k) * ch + c] += (v * g * g) as f32; } }
                                count += 1;
                            }
                        }
                    }
                }
                gone += t;
                if gone > longest * C { break; }
                let (soak, rough) = room.soak[room.of[i] as usize];
                for k in 0..7 { e[k] *= 1.0 - soak[k]; }
                if e.iter().fold(0.0f64, |a, b| a.max(*b)) < 1e-9 / (per * PARTS) as f64 { break; }
                o = add(o, d, t);
                let mut n = room.n[i];
                if dot(n, d) > 0.0 { n = n.map(|v| -v); }
                if i == last { o = add(o, n, 1e-6); }
                last = i;
                let flat = room.planes[room.plane[i] as usize].2;
                if rng(&mut seed) < rough {
                    // Scattered: any direction, more of them straight up (Lambert).
                    let (u, v) = (rng(&mut seed), rng(&mut seed) * 2.0 * PI);
                    let t1 = unit(if n[0].abs() > 0.9 { cross(n, [0.0, 1.0, 0.0]) } else { cross(n, [1.0, 0.0, 0.0]) });
                    let t2 = cross(n, t1);
                    let s = u.sqrt();
                    d = unit(std::array::from_fn(|k| t1[k] * s * v.cos() + t2[k] * s * v.sin() + n[k] * (1.0 - u).sqrt()));
                    walls = None;
                } else {
                    d = unit(add(d, n, -2.0 * dot(d, n)));
                    if flat { if let Some(w) = &mut walls { w.push(room.plane[i]); } } else { walls = None; }
                }
            }
        }
        (sum, paths, count)
    });
    let mut sum = vec![0.0f64; bins * 7 * ch];
    let mut paths: std::collections::BTreeSet<Vec<u32>> = Default::default();
    let mut count = 0;
    for (s, p, c) in runs { for (a, b) in sum.iter_mut().zip(s) { *a += f64::from(b); } paths.extend(p); count += c; }

    // Clear echoes: mirror the source in each wall, then check that the path really touches those walls.
    let mut echoes: Vec<Echo> = Vec::new();
    for w in &paths {
        let mut images = vec![from];
        for p in w { let (n, d, _) = room.planes[*p as usize]; let s = *images.last().expect("source"); images.push(add(s, n, -2.0 * (dot(s, n) - d))); }
        let mut power = [1.0f64; 7];
        let mut o = ear;
        let mut ok = true;
        for k in (1..images.len()).rev() {
            let dir = sub(images[k], o);
            let l = dot(dir, dir).sqrt();
            let Some((t, i)) = room.hit(o, dir.map(|v| v / l), l) else { ok = false; break };
            if room.plane[i] != w[k - 1] { ok = false; break; }
            let (soak, rough) = room.soak[room.of[i] as usize];
            for b in 0..7 { power[b] *= (1.0 - soak[b]) * (1.0 - rough); }
            o = add(o, dir, t / l * (1.0 - 1e-7));
        }
        if !ok || room.blocked(o, from) { continue; }
        let (az, el, far) = heard(*images.last().expect("image"), ear, look);
        for k in 0..7 { power[k] *= 10f64.powf(-AIR[k] * far / 10_000.0) / (far * far); }
        echoes.push(Echo { at: far / C, power, az, el });
    }
    echoes.sort_by(|a, b| a.at.total_cmp(&b.at));

    // Fall of the sound, all channels together, for the numbers and to know where to stop.
    let total: Vec<[f64; 7]> = (0..bins).map(|b| { let mut v: [f64; 7] = std::array::from_fn(|k| (0..ch).map(|c| sum[(b * 7 + k) * ch + c]).sum()); for e in &echoes { if (e.at / BIN) as usize == b { for k in 0..7 { v[k] += e.power[k]; } } } v }).collect();
    let falls: [f64; 7] = std::array::from_fn(|k| decay(&total.iter().map(|v| v[k]).collect::<Vec<_>>()));
    let heard_of = |v: &[f64; 7]| v[3].max(v[0] * 0.3);
    let whole: f64 = total.iter().map(heard_of).sum::<f64>().max(1e-30);
    let mut left = whole;
    let mut end = bins;
    for (b, v) in total.iter().enumerate() { left -= heard_of(v); if left < whole * 1e-7 { end = b + 1; break; } }
    let secs = (end as f64 * BIN + 0.05).min(longest);
    let n = (secs * rate) as usize;
    let size = (n + 4096).next_power_of_two();

    // Echoes a second grow with time; where they are sparse, single clicks, later noise.
    let reach = 4.0 * PI * C.powi(3) / room.volume.max(1.0);
    let out = kinema_sim::par::map(ch, |c| {
        let mut parts: Vec<Vec<f64>> = vec![vec![0.0; size]; 7];
        let mut seed = 0xD1B5_4A32_D192_ED03u64.wrapping_mul(c as u64 + 3) | 1;
        for _ in 0..8 { rng(&mut seed); }
        if layout.bass() != Some(c) {
            let step = BIN * rate;
            for i in 0..n {
                let t = i as f64 / rate;
                let p = (reach * t * t).clamp(1200.0, rate) / rate;
                if rng(&mut seed) >= p { continue; }
                let sign = if rng(&mut seed) < 0.5 { -1.0 } else { 1.0 } / p.sqrt();
                let at = (i as f64 / step - 0.5).max(0.0);
                let (b, f) = (at as usize, at.fract());
                for (k, part) in parts.iter_mut().enumerate() { let g = |b: usize| if b < bins { sum[(b * 7 + k) * ch + c] } else { 0.0 }; part[i] += sign * ((g(b) * (1.0 - f) + g(b + 1) * f) / step).sqrt(); }
            }
            for e in &echoes {
                let g = layout.gains(e.az, e.el, 0.0)[c];
                let at = e.at * rate;
                // Between two samples: a short sinc.
                for j in -8i64..=8 { let i = at.floor() as i64 + j; if i < 0 || i as usize >= n { continue; } let x = i as f64 - at; let s = if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) } * (0.5 + 0.5 * (PI * x / 9.0).cos()); for (k, part) in parts.iter_mut().enumerate() { part[i as usize] += s * g * e.power[k].sqrt(); } }
            }
        }
        // Each band gets its own strength; the bands add up to everything.
        let mut all = (vec![0.0; size], vec![0.0; size]);
        for (k, part) in parts.into_iter().enumerate() {
            let mut re = part;
            let mut im = vec![0.0; size];
            fft(&mut re, &mut im);
            for i in 0..size { let hz = i.min(size - i) as f64 * rate / size as f64; let w = share(hz, k); all.0[i] += re[i] * w; all.1[i] += im[i] * w; }
        }
        fft(&mut all.1, &mut all.0);
        let mut y: Vec<f64> = all.0[..n].iter().map(|v| v / size as f64).collect();
        let fade = (0.02 * rate) as usize;
        let m = y.len();
        for i in 0..fade.min(m) { y[m - 1 - i] *= i as f64 / fade as f64; }
        y
    });
    let expect = room.eyring();
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let first = echoes.first().map(|e| (e.at - dot(sub(ear, from), sub(ear, from)).sqrt() / C) * 1000.0);
    (out, json!({"fades_60db_in_s": falls.map(r2), "eyring_s": expect.map(r2), "bands_hz": BANDS, "clear_echoes": echoes.len(), "first_echo_after_ms": first.map(|v| (v * 10.0).round() / 10.0), "volume_m3": r2(room.volume), "walls_m2": r2(room.area), "seconds": r2(secs), "arrivals": count, "note": if count < 3000 { Some("few sound rays reached the ear: is it outside, or behind a closed wall?") } else { None }}))
}

/// Which part of a frequency belongs to a band: soft borders halfway between the middles.
fn share(hz: f64, k: usize) -> f64 {
    let x = (hz.max(1.0) / BANDS[0]).log2().clamp(0.0, 6.0);
    let d = (x - k as f64).abs();
    if d >= 1.0 { 0.0 } else { (d * PI / 2.0).cos().powi(2) }
}

/// Seconds to fall by 60 dB, from the slope between -5 and -35 dB of what is still to come (Schroeder).
pub fn decay(p: &[f64]) -> f64 {
    let mut left = vec![0.0; p.len() + 1];
    for i in (0..p.len()).rev() { left[i] = left[i + 1] + p[i]; }
    if left[0] <= 0.0 { return 0.0; }
    let d: Vec<(f64, f64)> = left.iter().enumerate().filter(|(_, v)| **v > 0.0).map(|(i, v)| (i as f64 * BIN, 10.0 * (v / left[0]).log10())).filter(|(_, d)| *d <= -5.0 && *d >= -35.0).collect();
    if d.len() < 3 { return 0.0; }
    let n = d.len() as f64;
    let (mx, my) = (d.iter().map(|v| v.0).sum::<f64>() / n, d.iter().map(|v| v.1).sum::<f64>() / n);
    let s = d.iter().map(|v| (v.0 - mx) * (v.1 - my)).sum::<f64>() / d.iter().map(|v| (v.0 - mx).powi(2)).sum::<f64>().max(1e-12);
    if s < 0.0 { -60.0 / s } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn room(j: Value) -> Shape { Shape::new(&serde_json::from_value(j).unwrap()).unwrap() }
    #[test]
    fn fades_as_the_formula_says() {
        // Even absorption and rough walls: the case Eyring's formula is for.
        for (what, size) in [("brick", [8.0, 5.0, 11.0]), ("books", [6.0, 4.0, 7.0])] {
            let s = room(json!({"box": {"size": size, "made_of": what}}));
            assert!((s.volume - size[0] * size[1] * size[2]).abs() < 1e-3);
            let (ir, n) = response(&s, [1.5, 1.5, -2.0], [-1.2, 1.7, 1.6], [0.0, 0.0, -1.0], Layout::Stereo, 12_000, 6.0, 48000.0);
            for k in [0, 2, 3, 5] { let (a, b) = (n["fades_60db_in_s"][k].as_f64().unwrap(), n["eyring_s"][k].as_f64().unwrap()); assert!((a / b - 1.0).abs() < 0.13, "{what} band {k}: {a} s, formula {b} s"); }
            assert!(ir.len() == 2 && ir[0].iter().all(|v| v.is_finite()));
        }
    }
    #[test]
    fn first_echoes_come_when_they_should() {
        // Bare flat walls 1 m left of both: the shortest echo is off the nearest wall.
        let s = room(json!({"box": {"size": [10.0, 6.0, 12.0], "low": [0.0, 0.0, 0.0], "made_of": "tiles"}}));
        let (from, ear) = ([4.0, 1.5, 5.0], [4.0, 1.5, 8.0]);
        let (ir, n) = response(&s, from, ear, [0.0, 0.0, -1.0], Layout::Five, 20_000, 0.4, 48000.0);
        // Off the floor: 3 m along, 3 m down and up.
        let want = (18f64.sqrt() - 3.0) / C * 1000.0;
        assert!((n["first_echo_after_ms"].as_f64().unwrap() - want).abs() < 0.06, "{n}");
        // Loudness of that echo: 1 over the way, less what tiles and roughness take.
        let i = (18f64.sqrt() / C * 48000.0) as usize;
        let e: f64 = (0..6).map(|c| ir[c][i - 12..i + 12].iter().map(|v| v * v).sum::<f64>()).sum();
        let hope = 0.985 * 0.95 / 18.0;
        assert!((e / hope - 1.0).abs() < 0.35, "{e} {hope}");
        assert!(ir[3].iter().all(|v| *v == 0.0));
    }
    #[test]
    fn energy_is_right_in_a_live_room() {
        // Loudness of the echoes together in an even room: 16 pi / R, with R the room constant A / (1 - a);
        // the direct sound at 1 m is 1.
        let s = room(json!({"box": {"size": [9.0, 7.0, 8.0], "made_of": "rock"}}));
        let (ir, _) = response(&s, [2.0, 2.0, 2.0], [-2.0, 3.0, -2.0], [0.0, 0.0, -1.0], Layout::Mono, 12_000, 7.0, 48000.0);
        let e: f64 = ir[0].iter().map(|v| v * v).sum();
        // Averaged over all pitches the top bands weigh most: 8 kHz and above is more than half of them.
        let a = |k: usize| { let m = stuff("rock").unwrap().0[k]; (s.area * m + 4.0 * AIR[k] / 1000.0 / 4.343 * s.volume) / (1.0 - m) };
        let weight: Vec<f64> = (0..7).map(|k| (0..4000).map(|i| share(f64::from(i) * 6.0, k)).sum::<f64>() / 4000.0).collect();
        let hope: f64 = (0..7).map(|k| weight[k] * 16.0 * PI / a(k)).sum();
        assert!((e / hope).log10().abs() * 10.0 < 1.0, "{e} {hope}");
    }
    #[test]
    fn a_hall_rings_as_long_as_a_hall() {
        // The hall scores are played in. Good halls of this size: 1.8 to 2.4 s empty, more in the bass.
        let s = room(json!({"box": {"size": [22, 15, 38], "low": [-11, -1.2, -17], "made_of": {"floor": "seats", "ceiling": "hall_walls", "walls": "hall_walls"}}}));
        let (ir, n) = response(&s, [-4.0, 0.0, -4.0], [0.0, 0.6, 1.5], [0.0, 0.0, -1.0], Layout::Stereo, 12_000, 4.0, 48000.0);
        let f = |k: usize| n["fades_60db_in_s"][k].as_f64().unwrap();
        assert!((1.5..2.6).contains(&f(3)) && f(0) < 3.0 && f(5) < f(3), "{n}");
        assert!(ir[0].len() as f64 / 48000.0 > 1.4, "{n}");
        // The two ears hear different echoes, or it would sound in the middle of the head.
        let t = 24000..72000;
        let (a, b) = (&ir[0][t.clone()], &ir[1][t]);
        let c = a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() / (a.iter().map(|v| v * v).sum::<f64>() * b.iter().map(|v| v * v).sum::<f64>()).sqrt();
        assert!(c.abs() < 0.2, "{c}");
    }
    #[test]
    fn unknown_walls_are_named() { let r: Room = serde_json::from_value(json!({"box": {"size": [3, 3, 3], "made_of": {"walls": "cheese"}}})).unwrap(); assert!(Shape::new(&r).err().unwrap().contains("cheese")); }
}
