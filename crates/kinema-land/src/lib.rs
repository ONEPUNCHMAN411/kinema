//! Land worked out from what makes it: ground that rises, rain that cuts valleys, slopes that slide, waves that eat the coast.
//!
//! Rivers cut by the stream power law, solved for whole steps at once (Braun and Willett 2013; Cordonnier and others 2016), from a
//! coarse square to a fine one. Rivers, lakes, beaches and the way swell bends into a bay follow from the shape.
pub mod carve;
pub mod grid;
pub mod noise;
pub mod shore;
pub mod water;

use grid::Grid;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Swell { /// Compass-like: degrees the waves come from, 0 from the south edge (+z), 90 from the east (+x).
    pub from: f32, /// Seconds between waves.
    pub period: f32, /// Metres, far out.
    pub height: f32 }
impl Default for Swell { fn default() -> Self { Swell { from: 20.0, period: 9.0, height: 1.2 } } }

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Spec {
    /// mountains, hills, canyon, coast or island.
    pub kind: String,
    /// Side of the square in metres.
    pub size: f32,
    /// Points along a side: 512, 1024, 2048 or 4096, plus one.
    pub cells: usize,
    pub seed: u32,
    /// Metres from the lowest ground to the highest top.
    pub height: f32,
    /// How long rivers have cut: 0.2 young with flat tops left, 1 grown, 3 old and low between tops.
    pub age: f32,
    /// Metres of rain that runs off in a year: how much water the rivers carry.
    pub rain: f32,
    /// Degrees loose slopes stand at.
    pub talus: f32,
    /// 0 to 1: hard and soft layers that show as steps and cliffs.
    pub layers: f32,
    /// 0 to 1: how round tops are.
    pub soft: f32,
    pub lakes: usize,
    /// Metres of the narrowest river that is drawn; 0 takes what suits the size.
    pub narrowest: f32,
    /// 0 to 1: how far waves have cut into the headlands.
    pub cliffs: f32,
    pub swell: Swell,
    /// Edges water leaves by, of "nsew". The sea is always one.
    pub drains: String,
}
impl Default for Spec { fn default() -> Self { Spec { kind: "mountains".into(), size: 4000.0, cells: 1024, seed: 1, height: 0.0, age: 1.0, rain: 1.0, talus: 38.0, layers: -1.0, soft: -1.0, lakes: 0, narrowest: 0.0, cliffs: 0.5, swell: Swell::default(), drains: String::new() } } }

pub struct Land {
    pub spec: Spec, pub sea: bool, pub ground: Grid,
    /// Of 0 to 1: water that passes (log), loose stones, hardness of the rock, sand.
    pub cover: Vec<[u8; 4]>,
    pub rivers: Vec<water::River>, pub lakes: Vec<water::Lake>,
    /// Number of the lake over a cell, from 1.
    pub lake_of: Vec<u8>, pub shore: Option<shore::Shore>,
}

