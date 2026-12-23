//! Two networks for footage: how far away things are (Depth Anything V2 small, Yang and others 2024, Apache 2.0)
//! and a sharper enlargement (Real-ESRGAN's compact network, Wang and others 2021, BSD).

use crate::lin::{apply, M3};
use crate::{Colour, Plane};
use kinema_nn::{gelu, torch_lists, Attn, Conv, Lin, Map, Mat, Norm, Weights};
use kinema_sim::par;
use std::path::Path;

struct Block { n1: Norm, a: Attn, s1: Vec<f32>, n2: Norm, up: Lin, down: Lin, s2: Vec<f32> }
struct Rest { a: Conv, b: Conv }
impl Rest { fn go(&self, x: &Map) -> Map { self.b.go(&self.a.go(&x.clone().relu(), false).relu(), false).plus(x) } }
struct Fuse { side: Rest, own: Rest, out: Conv }
pub struct Depth { patch: Lin, cls: Vec<f32>, place: Mat, blocks: Vec<Block>, end: Norm, taps: Vec<usize>, shrink: Vec<Conv>, size: Vec<Option<Conv>>, same: Vec<Conv>, fuse: Vec<Fuse>, head: [Conv; 3] }
impl Depth {
    pub fn open(dir: &Path) -> Result<Depth, String> {
        let mut w = Weights::open(&dir.join("model.safetensors"))?;
        let mut blocks = Vec::new();
        for i in 0..12 { let p = format!("backbone.encoder.layer.{i}"); blocks.push(Block { n1: w.norm(&format!("{p}.norm1"), 1e-6)?, a: Attn { q: w.lin(&format!("{p}.attention.attention.query"))?, k: w.lin(&format!("{p}.attention.attention.key"))?, v: w.lin(&format!("{p}.attention.attention.value"))?, o: w.lin(&format!("{p}.attention.output.dense"))?, heads: 6 }, s1: w.get(&format!("{p}.layer_scale1.lambda1"))?.v, n2: w.norm(&format!("{p}.norm2"), 1e-6)?, up: w.lin(&format!("{p}.mlp.fc1"))?, down: w.lin(&format!("{p}.mlp.fc2"))?, s2: w.get(&format!("{p}.layer_scale2.lambda1"))?.v }); }
        let conv = |w: &mut Weights, p: String, size: usize, step: usize, pad: usize| -> Result<Conv, String> { Ok(Conv::new(w.lin(&p)?, size, step, pad)) };
        let place = w.get("backbone.embeddings.position_embeddings")?;
        let mut fuse = Vec::new();
        for i in 0..4 { let p = format!("neck.fusion_stage.layers.{i}"); let mut r = |k: usize| -> Result<Rest, String> { Ok(Rest { a: conv(&mut w, format!("{p}.residual_layer{k}.convolution1"), 3, 1, 1)?, b: conv(&mut w, format!("{p}.residual_layer{k}.convolution2"), 3, 1, 1)? }) }; let (side, own) = (r(1)?, r(2)?); fuse.push(Fuse { side, own, out: conv(&mut w, format!("{p}.projection"), 1, 1, 0)? }); }
        Ok(Depth {
            patch: w.lin("backbone.embeddings.patch_embeddings.projection")?, cls: w.get("backbone.embeddings.cls_token")?.v, place: Mat { r: place.v.len() / 384, c: 384, v: place.v }, blocks, end: w.norm("backbone.layernorm", 1e-6)?, taps: vec![3, 6, 9, 12],
            shrink: (0..4).map(|i| conv(&mut w, format!("neck.reassemble_stage.layers.{i}.projection"), 1, 1, 0)).collect::<Result<_, _>>()?,
            size: vec![Some(conv(&mut w, "neck.reassemble_stage.layers.0.resize".into(), 4, 4, 0)?), Some(conv(&mut w, "neck.reassemble_stage.layers.1.resize".into(), 2, 2, 0)?), None, Some(conv(&mut w, "neck.reassemble_stage.layers.3.resize".into(), 3, 2, 1)?)],
            same: (0..4).map(|i| conv(&mut w, format!("neck.convs.{i}"), 3, 1, 1)).collect::<Result<_, _>>()?, fuse,
            head: [conv(&mut w, "head.conv1".into(), 3, 1, 1)?, conv(&mut w, "head.conv2".into(), 3, 1, 1)?, conv(&mut w, "head.conv3".into(), 1, 1, 0)?],
        })
    }
    /// Nearness: large is close, 0 is far away. Its unit is free; `fit` ties it to metres.
    /// `short`: pixels of the short side it looks at, 518 usual, more finds finer edges.
    pub fn see(&self, c: &Colour, short: usize) -> Plane {
        let (w0, h0) = (c.w(), c.h());
        let k = short as f64 / w0.min(h0) as f64;
        let (gw, gh) = (((w0 as f64 * k / 14.0).round() as usize).max(2), ((h0 as f64 * k / 14.0).round() as usize).max(2));
        let (w, h) = (gw * 14, gh * 14);
        let small = c.map(|p| p.resized(w, h));
        let (mean, dev) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
        // Patches of 14 by 14.
        let mut p = Mat::new(gw * gh, 588);
        for gy in 0..gh { for gx in 0..gw { let r = &mut p.v[(gy * gw + gx) * 588..][..588]; for k in 0..3 { for y in 0..14 { for x in 0..14 { r[(k * 14 + y) * 14 + x] = (small.c[k].v[(gy * 14 + y) * w + gx * 14 + x] - mean[k]) / dev[k]; } } } } }
        let p = self.patch.go(&p);
        let mut x = Mat::new(gw * gh + 1, 384);
        for (o, (a, b)) in x.v[..384].iter_mut().zip(self.cls.iter().zip(self.place.row(0))) { *o = a + b; }
        // Places were learned on a square grid: read in between (cubic).
        let g = ((self.place.r - 1) as f64).sqrt().round() as usize;
        let cubic = |t: f64| -> [f64; 4] { let f = |x: f64| { let x = x.abs(); const A: f64 = -0.75; if x <= 1.0 { ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0 } else if x < 2.0 { ((A * x - 5.0 * A) * x + 8.0 * A) * x - 4.0 * A } else { 0.0 } }; [f(t + 1.0), f(t), f(1.0 - t), f(2.0 - t)] };
        let at = |i: usize, n: usize| { let s = (i as f64 + 0.5) * g as f64 / n as f64 - 0.5; let f = s.floor(); (f as isize, cubic(s - f)) };
        par::chunks(&mut x.v[384..], 384 * gw, |gy, o| { let (y0, wy) = at(gy, gh); for gx in 0..gw { let (x0, wx) = at(gx, gw); let r = &mut o[gx * 384..][..384]; r.copy_from_slice(p.row(gy * gw + gx)); for (j, a) in wy.iter().enumerate() { for (i, b) in wx.iter().enumerate() { let (yy, xx) = ((y0 + j as isize - 1).clamp(0, g as isize - 1) as usize, (x0 + i as isize - 1).clamp(0, g as isize - 1) as usize); let m = (a * b) as f32; for (o, v) in r.iter_mut().zip(self.place.row(1 + yy * g + xx)) { *o += m * v; } } } } });
        let mut taps: Vec<Map> = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let n = b.n1.go(&x);
            let (k, v) = (b.a.k.go(&n), b.a.v.go(&n));
            let (y, _) = b.a.go(&n, &k, &v, None, false);
            for (r, q) in x.v.as_chunks_mut::<384>().0.iter_mut().zip(y.v.chunks_exact(384)) { for ((a, b), s) in r.iter_mut().zip(q).zip(&b.s1) { *a += b * s; } }
            let mut m = b.up.go(&b.n2.go(&x));
            gelu(&mut m);
            let y = b.down.go(&m);
            for (r, q) in x.v.as_chunks_mut::<384>().0.iter_mut().zip(y.v.chunks_exact(384)) { for ((a, b), s) in r.iter_mut().zip(q).zip(&b.s2) { *a += b * s; } }
            if self.taps.contains(&(i + 1)) { let n = self.end.go(&x); let mut o = Map::new(384, gh, gw); for t in 0..gw * gh { for (k, v) in n.row(t + 1).iter().enumerate() { o.v[k * gw * gh + t] = *v; } } taps.push(o); }
        }
        let side: Vec<Map> = taps.iter().enumerate().map(|(i, t)| { let s = self.shrink[i].go(t, false); let s = match (&self.size[i], i) { (Some(c), 3) => c.go(&s, false), (Some(c), _) => c.grow(&s), (None, _) => s }; self.same[i].go(&s, false) }).collect();
        let mut all: Option<Map> = None;
        for i in 0..4 {
            let s = &side[3 - i];
            let f = &self.fuse[i];
            let m = match all { None => s.clone(), Some(a) => { let q = if (a.h, a.w) == (s.h, s.w) { s.clone() } else { s.stretch(a.h, a.w) }; a.plus(&f.side.go(&q)) } };
            let m = f.own.go(&m);
            let (h, w) = if i < 3 { (side[2 - i].h, side[2 - i].w) } else { (m.h * 2, m.w * 2) };
            all = Some(f.out.go(&m.stretch(h, w), false));
        }
        let m = self.head[0].go(&all.expect("four steps"), false).stretch(h, w);
        let m = self.head[2].go(&self.head[1].go(&m, false).relu(), false).relu();
        sharpen(&Plane { w, h, v: m.v }, c)
    }
}

