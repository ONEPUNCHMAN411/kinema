//! What a shot looks like in numbers, so another can be brought to it: brightness and contrast, the colour of
//! its light, how strong its colours are, and its grain.

use crate::{Colour, Plane};
use kinema_color::{cdl::Cdl, space, Convert, Rgb};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct Look { /** Brightness in stops around 18 % grey: dark, middle and bright tenths. */ pub stops: [f64; 9], /** Colour of what is nearly grey, stops of red and blue over green. */ pub cast: [f64; 2], pub colour: f64 }

fn y(v: Rgb) -> f64 { 0.272_228_72 * v[0] + 0.674_081_77 * v[1] + 0.053_689_52 * v[2] }
/// Pixels of some frames as scene light (ACEScg). `from`: the colour space of the pictures.
pub fn light(frames: &[Colour], from: &str) -> Result<Vec<Rgb>, String> {
    let c = Convert::new(space(from).ok_or_else(|| format!("no colour space `{from}`"))?, space("acescg").expect("exists"));
    Ok(frames.iter().flat_map(|f| { let n = f.c[0].v.len(); let step = (n / 60_000).max(1) | 1; (0..n).step_by(step).map(|i| c.rgb([f64::from(f.c[0].v[i]), f64::from(f.c[1].v[i]), f64::from(f.c[2].v[i])])).collect::<Vec<_>>() }).collect())
}
pub fn look(px: &[Rgb]) -> Look {
    let mut s: Vec<f64> = px.iter().map(|p| (y(*p).max(1e-5) / 0.18).log2()).collect();
    s.sort_by(f64::total_cmp);
    let stops = std::array::from_fn(|i| s[(s.len() - 1) * (i + 1) / 10]);
    // Nearly grey: first against pure grey, then against the cast found, so a strong cast is still seen.
    let mut cast = [0.0; 2];
    for wide in [0.9, 0.6, 0.45] { let (mut n, mut a) = (1e-9, [0.0; 2]); for p in px { let l = (y(*p) / 0.18).log2(); if !(-4.0..2.2).contains(&l) || p.iter().any(|v| *v < 1e-4) { continue; } let d = [(p[0] / p[1]).log2(), (p[2] / p[1]).log2()]; let e = (d[0] - cast[0]).hypot(d[1] - cast[1]); let w = (-(e / wide).powi(2)).exp(); n += w; a[0] += w * d[0]; a[1] += w * d[1]; } cast = [a[0] / n, a[1] / n]; }
    let colour = { let (mut n, mut a) = (1e-9, 0.0); for p in px { let l = y(*p); if l < 0.01 { continue; } let q = [p[0] / cast[0].exp2(), p[1], p[2] / cast[1].exp2()]; let l = y(q); a += (0..3).map(|k| (q[k] - l).abs()).sum::<f64>() / l; n += 1.0; } a / n };
    Look { stops, cast, colour }
}
/// The grade that brings `from` to `to`. `strength` 1 all the way.
pub fn bring(from: &Look, to: &Look, strength: f64) -> Cdl {
    // Brightness and contrast: the line through the tenths. The middle counts most.
    let w = [0.4, 0.7, 1.0, 1.2, 1.3, 1.2, 1.0, 0.7, 0.4];
    let (mut n, mut a, mut b, mut aa, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..9 { let (p, q) = (from.stops[i].max(-7.0), to.stops[i].max(-7.0)); n += w[i]; a += w[i] * p; b += w[i] * q; aa += w[i] * p * p; ab += w[i] * p * q; }
    let k = ((n * ab - a * b) / (n * aa - a * a).max(1e-6)).clamp(0.7, 1.45);
    let k = 1.0 + (k - 1.0) * strength;
    let lift = ((b - a * k) / n * strength).clamp(-3.0, 3.0);
    // Places differ: a match never pushes the brightest parts past the hero's.
    let lift = lift.min((to.stops[8] - k * from.stops[8]).max(0.0) + 0.1);
    let cast: [f64; 2] = std::array::from_fn(|i| ((to.cast[i] - from.cast[i]) * strength).clamp(-1.2, 1.2));
    // out = (in x slope) ^ power, both around grey.
    let g = 0.18f64.log2();
    let base = (lift + g) / k - g;
    let wb = { let c = [cast[0], 0.0, cast[1]]; let m = 0.272 * c[0] + 0.674 * c[1] + 0.054 * c[2]; c.map(|v| (v - m) / k) };
    let saturation = (to.colour / from.colour.max(1e-6)).powf(0.7 * strength).clamp(0.7, 1.35) / k.powf(0.7);
    Cdl { id: "match".into(), slope: wb.map(|v| (v + base).exp2()), offset: [0.0; 3], power: [k; 3], saturation }
}
/// How far apart two looks are, as a colourist would see it: 0 the same, over 1 clearly different.
pub fn apart(a: &Look, b: &Look) -> f64 { let s = (0..9).map(|i| (a.stops[i].max(-6.0) - b.stops[i].max(-6.0)).powi(2)).sum::<f64>() / 9.0; (s + 4.0 * ((a.cast[0] - b.cast[0]).powi(2) + (a.cast[1] - b.cast[1]).powi(2)) + (a.colour / b.colour.max(1e-6)).ln().powi(2)).sqrt() }

pub struct Grain { pub amount: f64, pub size: f64, pub colour: f64, pub patches: usize }
const N: usize = 16;
/// Of every patch: variance without its slope and bend, brightness, likeness to the neighbour pixel, and between channels.
type Patch = (f64, f64, f64, f64);
fn patches(w: usize, h: usize, at: &(dyn Fn(usize, usize) -> Option<Rgb> + Sync)) -> Vec<Patch> {
    kinema_sim::par::map(h / N, |by| (0..w / N).filter_map(|bx| {
        let mut p = [[0.0f64; N * N]; 3];
        for y in 0..N { for x in 0..N { let v = at(bx * N + x, by * N + y)?; for k in 0..3 { p[k][y * N + x] = v[k]; } } }
        let level = p[1].iter().sum::<f64>() / (N * N) as f64;
        // Take away 1, x, y, xy, xx, yy.
        for q in &mut p { for b in 0..6 { let g = |x: usize, y: usize| { let (u, v) = ((x as f64 - 7.5) / 8.0, (y as f64 - 7.5) / 8.0); match b { 0 => 1.0, 1 => u, 2 => v, 3 => u * v, 4 => u * u - 0.332_03, _ => v * v - 0.332_03 } }; let (mut s, mut n) = (0.0, 0.0); for y in 0..N { for x in 0..N { let e = g(x, y); s += e * q[y * N + x]; n += e * e; } } for y in 0..N { for x in 0..N { q[y * N + x] -= s / n * g(x, y); } } } }
        let var = |q: &[f64]| q.iter().map(|v| v * v).sum::<f64>() / (N * N - 6) as f64;
        let v = p.iter().map(|q| var(q)).sum::<f64>() / 3.0;
        if v < 1e-9 { return None; }
        let mut near = 0.0;
        for q in &p { let mut s = 0.0; for y in 0..N { for x in 0..N - 1 { s += q[y * N + x] * q[y * N + x + 1] + q[x * N + y] * q[(x + 1) * N + y]; } } near += s / (2 * N * (N - 1)) as f64 / var(q).max(1e-12) / 3.0; }
        let cross = { let s = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>() / (N * N - 6) as f64 / (var(a) * var(b)).sqrt().max(1e-12); (s(&p[0], &p[1]) + s(&p[1], &p[2]) + s(&p[0], &p[2])) / 3.0 };
        Some((v, level, near, cross))
    }).collect::<Vec<_>>()).into_iter().flatten().collect()
}
/// The flattest twelfth, but for the very flattest.
fn flattest(mut g: Vec<Patch>) -> Vec<Patch> { g.sort_by(|a, b| a.0.total_cmp(&b.0)); let n = (g.len() / 12).max(4); g[n / 4..(n + n / 4).min(g.len())].to_vec() }
fn middle(p: &[Patch], f: impl Fn(&Patch) -> f64) -> f64 { let mut v: Vec<f64> = p.iter().map(f).collect(); v.sort_by(f64::total_cmp); v[v.len() / 2] }

/// The grain of a shot, read from its flattest patches, as numbers for the compositor's `grain` node.
pub fn grain(frames: &[Colour], from: &str) -> Result<Grain, String> {
    let c = Convert::new(space(from).ok_or_else(|| format!("no colour space `{from}`"))?, space("acescct").expect("exists"));
    let all: Vec<Patch> = frames.iter().flat_map(|f| patches(f.w(), f.h(), &|x, y| { let i = y * f.w() + x; let raw = [f.c[0].v[i], f.c[1].v[i], f.c[2].v[i]]; if raw.iter().any(|v| *v < 0.02 || *v > 0.97) { None } else { Some(c.rgb(raw.map(f64::from))) } })).collect();
    // Of patches of like brightness the flattest show only grain.
    let mut flat = Vec::new();
    for b in 0..8 { let (lo, hi) = (0.1 + 0.07 * f64::from(b), 0.17 + 0.07 * f64::from(b)); let g: Vec<Patch> = all.iter().filter(|p| p.1 >= lo && p.1 < hi).copied().collect(); if g.len() >= 24 { flat.extend(flattest(g)); } }
    if flat.len() < 8 { return Err("no flat, evenly lit patches to read the grain from: pick frames with sky or a wall".into()); }
    let near = middle(&flat, |p| p.2);
    // The flattest patches of pure grain are flatter than grain is. The same is done to grain of known size, to
    // see which size looks like this and how much is lost.
    let mut d = crate::lin::Dice(2_463_534_242);
    let white: [Plane; 3] = std::array::from_fn(|_| Plane { w: 384, h: 384, v: (0..384 * 384).map(|_| ((-2.0 * d.next().max(1e-12).ln()).sqrt() * (std::f64::consts::TAU * d.next()).cos()) as f32).collect() });
    let mut best = (f64::MAX, 0.0, 1.0);
    for i in 0..=22 {
        let s = f64::from(i) * 0.1;
        let soft: Vec<Plane> = white.iter().map(|w| if s > 0.05 { let b = w.blur(s as f32); let g = (b.v.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / b.v.len() as f64).sqrt(); Plane { w: b.w, h: b.h, v: b.v.iter().map(|v| (f64::from(*v) / g) as f32).collect() } } else { w.clone() }).collect();
        let p = flattest(patches(384, 384, &|x, y| Some(std::array::from_fn(|k| f64::from(soft[k].v[y * 384 + x])))));
        let off = (middle(&p, |p| p.2) - near).abs();
        if off < best.0 { best = (off, s, middle(&p, |p| p.0)); }
    }
    let cross = middle(&flat, |p| p.3).clamp(0.0, 1.0);
    let colour = { let (mut a, mut b) = (0.0f64, 1.0f64); for _ in 0..40 { let m = (a + b) / 2.0; let s = (1.0 - m).powi(2); if s / (s + m * m) > cross { a = m; } else { b = m; } } (a + b) / 2.0 };
    let power = ((1.0 - colour).powi(2) + colour * colour).sqrt();
    // The node: strength x 0.05 in ACEScct, strongest near mid grey; its size is twice the blur that makes it.
    let amount = middle(&flat, |p| { let r = (-((p.1 - 0.41) / 0.22).powi(2)).exp(); (p.0 / best.2).sqrt() / (0.05 * (0.25 + 0.75 * r)) }) / power;
    Ok(Grain { amount, size: best.1 * 2.0, colour, patches: flat.len() })
}

pub fn to_json(l: &Look) -> Value { let r = |v: f64| (v * 100.0).round() / 100.0; json!({"dark": r(l.stops[0]), "middle": r(l.stops[4]), "bright": r(l.stops[8]), "warm": r((l.cast[0] - l.cast[1]) / 2.0), "magenta": r((l.cast[0] + l.cast[1]) / 2.0), "colour": r(l.colour)}) }

/// Copy one place over another in the same picture, with the light of where it goes.
pub fn clone_over(c: &Colour, mask: &Plane, by: [f32; 2]) -> Colour { let (w, h) = (c.w(), c.h()); let from = Colour::build(w, h, |x, y| if mask.v[y * w + x] > 0.0 { std::array::from_fn(|k| c.c[k].fine(x as f32 + by[0], y as f32 + by[1]).clamp(0.0, 1.0)) } else { [c.c[0].v[y * w + x], c.c[1].v[y * w + x], c.c[2].v[y * w + x]] }); crate::mend::seam(c, &from, mask) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::tests::scene;
    fn shot(seed: f64) -> Vec<Rgb> { let p = scene(200, 120, |x, y| (x * 0.9 + seed, y * 0.9 + seed)); let q = scene(200, 120, |x, y| (x * 0.7 + 400.0 + seed, y * 0.7)); p.v.iter().zip(&q.v).map(|(a, b)| { let l = 0.18 * ((f64::from(*a) - 0.5) * 9.0).exp2(); let h = f64::from(*b) - 0.5; [l * (h * 0.9).exp2(), l, l * (-h * 0.7).exp2()] }).collect() }
    #[test]
    fn a_shot_is_brought_back() {
        // The same place, shot darker, warmer, flatter and paler.
        let a = shot(0.0);
        let hurt = Cdl { id: "x".into(), slope: [0.7, 0.55, 0.36], offset: [0.0; 3], power: [0.85; 3], saturation: 0.8 };
        let b: Vec<Rgb> = shot(9.0).iter().map(|p| hurt.apply(*p)).collect();
        let (la, lb) = (look(&a), look(&b));
        assert!(apart(&la, &lb) > 0.9, "{}", apart(&la, &lb));
        let g = bring(&lb, &la, 1.0);
        let c = look(&b.iter().map(|p| g.apply(*p)).collect::<Vec<_>>());
        assert!(apart(&la, &c) < 0.25, "{} {g:?} {la:?} {c:?}", apart(&la, &c));
        // Half way is half way.
        let h = look(&b.iter().map(|p| bring(&lb, &la, 0.5).apply(*p)).collect::<Vec<_>>());
        assert!(apart(&la, &h) < apart(&la, &lb) * 0.7 && apart(&la, &h) > apart(&la, &c));
    }
}