pub fn make(mut s: Spec) -> Result<Land, String> {
    let sea = match s.kind.as_str() { "coast" | "island" => true, "mountains" | "hills" | "canyon" => false, k => return Err(format!("no kind of land \"{k}\"; there are mountains, hills, canyon, coast, island")) };
    if ![256, 512, 1024, 2048, 4096].contains(&s.cells) { return Err("cells is 256, 512, 1024, 2048 or 4096".into()); }
    if !(100.0..=200_000.0).contains(&s.size) { return Err("size is 100 to 200000 metres".into()); }
    if s.drains.is_empty() { s.drains = match s.kind.as_str() { "mountains" => "sew", "hills" => "se", "canyon" => "s", _ => "" }.into(); }
    if s.narrowest <= 0.0 { s.narrowest = (s.size * 0.0002).clamp(0.4, 3.0); }
    if s.drains.chars().any(|c| !"nsew".contains(c)) { return Err("drains names edges of n, s, e, w".into()); }
    if !(5.0..=85.0).contains(&s.talus) || s.age <= 0.0 { return Err("talus is 5 to 85 degrees and age is above 0".into()); }
    if s.height <= 0.0 { s.height = s.size * match s.kind.as_str() { "mountains" => 0.26, "hills" => 0.05, "canyon" => 0.1, "coast" => 0.06, _ => 0.12 }; }
    if s.layers < 0.0 { s.layers = match s.kind.as_str() { "canyon" => 1.0, "mountains" => 0.35, "hills" => 0.0, _ => 0.3 }; }
    if s.soft < 0.0 { s.soft = match s.kind.as_str() { "hills" => 0.8, "coast" => 0.5, "canyon" => 0.05, _ => 0.12 }; }
    let (mut ground, hard) = carve::carve(&s, sea);
    let mut sand = vec![0f32; ground.v.len()]; if sea { shore::beach(&s, &mut ground, &mut sand); }
    let w = water::water(&s, sea, &mut ground); let shore = sea.then(|| shore::swell(&s, &ground));
    // Loose stones lie where the slope is just what they stand at, under steeper ground.
    let n = ground.n; let stand = s.talus.to_radians().tan(); let wide = ground.blur((n / 100).max(1)); let most = w.area.iter().fold(1.0f32, |a, b| a.max(*b)).ln(); let least = (ground.cell * ground.cell).ln();
    let mut cover = vec![[0u8; 4]; n * n]; kinema_sim::par::chunks(&mut cover, n, |y, row| for (x, o) in row.iter_mut().enumerate() { let i = y * n + x; let sl = ground.slope(i); let low = ((wide.v[i] - ground.v[i]) / (ground.cell * 6.0) + 0.5).clamp(0.0, 1.0); let loose = noise::smooth(0.35, 0.75, sl / stand) * (1.0 - noise::smooth(1.02, 1.25, sl / stand)) * low; let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; *o = [q((w.area[i].ln() - least) / (most - least)), q(loose), q(hard.v[i] * 0.5), q(sand[i])]; });
    Ok(Land { sea, cover, rivers: w.rivers, lakes: w.lakes, lake_of: w.lake_of, shore, ground, spec: s })
}