/// Enlarge a coarse plane along the edges of the picture it belongs to (guided filter, He and others 2013).
fn sharpen(p: &Plane, c: &Colour) -> Plane {
    let g = c.grey();
    if (p.w, p.h) == (g.w, g.h) { return p.clone(); }
    let s = g.resized(p.w, p.h);
    let r = 3.5;
    let m = |f: &(dyn Fn(usize) -> f32 + Sync)| Plane::build(p.w, p.h, |x, y| f(y * p.w + x)).blur(r);
    let (mi, mp, ii, ip) = (s.blur(r), p.blur(r), m(&|i| s.v[i] * s.v[i]), m(&|i| s.v[i] * p.v[i]));
    let a = Plane::build(p.w, p.h, |x, y| { let i = y * p.w + x; (ip.v[i] - mi.v[i] * mp.v[i]) / (ii.v[i] - mi.v[i] * mi.v[i] + 4e-4) });
    let b = Plane::build(p.w, p.h, |x, y| { let i = y * p.w + x; mp.v[i] - a.v[i] * mi.v[i] });
    let up = p.resized(g.w, g.h);
    let (a, b) = (a.blur(r).resized(g.w, g.h), b.blur(r).resized(g.w, g.h));
    let top = p.v.iter().copied().fold(0.0, f32::max);
    // Only the fine part comes from the picture; a print on a shirt is not a hole in it.
    Plane::build(g.w, g.h, |x, y| { let i = y * g.w + x; let q = a.v[i] * g.v[i] + b.v[i]; (up.v[i] + (q - up.v[i]).clamp(-0.03 * top, 0.03 * top)).max(0.0) })
}

