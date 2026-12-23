//! Snow, sand, mud, jelly and soft things: the material point method (Sulsky 1994; MLS form after Hu et al.
//! 2018). Particles carry the stuff with its stretch and its history; a grid lets them push each other. Snow
//! packs and crumbles (Stomakhin et al. 2013), sand heaps at its angle of rest (Klar et al. 2016), soft
//! bodies spring back.

use crate::grid::Dim;
use crate::liquid::hash;
use crate::par;
use crate::shapes::{add, dot, len, mul, sub, Shape, V3};
use serde::Deserialize;

type M3 = [[f32; 3]; 3];
const ONE: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
fn mm(a: &M3, b: &M3) -> M3 { std::array::from_fn(|i| std::array::from_fn(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j])) }
fn tr(a: &M3) -> M3 { std::array::from_fn(|i| std::array::from_fn(|j| a[j][i])) }
fn mv(a: &M3, v: V3) -> V3 { std::array::from_fn(|i| dot(a[i], v)) }
fn det(a: &M3) -> f32 { a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]) }

/// F = U S V^T by turning the columns until they stand square (one-sided Jacobi). U and V turn only, so a
/// stretch may come out negative when the stuff is inside out.
fn svd(f: &M3) -> (M3, V3, M3) {
    let mut a = tr(f); // rows are the columns of F
    let mut v = ONE; // rows are the columns of V
    for _ in 0..5 {
        let mut off = 0.0f32;
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            let (x, y, z) = (dot(a[p], a[p]), dot(a[q], a[q]), dot(a[p], a[q]));
            off = off.max(z.abs() / (x * y).sqrt().max(1e-20));
            if z.abs() < 1e-12 * (x + y) { continue; }
            let t = (y - x) / (2.0 * z);
            let t = t.signum() / (t.abs() + (1.0 + t * t).sqrt());
            let c = 1.0 / (1.0 + t * t).sqrt(); let s = c * t;
            for m in [&mut a, &mut v] { let (e, g) = (m[p], m[q]); m[p] = sub(mul(e, c), mul(g, s)); m[q] = add(mul(e, s), mul(g, c)); }
        }
        if off < 1e-6 { break; }
    }
    let mut s: V3 = std::array::from_fn(|i| len(a[i]));
    let mut u: M3 = std::array::from_fn(|i| if s[i] > 1e-9 { mul(a[i], 1.0 / s[i]) } else { [0.0; 3] });
    // Nothing left in one direction: fill in the one square to the others.
    for i in 0..3 { if s[i] <= 1e-9 { let (b, c) = (u[(i + 1) % 3], u[(i + 2) % 3]); u[i] = crate::shapes::cross(b, c); } }
    if det(&u) < 0.0 { let k = if s[0] <= s[1] && s[0] <= s[2] { 0 } else if s[1] <= s[2] { 1 } else { 2 }; u[k] = mul(u[k], -1.0); s[k] = -s[k]; }
    if det(&v) < 0.0 { v[0] = mul(v[0], -1.0); s[0] = -s[0]; }
    (tr(&u), s, tr(&v))
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Snow, Sand, Mud, Soft }

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Heap {
    pub kind: Kind,
    pub shape: Shape,
    #[serde(default)] pub velocity: V3,
    #[serde(default)] pub from: f32,
    /// A tap: keeps adding until then.
    #[serde(default)] pub to: f32,
    /// Stiffness in pascals. Usual: snow 140000, sand 350000, mud 50000, soft 20000 (jelly 3000, rubber 1000000).
    #[serde(default)] pub stiff: f32,
    /// Kilograms a cubic metre. Usual: snow 400, sand 1600, mud 1700, soft 1000.
    #[serde(default)] pub weight: f32,
    /// Sand: angle at which it slides in degrees, usually 30. Mud: the push it takes to make it flow, pascals, usually 400.
    #[serde(default)] pub hold: f32,
    /// Sand: how strongly damp grains stick, pascals. Dry 0, sandcastle 1500, clay 8000.
    #[serde(default)] pub damp: f32,
    /// Snow: how much it hardens as it packs, usually 10. Wet snow 5, icy 15.
    #[serde(default)] pub pack: f32,
    /// A number the scene can tell this heap by.
    #[serde(default)] pub tag: u8,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Grains {
    pub low: V3, pub size: V3, pub cell: f32,
    pub heaps: Vec<Heap>,
    #[serde(default)] pub solids: Vec<Shape>,
    /// Pushes and pulls that are a choice, not physics: see `guide`.
    #[serde(default)] pub guides: Vec<crate::guide::Guide>,
    #[serde(default = "gravity")] pub gravity: V3,
    /// Particles in a cell: 8, or 27 for finer grains.
    #[serde(default = "eight")] pub fill: usize,
    /// Slip on the floor and the sides: 0 ice, 0.4 usual, 1 sticks.
    #[serde(default = "half")] pub friction: f32,
    /// Sides without a wall, as for liquids.
    #[serde(default)] pub open: Vec<String>,
    #[serde(default)] pub seed: u32,
}
fn gravity() -> V3 { [0.0, -9.81, 0.0] }
fn eight() -> usize { 8 }
fn half() -> f32 { 0.4 }