/// A spot worth standing at: where the eye is and what it looks at, metres; heights are absolute.
pub struct Place { pub name: String, pub eye: [f32; 3], pub look: [f32; 3] }
impl Land {
    fn cell_at(&self, x: f32, z: f32) -> (f32, f32) { let h = (self.ground.n - 1) as f32 / 2.0; (x / self.ground.cell + h, z / self.ground.cell + h) }
    pub fn height(&self, x: f32, z: f32) -> f32 { let (a, b) = self.cell_at(x, z); self.ground.at(a, b) }
    fn eye(&self, x: f32, z: f32, up: f32) -> [f32; 3] { let floor = self.height(x, z).max(if self.sea { 0.0 } else { f32::MIN }); [x, floor + up, z] }
    /// How much can be seen from a point: metres to the first ground in the way, over many directions.
    fn open(&self, e: [f32; 3], a: f32) -> f32 { let half = self.spec.size * 0.5; let mut d = self.ground.cell; while d < half { let (x, z) = (e[0] + a.cos() * d, e[2] + a.sin() * d); if x.abs() > half || z.abs() > half { break; } if self.height(x, z) > e[1] - 0.02 * d { break; } d *= 1.08; } d }
    pub fn places(&self) -> Vec<Place> {
        let mut out = Vec::new(); let n = self.ground.n; let c = self.ground.cell; let half = (n - 1) as f32 / 2.0; let xy = |i: usize| (((i % n) as f32 - half) * c, ((i / n) as f32 - half) * c); let inner = |i: usize| { let m = n / 8; (m..n - m).contains(&(i % n)) && (m..n - m).contains(&(i / n)) };
        if let Some(s) = &self.shore {
            // On the sand, looking along the water; and just off it, where the waves break.
            let slope = |i: usize| { let g = [s.away[i + 1] - s.away[i - 1], s.away[i + n] - s.away[i - n]]; let l = g[0].hypot(g[1]).max(1e-6); [g[0] / l, g[1] / l] };
            let best = (0..n * n).filter(|i| inner(*i) && s.away[*i] < -c && s.away[*i] > -c - 10.0).max_by(|a, b| { let v = |i: usize| { let d = slope(i); let (x, z) = xy(i); let wide: f32 = [-60.0f32, -30.0, 0.0, 30.0, 60.0].iter().map(|q| { let (a, b) = (x + d[0] * 70.0 - d[1] * q, z + d[1] * 70.0 + d[0] * q); (-self.height(a, b)).clamp(0.0, 2.0) }).sum(); let (a, b) = self.cell_at(x + d[0] * 40.0, z + d[1] * 40.0); let j = b as usize * n + a as usize; wide * s.swell[j.min(n * n - 1)] * f32::from(self.cover[i][3]) }; v(*a).total_cmp(&v(*b)) });
            if let Some(i) = best { let d = slope(i); let (x, z) = xy(i); let along = [-d[1], d[0]]; let e = self.eye(x, z, 1.7); out.push(Place { name: "beach".into(), eye: e, look: [x + along[0] * 60.0 + d[0] * 22.0, 0.5, z + along[1] * 60.0 + d[1] * 22.0] }); let (a, b) = (x + d[0] * 26.0, z + d[1] * 26.0); out.push(Place { name: "surf".into(), eye: [a, 1.6, b], look: [a + along[0] * 30.0 + d[0] * 9.0, 0.6, b + along[1] * 30.0 + d[1] * 9.0] }); if let Some(j) = (0..n * n).filter(|j| inner(*j) && (-9.0..-5.0).contains(&self.ground.v[*j])).min_by(|p, q| { let v = |j: usize| { let (a, b) = xy(j); (a - x).hypot(b - z) }; v(*p).total_cmp(&v(*q)) }) { let (a, b) = xy(j); let deep = self.ground.v[j]; let d = slope(j); out.push(Place { name: "underwater".into(), eye: [a, deep * 0.6, b], look: [a - d[0] * 12.0 - d[1] * 16.0, deep * 0.62, b - d[1] * 12.0 + d[0] * 16.0] }); } }
        }
        let wide = self.rivers.iter().flat_map(|r| { let m = r.points.len(); r.points.iter().enumerate().skip(10).take(m.saturating_sub(24)).map(move |(k, p)| (r, k, *p)) }).filter(|(_, _, p)| !p.drowned && p.x.abs() < self.spec.size * 0.4 && p.z.abs() < self.spec.size * 0.4).max_by(|a, b| (a.2.wide * (0.6 + a.2.speed)).total_cmp(&(b.2.wide * (0.6 + b.2.speed))));
        if let Some((r, k, p)) = wide { let up = r.points[k - 10]; let l = (up.x - p.x).hypot(up.z - p.z).max(0.1); let side = [-(up.z - p.z) / l, (up.x - p.x) / l]; let (x, z) = (p.x + side[0] * p.wide * 0.9, p.z + side[1] * p.wide * 0.9); let e = self.eye(x, z, 1.5); out.push(Place { name: "river".into(), eye: [e[0], e[1].max(p.level + 1.2), e[2]], look: [up.x, up.level + 0.2, up.z] }); }
        if let Some((k, l)) = self.lakes.iter().enumerate().max_by(|a, b| a.1.area.total_cmp(&b.1.area)) { let (mut sx, mut sz, mut m) = (0.0f64, 0.0f64, 0); for i in 0..n * n { if self.lake_of[i] as usize == k + 1 { let (x, z) = xy(i); sx += f64::from(x); sz += f64::from(z); m += 1; } } let (mx, mz) = ((sx / f64::from(m)) as f32, (sz / f64::from(m)) as f32); let r = (l.area / std::f32::consts::PI).sqrt(); if let Some(i) = (0..n * n).filter(|i| { let (x, z) = xy(*i); let d = (x - mx).hypot(z - mz); self.lake_of[*i] == 0 && self.ground.v[*i] > l.level + 1.0 && self.ground.v[*i] < l.level + 14.0 && d > r * 0.8 && d < r * 3.0 }).max_by(|a, b| { let v = |i: usize| { let (x, z) = xy(i); (x - mx).hypot(z - mz) }; v(*a).total_cmp(&v(*b)) }) { let (x, z) = xy(i); out.push(Place { name: "lake".into(), eye: self.eye(x, z, 2.0), look: [mx, l.level, mz] }); } }
        // The widest view: of many high places the one that sees farthest, towards the most relief.
        let mut top: Vec<usize> = (0..n * n).step_by((n / 40).max(1) * 7 + 1).filter(|i| inner(*i)).collect(); top.sort_by(|a, b| self.ground.v[*b].total_cmp(&self.ground.v[*a])); let from = top.len() / 12; let best = top[from..].iter().take(500).map(|i| { let (x, z) = xy(*i); let e = self.eye(x, z, 3.0); let mut v = (0.0, 0.0); for k in 0..24 { let a = k as f32 * 0.2618; let s: f32 = [-0.3, 0.0, 0.3].iter().map(|d| self.open(e, a + d).min(self.spec.size * 0.3)).sum::<f32>() + { let r = self.spec.size * 0.3; (self.height(e[0] + a.cos() * r, e[2] + a.sin() * r) - e[1]).max(-200.0) }; if s > v.0 { v = (s, a); } } (v.0, v.1, e) }).max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, a, e)) = best { let r = self.spec.size * 0.25; let (x, z) = (e[0] + a.cos() * r, e[2] + a.sin() * r); let h = self.height(x, z); out.push(Place { name: "view".into(), eye: e, look: [x, (h + e[1]) * 0.5, z] }); }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(v: &str) -> Spec { serde_json::from_str(v).unwrap() }
    #[test]
    fn rivers_run_down_to_the_edge_and_carry_what_falls() {
        let l = make(spec(r#"{"cells": 512, "seed": 3, "lakes": 1}"#)).unwrap(); let (lo, hi) = l.ground.v.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        println!("mountains: {lo:.0} to {hi:.0} m, {} rivers, {} lakes", l.rivers.len(), l.lakes.len()); assert!((hi - lo) > 0.8 * l.spec.height && (hi - lo) < 1.3 * l.spec.height);
        assert!(!l.rivers.is_empty() && l.lakes.len() == 1); let mut wet = 0; let mut of = 0;
        for r in &l.rivers { for w in r.points.windows(2) { assert!(w[1].level <= w[0].level + 1e-4, "a river runs up"); } for p in &r.points { let g = l.ground.at((p.x / l.ground.cell) + (l.ground.n - 1) as f32 / 2.0, (p.z / l.ground.cell) + (l.ground.n - 1) as f32 / 2.0); of += 1; if g < p.level { wet += 1; } } }
        println!("{wet} of {of} river points have water over their bed"); assert!(wet as f32 > 0.97 * of as f32);
        let q: f32 = l.rivers.iter().map(|r| r.points.last().unwrap().flow).fold(0.0, f32::max); let all = l.spec.size * l.spec.size * l.spec.rain / 3.156e7; println!("largest river {q:.2} of {all:.2} m3/s"); assert!(q <= all * 1.01 && q > all * 0.1);
    }
    #[test]
    fn old_slopes_have_the_shape_rivers_give_them() {
        // Where rivers have cut long enough, slope times the square root of the area is the same everywhere uplift and rock are.
        let g = carve::plain(257, 40.0); let f = grid::flow(&g, |i| i < 257, 9); let mut k = Vec::new(); for i in 0..g.v.len() { let t = f.to[i] as usize; if t == i || f.area[i] < 60.0 * 1600.0 { continue; } let d = if (i % 257) != (t % 257) && (i / 257) != (t / 257) { 56.57 } else { 40.0 }; k.push((g.v[i] - g.v[t]) / d * f.area[i].sqrt()); }
        k.sort_by(f32::total_cmp); let q = |p: f32| k[(k.len() as f32 * p) as usize]; println!("steepness: middle {:.3}, half of all between {:.3} and {:.3}", q(0.5), q(0.25), q(0.75)); assert!((q(0.5) - 1.0).abs() < 0.1 && q(0.75) / q(0.25) < 1.5);
    }
    #[test]
    fn swell_slows_and_turns_towards_the_beach() {
        let l = make(spec(r#"{"kind": "coast", "cells": 512, "size": 1600, "swell": {"from": 35, "period": 8, "height": 1}}"#)).unwrap(); let s = l.shore.as_ref().unwrap(); let n = l.ground.n; let (mut a, mut b, mut c) = (0.0f64, 0.0f64, 0);
        for y in 2..n - 2 { for x in 2..n - 2 { let i = y * n + x; let d = -l.ground.v[i]; if !(0.5..2.0).contains(&d) || !(20..n - 20).contains(&x) { continue; } let g = |q: &[f32]| { let v = [q[i + 1] - q[i - 1], q[i + n] - q[i - n]]; let l = v[0].hypot(v[1]).max(1e-9); [v[0] / l, v[1] / l] }; let (t, to) = (g(&s.arrival), g(&s.away)); let deep = [-(35f32.to_radians().sin()), -(35f32.to_radians().cos())]; a += f64::from((-(t[0] * to[0] + t[1] * to[1])).clamp(-1.0, 1.0).acos()); b += f64::from((-(deep[0] * to[0] + deep[1] * to[1])).clamp(-1.0, 1.0).acos()); c += 1; } }
        let (a, b) = ((a / f64::from(c)).to_degrees(), (b / f64::from(c)).to_degrees()); println!("angle to the beach: {b:.0} degrees far out, {a:.0} in the shallows, {c} cells"); assert!(c > 200 && a < b * 0.7);
    }
}