/// Nearness to one over metres with the points of a solved camera: the scale and shift most points agree on.
/// `seen`: pixel and distance in front of the camera, metres.
pub fn fit(near: &Plane, seen: &[([f32; 2], f64)]) -> Option<(f64, f64)> {
    let s: Vec<(f64, f64)> = seen.iter().filter(|s| s.1 > 0.0).map(|(p, z)| (f64::from(near.get(p[0], p[1])), 1.0 / z)).collect();
    if s.len() < 8 { return None; }
    let mut w = vec![1.0; s.len()];
    let mut best = (0.0, 0.0);
    for _ in 0..25 {
        let (mut n, mut x, mut y, mut xx, mut xy) = (1e-12, 0.0, 0.0, 0.0, 0.0);
        for ((a, b), w) in s.iter().zip(&w) { n += w; x += w * a; y += w * b; xx += w * a * a; xy += w * a * b; }
        let d = n * xx - x * x;
        if d.abs() < 1e-18 { return None; }
        let k = (n * xy - x * y) / d;
        best = (k, (y - k * x) / n);
        let mut e: Vec<f64> = s.iter().map(|(a, b)| (best.0 * a + best.1 - b).abs()).collect();
        let r = e.clone();
        let m = e.len() / 2;
        e.select_nth_unstable_by(m, f64::total_cmp);
        let t = (e[m] * 2.5).max(1e-9);
        for (w, r) in w.iter_mut().zip(r) { *w = 1.0 / (1.0 + (r / t).powi(2)); }
    }
    (best.0 > 0.0).then_some(best)
}