#[derive(Clone, Copy)]
struct Grain { at: V3, v: V3, c: M3, f: M3, /** Snow: how packed. Sand: volume owed. */ j: f32, heap: u16, id: u32 }

struct Stuff { kind: Kind, mu: f32, la: f32, mass: f32, vol: f32, hold: f32, pack: f32, /** Sand: the pull it stands before it parts, as a stretch. */ damp: f32 }

pub struct GrainSim { pub spec: Grains, d: Dim, grains: Vec<Grain>, stuff: Vec<Stuff>, open: [bool; 6], pub t: f32, pub steps: usize, dt: f32, born: u32, rnd: u32, first: Vec<u32>, wall: Vec<[f32; 4]>, moves: bool, bodies: Vec<Body>, /** Soft bodies: where each grain was at the start, for skins that go along. */ rest: Vec<V3> }

/// A mesh bound to the grains inside it: each point follows its nearest ones, with their stretch and turn.
struct Body { heap: usize, tag: u8, faces: Vec<u32>, hold: Vec<[(u32, f32, V3); 6]> }

const B: usize = 4;

impl GrainSim {
    pub fn new(mut spec: Grains) -> Result<Self, String> {
        if !(spec.cell > 0.0) || spec.size.iter().any(|s| !(*s > spec.cell * 6.0)) { return Err("grains need `size` of at least 6 cells each way, and a `cell` above 0".into()); }
        if spec.heaps.is_empty() { return Err("grains need at least one of `heaps`".into()); }
        for h in &mut spec.heaps { h.shape.prepare(spec.cell)?; if h.shape.bounds(0.0).is_none() { return Err("a heap needs a shape with an end: box, sphere, cylinder or mesh".into()); } }
        for s in &mut spec.solids { s.prepare(spec.cell)?; }
        for g in &mut spec.guides { g.prepare(spec.cell)?; }
        let mut open = [false; 6];
        for o in &spec.open { let k = ["x-", "x+", "y-", "y+", "z-", "z+"].iter().position(|s| s == o).ok_or(format!("`open` has \"{o}\"; use x-, x+, y-, y+, z-, z+"))?; open[k] = true; }
        // Two cells of rim: a particle reaches one and a half cells.
        let n: [usize; 3] = std::array::from_fn(|k| (spec.size[k] / spec.cell).round() as usize + 5);
        let d = Dim { x: n[0], y: n[1], z: n[2] };
        if d.len() > 200_000_000 { return Err(format!("{} million cells is more than this can hold; use a larger `cell`", d.len() / 1_000_000)); }
        let fill = spec.fill.clamp(1, 64);
        let mut fastest = 1.0f32;
        let stuff: Vec<Stuff> = spec.heaps.iter().map(|h| {
            let or = |v: f32, u: f32| if v > 0.0 { v } else { u };
            let (e, nu, rho, hold, pack) = match h.kind { Kind::Snow => (or(h.stiff, 1.4e5), 0.2, or(h.weight, 400.0), 0.0, or(h.pack, 10.0)), Kind::Sand => (or(h.stiff, 3.5e5), 0.3, or(h.weight, 1600.0), or(h.hold, 30.0), 0.0), Kind::Mud => (or(h.stiff, 5e4), 0.35, or(h.weight, 1700.0), or(h.hold, 400.0), 0.0), Kind::Soft => (or(h.stiff, 2e4), 0.42, or(h.weight, 1000.0), 0.0, 0.0) };
            let vol = (spec.cell / (fill as f32).cbrt()).powi(3);
            let (mu, la) = (e / (2.0 * (1.0 + nu)), e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)));
            fastest = fastest.max(((la + 2.0 * mu) / rho).sqrt() * if h.kind == Kind::Snow { 1.6 } else { 1.0 });
            // Sand: from the angle to how much shear a push can hold (Drucker and Prager).
            let hold = if h.kind == Kind::Sand { let s = hold.to_radians().sin(); (2.0f32 / 3.0).sqrt() * 2.0 * s / (3.0 - s) } else { hold };
            Stuff { kind: h.kind, mu, la, mass: rho * vol, vol, hold, pack, damp: h.damp / (3.0 * la + 2.0 * mu) }
        }).collect();
        let dt = (0.35 * spec.cell / fastest).min(1.0 / 400.0);
        let moves = spec.solids.iter().any(Shape::moves);
        let mut s = GrainSim { d, grains: vec![], stuff, open, t: 0.0, steps: 0, dt, born: 0, rnd: spec.seed.wrapping_mul(7919) + 1, first: vec![], wall: vec![], moves, bodies: vec![], rest: vec![], spec };
        s.walls();
        for k in 0..s.spec.heaps.len() { if s.spec.heaps[k].from <= 0.0 { s.pour(k); } }
        for k in 0..s.spec.heaps.len() { s.bind(k); }
        s.sort();
        Ok(s)
    }
    pub fn count(&self) -> usize { self.grains.len() }
    /// Grid units: the first cell of the space is number 2.
    fn units(&self, p: V3) -> V3 { std::array::from_fn(|k| (p[k] - self.spec.low[k]) / self.spec.cell + 2.0) }
    fn place(&self, g: V3) -> V3 { std::array::from_fn(|k| self.spec.low[k] + (g[k] - 2.0) * self.spec.cell) }

    /// At every grid point near a solid: how far it is and which way is out.
    fn walls(&mut self) {
        if self.spec.solids.is_empty() { return; }
        let d = self.d;
        let me = &*self;
        let mut w = vec![[1e9f32, 0.0, 0.0, 0.0]; d.len()];
        let c = self.spec.cell;
        par::chunks(&mut w, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let p = me.place([(i % d.x) as f32, (i / d.x) as f32, z as f32]); for s in &me.spec.solids { let e = s.distance(p, me.t); if e < v[0] { *v = [e, 0.0, 0.0, 0.0]; if e < 1.5 * c { let n = s.normal(p, me.t, 0.3 * c); *v = [e, n[0], n[1], n[2]]; } } } });
        self.wall = w;
    }

    fn pour(&mut self, k: usize) {
        let h = self.spec.heaps[k].clone();
        let fill = self.spec.fill.clamp(1, 64);
        let side = (fill as f32).cbrt().round().max(1.0);
        let step = self.spec.cell / side;
        let Some((lo, hi)) = h.shape.bounds(self.t) else { return };
        let a: [i32; 3] = std::array::from_fn(|j| ((lo[j] - self.spec.low[j]) / step).floor().max(0.0) as i32);
        let b: [i32; 3] = std::array::from_fn(|j| ((hi[j].min(self.spec.low[j] + self.spec.size[j]) - self.spec.low[j]) / step).ceil() as i32);
        let key = |p: V3| -> [i32; 3] { std::array::from_fn(|j| ((p[j] - self.spec.low[j]) / step) as i32) };
        let taken: std::collections::HashSet<[i32; 3]> = self.grains.iter().map(|g| key(g.at)).filter(|q| (0..3).all(|j| q[j] >= a[j] && q[j] < b[j])).collect();
        for z in a[2]..b[2] { for y in a[1]..b[1] { for x in a[0]..b[0] {
            if taken.contains(&[x, y, z]) { continue; }
            self.rnd = self.rnd.wrapping_add(3);
            // Soft bodies start even, or they would twitch; grains start shaken, or rows would show.
            let j = if h.kind == Kind::Soft { [0.5; 3] } else { [hash(self.rnd), hash(self.rnd + 1), hash(self.rnd + 2)].map(|v| 0.1 + 0.8 * v) };
            let p: V3 = [self.spec.low[0] + (x as f32 + j[0]) * step, self.spec.low[1] + (y as f32 + j[1]) * step, self.spec.low[2] + (z as f32 + j[2]) * step];
            if h.shape.distance(p, self.t) >= 0.0 || self.spec.solids.iter().any(|s| s.distance(p, self.t) < 0.0) { continue; }
            self.grains.push(Grain { at: p, v: h.velocity, c: [[0.0; 3]; 3], f: ONE, j: if h.kind == Kind::Snow { 1.0 } else { 0.0 }, heap: k as u16, id: self.born });
            self.rest.push(p);
            self.born += 1;
        } } }
    }

    fn bind(&mut self, k: usize) {
        let h = &self.spec.heaps[k];
        let crate::shapes::Form::Mesh { points, faces } = &h.shape.form else { return };
        if h.kind != Kind::Soft || h.from > 0.0 { return; }
        let mine: Vec<u32> = (0..self.grains.len() as u32).filter(|i| self.grains[*i as usize].heap == k as u16).collect();
        if mine.len() < 6 { return; }
        let reach = self.spec.cell * 1.5;
        let mut at = std::collections::HashMap::<[i32; 3], Vec<u32>>::new();
        let key = |p: V3| p.map(|v| (v / reach).floor() as i32);
        for i in &mine { at.entry(key(self.grains[*i as usize].at)).or_default().push(*i); }
        let hold = points.as_chunks::<3>().0.iter().map(|p| {
            let p = h.shape.to_world([p[0], p[1], p[2]], 0.0);
            let q = key(p);
            let mut near: Vec<(f32, u32)> = Vec::new();
            for r in 1..4 { near.clear(); for z in -r..=r { for y in -r..=r { for x in -r..=r { if let Some(l) = at.get(&[q[0] + x, q[1] + y, q[2] + z]) { near.extend(l.iter().map(|i| (len(sub(self.grains[*i as usize].at, p)), *i))); } } } } if near.len() >= 12 { break; } }
            if near.len() < 6 { near = mine.iter().map(|i| (len(sub(self.grains[*i as usize].at, p)), *i)).collect(); }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let far = near[5].0 * 1.05 + 1e-6;
            let all: f32 = near[..6].iter().map(|(d, _)| (1.0 - d / far).powi(2)).sum();
            std::array::from_fn(|j| { let (d, i) = near[j]; (self.grains[i as usize].id, (1.0 - d / far).powi(2) / all, sub(p, self.grains[i as usize].at)) })
        }).collect();
        self.bodies.push(Body { heap: k, tag: h.tag, faces: faces.clone(), hold });
    }

    /// By layers of blocks, then by cell, so the layers can be added up side by side.
    fn sort(&mut self) {
        let d = self.d;
        let me = &*self;
        let n = self.grains.len();
        let mut keys = vec![0u64; n];
        par::chunks(&mut keys, 16384, |k, o| for (j, v) in o.iter_mut().enumerate() { let i = k * 16384 + j; let g = me.units(me.grains[i].at).map(|x| x as usize); *v = ((d.at(g[0].min(d.x - 1), g[1].min(d.y - 1), g[2].min(d.z - 1)) as u64) << 32) | i as u64; });
        keys.sort_unstable();
        let old = std::mem::take(&mut self.grains);
        let mut out = Vec::with_capacity(n);
        let mut first = vec![0u32; d.z + 1];
        for k in &keys { out.push(old[(*k & 0xffff_ffff) as usize]); first[(*k >> 32) as usize / d.slab() + 1] += 1; }
        for z in 0..d.z { first[z + 1] += first[z]; }
        self.grains = out;
        self.first = first;
    }

    /// Stress of a grain, and what its stretch becomes when the stuff gives way.
    #[inline(always)]
    fn give(s: &Stuff, g: &mut Grain) -> M3 {
        match s.kind {
            Kind::Soft => {
                // Neo-Hooke: springs back from any stretch.
                let j = det(&g.f).max(0.05);
                let b = mm(&g.f, &tr(&g.f));
                let l = s.la * j.ln();
                std::array::from_fn(|r| std::array::from_fn(|c| s.mu * (b[r][c] - ONE[r][c]) + l * ONE[r][c]))
            }
            Kind::Snow => {
                let (u, e, v) = svd(&g.f);
                // Beyond these it breaks or packs for good.
                let k = e.map(|x| x.clamp(1.0 - 0.025, 1.0 + 0.0075));
                g.j = (g.j * (e[0] * e[1] * e[2]) / (k[0] * k[1] * k[2])).clamp(0.6, 20.0);
                let ud: M3 = std::array::from_fn(|r| std::array::from_fn(|c| u[r][c] * k[c]));
                g.f = mm(&ud, &tr(&v));
                let hard = (s.pack * (1.0 - g.j)).clamp(-5.0, 2.5).exp();
                let (mu, la) = (s.mu * hard, s.la * hard);
                let j = k[0] * k[1] * k[2];
                let d: V3 = std::array::from_fn(|i| 2.0 * mu * (k[i] - 1.0) * k[i] + la * (j - 1.0) * j);
                std::array::from_fn(|r| std::array::from_fn(|c| u[r][0] * d[0] * u[c][0] + u[r][1] * d[1] * u[c][1] + u[r][2] * d[2] * u[c][2]))
            }
            Kind::Sand | Kind::Mud => {
                let (u, e, v) = svd(&g.f);
                let mut l = e.map(|x| x.abs().max(0.05).ln());
                let sum = l[0] + l[1] + l[2];
                if s.kind == Kind::Sand {
                    // Damp grains hold on: the same rule, moved by the pull they can stand.
                    let t = sum + g.j - 3.0 * s.damp;
                    let dev = l.map(|x| x - sum / 3.0);
                    let n = len(dev);
                    if t >= 0.0 { g.j = t; l = [s.damp; 3]; } else {
                        // Pushed together it holds shear in measure of the push; more than that slides.
                        g.j = 0.0;
                        let over = n + (3.0 * s.la + 2.0 * s.mu) / (2.0 * s.mu) * t * s.hold;
                        if over > 0.0 && n > 1e-9 { for k in 0..3 { l[k] = s.damp + t / 3.0 + dev[k] * (1.0 - over / n); } } else { for k in 0..3 { l[k] = s.damp + t / 3.0 + dev[k]; } }
                    }
                } else {
                    let dev = l.map(|x| x - sum / 3.0);
                    let n = len(dev);
                    let most = s.hold / (2.0 * s.mu);
                    // Mud keeps its volume, holds a small shear, then flows. Pulled apart it lets go.
                    let vol = sum.min(0.002);
                    let k = if n > most { most / n } else { 1.0 };
                    for i in 0..3 { l[i] = vol / 3.0 + dev[i] * k; }
                }
                let k = l.map(f32::exp);
                let ud: M3 = std::array::from_fn(|r| std::array::from_fn(|c| u[r][c] * k[c]));
                g.f = mm(&ud, &tr(&v));
                let sum = l[0] + l[1] + l[2];
                let d: V3 = std::array::from_fn(|i| 2.0 * s.mu * l[i] + s.la * sum);
                std::array::from_fn(|r| std::array::from_fn(|c| u[r][0] * d[0] * u[c][0] + u[r][1] * d[1] * u[c][1] + u[r][2] * d[2] * u[c][2]))
            }
        }
    }

    fn step(&mut self, dt: f32) {
        self.steps += 1;
        for k in 0..self.spec.heaps.len() { let h = &self.spec.heaps[k]; if h.to > h.from && self.t >= h.from && self.t < h.to && (self.steps.is_multiple_of(8) || h.from > self.t - dt) { self.pour(k); } }
        if self.moves { self.walls(); }
        if self.steps % 4 == 1 || self.first.last().copied().unwrap_or(0) as usize != self.grains.len() { self.sort(); }
        let (d, c, slab) = (self.d, self.spec.cell, self.d.slab());
        let inv = 1.0 / c;
        let low = self.spec.low;
        let n = self.grains.len();
        // Layers in blocks; grains may have moved a little since the sort, so a block's rim is wide enough.
        let blocks = d.z.div_ceil(B);
        let starts: Vec<usize> = (0..=blocks).map(|b| self.first[(b * B).min(d.z)] as usize).collect();
        let (stuff, first) = (&self.stuff, &starts);
        let mut parts: Vec<std::sync::Mutex<&mut [Grain]>> = Vec::with_capacity(blocks);
        let mut rest: &mut [Grain] = &mut self.grains;
        for b in 0..blocks { let (a, r) = rest.split_at_mut(first[b + 1] - first[b]); parts.push(std::sync::Mutex::new(a)); rest = r; }
        let weights = |x: f32| -> (usize, V3, f32) { let i = (x - 0.5).max(0.0) as usize; let f = x - i as f32; (i, [0.5 * (1.5 - f) * (1.5 - f), 0.75 - (f - 1.0) * (f - 1.0), 0.5 * (f - 0.5) * (f - 0.5)], f) };
        const RIM: usize = 2;
        let sums: Vec<Vec<[f32; 4]>> = par::map(blocks, |b| {
            let mut g = parts[b].lock().expect("block");
            if g.is_empty() { return Vec::new(); }
            let base = b * B;
            let mut acc = vec![[0.0f32; 4]; (B + 2 * RIM + 2) * slab];
            for p in g.iter_mut() {
                let s = &stuff[p.heap as usize];
                let t = Self::give(s, p);
                let u: V3 = std::array::from_fn(|k| ((p.at[k] - low[k]) * inv + 2.0).clamp(1.0, [d.x, d.y, d.z][k] as f32 - 2.001));
                let (w0, w1, w2) = (weights(u[0]), weights(u[1]), weights(u[2]));
                let k = -dt * s.vol * 4.0 * inv * inv;
                let a: M3 = std::array::from_fn(|r| std::array::from_fn(|q| t[r][q] * k + s.mass * p.c[r][q]));
                for z in 0..3 { for y in 0..3 { let wyz = w2.1[z] * w1.1[y]; let row = ((w2.0 + z + RIM).saturating_sub(base).min(B + 2 * RIM + 1) * d.y + w1.0 + y) * d.x + w0.0; for x in 0..3 {
                    let w = wyz * w0.1[x];
                    let e = [(x as f32 - w0.2) * c, (y as f32 - w1.2) * c, (z as f32 - w2.2) * c];
                    let m = mv(&a, e);
                    let o = &mut acc[row + x];
                    o[0] += w * (s.mass * p.v[0] + m[0]); o[1] += w * (s.mass * p.v[1] + m[1]); o[2] += w * (s.mass * p.v[2] + m[2]); o[3] += w * s.mass;
                } } }
            }
            acc
        });
        // The grid: speeds, weight, walls.
        let mut grid = vec![[0.0f32; 4]; d.len()];
        let (wall, spec, open, time, moves) = (&self.wall, &self.spec, self.open, self.t, self.moves);
        let far = [d.x, d.y, d.z];
        par::chunks(&mut grid, slab, |z, o| {
            let b = z / B;
            let mut any = false;
            for k in b.saturating_sub(1)..=(b + 1).min(blocks - 1) { if sums[k].is_empty() { continue; } let at = z as isize + RIM as isize - (k * B) as isize; if (0..(B + 2 * RIM + 2) as isize).contains(&at) { any = true; for (e, s) in o.iter_mut().zip(&sums[k][at as usize * slab..(at as usize + 1) * slab]) { for j in 0..4 { e[j] += s[j]; } } } }
            if !any { return; }
            for (i, e) in o.iter_mut().enumerate() {
                if e[3] <= 0.0 { continue; }
                let mut v: V3 = std::array::from_fn(|k| e[k] / e[3] + spec.gravity[k] * dt);
                if !spec.guides.is_empty() { v = crate::guide::steer(&spec.guides, [low[0] + ((i % d.x) as f32 - 2.0) * c, low[1] + ((i / d.x) as f32 - 2.0) * c, low[2] + (z as f32 - 2.0) * c], v, time, dt, c); }
                if !wall.is_empty() {
                    let w = wall[z * slab + i];
                    if w[0] < -0.15 * c {
                        let n = [w[1], w[2], w[3]];
                        let p: V3 = [low[0] + ((i % d.x) as f32 - 2.0) * c, low[1] + ((i / d.x) as f32 - 2.0) * c, low[2] + (z as f32 - 2.0) * c];
                        let (own, slip) = spec.solids.iter().map(|s| (s.distance(p, time), s)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(([0.0; 3], 0.5), |(_, s)| (if moves { s.velocity(p, time) } else { [0.0; 3] }, s.friction));
                        let r = sub(v, own);
                        let into = dot(r, n);
                        if into < 0.0 { let along = sub(r, mul(n, into)); let l = len(along); let k = if slip >= 1.0 { 0.0 } else { (1.0 + slip * into / l.max(1e-9)).max(0.0) }; v = add(own, mul(along, k)); }
                    }
                }
                let q = [i % d.x, i / d.x, z];
                for k in 0..3 { for s in 0..2 { let hit = if s == 0 { q[k] < 2 } else { q[k] + 3 > far[k] }; if hit && !open[k * 2 + s] && (if s == 0 { v[k] < 0.0 } else { v[k] > 0.0 }) { let push = v[k].abs(); v[k] = 0.0; let l = len(v); let f = if spec.friction >= 1.0 { 0.0 } else { (1.0 - spec.friction * push / l.max(1e-9)).max(0.0) }; v = mul(v, f); } } }
                *e = [v[0], v[1], v[2], e[3]];
            }
        });
        // Back to the grains, which move along and stretch as the grid does.
        let grid = &grid;
        par::run(blocks, |b| {
            let mut g = parts[b].lock().expect("block");
            for p in g.iter_mut() {
                let u: V3 = std::array::from_fn(|k| ((p.at[k] - low[k]) * inv + 2.0).clamp(1.0, far[k] as f32 - 2.001));
                let (w0, w1, w2) = (weights(u[0]), weights(u[1]), weights(u[2]));
                let (mut v, mut m) = ([0.0f32; 3], [[0.0f32; 3]; 3]);
                for z in 0..3 { for y in 0..3 { let wyz = w2.1[z] * w1.1[y]; let row = d.at(w0.0, w1.0 + y, w2.0 + z); for x in 0..3 {
                    let w = wyz * w0.1[x];
                    let q = grid[row + x];
                    let e = [x as f32 - w0.2, y as f32 - w1.2, z as f32 - w2.2];
                    for r in 0..3 { v[r] += w * q[r]; for k in 0..3 { m[r][k] += w * q[r] * e[k]; } }
                } } }
                for r in &mut m { *r = mul(*r, 4.0 * inv); }
                p.v = v; p.c = m;
                p.at = add(p.at, mul(v, dt));
                let g: M3 = std::array::from_fn(|r| std::array::from_fn(|k| ONE[r][k] + dt * m[r][k]));
                p.f = mm(&g, &p.f);
            }
        });
        drop(parts);
        let _ = n;
        // What left through an open side is gone.
        if self.open.iter().any(|o| *o) { let top = add(low, self.spec.size); let was = self.grains.len(); self.grains.retain(|p| (0..3).all(|k| p.at[k] > low[k] - c && p.at[k] < top[k] + c)); if self.grains.len() != was { self.first.clear(); } }
        self.t += dt;
    }

    pub fn advance(&mut self, to: f32) {
        while self.t < to - 1e-7 {
            let fast = if self.steps.is_multiple_of(16) { let v = self.grains.iter().map(|p| dot(p.v, p.v)).fold(0.0f32, f32::max).sqrt(); self.dt = self.dt.min(0.4 * self.spec.cell / v.max(1e-3)); v } else { 0.0 };
            let _ = fast;
            let left = to - self.t;
            let dt = if left < self.dt { left } else if left < 2.0 * self.dt { left * 0.5 } else { self.dt };
            self.step(dt);
        }
        self.t = to;
    }
    pub fn points(&self) -> Vec<V3> { self.grains.iter().map(|g| g.at).collect() }
}

