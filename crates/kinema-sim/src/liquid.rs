//! Liquids. Particles carry the liquid and its motion; a grid makes it incompressible (FLIP and APIC, after
//! Zhu and Bridson 2005 and Jiang et al. 2015), with the surface placed between grid cells (ghost fluid,
//! Enright et al. 2003). Air caught in waves and crests leaves spray, foam and bubbles (Ihmsen et al. 2012).

use crate::grid::{Dim, Pressure, AIR, WALL, WET};
use crate::par;
use crate::shapes::{add, dot, len, mul, sub, Shape, V3};
use crate::surface::{skin, Mesh};
use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Pour { pub shape: Shape, #[serde(default)] pub velocity: V3, #[serde(default)] pub from: f32, #[serde(default = "never")] pub to: f32 }
fn never() -> f32 { 1e9 }
fn one() -> f32 { 1.0 }
fn gravity() -> V3 { [0.0, -9.81, 0.0] }

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Liquid {
    /// Lowest corner and size of the space, metres, and the width of a grid cell.
    pub low: V3, pub size: V3, pub cell: f32,
    /// Liquid at the start, with its motion.
    #[serde(default)] pub fill: Vec<Pour>,
    /// Taps: they keep adding liquid while they are on.
    #[serde(default)] pub taps: Vec<Pour>,
    #[serde(default)] pub solids: Vec<Shape>,
    /// Pushes and pulls that are a choice, not physics: see `guide`.
    #[serde(default)] pub guides: Vec<crate::guide::Guide>,
    #[serde(default = "gravity")] pub gravity: V3,
    /// Thickness in square metres per second: water 0.000001, oil 0.0001, honey 0.005, batter 0.02.
    #[serde(default)] pub viscosity: f32,
    /// Sides without a wall, where liquid leaves: any of "x-", "x+", "y-", "y+", "z-", "z+".
    #[serde(default)] pub open: Vec<String>,
    /// Foam, spray and bubbles: 0 none, 1 usual, 2 twice as much.
    #[serde(default = "one")] pub foam: f32,
    /// Splash, 0 calm to 1 lively.
    #[serde(default = "lively")] pub splash: f32,
    #[serde(default)] pub seed: u32,
    /// Finer skin: grid of the surface in cells, 0.5 is twice as fine as the liquid.
    #[serde(default = "half")] pub skin: f32,
    /// Passes that smooth the skin: more takes out ripples smaller than a cell, less keeps every drop's mark.
    #[serde(default = "three")] pub calm: usize,
    /// How far the skin reaches into walls, in cells, so no gap shows: 0 for walls that are not drawn.
    #[serde(default = "quarter")] pub seat: f32,
    /// A floor that gets wet: height of the floor, and the seconds it takes to dry.
    #[serde(default)] pub damp: Option<Damp>,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Damp { pub at: f32, #[serde(default = "minute")] pub dry: f32 }
fn minute() -> f32 { 60.0 }
fn lively() -> f32 { 0.92 }
fn half() -> f32 { 0.5 }
fn quarter() -> f32 { 0.25 }
fn three() -> usize { 3 }

/// A bit of foam: where, how it moves, how long it lives, and whether it flies, floats or rises.
#[derive(Clone, Copy, Debug)]
pub struct Fleck { pub at: V3, pub v: V3, pub life: f32, pub kind: u8 }
pub const SPRAY: u8 = 0;
pub const FOAM: u8 = 1;
pub const BUBBLE: u8 = 2;

#[derive(Clone, Copy)]
struct Drop { at: V3, v: V3, c: [V3; 3], /** Stays the same for life, so what is drawn for it does too. */ id: u32 }

/// One part of the motion, kept in the middle of the cells' faces.
#[derive(Clone)]
pub(crate) struct Faces { pub d: Dim, pub v: Vec<f32>, pub ok: Vec<u8>, pub off: V3 }

pub struct LiquidSim {
    pub spec: Liquid, d: Dim, drops: Vec<Drop>, first: Vec<u32>, faces: [Faces; 3], old: [Vec<f32>; 3], kind: Vec<u8>, phi: Vec<f32>, press: Pressure, q: Vec<f32>, wall: Vec<f32>, wall_t: f32, moving: bool,
    pub t: f32, pub flecks: Vec<Fleck>, rnd: u32, born: u32, open: [bool; 6], wet: Vec<f32>, pub steps: usize,
    /// Seconds spent in each part of a step.
    pub clock: [f64; 8],
}

pub(crate) fn hash(mut n: u32) -> f32 { n = (n ^ 61) ^ (n >> 16); n = n.wrapping_mul(9); n ^= n >> 4; n = n.wrapping_mul(0x27d4_eb2d); (n ^ (n >> 15)) as f32 / u32::MAX as f32 }

impl Faces {
    pub(crate) fn new(d: Dim, axis: usize) -> Self {
        let mut f = d;
        match axis { 0 => f.x += 1, 1 => f.y += 1, _ => f.z += 1 }
        let off = std::array::from_fn(|k| if k == axis { 0.0 } else { 0.5 });
        Faces { d: f, v: vec![0.0; f.len()], ok: vec![0; f.len()], off }
    }
    /// The eight faces around a place in grid units, and how much each counts.
    #[inline(always)]
    pub(crate) fn spot(&self, g: V3) -> ([usize; 3], V3) {
        let m = [self.d.x, self.d.y, self.d.z];
        let q: V3 = std::array::from_fn(|k| (g[k] - self.off[k]).clamp(0.0, m[k] as f32 - 1.0001));
        let i = q.map(|v| v as usize);
        (i, std::array::from_fn(|k| q[k] - i[k] as f32))
    }
    #[inline(always)]
    pub(crate) fn read(&self, v: &[f32], g: V3) -> f32 {
        let (i, f) = self.spot(g);
        let a = self.d.at(i[0], i[1], i[2]);
        let (y, z) = (self.d.x, self.d.slab());
        let l = |p: usize| v[p] + (v[p + 1] - v[p]) * f[0];
        let (p, q) = (l(a) + (l(a + y) - l(a)) * f[1], l(a + z) + (l(a + y + z) - l(a + z)) * f[1]);
        p + (q - p) * f[2]
    }
    /// Value now, its slope, and the value before.
    #[inline(always)]
    fn slope(&self, old: &[f32], g: V3) -> (f32, V3, f32) {
        let (i, f) = self.spot(g);
        let a = self.d.at(i[0], i[1], i[2]);
        let (y, z) = (self.d.x, self.d.slab());
        let at = [a, a + y, a + z, a + y + z];
        let c = |v: &[f32]| -> [[f32; 2]; 4] { at.map(|p| [v[p], v[p + 1]]) };
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let v = c(&self.v);
        let x = v.map(|p| mix(p[0], p[1], f[0]));
        let dx = v.map(|p| p[1] - p[0]);
        let (lo, hi) = (mix(x[0], x[1], f[1]), mix(x[2], x[3], f[1]));
        let o = c(old).map(|p| mix(p[0], p[1], f[0]));
        (mix(lo, hi, f[2]), [mix(mix(dx[0], dx[1], f[1]), mix(dx[2], dx[3], f[1]), f[2]), mix(x[1] - x[0], x[3] - x[2], f[2]), hi - lo], mix(mix(o[0], o[1], f[1]), mix(o[2], o[3], f[1]), f[2]))
    }
}

const BLOCK: usize = 6;

impl LiquidSim {
    pub fn new(mut spec: Liquid) -> Result<Self, String> {
        if !(spec.cell > 0.0) || spec.size.iter().any(|s| !(*s > spec.cell * 4.0)) { return Err("a liquid needs `size` of at least 4 cells each way, and a `cell` above 0".into()); }
        for s in spec.fill.iter_mut().chain(&mut spec.taps) { s.shape.prepare(spec.cell)?; }
        for s in &mut spec.solids { s.prepare(spec.cell)?; }
        for g in &mut spec.guides { g.prepare(spec.cell)?; }
        let n: [usize; 3] = std::array::from_fn(|k| (spec.size[k] / spec.cell).round() as usize);
        let d = Dim { x: n[0], y: n[1], z: n[2] };
        if d.len() > 120_000_000 { return Err(format!("{} million cells is more than this can hold; use a larger `cell`", d.len() / 1_000_000)); }
        let mut open = [false; 6];
        for o in &spec.open { let k = ["x-", "x+", "y-", "y+", "z-", "z+"].iter().position(|s| s == o).ok_or(format!("`open` has \"{o}\"; use x-, x+, y-, y+, z-, z+"))?; open[k] = true; }
        let moving = spec.solids.iter().any(Shape::moves);
        let mut s = LiquidSim { d, drops: Vec::new(), first: vec![0; d.len() + 1], faces: [0, 1, 2].map(|a| Faces::new(d, a)), old: [vec![], vec![], vec![]], kind: vec![AIR; d.len()], phi: vec![0.0; d.len()], press: Pressure::new(d), q: vec![0.0; d.len()], wall: vec![1e9; d.len()], wall_t: -1.0, moving, t: 0.0, flecks: Vec::new(), rnd: spec.seed.wrapping_mul(7919) + 1, open, wet: if spec.damp.is_some() { vec![0.0; d.x * d.z] } else { vec![] }, spec, born: 0, steps: 0, clock: [0.0; 8] };
        s.walls();
        for p in s.spec.fill.clone() { s.pour(&p); }
        s.sort();
        Ok(s)
    }
    pub fn count(&self) -> usize { self.drops.len() }
    pub fn points(&self) -> Vec<V3> { self.drops.iter().map(|d| d.at).collect() }
    fn world(&self, x: f32, y: f32, z: f32) -> V3 { let c = self.spec.cell; [self.spec.low[0] + x * c, self.spec.low[1] + y * c, self.spec.low[2] + z * c] }
    fn units(&self, p: V3) -> V3 { std::array::from_fn(|k| (p[k] - self.spec.low[k]) / self.spec.cell) }
    fn solid(&self, p: V3, t: f32) -> f32 { self.spec.solids.iter().map(|s| s.distance(p, t)).fold(1e9, f32::min) }

    /// Distance to the nearest solid at every cell's centre. Only done again when something moves.
    fn walls(&mut self) {
        if self.wall_t == self.t || (self.wall_t >= 0.0 && !self.moving) || self.spec.solids.is_empty() { self.wall_t = self.t; return; }
        let mut w = std::mem::take(&mut self.wall);
        let d = self.d;
        par::chunks(&mut w, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { *v = self.solid(self.world((i % d.x) as f32 + 0.5, (i / d.x) as f32 + 0.5, z as f32 + 0.5), self.t); });
        self.wall = w;
        self.wall_t = self.t;
    }

    /// Eight drops to a cell, each in its own corner, wherever the shape is and no liquid is yet.
    fn pour(&mut self, p: &Pour) {
        let c = self.spec.cell;
        let (lo, hi) = p.shape.bounds(self.t).unwrap_or((self.spec.low, add(self.spec.low, self.spec.size)));
        let n = [self.d.x, self.d.y, self.d.z];
        let a: [usize; 3] = std::array::from_fn(|k| ((lo[k] - self.spec.low[k]) / c * 2.0).floor().clamp(0.0, n[k] as f32 * 2.0) as usize);
        let b: [usize; 3] = std::array::from_fn(|k| ((hi[k] - self.spec.low[k]) / c * 2.0).ceil().clamp(0.0, n[k] as f32 * 2.0) as usize);
        let mut taken = std::collections::HashSet::new();
        for d in &self.drops { let g = self.units(d.at); let q = g.map(|v| (v * 2.0) as i32); if (0..3).all(|k| q[k] >= a[k] as i32 && q[k] < b[k] as i32) { taken.insert(q); } }
        for z in a[2]..b[2] { for y in a[1]..b[1] { for x in a[0]..b[0] {
            if taken.contains(&[x as i32, y as i32, z as i32]) { continue; }
            self.rnd = self.rnd.wrapping_add(3);
            let j = [hash(self.rnd), hash(self.rnd + 1), hash(self.rnd + 2)];
            let at = self.world((x as f32 + 0.2 + 0.6 * j[0]) * 0.5, (y as f32 + 0.2 + 0.6 * j[1]) * 0.5, (z as f32 + 0.2 + 0.6 * j[2]) * 0.5);
            if p.shape.distance(at, self.t) < 0.0 && self.solid(at, self.t) > 0.0 { self.born += 1; self.drops.push(Drop { at, v: p.velocity, c: [[0.0; 3]; 3], id: self.born }); }
        } } }
    }

    fn cell_of(&self, p: V3) -> usize { let g = self.units(p); self.d.at((g[0].max(0.0) as usize).min(self.d.x - 1), (g[1].max(0.0) as usize).min(self.d.y - 1), (g[2].max(0.0) as usize).min(self.d.z - 1)) }
    /// Drops in the order of their cells: neighbours in space are neighbours in memory.
    fn sort(&mut self) {
        const PART: usize = 32768;
        let (d, slab, n) = (self.d, self.d.slab(), self.drops.len());
        let none = Drop { at: [0.0; 3], v: [0.0; 3], c: [[0.0; 3]; 3], id: 0 };
        // First into layers: every part counts its own, so the parts can move their drops side by side.
        let me = &*self;
        let parts: Vec<(Vec<u32>, Vec<u32>)> = par::map(n.div_ceil(PART), |k| { let mut h = vec![0u32; d.z]; let c: Vec<u32> = me.drops[k * PART..((k + 1) * PART).min(n)].iter().map(|p| { let c = me.cell_of(p.at); h[c / slab] += 1; c as u32 }).collect(); (c, h) });
        let mut start = vec![0u32; d.z + 1];
        for (_, h) in &parts { for (s, c) in start[1..].iter_mut().zip(h) { *s += c; } }
        for z in 0..d.z { start[z + 1] += start[z]; }
        let mut at: Vec<Vec<u32>> = Vec::with_capacity(parts.len());
        let mut run = start[..d.z].to_vec();
        for (_, h) in &parts { at.push(run.clone()); for (r, c) in run.iter_mut().zip(h) { *r += c; } }
        let mut mid = vec![(0u32, 0u32); n];
        let out = crate::grid::SharedSlice(mid.as_mut_ptr(), n);
        par::run(parts.len(), |k| { let mut next = at[k].clone(); for (j, c) in parts[k].0.iter().enumerate() { let z = *c as usize / slab;
            // SAFETY: each part has its own run of places in every layer.
            unsafe { out.set(next[z] as usize, ((k * PART + j) as u32, *c)); } next[z] += 1; } });
        // Then each layer by cell.
        let mut sorted = vec![none; n];
        let mut first = std::mem::take(&mut self.first);
        first[d.len()] = n as u32;
        let (o, f) = (crate::grid::SharedSlice(sorted.as_mut_ptr(), n), crate::grid::SharedSlice(first.as_mut_ptr(), d.len()));
        let drops = &self.drops;
        par::run(d.z, |z| {
            let m = &mid[start[z] as usize..start[z + 1] as usize];
            let mut h = vec![0u32; slab + 1];
            for (_, c) in m { h[*c as usize - z * slab + 1] += 1; }
            let mut s = start[z];
            // SAFETY: a layer's cells and its run of drops belong to this worker alone.
            for i in 0..slab { s += h[i]; h[i] = s; unsafe { f.set(z * slab + i, s); } }
            for (i, c) in m { let q = &mut h[*c as usize - z * slab]; unsafe { o.set(*q as usize, drops[*i as usize]); } *q += 1; }
        });
        self.first = first;
        self.drops = sorted;
    }

    /// Drops give their motion to the faces around them.
    fn to_grid(&mut self) {
        let d = self.d;
        let blocks = d.z.div_ceil(BLOCK);
        let affine = self.spec.cell;
        let (drops, first, spec) = (&self.drops, &self.first, &self.spec);
        for axis in 0..3 {
            let f = &self.faces[axis];
            let fd = f.d;
            let slab = fd.slab();
            // Each block of layers adds up on its own, with a rim it shares with its neighbours.
            let parts: Vec<Vec<[f32; 2]>> = par::map(blocks, |b| {
                let mut acc = vec![[0.0f32; 2]; (BLOCK + 3) * slab];
                let base = b * BLOCK;
                for p in &drops[first[base * d.slab()] as usize..first[((base + BLOCK).min(d.z)) * d.slab()] as usize] {
                    let g: V3 = std::array::from_fn(|k| (p.at[k] - spec.low[k]) / spec.cell);
                    let (i, w) = f.spot(g);
                    for k in 0..8 {
                        let o = [k & 1, k >> 1 & 1, k >> 2];
                        let z = i[2] + o[2];
                        if z + 1 < base { continue; }
                        let q: V3 = std::array::from_fn(|j| if o[j] == 1 { w[j] } else { 1.0 - w[j] });
                        let m = q[0] * q[1] * q[2];
                        // The affine part: a drop also knows how its surroundings turn and stretch.
                        let r: V3 = std::array::from_fn(|j| ((i[j] + o[j]) as f32 + f.off[j] - g[j]) * affine);
                        let e = &mut acc[(z + 1 - base) * slab + (i[1] + o[1]) * fd.x + i[0] + o[0]];
                        e[0] += m * (p.v[axis] + dot(p.c[axis], r));
                        e[1] += m;
                    }
                }
                acc
            });
            let f = &mut self.faces[axis];
            let Faces { v, ok, .. } = f;
            let v_ok: Vec<std::sync::Mutex<(&mut [f32], &mut [u8])>> = v.chunks_mut(slab).zip(ok.chunks_mut(slab)).map(std::sync::Mutex::new).collect();
            par::run(fd.z, |z| {
                let mut g = v_ok[z].lock().expect("layer");
                let b = z / BLOCK;
                for i in 0..slab {
                    let (mut s, mut m) = (0.0, 0.0);
                    for k in b.saturating_sub(1)..=(b + 1).min(blocks - 1) { let at = z as isize + 1 - (k * BLOCK) as isize; if (0..(BLOCK + 3) as isize).contains(&at) { let e = parts[k][at as usize * slab + i]; s += e[0]; m += e[1]; } }
                    g.1[i] = u8::from(m > 1e-6);
                    g.0[i] = if m > 1e-6 { s / m } else { 0.0 };
                }
            });
        }
    }

    /// Which cells hold liquid, and how far the surface is from each centre.
    fn label(&mut self) {
        let d = self.d;
        let slab = d.slab();
        let (first, drops, spec, wall, open) = (&self.first, &self.drops, &self.spec, &self.wall, self.open);
        let r = spec.cell * 0.58;
        par::chunks(&mut self.kind, slab, |z, o| for (i, k) in o.iter_mut().enumerate() {
            let c = z * slab + i;
            let (x, y) = (i % d.x, i / d.x);
            let edge = (open[0] && x == 0) || (open[1] && x + 1 == d.x) || (open[2] && y == 0) || (open[3] && y + 1 == d.y) || (open[4] && z == 0) || (open[5] && z + 1 == d.z);
            *k = if wall[c] < 0.0 { WALL } else if !edge && first[c + 1] > first[c] { WET } else { AIR };
        });
        let kind = &self.kind;
        par::chunks(&mut self.phi, slab, |z, o| for (i, v) in o.iter_mut().enumerate() {
            let (x, y) = (i % d.x, i / d.x);
            let near = |f: &dyn Fn(usize) -> bool| (z.saturating_sub(1)..(z + 2).min(d.z)).any(|c| (y.saturating_sub(1)..(y + 2).min(d.y)).any(|b| (x.saturating_sub(1)..(x + 2).min(d.x)).any(|a| f(d.at(a, b, c)))));
            let me = kind[z * slab + i];
            if !near(&|c| kind[c] == WET) { *v = spec.cell * 1.5; continue; }
            if me == WET && !near(&|c| kind[c] == AIR) { *v = -spec.cell; continue; }
            let p: V3 = [spec.low[0] + (x as f32 + 0.5) * spec.cell, spec.low[1] + (y as f32 + 0.5) * spec.cell, spec.low[2] + (z as f32 + 0.5) * spec.cell];
            let mut best = spec.cell * 1.5 + r;
            for c in z.saturating_sub(1)..(z + 2).min(d.z) { for b in y.saturating_sub(1)..(y + 2).min(d.y) { let a = d.at(x.saturating_sub(1), b, c); let e = d.at((x + 1).min(d.x - 1), b, c); for q in &drops[first[a] as usize..first[e + 1] as usize] { let s = sub(q.at, p); best = best.min(dot(s, s).sqrt()); } } }
            *v = best - r;
            if me == WET { *v = v.min(-0.02 * spec.cell); } else { *v = v.max(0.02 * spec.cell); }
        });
    }

    fn forces(&mut self, dt: f32) {
        for a in 0..3 { let g = self.spec.gravity[a] * dt; let Faces { v, ok, .. } = &mut self.faces[a]; for (v, k) in v.iter_mut().zip(ok.iter()) { if *k == 1 { *v += g; } } }
        if self.spec.viscosity > 1e-5 { self.boundaries(); self.thicken(dt); }
    }
    /// Thick liquids: neighbours drag each other along. Solved for the end of the step, so honey stays stable.
    fn thicken(&mut self, dt: f32) {
        let k = self.spec.viscosity * dt / (self.spec.cell * self.spec.cell);
        let times = (8.0 + k.sqrt() * 14.0).min(80.0) as usize;
        let open = self.open;
        for a in 0..3 {
            let f = &mut self.faces[a];
            let d = f.d;
            let base = f.v.clone();
            // Thick liquid sticks to the walls it slides along: they pull with the speed of the wall, none.
            let hold = |axis: usize, top: usize| if axis == a || open[axis * 2 + top] { 0.0 } else { 2.0f32 };
            for _ in 0..times {
                let old = f.v.clone();
                let ok = &f.ok;
                par::chunks(&mut f.v, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() {
                    let c = z * d.slab() + i;
                    if ok[c] != 1 { continue; }
                    let (x, y) = (i % d.x, i / d.x);
                    let (mut s, mut n) = (0.0, 0.0);
                    let mut t = |inside: bool, j: usize| if inside && (ok[j] == 1 || ok[j] == 3) { s += old[j]; n += 1.0; };
                    t(x > 0, c.wrapping_sub(1)); t(x + 1 < d.x, c + 1); t(y > 0, c.wrapping_sub(d.x)); t(y + 1 < d.y, c + d.x); t(z > 0, c.wrapping_sub(d.slab())); t(z + 1 < d.z, c + d.slab());
                    for (axis, at, last) in [(0, x, d.x - 1), (1, y, d.y - 1), (2, z, d.z - 1)] { if at == 0 { n += hold(axis, 0); } if at == last { n += hold(axis, 1); } }
                    let new = (base[c] + k * s) / (1.0 + k * n);
                    *v = old[c] + (new - old[c]) * 0.9;
                });
            }
        }
    }

    /// Walls and moving things decide the flow through their faces.
    fn boundaries(&mut self) {
        let d = self.d;
        let (kind, spec, t, open) = (&self.kind, &self.spec, self.t, self.open);
        // Faces inside a solid: thick liquid is dragged by them, thin liquid slides past and must not feel them.
        let thick = spec.viscosity > 1e-5;
        for a in 0..3 {
            let f = &mut self.faces[a];
            let fd = f.d;
            let off = f.off;
            let Faces { v, ok, .. } = f;
            let both: Vec<std::sync::Mutex<(&mut [f32], &mut [u8])>> = v.chunks_mut(fd.slab()).zip(ok.chunks_mut(fd.slab())).map(std::sync::Mutex::new).collect();
            par::run(fd.z, |z| {
                let mut g = both[z].lock().expect("layer");
                for i in 0..fd.slab() {
                    let p = [i % fd.x, i / fd.x, z];
                    let last = [d.x, d.y, d.z][a];
                    if (p[a] == 0 && !open[a * 2]) || (p[a] == last && !open[a * 2 + 1]) { g.0[i] = 0.0; g.1[i] = 1; continue; }
                    let mut lo = p; if p[a] > 0 { lo[a] -= 1; }
                    let mut hi = p; if p[a] == last { hi[a] -= 1; }
                    let (l, h) = (kind[d.at(lo[0], lo[1], lo[2])] == WALL, kind[d.at(hi[0], hi[1], hi[2])] == WALL);
                    if l && h && !thick { g.0[i] = 0.0; g.1[i] = 0; continue; }
                    if l || h {
                        let w: V3 = std::array::from_fn(|k| spec.low[k] + (p[k] as f32 + off[k]) * spec.cell);
                        g.0[i] = spec.solids.iter().map(|s| (s.distance(w, t), s)).min_by(|x, y| x.0.total_cmp(&y.0)).map_or(0.0, |(_, s)| if s.moves() { s.velocity(w, t)[a] } else { 0.0 });
                        g.1[i] = 3;
                    }
                }
            });
        }
    }

    fn share(&self, wet: usize, air: usize) -> f32 { (self.phi[wet] / (self.phi[wet] - self.phi[air])).clamp(0.12, 1.0) }

    /// Make the flow keep its volume.
    fn project(&mut self, dt: f32) {
        let d = self.d;
        let slab = d.slab();
        let [u, v, w] = [&self.faces[0], &self.faces[1], &self.faces[2]];
        let me = &*self;
        let mut b = vec![0.0f32; d.len()];
        let rest = 8.0;
        par::chunks(&mut b, slab, |z, o| for (i, e) in o.iter_mut().enumerate() {
            let c = z * slab + i;
            if me.kind[c] != WET { continue; }
            let (x, y) = (i % d.x, i / d.x);
            *e = -(u.v[u.d.at(x + 1, y, z)] - u.v[u.d.at(x, y, z)] + v.v[v.d.at(x, y + 1, z)] - v.v[v.d.at(x, y, z)] + w.v[w.d.at(x, y, z + 1)] - w.v[w.d.at(x, y, z)]);
            // Deep inside, eight drops to a cell: where they crowd let them spread, where they thin out draw them
            // together, or the liquid slowly gains or loses volume.
            if me.phi[c] <= -me.spec.cell {
                let (mut n, mut m) = (0u32, 0u32);
                for c in z.saturating_sub(1)..(z + 2).min(d.z) { for b in y.saturating_sub(1)..(y + 2).min(d.y) { for a in x.saturating_sub(1)..(x + 2).min(d.x) { let j = d.at(a, b, c); if me.kind[j] == WET { n += me.first[j + 1] - me.first[j]; m += 1; } } } }
                *e += (n as f32 / (m as f32 * rest) - 1.0).clamp(-0.3, 0.3) * me.spec.cell / dt * 0.2;
            }
        });
        let mut extra = vec![0.0f32; d.len()];
        par::chunks(&mut extra, slab, |z, o| for (i, e) in o.iter_mut().enumerate() {
            let c = z * slab + i;
            if me.kind[c] != WET { continue; }
            let (x, y) = (i % d.x, i / d.x);
            let mut t = |inside: bool, j: usize| if inside && me.kind[j] == AIR { *e += 1.0 / me.share(c, j) - 1.0; };
            t(x > 0, c.wrapping_sub(1)); t(x + 1 < d.x, c + 1); t(y > 0, c.wrapping_sub(d.x)); t(y + 1 < d.y, c + d.x); t(z > 0, c.wrapping_sub(slab)); t(z + 1 < d.z, c + slab);
        });
        let mut q = std::mem::take(&mut self.q);
        self.press.solve(&self.kind, &b, &extra, &mut q, 1e-3, 40);
        self.q = q;
        for a in 0..3 {
            let mut vals = std::mem::take(&mut self.faces[a].v);
            let mut ok = std::mem::take(&mut self.faces[a].ok);
            let fd = self.faces[a].d;
            let me = &*self;
            let step = [1, d.x, slab][a];
            let both: Vec<std::sync::Mutex<(&mut [f32], &mut [u8])>> = vals.chunks_mut(fd.slab()).zip(ok.chunks_mut(fd.slab())).map(std::sync::Mutex::new).collect();
            par::run(fd.z, |z| {
                let mut g = both[z].lock().expect("layer");
                for i in 0..fd.slab() {
                    let p = [i % fd.x, i / fd.x, z];
                    if p[a] == 0 || p[a] == [d.x, d.y, d.z][a] { continue; }
                    let hi = d.at(p[0], p[1], p[2]);
                    let lo = hi - step;
                    let (kl, kh) = (me.kind[lo], me.kind[hi]);
                    if kl == WALL || kh == WALL { continue; }
                    g.1[i] = u8::from(kl == WET || kh == WET);
                    if kl == WET && kh == WET { g.0[i] -= me.q[hi] - me.q[lo]; } else if kl == WET { g.0[i] += me.q[lo] / me.share(lo, hi); } else if kh == WET { g.0[i] -= me.q[hi] / me.share(hi, lo); }
                }
            });
            self.faces[a].v = vals;
            self.faces[a].ok = ok;
        }
    }

    /// Continue the flow a few cells into the air, for drops that leave the surface.
    fn extend(&mut self) {
        for f in &mut self.faces {
            let d = f.d;
            for _ in 0..4 {
                let (old, was) = (f.v.clone(), f.ok.clone());
                let both: Vec<std::sync::Mutex<(&mut [f32], &mut [u8])>> = f.v.chunks_mut(d.slab()).zip(f.ok.chunks_mut(d.slab())).map(std::sync::Mutex::new).collect();
                par::run(d.z, |z| { let mut g = both[z].lock().expect("layer"); for i in 0..d.slab() {
                    let c = z * d.slab() + i;
                    if was[c] != 0 { continue; }
                    let (x, y) = (i % d.x, i / d.x);
                    let (mut s, mut n) = (0.0, 0.0);
                    let mut t = |inside: bool, j: usize| if inside && was[j] != 0 { s += old[j]; n += 1.0; };
                    t(x > 0, c.wrapping_sub(1)); t(x + 1 < d.x, c + 1); t(y > 0, c.wrapping_sub(d.x)); t(y + 1 < d.y, c + d.x); t(z > 0, c.wrapping_sub(d.slab())); t(z + 1 < d.z, c + d.slab());
                    if n > 0.0 { g.0[i] = s / n; g.1[i] = 2; }
                } });
            }
        }
    }

    fn flow(&self, p: V3) -> V3 { let g = self.units(p); std::array::from_fn(|a| self.faces[a].read(&self.faces[a].v, g)) }

    /// Drops take the new motion and move along it.
    fn move_drops(&mut self, dt: f32) {
        let mut drops = std::mem::take(&mut self.drops);
        let me = &*self;
        let lively = self.spec.splash.clamp(0.0, 0.99);
        let c = self.spec.cell;
        let top = add(self.spec.low, self.spec.size);
        let thick = self.spec.viscosity > 1e-4;
        par::chunks(&mut drops, 8192, |_, o| for p in o {
            let g = me.units(p.at);
            let (mut pic, mut was) = ([0.0; 3], [0.0; 3]);
            for a in 0..3 { let (v, s, o) = me.faces[a].slope(&me.old[a], g); pic[a] = v; was[a] = o; p.c[a] = mul(s, 1.0 / c); }
            // Mostly the change of the grid (keeps splashes alive), a little the grid itself (keeps it calm).
            let k = if thick { 0.0 } else { lively };
            for a in 0..3 { p.v[a] = pic[a] * (1.0 - k) + (p.v[a] + pic[a] - was[a]) * k; }
            if k > 0.5 { for r in &mut p.c { *r = mul(*r, 1.0 - k); } }
            let mid = add(p.at, mul(me.flow(p.at), dt * 0.5));
            let next = add(p.at, mul(me.flow(mid), dt));
            p.at = next;
            let t = me.t + dt;
            for s in &me.spec.solids { let q = s.distance(p.at, t); if q < 0.1 * c { let n = s.normal(p.at, t, 0.25 * c); p.at = add(p.at, mul(n, 0.1 * c - q)); let w = s.velocity(p.at, t); let r = sub(p.v, w); let into = dot(r, n); if into < 0.0 { let slide = sub(r, mul(n, into)); p.v = add(w, mul(slide, 1.0 - s.friction.clamp(0.0, 1.0))); } } }
            for a in 0..3 { let (lo, hi) = (me.spec.low[a] + 0.02 * c, top[a] - 0.02 * c); if p.at[a] < lo { if me.open[a * 2] { p.at[a] = f32::NAN; } else { p.at[a] = lo; p.v[a] = p.v[a].max(0.0); } } else if p.at[a] > hi { if me.open[a * 2 + 1] { p.at[a] = f32::NAN; } else { p.at[a] = hi; p.v[a] = p.v[a].min(0.0); } } }
        });
        drops.retain(|p| p.at.iter().all(|v| v.is_finite()));
        self.drops = drops;
    }

    /// Push apart drops that sit on top of each other.
    fn spread(&mut self) {
        let d = self.d;
        let r = self.spec.cell * 0.5 * 0.82;
        let me = &*self;
        let mut moves = vec![[0.0f32; 3]; self.drops.len()];
        par::chunks(&mut moves, 4096, |k, o| for (j, m) in o.iter_mut().enumerate() {
            let i = k * 4096 + j;
            let p = me.drops[i].at;
            let g = me.units(p);
            let near = g.map(|v| ((v - 0.41).max(0.0) as usize, (v + 0.41).max(0.0) as usize));
            for z in near[2].0..=near[2].1.min(d.z - 1) { for y in near[1].0..=near[1].1.min(d.y - 1) { if near[0].0 >= d.x { continue; } let (a, b) = (d.at(near[0].0, y, z), d.at(near[0].1.min(d.x - 1), y, z)); for q in me.first[a] as usize..me.first[b + 1] as usize { if q == i { continue; } let e = sub(p, me.drops[q].at); let l = dot(e, e); if l < r * r && l > 1e-14 { let l = l.sqrt(); *m = add(*m, mul(e, (r - l) / l * 0.25)); } } } }
        });
        let c = self.spec.cell;
        for (p, m) in self.drops.iter_mut().zip(moves) { let l = len(m); p.at = add(p.at, if l > 0.15 * c { mul(m, 0.15 * c / l) } else { m }); }
    }

    /// Air that is beaten into the liquid: born where drops collide and where crests curl, then it flies, floats or rises.
    fn whiten(&mut self, dt: f32) {
        let d = self.d;
        let c = self.spec.cell;
        let mut all = std::mem::take(&mut self.flecks);
        let me = &*self;
        let ramp = |v: f32, a: f32, b: f32| ((v.min(b) - v.min(a)) / (b - a)).clamp(0.0, 1.0);
        // How fast is violent: falling a few cells, and never below the speed at which water's own surface
        // tension lets drops tear off, or a glass being filled would foam like a breaker.
        let scale = (9.81 * c * 8.0 + 1.1).sqrt();
        let much = self.spec.foam;
        let near = |p: V3| { let g = me.units(p); let i = g.map(|v| v.max(0.0) as usize); (i[2].saturating_sub(1)..(i[2] + 2).min(d.z)).flat_map(move |z| (i[1].saturating_sub(1)..(i[1] + 2).min(d.y)).map(move |y| (z, y))).flat_map(move |(z, y)| { let (a, b) = (d.at(i[0].saturating_sub(1).min(d.x - 1), y, z), d.at((i[0] + 1).min(d.x - 1), y, z)); me.first[a] as usize..me.first[b + 1] as usize }) };
        let born: Vec<Vec<Fleck>> = par::map(self.drops.len().div_ceil(4096), |k| {
            let mut out = Vec::new();
            for i in (k * 4096..((k + 1) * 4096).min(me.drops.len())).step_by(2) {
                let p = &me.drops[i];
                let cell = me.cell_of(p.at);
                if me.phi[cell] < -0.9 * c { continue; }
                let speed = dot(p.v, p.v);
                let lively = ramp(speed, 0.6 * scale * scale, 5.0 * scale * scale);
                if lively <= 0.0 { continue; }
                let (mut trapped, mut lean, mut n) = (0.0, [0.0f32; 3], 0);
                for j in near(p.at) { if j == i { continue; } let q = &me.drops[j]; let e = sub(p.at, q.at); let l = len(e); if l > c || l < 1e-9 { continue; } let v = sub(p.v, q.v); let s = len(v); let w = 1.0 - l / c; if s > 1e-6 { trapped += s * (1.0 - dot(v, e) / (s * l)) * w; } lean = add(lean, mul(e, w / l)); n += 1; }
                let curl = if n > 0 && len(lean) > 0.6 && dot(p.v, lean) > 0.6 * len(p.v) * len(lean) { len(lean) } else { 0.0 };
                let want = (ramp(trapped, 3.0 * scale, 14.0 * scale) * 260.0 + ramp(curl, 2.0, 8.0) * 90.0) * lively * dt * 2.0 * much;
                let salt = (i as u32).wrapping_mul(2_654_435_761).wrapping_add((me.t * 9973.0) as u32);
                let count = (want + hash(salt)) as u32;
                for m in 0..count.min(12) {
                    let h = |a: u32| hash(salt.wrapping_add(m * 7 + a)) - 0.5;
                    let along = p.v;
                    out.push(Fleck { at: add(add(p.at, mul([h(1), h(2), h(3)], c)), mul(along, (h(4) + 0.5) * dt)), v: add(along, mul([h(5), h(6), h(7)], 0.25 * len(along))), life: 0.8 + 3.4 * (h(8) + 0.5) * (0.4 + 0.6 * lively), kind: SPRAY });
                }
            }
            out
        });
        all.extend(born.into_iter().flatten());
        let top = add(me.spec.low, me.spec.size);
        par::chunks(&mut all, 4096, |_, o| for f in o {
            let n = { let r = c * 0.8; near(f.at).filter(|j| { let e = sub(me.drops[*j].at, f.at); dot(e, e) < r * r }).count() };
            f.kind = if n < 5 { SPRAY } else if n < 22 { FOAM } else { BUBBLE };
            let w = me.flow(f.at);
            match f.kind {
                SPRAY => { f.v = add(f.v, mul(me.spec.gravity, dt)); f.v = mul(f.v, 1.0 - 0.35 * dt); f.at = add(f.at, mul(f.v, dt)); f.life -= dt * 0.35; }
                FOAM => { f.v = w; f.at = add(f.at, mul(w, dt)); f.life -= dt; }
                _ => { f.v = add(f.v, add(mul(me.spec.gravity, -1.6 * dt), mul(sub(w, f.v), (6.0 * dt).min(1.0)))); f.at = add(f.at, mul(f.v, dt)); }
            }
            for s in &me.spec.solids { let q = s.distance(f.at, me.t); if q < 0.0 { let e = s.normal(f.at, me.t, 0.25 * c); f.at = add(f.at, mul(e, -q)); let i = dot(f.v, e); if i < 0.0 { f.v = sub(f.v, mul(e, i * 1.2)); } } }
            for a in 0..3 { if f.at[a] < me.spec.low[a] || f.at[a] > top[a] { f.life = 0.0; } }
        });
        all.retain(|f| f.life > 0.0);
        if all.len() > 1_500_000 { let n = all.len(); all.drain(..n - 1_500_000); }
        self.flecks = all;
    }

    /// The floor takes up what touches it: a drop wets its cell at once, a fleck of spray leaves a spot.
    fn soak(&mut self, dt: f32) {
        let Some(damp) = self.spec.damp else { return };
        let (c, d) = (self.spec.cell, self.d);
        let mut wet = std::mem::take(&mut self.wet);
        let keep = (-dt / damp.dry.max(1e-3)).exp();
        for w in &mut wet { *w *= keep; }
        let spot = |p: V3| { let g = self.units(p); (g[0] >= 0.0 && g[2] >= 0.0 && (g[0] as usize) < d.x && (g[2] as usize) < d.z).then(|| g[2] as usize * d.x + g[0] as usize) };
        for p in &self.drops { if (p.at[1] - damp.at).abs() < 0.9 * c { if let Some(i) = spot(p.at) { wet[i] = 1.0; } } }
        for f in &self.flecks { if f.v[1] < 0.0 && f.at[1] - damp.at < 0.5 * c && f.at[1] - damp.at > -c { if let Some(i) = spot(f.at) { wet[i] = (wet[i] + 0.4).min(1.0); } } }
        self.wet = wet;
    }

    fn step(&mut self, dt: f32) {
        self.steps += 1;
        for p in self.spec.taps.clone() { if self.t >= p.from && self.t < p.to { self.pour(&p); } }
        #[cfg(not(target_arch = "wasm32"))]
        let mut last = std::time::Instant::now();
        #[allow(unused_mut)]
        let mut lap = |_s: &mut Self, _k: usize| { #[cfg(not(target_arch = "wasm32"))] { _s.clock[_k] += last.elapsed().as_secs_f64(); last = std::time::Instant::now(); } };
        self.walls();
        if !self.spec.guides.is_empty() { let (g, t, c) = (&self.spec.guides, self.t, self.spec.cell); par::chunks(&mut self.drops, 4096, |_, o| for p in o { p.v = crate::guide::steer(g, p.at, p.v, t, dt, c); }); }
        self.sort();
        self.spread();
        lap(self, 0);
        self.to_grid();
        lap(self, 1);
        self.label();
        lap(self, 2);
        self.old = [0, 1, 2].map(|a| self.faces[a].v.clone());
        self.forces(dt);
        self.boundaries();
        lap(self, 3);
        self.project(dt);
        lap(self, 4);
        self.extend();
        for a in 0..3 { let f = &self.faces[a]; for (o, (v, k)) in self.old[a].iter_mut().zip(f.v.iter().zip(&f.ok)) { if *k == 2 { *o = *v; } } }
        lap(self, 5);
        if self.spec.foam > 0.0 { self.whiten(dt); }
        self.soak(dt);
        lap(self, 6);
        self.move_drops(dt);
        self.t += dt;
        lap(self, 7);
    }

    /// Go to a time, in steps no drop crosses more than four cells in.
    pub fn advance(&mut self, to: f32) {
        let end = to;
        while self.t < end - 1e-6 {
            let fast = self.drops.iter().map(|p| dot(p.v, p.v)).fold(0.0f32, f32::max).sqrt() + (2.0 * self.spec.cell * len(self.spec.gravity)).sqrt();
            let dt = (4.0 * self.spec.cell / fast.max(1e-3)).min(1.0 / 60.0).max(1.0 / 2400.0).min(end - self.t);
            // Two even steps end better than a long and a tiny one.
            let dt = if end - self.t > dt && end - self.t < 2.0 * dt { (end - self.t) * 0.5 } else { dt };
            self.step(dt);
        }
        self.t = end;
    }

    /// How crowded the flecks are around each one, 0 to 1: foam in a patch looks like foam, alone like a drop.
    fn crowd(&self) -> Vec<f32> {
        let key = |p: V3| -> (i32, i32, i32) { let g = self.units(p); (g[0].floor() as i32, g[1].floor() as i32, g[2].floor() as i32) };
        let mut n = std::collections::HashMap::new();
        for f in &self.flecks { *n.entry(key(f.at)).or_insert(0u32) += 1; }
        self.flecks.iter().map(|f| (n[&key(f.at)] as f32 / 24.0).min(1.0)).collect()
    }

    /// Bring the skin up to walls and a little into them. Drops stop short of a wall; the thin gap they leave
    /// would show as a film of air between water and glass.
    fn seat(&self, f: &mut crate::surface::Field) {
        let (c, d, low, step) = (self.spec.cell, f.d, f.low, f.step);
        let into = self.spec.seat * c;
        let top = add(self.spec.low, self.spec.size);
        let old = crate::surface::Field { d, low, step, v: f.v.clone(), calm: 1 };
        par::chunks(&mut f.v, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() {
            let p: V3 = [low[0] + (i % d.x) as f32 * step, low[1] + (i / d.x) as f32 * step, low[2] + z as f32 * step];
            // Nearest wall: a solid, or a closed side of the space.
            let (mut near, mut out) = (1e9f32, [0.0f32; 3]);
            for k in 0..3 { for (j, e) in [(0, p[k] - self.spec.low[k]), (1, top[k] - p[k])] { if !self.open[k * 2 + j] && e < near { near = e; out = [0.0; 3]; out[k] = if j == 0 { 1.0 } else { -1.0 }; } } }
            for s in &self.spec.solids { let e = s.distance(p, self.t); if e < near { near = e; out = if e < 1.2 * c { s.normal(p, self.t, 0.25 * c) } else { [0.0; 3] }; } }
            if near < 0.9 * c { *v = v.min(old.at(add(p, mul(out, 0.9 * c - near)))); }
            *v = v.max(-near - into);
        });
    }

    pub fn surface(&self) -> Mesh { self.look().0 }
    /// The skin, and which drops fly on their own.
    fn look(&self) -> (Mesh, Vec<bool>) {
        if self.drops.is_empty() { return (Mesh::default(), vec![]); }
        let c = self.spec.cell;
        let step = c * self.spec.skin.clamp(0.25, 1.0);
        let p = self.points();
        let (lo, hi) = p.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), v| (std::array::from_fn(|k| a[k].min(v[k])), std::array::from_fn(|k| b[k].max(v[k]))));
        // Always on the same grid lines, or the skin would shimmer as the box changes.
        let low: V3 = std::array::from_fn(|k| self.spec.low[k] + (((lo[k] - self.spec.low[k]) / step).floor() - 6.0) * step);
        let deep: Vec<bool> = p.iter().map(|q| self.phi[self.cell_of(*q)] <= -c).collect();
        let (mut f, alone) = skin(&p, &deep, low, std::array::from_fn(|k| hi[k] + 5.0 * step), step, c * 0.5);
        for _ in 0..self.spec.calm { f.soften(); }
        f.calm = self.spec.calm;
        self.seat(&mut f);
        let mut m = f.mesh();
        m.velocity = m.points.iter().map(|q| self.flow(*q)).collect();
        (m, alone)
    }
}

impl crate::Sim for LiquidSim {
    fn advance(&mut self, to: f32) { LiquidSim::advance(self, to); }
    fn frame(&self) -> crate::cache::Frame {
        let mut f = crate::cache::Frame::default();
        let (m, alone) = self.look();
        f.points("skin.points", &m.points);
        f.unit("skin.normals", 3, m.normals.as_flattened());
        f.points("skin.velocity", &m.velocity);
        f.fine("skin.depth", 1, &m.depth);
        f.numbers("skin.faces", 3, &m.faces);
        if self.spec.foam > 0.0 {
            let mut order: Vec<usize> = (0..self.flecks.len()).collect();
            order.sort_by_key(|i| self.cell_of(self.flecks[*i].at));
            let crowd = self.crowd();
            let mut at: Vec<V3> = order.iter().map(|i| self.flecks[*i].at).collect();
            let mut v: Vec<V3> = order.iter().map(|i| self.flecks[*i].v).collect();
            // Fades over its last third of a second; kind; and the company it has.
            let mut look: Vec<f32> = order.iter().flat_map(|i| { let p = &self.flecks[*i]; [(p.life * 3.0).min(1.0), f32::from(p.kind) / 2.0, crowd[*i]] }).collect();
            // Water that left the skin breaks into a few drops of uneven size, the same ones for as long as it flies.
            let mut wide: Vec<f32> = vec![0.0; at.len()];
            let own = 0.31 * self.spec.cell;
            for (p, _) in self.drops.iter().zip(&alone).filter(|(_, a)| **a) {
                let h = |k: u32| hash(p.id.wrapping_mul(2_654_435_761).wrapping_add(k * 97));
                let n = 1 + (h(0) * h(0) * 7.0) as u32;
                let part: Vec<f32> = (0..n).map(|k| 0.08 + h(k * 5 + 1).powi(3)).collect();
                let all: f32 = part.iter().sum();
                for (k, s) in part.iter().enumerate() { let k = k as u32; let o = [h(k * 5 + 2) - 0.5, h(k * 5 + 3) - 0.5, h(k * 5 + 4) - 0.5]; at.push(add(p.at, mul(o, if n > 1 { 1.1 * self.spec.cell } else { 0.0 }))); v.push(add(p.v, mul(o, 0.12 * len(p.v)))); look.extend([1.0, 0.0, 0.0]); wide.push(own * (s / all).cbrt()); }
            }
            f.points("fleck.points", &at);
            f.points("fleck.velocity", &v);
            f.coarse("fleck.look", 3, &look, 1.0);
            // Radius where the size is known, else 0: the scene picks a size for foam and mist.
            f.coarse("fleck.radius", 1, &wide, own);
        }
        if let Some(damp) = self.spec.damp {
            // Water creeps a little way into what is around it: no hard steps from cell to cell.
            let (x, z) = (self.d.x, self.d.z);
            let at = |i: i64, k: i64| self.wet[k.clamp(0, z as i64 - 1) as usize * x + i.clamp(0, x as i64 - 1) as usize];
            let soft: Vec<f32> = (0..z as i64).flat_map(|k| (0..x as i64).map(move |i| (i, k))).map(|(i, k)| { let mut s = 0.0; for (a, w) in [(-1, 0.25), (0, 0.5), (1, 0.25)] { for (b, v) in [(-1, 0.25), (0, 0.5), (1, 0.25)] { s += at(i + a, k + b) * w * v; } } s }).collect();
            f.coarse("damp", 1, &soft, 1.0);
            f.facts.insert("damp".into(), serde_json::json!({"at": damp.at, "low": [self.spec.low[0], self.spec.low[2]], "cell": self.spec.cell, "cells": [x, z]}));
        }
        f.facts.insert("drops".into(), self.drops.len().into());
        f
    }
    fn size(&self) -> serde_json::Value { serde_json::json!({"cells": [self.d.x, self.d.y, self.d.z], "drops": self.drops.len(), "flecks": self.flecks.len()}) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sim(j: &str) -> LiquidSim { LiquidSim::new(serde_json::from_str(j).unwrap()).unwrap() }
    fn height(s: &LiquidSim) -> f32 { let mut y: Vec<f32> = s.points().iter().map(|p| p[1]).collect(); y.sort_by(f32::total_cmp); y[y.len() * 99 / 100] }

    #[test]
    fn a_floor_gets_wet_where_water_was_and_dries() {
        let mut s = sim(r#"{"low":[0,0,0],"size":[1,0.6,0.4],"cell":0.025,"open":["x+"],"damp":{"at":0,"dry":1},"fill":[{"shape":{"form":{"box":{"half":[0.1,0.15,0.2]}},"at":[0.1,0.15,0.2]}}]}"#);
        s.advance(0.1);
        let at = |s: &LiquidSim, x: usize| s.wet[8 * s.d.x + x];
        assert!(at(&s, 2) > 0.9 && at(&s, 35) == 0.0, "{} {}", at(&s, 2), at(&s, 35));
        s.advance(0.8);
        assert!(at(&s, 30) > 0.5, "{}", at(&s, 30));
        s.drops.clear(); s.flecks.clear();
        let before = at(&s, 20);
        s.advance(1.8);
        assert!((at(&s, 20) / before - (-1.0f32).exp()).abs() < 0.02, "{} {}", at(&s, 20), before);
    }

    #[test]
    fn still_water_stays_still() {
        let mut s = sim(r#"{"low":[0,0,0],"size":[1,1,0.5],"cell":0.05,"fill":[{"shape":{"form":{"box":{"half":[0.5,0.2,0.25]}},"at":[0.5,0.2,0.25]}}]}"#);
        let (n, h) = (s.count(), height(&s));
        s.advance(2.0);
        let v = s.drops.iter().map(|d| len(d.v)).sum::<f32>() / n as f32;
        println!("height {h:.3} -> {:.3}, mean speed {v:.3} m/s, {} steps", height(&s), s.steps);
        assert_eq!(s.count(), n);
        assert!((height(&s) - h).abs() < 0.03 && v < 0.06);
    }

    #[test]
    fn calm_water_has_a_calm_skin() {
        // A pool filled wall to wall and moving along evenly: no waves, so every ripple is a mark of particles.
        for calm in [0, 1, 3, 5] {
            let mut s = sim(&format!(r#"{{"low":[0,0,0],"size":[2,0.8,1],"cell":0.04,"calm":{calm},"foam":0,"fill":[{{"shape":{{"form":{{"box":{{"half":[1,0.2,0.5]}}}},"at":[1,0.2,0.5]}}}}]}}"#));
            for d in &mut s.drops { d.v = [0.3 * (d.at[1] * 9.0).sin(), 0.0, 0.0]; }
            s.advance(0.6);
            let m = s.surface();
            // How far each normal is from the mean of those within a cell: waves are longer than that, ripples of
            // single particles are not. Looked at on the top, away from the walls.
            let top: Vec<usize> = (0..m.points.len()).filter(|i| { let p = m.points[*i]; m.normals[*i][1] > 0.7 && p[0] > 0.2 && p[0] < 1.8 && p[2] > 0.2 && p[2] < 0.8 }).collect();
            let (mut e, mut n) = (0.0f32, 0);
            for i in top.iter().step_by(7) { let p = m.points[*i]; let mut mean = [0.0f32; 3]; for j in &top { let d = sub(m.points[*j], p); if dot(d, d) < 0.05 * 0.05 { mean = add(mean, m.normals[*j]); } } let d = sub(m.normals[*i], mul(mean, 1.0 / len(mean))); e += dot(d, d); n += 1; }
            let bend = (e / n as f32).sqrt().to_degrees();
            println!("calm {calm}: ripples of {bend:.2} degrees, volume {:.3} of 0.8", m.volume());
            if calm == 3 { assert!(bend < 1.2 && (m.volume() / 0.8 - 1.0).abs() < 0.08); }
        }
    }

    #[test]
    fn a_breaking_dam_runs_as_fast_as_measured() {
        // Martin and Moyce 1952: the front of a square column a wide is near 2.3 a at t sqrt(2g/a) = 1.8 and 3.9 a at 3.
        let a = 0.5f32;
        let mut s = sim(r#"{"low":[0,0,0],"size":[2.6,1.0,0.2],"cell":0.02,"foam":0,"fill":[{"shape":{"form":{"box":{"half":[0.25,0.25,0.1]}},"at":[0.25,0.25,0.1]}}]}"#);
        for (t, want) in [(1.8f32, 2.3f32), (3.0, 3.9)] {
            s.advance(t / (2.0 * 9.81 / a).sqrt());
            let mut x: Vec<f32> = s.points().iter().map(|p| p[0]).collect();
            x.sort_by(f32::total_cmp);
            let front = x[x.len() * 995 / 1000] / a;
            println!("time {t}: front at {front:.2} a, measured {want}");
            assert!((front / want - 1.0).abs() < 0.18);
        }
    }

    #[test]
    fn same_result_every_time_and_volume_is_kept() {
        let run = || { let mut s = sim(r#"{"low":[0,0,0],"size":[1.2,1,0.8],"cell":0.05,"fill":[{"shape":{"form":{"box":{"half":[0.2,0.35,0.4]}},"at":[0.2,0.35,0.4]}}],"solids":[{"form":{"sphere":{"r":0.15}},"at":[0.8,0.15,0.4]}]}"#); s.advance(3.0); s };
        let (a, b) = (run(), run());
        assert_eq!(a.points(), b.points());
        assert!(a.points().iter().all(|p| len(sub(*p, [0.8, 0.15, 0.4])) > 0.14));
        let v = a.surface().volume();
        let want = 0.4 * 0.7 * 0.8;
        let wet = a.kind.iter().filter(|k| **k == WET).count() as f32 * 0.05f32.powi(3);
        println!("volume after 3 s: skin {v:.3}, cells {wet:.3}, drops {:.3}, of {want:.3}; {} flecks, {} steps", a.count() as f32 * 0.025f32.powi(3), a.flecks.len(), a.steps);
        assert!((v / want - 1.0).abs() < 0.15);
    }

    #[test]
    fn honey_falls_slower_than_water() {
        let front = |nu: f32| { let mut s = sim(&format!(r#"{{"low":[0,0,0],"size":[1.5,0.6,0.3],"cell":0.03,"viscosity":{nu},"foam":0,"fill":[{{"shape":{{"form":{{"box":{{"half":[0.15,0.2,0.15]}}}},"at":[0.15,0.2,0.15]}}}}]}}"#)); s.advance(0.4); s.points().iter().map(|p| p[0]).fold(0.0, f32::max) };
        let (w, h) = (front(0.0), front(0.05));
        println!("water {w:.2} m, honey {h:.2} m");
        assert!(h < w * 0.62);
    }
}