/// The line y = k x + b most pairs agree on.
pub fn line(p: &[(f64, f64)]) -> Option<(f64, f64)> {
    fit(&Plane { w: p.len(), h: 1, v: p.iter().map(|p| p.0 as f32).collect() }, &p.iter().enumerate().filter(|(_, p)| p.1 > 0.0).map(|(i, p)| ([i as f32, 0.0], 1.0 / p.1)).collect::<Vec<_>>())
}

/// Which way every surface looks, from distances: x right, y up, z to the camera.
pub fn normals(metres: &Plane, f: f64) -> Colour {
    let d = metres.blur((metres.w as f32 / 1100.0).max(0.8));
    let (cx, cy) = (metres.w as f64 / 2.0, metres.h as f64 / 2.0);
    let p = |x: isize, y: isize| { let z = f64::from(d.at(x, y)); let (x, y) = (x.clamp(0, metres.w as isize - 1) as f64, y.clamp(0, metres.h as isize - 1) as f64); [(x - cx) * z / f, -(y - cy) * z / f, -z] };
    let take = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| { let (l, r) = (crate::lin::sub(b, a), crate::lin::sub(c, b)); if l[2].abs() < r[2].abs() { l } else { r } };
    Colour::build(metres.w, metres.h, |x, y| { let (x, y) = (x as isize, y as isize); let m = p(x, y); let u = take(p(x - 1, y), m, p(x + 1, y)); let v = take(p(x, y + 1), m, p(x, y - 1)); let n = crate::lin::unit(crate::lin::cross(u, v)); let n = if crate::lin::dot(n, m) > 0.0 { n.map(|v| -v) } else { n }; n.map(|v| (v * 0.5 + 0.5) as f32) })
}
/// The place of a world point in a camera turned by `r` and moved by `t`.
pub fn ahead(r: &M3, t: [f64; 3], p: [f64; 3]) -> f64 { apply(r, p)[2] + t[2] }