impl GrainSim {
    /// Grains with full cells all around them: nobody can see them, so they are not stored.
    fn buried(&self) -> Vec<bool> {
        let d = self.d;
        let mut full = vec![0u8; d.len()];
        let cell = |p: V3| { let g = self.units(p).map(|x| x.max(0.0) as usize); [g[0].min(d.x - 1), g[1].min(d.y - 1), g[2].min(d.z - 1)] };
        let some = (self.spec.fill / 4).max(1) as u8;
        for g in &self.grains { let c = cell(g.at); let i = d.at(c[0], c[1], c[2]); full[i] = full[i].saturating_add(1); }
        // Under the floor and behind the sides counts as full.
        let is = |x: isize, y: isize, z: isize| -> bool { let lim = [d.x, d.y, d.z]; let c = [x, y, z]; if (0..3).any(|k| (c[k] < 2 && !self.open[k * 2]) || (c[k] + 3 > lim[k] as isize && !self.open[k * 2 + 1])) { return true; } if (0..3).any(|k| c[k] < 0 || c[k] >= lim[k] as isize) { return false; } full[d.at(x as usize, y as usize, z as usize)] >= some };
        let mut out = vec![false; self.grains.len()];
        par::chunks(&mut out, 4096, |k, o| for (j, v) in o.iter_mut().enumerate() { let c = cell(self.grains[k * 4096 + j].at).map(|x| x as isize); *v = (-2..=2).all(|z: isize| (-2..=2).all(|y: isize| (-2..=2).all(|x: isize| x.abs() + y.abs() + z.abs() > 3 || is(c[0] + x, c[1] + y, c[2] + z)))); });
        out
    }
}