/// Four times the size.
pub struct Larger { layers: Vec<(Conv, Option<Vec<f32>>)> }
impl Larger {
    pub fn open(file: &Path) -> Result<Larger, String> {
        let v = torch_lists(file)?;
        if v.len() < 5 || (v.len() - 2) % 3 != 0 { return Err(format!("{} has {} lists: not the compact Real-ESRGAN network", file.display(), v.len())); }
        let mut it = v.into_iter();
        let mut layers = Vec::new();
        let mut from = 3;
        while let (Some(w), Some(b)) = (it.next(), it.next()) {
            if w.len() != b.len() * from * 9 { return Err(format!("{} is not the compact Real-ESRGAN network", file.display())); }
            from = b.len();
            let s = it.next();
            if s.as_ref().is_some_and(|s| s.len() != from) { return Err(format!("{} is not the compact Real-ESRGAN network", file.display())); }
            layers.push((Conv { w: Mat { r: from, c: w.len() / from, v: w }, b, size: 3, step: 1, pad: 1 }, s));
        }
        if from != 48 { return Err(format!("{} does not enlarge four times", file.display())); }
        Ok(Larger { layers })
    }
    pub fn go(&self, c: &Colour) -> Colour {
        const TILE: usize = 208;
        const EDGE: usize = 24;
        let (w, h) = (c.w(), c.h());
        let (nx, ny) = (w.div_ceil(TILE), h.div_ceil(TILE));
        let tiles: Vec<Map> = par::map(nx * ny, |t| {
            let (x0, y0) = ((t % nx) * TILE, (t / nx) * TILE);
            let (tw, th) = (TILE.min(w - x0), TILE.min(h - y0));
            let (pw, ph) = (tw + 2 * EDGE, th + 2 * EDGE);
            let mut m = Map::new(3, ph, pw);
            // Mirrored at the edges of the picture.
            let fold = |v: isize, n: usize| { let n = n as isize; let v = if v < 0 { -v } else if v >= n { 2 * n - 2 - v } else { v }; v.clamp(0, n - 1) as usize };
            for k in 0..3 { for y in 0..ph { let sy = fold((y0 + y) as isize - EDGE as isize, h); for x in 0..pw { let sx = fold((x0 + x) as isize - EDGE as isize, w); m.v[(k * ph + y) * pw + x] = c.c[k].v[sy * w + sx]; } } }
            let own = m.clone();
            for (conv, slope) in &self.layers { m = conv.go(&m, true); if let Some(s) = slope { for (l, s) in m.v.chunks_exact_mut(ph * pw).zip(s) { for v in l { if *v < 0.0 { *v *= s; } } } } }
            // 48 layers are 3 colours of 4 by 4 pixels; they are added to the plain enlargement.
            let mut o = Map::new(3, th * 4, tw * 4);
            for k in 0..3 { for y in 0..th { for x in 0..tw { let i = (y + EDGE) * pw + x + EDGE; for j in 0..16 { o.v[(k * th * 4 + y * 4 + j / 4) * tw * 4 + x * 4 + j % 4] = (own.v[k * ph * pw + i] + m.v[(k * 16 + j) * ph * pw + i]).clamp(0.0, 1.0); } } } }
            o
        });
        Colour { c: std::array::from_fn(|k| { let mut p = Plane::new(w * 4, h * 4); for (t, m) in tiles.iter().enumerate() { let (x0, y0) = ((t % nx) * TILE * 4, (t / nx) * TILE * 4); for y in 0..m.h { p.v[(y0 + y) * w * 4 + x0..][..m.w].copy_from_slice(&m.v[(k * m.h + y) * m.w..][..m.w]); } } p }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearness_is_tied_to_metres() {
        // near = 3 / z + 0.4, with some points that lie.
        let z = |x: f32| 2.0 + f64::from(x) * 0.05;
        let p = Plane::build(200, 50, |x, _| (3.0 / z(x as f32) + 0.4) as f32);
        let seen: Vec<([f32; 2], f64)> = (0..60).map(|i| { let x = (i * 3 + 5) as f32; ([x, 20.0], if i % 9 == 0 { 40.0 } else { z(x) }) }).collect();
        let (k, b) = fit(&p, &seen).unwrap();
        assert!((k - 1.0 / 3.0).abs() < 1e-3 && (b + 0.4 / 3.0).abs() < 1e-3, "{k} {b}");
    }
    #[test]
    fn a_floor_looks_up_and_a_wall_to_us() {
        let f = 300.0;
        // Wall 5 m away down to the horizon line, below it a floor 1.5 m under the camera.
        let d = Plane::build(320, 240, |_, y| if y < 211 { 5.0 } else { (1.5 * f / (y as f64 - 120.0)) as f32 });
        let n = normals(&d, f);
        let at = |x: usize, y: usize| [0, 1, 2].map(|k| n.c[k].v[y * 320 + x] * 2.0 - 1.0);
        assert!(at(100, 60)[2] > 0.99, "{:?}", at(100, 60));
        assert!(at(200, 230)[1] > 0.97, "{:?}", at(200, 230));
    }
}