impl crate::Sim for GrainSim {
    fn advance(&mut self, to: f32) { GrainSim::advance(self, to); }
    fn frame(&self) -> crate::cache::Frame {
        let mut f = crate::cache::Frame::default();
        // By number, so grain i is the same grain in every frame.
        let mut order: Vec<u32> = { let deep = self.buried(); (0..self.grains.len() as u32).filter(|i| !deep[*i as usize]).collect() };
        order.sort_unstable_by_key(|i| self.grains[*i as usize].id);
        let g = |i: &u32| &self.grains[*i as usize];
        f.points("grain.points", &order.iter().map(|i| g(i).at).collect::<Vec<_>>());
        f.points("grain.velocity", &order.iter().map(|i| g(i).v).collect::<Vec<_>>());
        f.numbers("grain.id", 1, &order.iter().map(|i| g(i).id).collect::<Vec<_>>());
        // Which heap, and for snow how packed it is: loose snow is brighter.
        f.coarse("grain.look", 2, &order.iter().flat_map(|i| [f32::from(self.spec.heaps[g(i).heap as usize].tag) / 255.0, (g(i).j / 2.0).clamp(0.0, 1.0)]).collect::<Vec<_>>(), 1.0);
        f.facts.insert("stored".into(), order.len().into());
        f.facts.insert("spacing".into(), (self.spec.cell / (self.spec.fill.clamp(1, 64) as f32).cbrt()).into());
        // Meshes that were given a soft inside, bent as it is.
        let mut slot = vec![u32::MAX; self.born as usize];
        for (i, g) in self.grains.iter().enumerate() { slot[g.id as usize] = i as u32; }
        for (n, b) in self.bodies.iter().enumerate() {
            let p: Vec<V3> = b.hold.iter().map(|h| h.iter().fold([0.0; 3], |a, (id, w, r)| { let i = slot[*id as usize]; if i == u32::MAX { return a; } let g = &self.grains[i as usize]; add(a, mul(add(g.at, mv(&g.f, *r)), *w)) })).collect();
            let v: Vec<V3> = b.hold.iter().map(|h| h.iter().fold([0.0; 3], |a, (id, w, _)| { let i = slot[*id as usize]; if i == u32::MAX { a } else { add(a, mul(self.grains[i as usize].v, *w)) } })).collect();
            f.points(&format!("body{n}.points"), &p);
            f.points(&format!("body{n}.velocity"), &v);
            f.numbers(&format!("body{n}.faces"), 3, &b.faces);
            f.facts.insert(format!("body{n}.tag"), b.tag.into());
        }
        // Soft bodies and wet stuff also as a skin.
        for (k, name) in [(Kind::Soft, "soft"), (Kind::Mud, "mud"), (Kind::Snow, "snow")] {
            let p: Vec<V3> = self.grains.iter().filter(|g| self.stuff[g.heap as usize].kind == k && !self.bodies.iter().any(|b| b.heap == g.heap as usize)).map(|g| g.at).collect();
            if p.is_empty() { continue; }
            let space = self.spec.cell / (self.spec.fill.clamp(1, 64) as f32).cbrt();
            let step = space * if k == Kind::Snow { 0.9 } else { 1.0 };
            let (lo, hi) = p.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), v| (std::array::from_fn(|k| a[k].min(v[k])), std::array::from_fn(|k| b[k].max(v[k]))));
            let low: V3 = std::array::from_fn(|k| self.spec.low[k] + (((lo[k] - self.spec.low[k]) / step).floor() - 6.0) * step);
            let deep = vec![false; p.len()];
            let (mut field, _) = crate::surface::skin(&p, &deep, low, std::array::from_fn(|k| hi[k] + 6.0 * step), step, space);
            if k != Kind::Snow { for _ in 0..2 { field.soften(); } }
            field.calm = if k == Kind::Snow { 0 } else { 3 };
            let m = field.mesh();
            f.points(&format!("{name}.points"), &m.points);
            f.unit(&format!("{name}.normals"), 3, m.normals.as_flattened());
            f.fine(&format!("{name}.depth"), 1, &m.depth);
            f.numbers(&format!("{name}.faces"), 3, &m.faces);
        }
        f.facts.insert("grains".into(), self.grains.len().into());
        f
    }
    fn size(&self) -> serde_json::Value { serde_json::json!({"cells": [self.d.x, self.d.y, self.d.z], "grains": self.grains.len(), "step": self.dt, "steps": self.steps}) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sim(j: &str) -> GrainSim { GrainSim::new(serde_json::from_str(j).unwrap()).unwrap() }

    #[test]
    fn a_stretch_comes_apart_and_goes_together_again() {
        for s in 0..200u32 {
            let f: M3 = std::array::from_fn(|i| std::array::from_fn(|j| hash(s * 9 + (i * 3 + j) as u32) * 2.0 - 1.0));
            let (u, e, v) = svd(&f);
            let ud: M3 = std::array::from_fn(|r| std::array::from_fn(|c| u[r][c] * e[c]));
            let g = mm(&ud, &tr(&v));
            for i in 0..3 { for j in 0..3 { assert!((g[i][j] - f[i][j]).abs() < 2e-4, "{f:?} {g:?}"); } }
            assert!((det(&u) - 1.0).abs() < 1e-3 && (det(&v) - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn sand_heaps_at_its_angle_of_rest() {
        // A column of dry sand falls and spreads. Lube et al. 2004 measured, for a column as high as its radius,
        // a heap 2.24 radii wide. The coarse grid of this test comes within a quarter of it; cells of a tenth of the
        // radius, as in a shot, within 12 percent.
        let mut s = sim(r#"{"low":[-0.5,0,-0.5],"size":[1,0.4,1],"cell":0.02,"heaps":[{"kind":"sand","shape":{"form":{"cylinder":{"r":0.12,"half":0.06}},"at":[0,0.06,0]}}]}"#);
        s.advance(1.2);
        let mut r: Vec<f32> = s.points().iter().map(|p| p[0].hypot(p[2])).collect();
        r.sort_by(f32::total_cmp);
        let wide = r[r.len() * 998 / 1000] / 0.12;
        let v = s.grains.iter().map(|g| len(g.v)).sum::<f32>() / s.count() as f32;
        println!("sand: {} grains, {} steps, ends {wide:.2} radii wide, still moving {v:.3} m/s", s.count(), s.steps);
        assert!(wide > 1.7 && wide < 2.6 && v < 0.03);
    }

    #[test]
    fn damp_sand_stands_where_dry_sand_slumps() {
        let high = |damp: f32| { let mut s = sim(&format!(r#"{{"low":[-0.2,0,-0.2],"size":[0.4,0.4,0.4],"cell":0.0125,"heaps":[{{"kind":"sand","stiff":100000,"damp":{damp},"shape":{{"form":{{"cylinder":{{"r":0.04,"half":0.08}}}},"at":[0,0.08,0]}}}}]}}"#)); s.advance(0.6); s.points().iter().map(|p| p[1]).fold(0.0, f32::max) };
        let (dry, damp) = (high(0.0), high(2500.0));
        println!("a tower of 16 cm: dry {:.1} cm, damp {:.1} cm", dry * 100.0, damp * 100.0);
        assert!(dry < 0.11 && damp > 0.145);
    }

    #[test]
    fn soft_things_spring_back_and_snow_stays_dented() {
        let run = |kind: &str| { let mut s = sim(&format!(r#"{{"low":[-0.3,0,-0.3],"size":[0.6,0.6,0.6],"cell":0.025,"heaps":[{{"kind":"{kind}","stiff":{},"shape":{{"form":{{"box":{{"half":[0.1,0.1,0.1]}}}},"at":[0,0.22,0]}},"velocity":[0,-2,0]}}]}}"#, if kind == "soft" { 80000 } else { 0 })); let high = |s: &GrainSim| { let p = s.points(); p.iter().map(|q| q[1]).fold(0.0, f32::max) - p.iter().map(|q| q[1]).fold(9.0, f32::min) }; let a = high(&s); s.advance(1.5); high(&s) / a };
        let (soft, snow) = (run("soft"), run("snow"));
        println!("height left: soft {soft:.2}, snow {snow:.2}");
        assert!(soft > 0.9 && soft < 1.08 && snow < 0.9);
    }

    #[test]
    fn a_mesh_goes_along_with_what_is_inside_it() {
        // A cube of 8 points falls, lands and comes to rest: its corners must end as a cube of the same size.
        let mut s = sim(r#"{"low":[-0.3,0,-0.3],"size":[0.6,0.6,0.6],"cell":0.025,"heaps":[{"kind":"soft","stiff":60000,"shape":{"form":{"mesh":{"points":[-0.1,-0.1,-0.1,0.1,-0.1,-0.1,0.1,0.1,-0.1,-0.1,0.1,-0.1,-0.1,-0.1,0.1,0.1,-0.1,0.1,0.1,0.1,0.1,-0.1,0.1,0.1],"faces":[0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,1,2,6,1,6,5,2,3,7,2,7,6,3,0,4,3,4,7]}},"at":[0,0.2,0]}}]}"#);
        s.advance(1.5);
        let f = crate::Sim::frame(&s);
        let b = f.blocks.iter().find(|b| b.name == "body0.points").unwrap();
        let (w, h) = (b.high[0] - b.low[0], b.high[1] - b.low[1]);
        println!("cube after landing: {w:.3} wide, {h:.3} high, lowest {:.3}", b.low[1]);
        assert!((w - 0.2).abs() < 0.02 && (h - 0.2).abs() < 0.02 && b.low[1].abs() < 0.02);
    }

    #[test]
    fn the_same_every_time() {
        let run = || { let mut s = sim(r#"{"low":[-0.3,0,-0.3],"size":[0.6,0.6,0.6],"cell":0.03,"heaps":[{"kind":"sand","shape":{"form":{"sphere":{"r":0.1}},"at":[0,0.3,0]}},{"kind":"mud","shape":{"form":{"box":{"half":[0.1,0.05,0.1]}},"at":[0,0.08,0]}}],"solids":[{"form":{"sphere":{"r":0.05}},"at":[0.1,0.05,0]}]}"#); s.advance(0.4); s.points() };
        let (a, b) = (run(), run());
        let mut s = sim(r#"{"low":[-0.3,0,-0.3],"size":[0.6,0.6,0.6],"cell":0.03,"heaps":[{"kind":"sand","shape":{"form":{"box":{"half":[0.3,0.15,0.3]}},"at":[0,0.15,0]}}]}"#);
        s.advance(0.01);
        let kept = crate::Sim::frame(&s).facts["stored"].as_u64().unwrap() as f64 / s.count() as f64;
        println!("of a full box {:.0} percent can be seen from above", kept * 100.0);
        assert!(kept > 0.1 && kept < 0.45);
        assert!(a == b && a.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }
}
