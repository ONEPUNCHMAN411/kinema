//! Fire, smoke, steam and explosions. Motion is worked out on a grid (staggered, MacCormack advection after
//! Selle et al. 2008, pressure by multigrid); smoke, heat and fuel live on a finer grid and are also carried
//! by small swirls the motion grid cannot hold (wavelet turbulence, Kim et al. 2008). Temperatures are real,
//! in kelvins above the air, so flames can be drawn with the colour of a glowing body. Only a box around the
//! gas is worked on; it grows and moves with it.

use crate::grid::{Dim, Pressure, AIR, WALL, WET};
use crate::liquid::{hash, Faces};
use crate::par;
use crate::shapes::{add, cross, len, mul, sub, Shape, V3};
use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub shape: Shape,
    #[serde(default)] pub from: f32,
    #[serde(default = "always")] pub to: f32,
    /// Smoke in the source, 1 is thick grey smoke.
    #[serde(default)] pub smoke: f32,
    /// Fuel: it burns, gives heat and glowing soot, then smoke.
    #[serde(default)] pub fuel: f32,
    /// Kelvins above the air.
    #[serde(default)] pub heat: f32,
    #[serde(default)] pub velocity: V3,
    /// How patchy the source is, 0 to 1, and the size of the patches in metres.
    #[serde(default = "some")] pub uneven: f32,
    #[serde(default)] pub patch: f32,
}
fn always() -> f32 { 1e9 }
fn some() -> f32 { 0.6 }
fn one() -> f32 { 1.0 }
fn two() -> usize { 2 }
fn gravity() -> V3 { [0.0, -9.81, 0.0] }

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Gas {
    /// Lowest corner and size of the largest space the gas may fill, metres; the width of a cell of the motion.
    pub low: V3, pub size: V3, pub cell: f32,
    /// Cells of smoke along one cell of motion: 1 to 4.
    #[serde(default = "two")] pub detail: usize,
    pub sources: Vec<Source>,
    #[serde(default)] pub solids: Vec<Shape>,
    /// Pushes and pulls that are a choice, not physics: see `guide`.
    #[serde(default)] pub guides: Vec<crate::guide::Guide>,
    #[serde(default = "gravity")] pub gravity: V3,
    #[serde(default)] pub wind: V3,
    /// Sides that are walls. Usually the ground, "y-".
    #[serde(default = "ground")] pub closed: Vec<String>,
    /// How strongly hot air rises. 1 is nature.
    #[serde(default = "one")] pub lift: f32,
    /// How heavy smoke is: it sinks when cold. Dust 1, smoke 0.1.
    #[serde(default)] pub weight: f32,
    /// Keeps large swirls alive, 0 to 1.
    #[serde(default = "third")] pub swirl: f32,
    /// Strength of the small swirls, 1 is nature.
    #[serde(default = "one")] pub turbulence: f32,
    /// Share of the smoke that thins away in a second.
    #[serde(default)] pub fade: f32,
    /// How fast it cools by glowing and mixing. 1 is an open fire.
    #[serde(default = "one")] pub cool: f32,
    /// Share of the fuel that burns in a second.
    #[serde(default = "burn")] pub burn: f32,
    /// How hot a flame gets, kelvins above the air.
    #[serde(default = "warmth")] pub warmth: f32,
    /// Smoke left by a full cell of fuel.
    #[serde(default = "soot")] pub soot: f32,
    /// How much burning fuel swells, times its own space: an open fire 1.5, an explosion 15.
    #[serde(default = "swell")] pub expand: f32,
    /// Seconds soot keeps glowing in full heat: an open fire 0.2, a large fireball 1.
    #[serde(default = "glow")] pub glow: f32,
    #[serde(default)] pub seed: u32,
}
fn glow() -> f32 { 0.3 }
fn third() -> f32 { 0.3 }
fn burn() -> f32 { 9.0 }
fn warmth() -> f32 { 1700.0 }
fn soot() -> f32 { 0.35 }
fn swell() -> f32 { 1.5 }
fn ground() -> Vec<String> { vec!["y-".into()] }

/// Air temperature, kelvins.
const AIR_T: f32 = 293.0;
const SMOKE: usize = 0;
const HEAT: usize = 1;
const FUEL: usize = 2;
/// Glowing soot: what is seen as flame.
const FLAME: usize = 3;
type Q = [f32; 4];
const BIT: usize = 8;
const TILE: usize = 64;

pub struct GasSim {
    pub spec: Gas,
    /// The whole space in cells, the box in use, and where it starts.
    whole: [usize; 3], d: Dim, at: [usize; 3],
    faces: [Faces; 3], q: Vec<Q>, press: Pressure, p: Vec<f32>, kind: Vec<u8>, wall: Vec<f32>,
    rest: [Vec<V3>; 2], tile: Vec<V3>, closed: [bool; 6], pub t: f32, pub steps: usize, pub fast: f32, pub clock: [f64; 6],
    /// Every other step the motion is reflected about its volume-keeping part instead of cut down to it, which
    /// keeps swirls spinning far longer for the same work (Zehnder et al. 2018).
    mirror: Option<[Vec<f32>; 3]>,
}

/// Value between eight cells.
#[inline(always)]
fn mix<const N: usize>(d: Dim, v: &[[f32; N]], g: V3) -> [f32; N] {
    let m = [d.x, d.y, d.z];
    let c: V3 = std::array::from_fn(|k| (g[k] - 0.5).clamp(0.0, m[k] as f32 - 1.0001));
    let i = c.map(|x| x as usize);
    let f: V3 = std::array::from_fn(|k| c[k] - i[k] as f32);
    let a = d.at(i[0], i[1], i[2]);
    let w = [(1.0 - f[1]) * (1.0 - f[2]), f[1] * (1.0 - f[2]), (1.0 - f[1]) * f[2], f[1] * f[2]];
    let mut out = [0.0; N];
    for (r, w) in [a, a + d.x, a + d.slab(), a + d.slab() + d.x].into_iter().zip(w) { let (p, q) = (&v[r], &v[r + 1]); for k in 0..N { out[k] += (p[k] + (q[k] - p[k]) * f[0]) * w; } }
    out
}
/// Lowest and highest of the eight cells.
#[inline(always)]
fn ends<const N: usize>(d: Dim, v: &[[f32; N]], g: V3) -> ([f32; N], [f32; N]) {
    let m = [d.x, d.y, d.z];
    let i: [usize; 3] = std::array::from_fn(|k| (g[k] - 0.5).clamp(0.0, m[k] as f32 - 1.0001) as usize);
    let a = d.at(i[0], i[1], i[2]);
    let (mut lo, mut hi) = (v[a], v[a]);
    for r in [a, a + 1, a + d.x, a + d.x + 1, a + d.slab(), a + d.slab() + 1, a + d.slab() + d.x, a + d.slab() + d.x + 1] { for k in 0..N { lo[k] = lo[k].min(v[r][k]); hi[k] = hi[k].max(v[r][k]); } }
    (lo, hi)
}

/// A block of small swirls that repeats without a seam: the curl of smooth noise in two sizes, so it neither
/// gathers nor thins the smoke.
fn swirls(seed: u32) -> Vec<V3> {
    let n = TILE;
    let mut pot = vec![[0.0f32; 3]; n * n * n];
    for (o, (count, amp)) in [(8usize, 1.0f32), (16, 0.28)].into_iter().enumerate() {
        let r = |x: usize, y: usize, z: usize, k: usize| hash((((z % count) * count + y % count) * count + x % count) as u32 * 3 + k as u32 + seed.wrapping_mul(31) + o as u32 * 100_003) * 2.0 - 1.0;
        let step = n / count;
        par::chunks(&mut pot, n * n, |z, out| for (i, v) in out.iter_mut().enumerate() {
            let c = [i % n, i / n, z];
            let b = c.map(|v| v / step);
            // Quadratic B-splines: smooth slopes, no grid pattern.
            let w: [[f32; 3]; 3] = std::array::from_fn(|k| { let f = (c[k] % step) as f32 / step as f32; [0.5 * (1.0 - f) * (1.0 - f), 0.75 - (f - 0.5) * (f - 0.5), 0.5 * f * f] });
            for a in 0..3 { for e in 0..3 { for g in 0..3 { let m = w[0][g] * w[1][e] * w[2][a] * amp; for (k, q) in v.iter_mut().enumerate() { *q += m * r(b[0] + g, b[1] + e, b[2] + a, k); } } } }
        });
    }
    let at = |x: usize, y: usize, z: usize| pot[((z % n) * n + y % n) * n + x % n];
    let mut out = vec![[0.0f32; 3]; n * n * n];
    par::chunks(&mut out, n * n, |z, o| for (i, v) in o.iter_mut().enumerate() {
        let (x, y) = (i % n, i / n);
        let (dx, dy, dz) = (sub(at(x + 1, y, z), at(x + n - 1, y, z)), sub(at(x, y + 1, z), at(x, y + n - 1, z)), sub(at(x, y, z + 1), at(x, y, z + n - 1)));
        *v = [dy[2] - dz[1], dz[0] - dx[2], dx[1] - dy[0]];
    });
    let rms = (out.iter().map(|v| crate::shapes::dot(*v, *v) as f64).sum::<f64>() / out.len() as f64 / 3.0).sqrt() as f32;
    out.iter_mut().for_each(|v| *v = mul(*v, 1.0 / rms));
    out
}
#[inline(always)]
fn tile(t: &[V3], g: V3) -> V3 {
    let f = g.map(|v| v.floor());
    let i: [usize; 3] = f.map(|v| (v as i32).rem_euclid(TILE as i32) as usize);
    let w: V3 = std::array::from_fn(|k| g[k] - f[k]);
    let at = |x: usize, y: usize, z: usize| t[(((i[2] + z) % TILE) * TILE + (i[1] + y) % TILE) * TILE + (i[0] + x) % TILE];
    let l = |a: V3, b: V3, t: f32| -> V3 { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) };
    l(l(l(at(0, 0, 0), at(1, 0, 0), w[0]), l(at(0, 1, 0), at(1, 1, 0), w[0]), w[1]), l(l(at(0, 0, 1), at(1, 0, 1), w[0]), l(at(0, 1, 1), at(1, 1, 1), w[0]), w[1]), w[2])
}

fn fine(d: Dim, k: usize) -> Dim { Dim { x: d.x * k, y: d.y * k, z: d.z * k } }

impl GasSim {
    pub fn new(mut spec: Gas) -> Result<Self, String> {
        if !(spec.cell > 0.0) || spec.size.iter().any(|s| !(*s >= spec.cell * 16.0)) { return Err("a gas needs `size` of at least 16 cells each way, and a `cell` above 0".into()); }
        if !(1..=4).contains(&spec.detail) { return Err("`detail` is 1 to 4".into()); }
        if spec.sources.is_empty() { return Err("a gas needs at least one of `sources`".into()); }
        for s in &mut spec.sources { s.shape.prepare(spec.cell)?; if s.shape.bounds(0.0).is_none() { return Err("a source needs a shape with an end: box, sphere, cylinder or mesh".into()); } }
        for s in &mut spec.solids { s.prepare(spec.cell)?; }
        for g in &mut spec.guides { g.prepare(spec.cell)?; }
        let mut closed = [false; 6];
        for o in &spec.closed { let k = ["x-", "x+", "y-", "y+", "z-", "z+"].iter().position(|s| s == o).ok_or(format!("`closed` has \"{o}\"; use x-, x+, y-, y+, z-, z+"))?; closed[k] = true; }
        let whole: [usize; 3] = std::array::from_fn(|k| ((spec.size[k] / spec.cell / BIT as f32).round() as usize).max(2) * BIT);
        let cells = whole.iter().product::<usize>() * spec.detail.pow(3);
        if cells > 1_500_000_000 { return Err(format!("{} million cells of smoke is more than this can hold; use a larger `cell` or less `detail`", cells / 1_000_000)); }
        let d = Dim { x: 0, y: 0, z: 0 };
        let tile = swirls(spec.seed);
        Ok(GasSim { spec, whole, d, at: [0; 3], faces: [0, 1, 2].map(|a| Faces::new(Dim { x: 1, y: 1, z: 1 }, a)), q: vec![], press: Pressure::new(Dim { x: 4, y: 4, z: 4 }), p: vec![], kind: vec![], wall: vec![], rest: [vec![], vec![]], tile, closed, t: 0.0, steps: 0, fast: 0.0, clock: [0.0; 6], mirror: None })
    }
    fn place(&self, g: V3) -> V3 { std::array::from_fn(|k| self.spec.low[k] + (g[k] + self.at[k] as f32) * self.spec.cell) }
    fn units(&self, p: V3) -> V3 { std::array::from_fn(|k| (p[k] - self.spec.low[k]) / self.spec.cell - self.at[k] as f32) }

    /// The box of cells that hold anything, and those the sources fill now, with room to move in.
    fn fit(&mut self, dt: f32) {
        let (mut lo, mut hi) = ([usize::MAX; 3], [0usize; 3]);
        let k = self.spec.detail;
        if !self.q.is_empty() {
            let (f, d, q) = (fine(self.d, k), self.d, &self.q);
            let rows: Vec<([usize; 3], [usize; 3])> = par::map(d.z, |z| {
                let (mut a, mut b) = ([usize::MAX; 3], [0; 3]);
                for zz in z * k..(z + 1) * k { for y in 0..f.y { let r = f.at(0, y, zz); let row = &q[r..r + f.x]; if let Some(first) = row.iter().position(|v| there(v)) { let last = row.iter().rposition(|v| there(v)).unwrap_or(first); for (j, (p, e)) in [(first / k, last / k), (y / k, y / k), (z, z)].into_iter().enumerate() { a[j] = a[j].min(p); b[j] = b[j].max(e + 1); } } } }
                (a, b)
            });
            for (a, b) in rows { for j in 0..3 { if a[j] < b[j] { lo[j] = lo[j].min(a[j] + self.at[j]); hi[j] = hi[j].max(b[j] + self.at[j]); } } }
        }
        for s in &self.spec.sources { if self.t >= s.from && self.t < s.to { if let Some((a, b)) = s.shape.bounds(self.t) { for j in 0..3 { let e = |v: f32| ((v - self.spec.low[j]) / self.spec.cell).clamp(0.0, self.whole[j] as f32 - 1.0) as usize; lo[j] = lo[j].min(e(a[j])); hi[j] = hi[j].max(e(b[j]) + 1); } } } }
        if lo[0] == usize::MAX { return; }
        let room = 7 + (self.fast * dt / self.spec.cell).ceil().min(6.0) as usize;
        let a: [usize; 3] = std::array::from_fn(|j| lo[j].saturating_sub(room) / BIT * BIT);
        let b: [usize; 3] = std::array::from_fn(|j| ((hi[j] + room).div_ceil(BIT) * BIT).min(self.whole[j]));
        let had: [usize; 3] = std::array::from_fn(|j| self.at[j] + [self.d.x, self.d.y, self.d.z][j]);
        // Keep the box while it fits and is not far too large: moving it costs a copy.
        let fits = self.d.x > 0 && (0..3).all(|j| self.at[j] <= a[j] && had[j] >= b[j]) && (0..3).map(|j| b[j] - a[j] + 2 * BIT).product::<usize>() * 2 > self.d.len();
        if fits { return; }
        let n: [usize; 3] = std::array::from_fn(|j| (b[j] - a[j]).max(2 * BIT).min(self.whole[j]));
        let a: [usize; 3] = std::array::from_fn(|j| a[j].min(self.whole[j] - n[j]));
        self.resize(a, Dim { x: n[0], y: n[1], z: n[2] });
    }

    fn resize(&mut self, at: [usize; 3], d: Dim) {
        let (old, od) = (self.at, self.d);
        let k = self.spec.detail;
        fn moved<T: Copy + Send + Sync>(v: &[T], od: Dim, old: [usize; 3], nd: Dim, new: [usize; 3], scale: usize, empty: T) -> Vec<T> {
            let mut out = vec![empty; nd.len()];
            if v.is_empty() { return out; }
            par::chunks(&mut out, nd.slab(), |z, o| {
                let zo = (z + new[2] * scale) as isize - (old[2] * scale) as isize;
                if zo < 0 || zo as usize >= od.z { return; }
                for y in 0..nd.y {
                    let yo = (y + new[1] * scale) as isize - (old[1] * scale) as isize;
                    if yo < 0 || yo as usize >= od.y { continue; }
                    let shift = (new[0] * scale) as isize - (old[0] * scale) as isize;
                    let a = (-shift).max(0) as usize; let b = (od.x as isize - shift).clamp(0, nd.x as isize) as usize;
                    if a < b { let s = od.at((a as isize + shift) as usize, yo as usize, zo as usize); o[y * nd.x + a..y * nd.x + b].copy_from_slice(&v[s..s + b - a]); }
                }
            });
            out
        }
        self.q = moved(&self.q, fine(od, k), old, fine(d, k), at, k, [0.0; 4]);
        for a in 0..3 { let mut f = Faces::new(d, a); if od.x > 0 { f.v = moved(&self.faces[a].v, self.faces[a].d, old, f.d, at, 1, self.spec.wind[a]); } else { f.v.fill(self.spec.wind[a]); } self.faces[a] = f; }
        for r in &mut self.rest {
            // Rest places are kept in cells of the whole space, so they survive a move of the box.
            *r = moved(r, od, old, d, at, 1, [f32::NAN; 3]);
            par::chunks(r, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { if v[0].is_nan() { *v = [(i % d.x + at[0]) as f32 + 0.5, (i / d.x + at[1]) as f32 + 0.5, (z + at[2]) as f32 + 0.5]; } });
        }
        self.at = at; self.d = d;
        self.p = vec![0.0; d.len()];
        self.kind = vec![WET; d.len()];
        self.wall = vec![1e9; d.len()];
        self.press = Pressure::new(d);
        self.walls();
    }

    fn walls(&mut self) {
        let d = self.d;
        let mut w = std::mem::take(&mut self.wall);
        if !self.spec.solids.is_empty() { par::chunks(&mut w, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let p = self.place([(i % d.x) as f32 + 0.5, (i / d.x) as f32 + 0.5, z as f32 + 0.5]); *v = self.spec.solids.iter().map(|s| s.distance(p, self.t)).fold(1e9, f32::min); }); }
        let n = [d.x, d.y, d.z];
        // A side of the box is open unless it is a closed side of the whole space.
        let shut: [bool; 6] = std::array::from_fn(|j| self.closed[j] && if j % 2 == 0 { self.at[j / 2] == 0 } else { self.at[j / 2] + n[j / 2] == self.whole[j / 2] });
        par::chunks(&mut self.kind, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let c = [i % d.x, i / d.x, z]; *v = if w[z * d.slab() + i] < 0.0 { WALL } else if (0..3).any(|k| (c[k] == 0 && !shut[k * 2]) || (c[k] + 1 == n[k] && !shut[k * 2 + 1])) { AIR } else { WET }; });
        self.wall = w;
    }

    fn feed(&mut self, dt: f32) {
        let (d, k, cell) = (self.d, self.spec.detail, self.spec.cell);
        let f = fine(d, k);
        for (n, s) in self.spec.sources.clone().iter().enumerate() {
            if self.t < s.from || self.t >= s.to { continue; }
            let Some((a, b)) = s.shape.bounds(self.t) else { continue };
            let (a, b) = (self.units(a), self.units(b));
            let patch = if s.patch > 0.0 { s.patch } else { cell * 4.0 };
            let (z0, z1) = ((a[2].max(0.0) * k as f32) as usize, ((b[2] + 1.0) * k as f32).clamp(0.0, f.z as f32) as usize);
            let mut q = std::mem::take(&mut self.q);
            let me = &*self;
            let rate = 1.0 - (-dt * 30.0f32).exp();
            par::chunks(&mut q, f.slab(), |z, o| {
                if z < z0 || z >= z1 { return; }
                for y in (a[1].max(0.0) * k as f32) as usize..((b[1] + 1.0) * k as f32).clamp(0.0, f.y as f32) as usize { for x in (a[0].max(0.0) * k as f32) as usize..((b[0] + 1.0) * k as f32).clamp(0.0, f.x as f32) as usize {
                    let p = me.place([(x as f32 + 0.5) / k as f32, (y as f32 + 0.5) / k as f32, (z as f32 + 0.5) / k as f32]);
                    let e = s.shape.distance(p, me.t);
                    if e > 0.0 { continue; }
                    // Patches drift upwards through the source, so it flickers and never repeats.
                    let g = [p[0] / patch * 8.0, (p[1] / patch - me.t * 1.7) * 8.0, p[2] / patch * 8.0 + n as f32 * 17.0 + me.t * 3.1];
                    let v = (1.0 - s.uneven) + s.uneven * (0.5 + 0.9 * tile(&me.tile, g)[0]).clamp(0.0, 1.6);
                    let v = v * (-e / (0.75 * cell)).min(1.0);
                    let c = &mut o[y * f.x + x];
                    for (j, w) in [(SMOKE, s.smoke), (HEAT, s.heat), (FUEL, s.fuel)] { let w = w * v; if w > c[j] { c[j] += (w - c[j]) * rate; } }
                } }
            });
            self.q = q;
            let strong = len(s.velocity);
            if s.velocity != [0.0; 3] || s.shape.moves() {
                for ax in 0..3 {
                    let fd = self.faces[ax].d;
                    let mut v = std::mem::take(&mut self.faces[ax].v);
                    let me = &*self;
                    let off = me.faces[ax].off;
                    par::chunks(&mut v, fd.slab(), |z, o| {
                        if (z as f32) < a[2] - 1.0 || z as f32 > b[2] + 1.0 { return; }
                        for y in a[1].max(0.0) as usize..((b[1] + 2.0) as usize).min(fd.y) { for x in a[0].max(0.0) as usize..((b[0] + 2.0) as usize).min(fd.x) {
                            let p = me.place([x as f32 + off[0], y as f32 + off[1], z as f32 + off[2]]);
                            if s.shape.distance(p, me.t) < 0.0 { let g = [p[0] / patch * 8.0, (p[1] / patch - me.t * 1.7) * 8.0, p[2] / patch * 8.0 + me.t * 5.3]; let w = s.velocity[ax] + s.shape.velocity(p, me.t)[ax] + 0.45 * s.uneven * strong * tile(&me.tile, g)[ax]; let c = &mut o[y * fd.x + x]; *c += (w - *c) * rate; }
                        } }
                    });
                    self.faces[ax].v = v;
                }
            }
        }
    }

    /// Fuel burns where it is, gives heat and glowing soot, and leaves smoke. Everything cools.
    fn react(&mut self, dt: f32) -> Vec<f32> {
        let (d, k) = (self.d, self.spec.detail);
        let f = fine(d, k);
        let s = &self.spec;
        let burnt = 1.0 - (-s.burn * dt).exp();
        let thin = (-s.fade * dt).exp();
        let mix = (-0.35 * s.cool * dt).exp();
        let mut swell = vec![0.0f32; d.len()];
        let parts: Vec<std::sync::Mutex<(&mut [Q], &mut [f32])>> = self.q.chunks_mut(f.slab() * k).zip(swell.chunks_mut(d.slab())).map(std::sync::Mutex::new).collect();
        par::run(d.z, |z| {
            let mut g = parts[z].lock().expect("layer");
            let (q, w) = &mut *g;
            for (i, c) in q.iter_mut().enumerate() {
                if !there(c) { *c = [0.0; 4]; continue; }
                let b = c[FUEL] * burnt;
                if b > 1e-6 {
                    // Fuel burns where it meets just enough air, and there it is as hot as flames get, however thin
                    // the mix: a trace of fuel still burns hot.
                    let hot = s.warmth * c[FUEL] / (c[FUEL] + 0.05);
                    if hot > c[HEAT] { c[HEAT] += (hot - c[HEAT]) * (1.0 - (-3.0 * s.burn * dt).exp()); }
                    c[FUEL] -= b; c[FLAME] += b * 2.2; c[SMOKE] += b * s.soot;
                    let (x, y) = (i % f.x / k, i % f.slab() / f.x / k);
                    w[y * d.x + x] += b;
                }
                // Glowing takes heat away with the fourth power of the temperature.
                let r = c[HEAT] / 1500.0;
                c[HEAT] = c[HEAT] / (1.0 + 2.2 * s.cool * dt * 3.0 * r * r * r).powf(1.0 / 3.0) * mix;
                // Soot glows until it has burnt or cooled.
                c[FLAME] *= (-dt / s.glow * (1.0 + 1.4 * (1.0 - r).max(0.0))).exp();
                c[SMOKE] *= thin;
            }
        });
        drop(parts);
        let per = s.expand / (k * k * k) as f32 / dt;
        swell.iter_mut().for_each(|v| *v *= per);
        // What swells thins out: the same smoke and fuel in more space, as hot as before.
        par::chunks(&mut self.q, f.slab() * k, |z, o| for y in 0..d.y { for x in 0..d.x { let w = swell[d.at(x, y, z)]; if w > 0.0 { let less = (-w * dt).exp(); for c in 0..k { for b in 0..k { let r = (c * f.y + y * k + b) * f.x + x * k; for e in &mut o[r..r + k] { e[SMOKE] *= less; e[FUEL] *= less; e[FLAME] *= less; } } } } } });
        swell
    }

    fn forces(&mut self, dt: f32) {
        let (d, k) = (self.d, self.spec.detail);
        let f = fine(d, k);
        // Weight of each cell of motion: the mean of its smoke cells.
        let mut push = vec![0.0f32; d.len()];
        let q = &self.q;
        let s = &self.spec;
        let share = 1.0 / (k * k * k) as f32;
        par::chunks(&mut push, d.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() {
            let (x, y) = (i % d.x, i / d.x);
            let (mut h, mut m) = (0.0, 0.0);
            for c in 0..k { for b in 0..k { let r = f.at(x * k, y * k + b, z * k + c); for e in &q[r..r + k] { h += e[HEAT]; m += e[SMOKE]; } } }
            // Thin hot air takes less space: past a few hundred kelvins it cannot get much lighter.
            let t = h * share / AIR_T;
            *v = s.lift * t / (1.0 + 0.35 * t) - s.weight * m * share;
        });
        for a in 0..3 {
            let g = -s.gravity[a] * dt;
            if g == 0.0 { continue; }
            let fd = self.faces[a].d;
            let step = [1, d.x, d.slab()][a];
            // The open rim has no pressure to hold it: nothing may push it.
            let air = &self.kind;
            par::chunks(&mut self.faces[a].v, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() {
                let p = [i % fd.x, i / fd.x, z];
                if p[a] == 0 || p[a] == [d.x, d.y, d.z][a] { continue; }
                let c = d.at(p[0], p[1], p[2]);
                if air[c] == AIR || air[c - step] == AIR { continue; }
                *v += g * 0.5 * (push[c] + push[c - step]);
            });
        }
        if self.spec.swirl > 0.0 { self.curl(dt); }
        if !self.spec.guides.is_empty() {
            for a in 0..3 {
                let mut v = std::mem::take(&mut self.faces[a].v);
                let me = &*self;
                let (fd, off) = (me.faces[a].d, me.faces[a].off);
                // Each face knows its own part of the motion; the other two are near enough for a push.
                par::chunks(&mut v, fd.slab(), |z, o| for (i, e) in o.iter_mut().enumerate() { let g = [(i % fd.x) as f32 + off[0], (i / fd.x) as f32 + off[1], z as f32 + off[2]]; let mut w = [0.0; 3]; for b in 0..3 { w[b] = if b == a { *e } else { me.faces[b].read(&me.faces[b].v, g) }; } *e = crate::guide::steer(&me.spec.guides, me.place(g), w, me.t, dt, me.spec.cell)[a]; });
                self.faces[a].v = v;
            }
        }
    }

    fn centre(&self, c: usize) -> V3 {
        let d = self.d;
        let (x, y, z) = (c % d.x, c / d.x % d.y, c / d.slab());
        let [u, v, w] = &self.faces;
        [0.5 * (u.v[u.d.at(x, y, z)] + u.v[u.d.at(x + 1, y, z)]), 0.5 * (v.v[v.d.at(x, y, z)] + v.v[v.d.at(x, y + 1, z)]), 0.5 * (w.v[w.d.at(x, y, z)] + w.v[w.d.at(x, y, z + 1)])]
    }

    /// Push swirls towards their middle, so the grid does not wear them out (Fedkiw et al. 2001).
    fn curl(&mut self, dt: f32) {
        let d = self.d;
        let slab = d.slab();
        let inside = |c: usize| { let p = [c % d.x, c / d.x % d.y, c / slab]; p[0] > 0 && p[1] > 0 && p[2] > 0 && p[0] + 1 < d.x && p[1] + 1 < d.y && p[2] + 1 < d.z };
        let me = &*self;
        let mut mid = vec![[0.0f32; 3]; d.len()];
        par::chunks(&mut mid, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { *v = me.centre(z * slab + i); });
        let mut w = vec![[0.0f32; 3]; d.len()];
        par::chunks(&mut w, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { let c = z * slab + i; if !inside(c) { continue; } let (x, y, e) = (sub(mid[c + 1], mid[c - 1]), sub(mid[c + d.x], mid[c - d.x]), sub(mid[c + slab], mid[c - slab])); *v = [0.5 * (y[2] - e[1]), 0.5 * (e[0] - x[2]), 0.5 * (x[1] - y[0])]; });
        let mut push = vec![[0.0f32; 3]; d.len()];
        // Per step a share of the swirl that grows with how far things move: the grid eats in the same measure.
        let far = self.fast * dt / self.spec.cell;
        let much = self.spec.swirl * 0.12 * far.min(3.0);
        par::chunks(&mut push, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { let c = z * slab + i; if !inside(c) { continue; } let g = [len(w[c + 1]) - len(w[c - 1]), len(w[c + d.x]) - len(w[c - d.x]), len(w[c + slab]) - len(w[c - slab])]; let l = len(g); if l > 1e-6 { *v = mul(cross(mul(g, 1.0 / l), w[c]), much); } });
        let kind = &self.kind;
        for a in 0..3 {
            let fd = self.faces[a].d;
            let step = [1, d.x, slab][a];
            par::chunks(&mut self.faces[a].v, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let p = [i % fd.x, i / fd.x, z]; if p[a] == 0 || p[a] == [d.x, d.y, d.z][a] { continue; } let c = d.at(p[0], p[1], p[2]); if kind[c] == AIR || kind[c - step] == AIR { continue; } *v += 0.5 * (push[c][a] + push[c - step][a]); });
        }
    }

    fn project(&mut self, swell: &[f32]) {
        let d = self.d;
        let slab = d.slab();
        // Walls and moving things first.
        for a in 0..3 {
            let mut v = std::mem::take(&mut self.faces[a].v);
            let me = &*self;
            let fd = me.faces[a].d;
            let last = [d.x, d.y, d.z][a];
            let off = me.faces[a].off;
            par::chunks(&mut v, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() {
                let p = [i % fd.x, i / fd.x, z];
                let hi = if p[a] < last { Some(d.at(p[0], p[1], p[2])) } else { None };
                let lo = if p[a] > 0 { let mut q = p; q[a] -= 1; Some(d.at(q[0], q[1], q[2])) } else { None };
                match (lo, hi) {
                    (Some(l), Some(h)) => if me.kind[l] == WALL || me.kind[h] == WALL { let w = me.place([p[0] as f32 + off[0], p[1] as f32 + off[1], p[2] as f32 + off[2]]); *v = me.spec.solids.iter().map(|s| (s.distance(w, me.t), s)).min_by(|x, y| x.0.total_cmp(&y.0)).map_or(0.0, |(_, s)| s.velocity(w, me.t)[a]); },
                    // The rim of the box: shut where the space is, else as the air inside moves.
                    (None, Some(h)) => if me.kind[h] != AIR { *v = 0.0; },
                    (Some(l), None) => if me.kind[l] != AIR { *v = 0.0; },
                    _ => {}
                }
            });
            self.faces[a].v = v;
        }
        let me = &*self;
        let [u, v, w] = &self.faces;
        let mut b = vec![0.0f32; d.len()];
        let h = self.spec.cell;
        par::chunks(&mut b, slab, |z, o| for (i, e) in o.iter_mut().enumerate() { let c = z * slab + i; if me.kind[c] != WET { continue; } let (x, y) = (i % d.x, i / d.x); *e = swell[c] * h - (u.v[u.d.at(x + 1, y, z)] - u.v[u.d.at(x, y, z)] + v.v[v.d.at(x, y + 1, z)] - v.v[v.d.at(x, y, z)] + w.v[w.d.at(x, y, z + 1)] - w.v[w.d.at(x, y, z)]); });
        let extra = vec![0.0; d.len()];
        let mut p = std::mem::take(&mut self.p);
        self.press.solve(&self.kind, &b, &extra, &mut p, 2e-3, 30);
        self.p = p;
        let kind = &self.kind;
        let p = &self.p;
        let twice = self.steps % 2 == 1;
        let before: Option<[Vec<f32>; 3]> = twice.then(|| std::array::from_fn(|a| self.faces[a].v.clone()));
        for a in 0..3 {
            let fd = self.faces[a].d;
            let last = [d.x, d.y, d.z][a];
            let step = [1, d.x, slab][a];
            par::chunks(&mut self.faces[a].v, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let q = [i % fd.x, i / fd.x, z]; if q[a] == 0 || q[a] == last { continue; } let c = d.at(q[0], q[1], q[2]); if kind[c] == WALL || kind[c - step] == WALL || (kind[c] == AIR && kind[c - step] == AIR) { continue; } *v -= p[c] - p[c - step]; });
            // Along the rim nothing holds the flow back; and air drawn in from outside starts from rest (or from
            // the wind), not at full speed. Without this the rim would feed the motion until it blew up.
            let wind = self.spec.wind[a];
            par::chunks(&mut self.faces[a].v, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let q = [i % fd.x, i / fd.x, z]; if q[a] == 0 || q[a] == last { continue; } let c = d.at(q[0], q[1], q[2]); let (l, h) = (kind[c - step] == AIR, kind[c] == AIR); if (l && h) || (l && *v > wind) || (h && *v < wind) { *v = wind + (*v - wind) * 0.7; } });
            // The rim lets through what comes.
            let copy = self.faces[a].v.clone();
            let fstep = [1, fd.x, fd.slab()][a];
            par::chunks(&mut self.faces[a].v, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let q = [i % fd.x, i / fd.x, z]; let c = z * fd.slab() + i; if q[a] == 0 { if kind[d.at(q[0], q[1], q[2])] == AIR { *v = copy[c + fstep]; } } else if q[a] == last { let mut r = q; r[a] -= 1; if kind[d.at(r[0], r[1], r[2])] == AIR { *v = copy[c - fstep]; } } });
        }
        self.mirror = before.map(|mut b| {
            for a in 0..3 {
                let (now, fd) = (&self.faces[a].v, self.faces[a].d);
                let last = [d.x, d.y, d.z][a];
                // The rim was copied, not solved: reflecting it would shake it harder every time.
                par::chunks(&mut b[a], fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() { let q = [i % fd.x, i / fd.x, z]; let n = now[z * fd.slab() + i]; *v = if q[a] <= 1 || q[a] + 1 >= last { n } else { 2.0 * n - *v }; });
            }
            b
        });
    }

    #[inline(always)]
    fn flow(&self, g: V3) -> V3 { std::array::from_fn(|a| self.faces[a].read(&self.faces[a].v, g)) }

    fn carry(&mut self, dt: f32) {
        let d = self.d;
        let slab = d.slab();
        let k = self.spec.detail;
        let f = fine(d, k);
        let s = dt / self.spec.cell;
        let me = &*self;
        // Where to come from: a half step, then a full one with the speed found there.
        let from = |g: V3, s: f32| -> V3 { let v = me.flow(g); sub(g, mul(me.flow(sub(g, mul(v, 0.5 * s))), s)) };
        // How far each cell's stuff has come, there and back: worked out once a cell of motion, for its motion and all its smoke.
        let mut come = vec![[0.0f32; 3]; d.len()];
        par::chunks(&mut come, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { let g = [(i % d.x) as f32 + 0.5, (i / d.x) as f32 + 0.5, z as f32 + 0.5]; *v = sub(g, from(g, s)); });

        let new: Vec<Vec<f32>> = (0..3).map(|a| {
            let fa = &me.faces[a];
            let fd = fa.d;
            let what = me.mirror.as_ref().map_or(&fa.v, |m| &m[a]);
            let mut out = vec![0.0f32; fd.len()];
            par::chunks(&mut out, fd.slab(), |z, o| for (i, v) in o.iter_mut().enumerate() {
                let g = [(i % fd.x) as f32 + fa.off[0], (i / fd.x) as f32 + fa.off[1], z as f32 + fa.off[2]];
                let b = sub(g, mix(d, &come, g));
                let one = fa.read(what, b);
                // MacCormack: go there and back, and take out half the error; never past the neighbours.
                let back = fa.read(what, g) - fa.read(what, add(b, mix(d, &come, b)));
                let (i, _) = fa.spot(b);
                let c = fa.d.at(i[0], i[1], i[2]);
                let (y, z) = (fa.d.x, fa.d.slab());
                let n = [c, c + 1, c + y, c + y + 1, c + z, c + z + 1, c + z + y, c + z + y + 1].map(|j| what[j]);
                let (lo, hi) = n.iter().fold((f32::MAX, f32::MIN), |a, b| (a.0.min(*b), a.1.max(*b)));
                *v = (one + 0.5 * back).clamp(lo, hi);
            });
            out
        }).collect();

        // Rest places for the small swirls: two sets, each started again in turn before it is stretched too far.
        let turn = 0.7f32;
        let phase: [f32; 2] = std::array::from_fn(|j| (me.t / turn + 0.5 * j as f32).fract());
        let next: [Vec<V3>; 2] = std::array::from_fn(|j| {
            let fresh = ((me.t + dt) / turn + 0.5 * j as f32).floor() > (me.t / turn + 0.5 * j as f32).floor() || me.steps == 1;
            let mut out = vec![[0.0f32; 3]; d.len()];
            par::chunks(&mut out, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { let g = [(i % d.x) as f32 + 0.5, (i / d.x) as f32 + 0.5, z as f32 + 0.5]; *v = if fresh { [g[0] + me.at[0] as f32, g[1] + me.at[1] as f32, g[2] + me.at[2] as f32] } else { mix(d, &me.rest[j], sub(g, come[z * slab + i])) }; });
            out
        });
        let w = phase.map(|p| 1.0 - (2.0 * p - 1.0).abs());
        let w = { let l = w[0].hypot(w[1]).max(1e-6); [w[0] / l, w[1] / l] };

        // Strength of the small swirls: shear between neighbouring cells breaks up into them (Smagorinsky 1963).
        let mut mid = vec![[0.0f32; 3]; d.len()];
        par::chunks(&mut mid, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { *v = me.centre(z * slab + i); });
        let mut amp = vec![[0.0f32; 1]; d.len()];
        let much = if k > 1 { self.spec.turbulence * 0.24 } else { 0.0 };
        par::chunks(&mut amp, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { let (x, y) = (i % d.x, i / d.x); if x == 0 || y == 0 || z == 0 || x + 1 == d.x || y + 1 == d.y || z + 1 == d.z { continue; } let c = z * slab + i; let mut m = 0.0; for s in [1, d.x, slab] { let e = sub(mid[c + s], mid[c - s]); m += crate::shapes::dot(e, e) * 0.25; } v[0] = m.sqrt() * much; });

        // Smoke, heat and fuel, only near cells that hold some.
        let q = &self.q;
        let mut busy = vec![0u8; d.len()];
        par::chunks(&mut busy, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { let (x, y) = (i % d.x, i / d.x); 'cell: for c in 0..k { for b in 0..k { let r = f.at(x * k, y * k + b, z * k + c); if q[r..r + k].iter().any(there) { *v = 1; break 'cell; } } } });
        let reach = (self.fast * s).ceil().clamp(1.0, 8.0) as usize + 1;
        for a in 0..3 { let old = busy.clone(); let step = [1, d.x, slab][a]; let n = [d.x, d.y, d.z][a]; par::chunks(&mut busy, slab, |z, o| for (i, v) in o.iter_mut().enumerate() { if *v == 1 { continue; } let c = z * slab + i; let p = [i % d.x, i / d.x, z][a]; for r in 1..=reach { if (p >= r && old[c - r * step] == 1) || (p + r < n && old[c + r * step] == 1) { *v = 1; break; } } }); }
        let mut out = vec![[0.0f32; 4]; q.len()];
        let kf = k as f32;
        let rest = &next;
        par::chunks(&mut out, f.slab() * k, |z, o| for y in 0..d.y { for x in 0..d.x {
            let low = d.at(x, y, z);
            if busy[low] == 0 || me.kind[low] == WALL { continue; }
            for c in 0..k { for b in 0..k { for a in 0..k {
                let g = [x as f32 + (a as f32 + 0.5) / kf, y as f32 + (b as f32 + 0.5) / kf, z as f32 + (c as f32 + 0.5) / kf];
                let e = mix(d, &amp, g)[0];
                let small = if e > 1e-4 { let t = |j: usize| tile(&me.tile, mul(mix(d, &rest[j], g), 4.0)); let (p, r) = (t(0), t(1)); mul(add(mul(p, w[0]), mul(r, w[1])), e * s) } else { [0.0; 3] };
                let to = sub(sub(g, mix(d, &come, g)), small);
                let one = mix(f, q, mul(to, kf));
                let (lo, hi) = ends(f, q, mul(to, kf));
                if hi == [0.0; 4] { continue; }
                let r = add(add(to, mix(d, &come, to)), small);
                let (was, now) = (mix(f, q, mul(r, kf)), q[f.at(x * k + a, y * k + b, z * k + c)]);
                let n = &mut o[(c * f.y + y * k + b) * f.x + x * k + a];
                for j in 0..4 { let v = one[j] + 0.5 * (now[j] - was[j]); n[j] = if v < lo[j] || v > hi[j] { one[j] } else { v }; }
            } } }
        } });
        self.q = out;
        self.rest = next;
        for (a, v) in new.into_iter().enumerate() { self.faces[a].v = v; }
    }

    fn step(&mut self, dt: f32) {
        self.steps += 1;
        #[cfg(not(target_arch = "wasm32"))]
        let mut last = std::time::Instant::now();
        #[allow(unused_mut)]
        let mut lap = |_s: &mut Self, _k: usize| { #[cfg(not(target_arch = "wasm32"))] { _s.clock[_k] += last.elapsed().as_secs_f64(); last = std::time::Instant::now(); } };
        self.fit(dt);
        if self.d.x == 0 { self.t += dt; return; }
        if self.spec.solids.iter().any(Shape::moves) { self.walls(); }
        lap(self, 0);
        self.feed(dt);
        lap(self, 1);
        let swell = self.react(dt);
        lap(self, 2);
        self.forces(dt);
        lap(self, 3);
        self.project(&swell);
        self.fast = self.speed();
        lap(self, 4);
        self.carry(dt);
        lap(self, 5);
        self.t += dt;
    }
    pub fn cycles(&self) -> usize { self.press.cycles }
    fn speed(&self) -> f32 { self.faces.iter().map(|f| f.v.iter().fold(0.0f32, |a, b| a.max(b.abs()))).fold(0.0, f32::max) }

    pub fn advance(&mut self, to: f32) {
        while self.t < to - 1e-6 {
            let jet = self.spec.sources.iter().map(|s| len(s.velocity)).fold(0.0, f32::max);
            let dt = (3.5 * self.spec.cell / self.fast.max(jet).max(1e-3)).clamp(1.0 / 2000.0, 1.0 / 30.0).min(to - self.t);
            let dt = if to - self.t > dt && to - self.t < 2.0 * dt { (to - self.t) * 0.5 } else { dt };
            self.step(dt);
        }
        self.t = to;
    }

    /// Totals of smoke, heat, fuel and flame, in cells of motion.
    pub fn totals(&self) -> [f64; 4] { let k = (self.spec.detail as f64).powi(3); std::array::from_fn(|j| self.q.iter().map(|c| f64::from(c[j])).sum::<f64>() / k) }
}

/// Light of a glowing body at 610 nm, against one at 1800 K: the same law the scene draws flames with.
fn shine(kelvin: f32) -> f64 { (-(1.4388e7 / 610.0) * (1.0 / f64::from(kelvin.max(600.0)) - 1.0 / 1800.0)).exp() }

#[inline(always)]
fn there(c: &Q) -> bool { c[SMOKE] > 0.002 || c[HEAT] > 6.0 || c[FUEL] > 0.002 || c[FLAME] > 0.002 }

impl crate::Sim for GasSim {
    fn advance(&mut self, to: f32) { GasSim::advance(self, to); }
    fn frame(&self) -> crate::cache::Frame {
        let mut out = crate::cache::Frame::default();
        let (d, k) = (self.d, self.spec.detail);
        let f = fine(d, k);
        // The part that can be seen.
        let seen = |c: &Q| c[SMOKE] > 0.004 || c[FLAME] > 0.01;
        let rows: Vec<([usize; 3], [usize; 3])> = par::map(f.z, |z| { let (mut a, mut b) = ([usize::MAX; 3], [0; 3]); for y in 0..f.y { let r = f.at(0, y, z); let row = &self.q[r..r + f.x]; if let Some(first) = row.iter().position(seen) { let last = row.iter().rposition(seen).unwrap_or(first); for (j, (p, e)) in [(first, last), (y, y), (z, z)].into_iter().enumerate() { a[j] = a[j].min(p); b[j] = b[j].max(e + 1); } } } (a, b) });
        let (mut a, mut b) = ([usize::MAX; 3], [0usize; 3]);
        for (p, e) in rows { for j in 0..3 { a[j] = a[j].min(p[j]); b[j] = b[j].max(e[j]); } }
        if a[0] >= b[0] { return out; }
        for j in 0..3 { a[j] = a[j].saturating_sub(1); b[j] = (b[j] + 1).min([f.x, f.y, f.z][j]); }
        let n: [usize; 3] = std::array::from_fn(|j| b[j] - a[j]);
        let e = Dim { x: n[0], y: n[1], z: n[2] };
        let cut = |j: usize| -> Vec<f32> { let mut v = vec![0.0f32; e.len()]; par::chunks(&mut v, e.slab(), |z, o| for y in 0..e.y { let r = f.at(a[0], a[1] + y, a[2] + z); for (x, c) in self.q[r..r + e.x].iter().enumerate() { o[y * e.x + x] = c[j]; } }); v };
        let side = self.spec.cell / k as f32;
        let low: V3 = std::array::from_fn(|j| self.spec.low[j] + (self.at[j] * k + a[j]) as f32 * side);
        let high: V3 = std::array::from_fn(|j| low[j] + n[j] as f32 * side);
        let smoke = cut(SMOKE);
        let flame = cut(FLAME);
        let heat = cut(HEAT);
        let top = |v: &[f32]| v.iter().fold(0.0f32, |a, b| a.max(*b));
        // Thin smoke needs steps as fine as thick smoke does: a square root spreads them.
        let root = |v: &[f32]| -> Vec<f32> { v.iter().map(|x| x.max(0.0).sqrt()).collect() };
        out.volume("smoke", n, low, high, &root(&smoke), top(&smoke).max(0.05).sqrt());
        // The motion, coarse: enough to blur the smoke while the shutter is open.
        let [mx, my, mz] = [0, 1, 2].map(|j| (n[j] / k).clamp(2, 128));
        let c = [mx, my, mz];
        let motion: Vec<V3> = (0..mx * my * mz).map(|i| { let p = [i % mx, i / mx % my, i / (mx * my)]; self.flow(std::array::from_fn(|j| (a[j] as f32 + (p[j] as f32 + 0.5) / c[j] as f32 * n[j] as f32) / k as f32)) }).collect();
        let most = motion.iter().flatten().fold(1e-3f32, |a, b| a.max(b.abs()));
        out.unit("motion", 3, &motion.iter().flatten().map(|v| v / most).collect::<Vec<_>>());
        out.blocks.last_mut().expect("motion").shape = c.to_vec();
        out.facts.insert("motion.top".into(), most.into());
        let glow = top(&flame);
        if glow > 0.01 {
            out.volume("flame", n, low, high, &root(&flame), glow.sqrt());
            out.volume("heat", n, low, high, &heat, 2600.0);
            // Light of the fire, for lamps in the scene: where it comes from and how strong it is.
            let (mut s, mut c, mut t, mut up) = (0.0f64, [0.0f64; 3], 0.0f64, 0.0f64);
            for (i, (g, h)) in flame.iter().zip(&heat).enumerate() { if *g > 0.01 { let w = f64::from(*g) * shine(h + AIR_T); s += w; t += w * f64::from(h + AIR_T); up += w * ((i / e.x % e.y) as f64).powi(2); for (j, p) in [i % e.x, i / e.x % e.y, i / e.slab()].into_iter().enumerate() { c[j] += w * p as f64; } } }
            if s > 0.0 { let at: Vec<f64> = (0..3).map(|j| f64::from(low[j]) + (c[j] / s + 0.5) * f64::from(side)).collect(); out.facts.insert("fire".into(), serde_json::json!({"power": s * f64::from(side).powi(3), "at": at, "tall": (up / s - (c[1] / s).powi(2)).max(0.0).sqrt() * f64::from(side), "kelvin": t / s})); }
        }
        out
    }
    fn size(&self) -> serde_json::Value { serde_json::json!({"space": self.whole, "box": [self.d.x, self.d.y, self.d.z], "detail": self.spec.detail, "smoke_cells": self.q.len(), "steps": self.steps}) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sim(j: &str) -> GasSim { GasSim::new(serde_json::from_str(j).unwrap()).unwrap() }

    #[test]
    fn a_warm_puff_rises_and_keeps_its_smoke() {
        let mut s = sim(r#"{"low":[-1,0,-1],"size":[2,4,2],"cell":0.0625,"cool":0,"turbulence":0.5,"sources":[{"shape":{"form":{"sphere":{"r":0.3}},"at":[0,0.6,0]},"smoke":1,"heat":60,"to":0.15,"uneven":0}]}"#);
        s.advance(0.2);
        let a = s.totals();
        let mid = |s: &GasSim| { let f = fine(s.d, 2); let (mut m, mut h) = (0.0, 0.0); for (i, c) in s.q.iter().enumerate() { m += c[0]; h += c[0] * ((i / f.x % f.y) as f32 + 0.5) / 2.0; } (h / m + s.at[1] as f32) * 0.0625 };
        let before = mid(&s);
        s.advance(1.2);
        let b = s.totals();
        println!("smoke {:.1} -> {:.1}, height {before:.2} -> {:.2} m, box {:?}, {} steps", a[0], b[0], mid(&s), s.d, s.steps);
        assert!((b[0] / a[0] - 1.0).abs() < 0.12);
        assert!(mid(&s) > before + 0.4);
    }

    #[test]
    fn a_ring_moves_in_place_without_wearing_out() {
        // Taylor-Green swirls in a closed box: the motion that is left after a while tells how much the grid eats.
        let mut s = sim(r#"{"low":[0,0,0],"size":[1,1,1],"cell":0.03125,"closed":["x-","x+","y-","y+","z-","z+"],"swirl":0,"gravity":[0,0,0],"sources":[{"shape":{"form":{"box":{"half":[0.5,0.5,0.5]}},"at":[0.5,0.5,0.5]},"smoke":0.5,"uneven":0,"to":0.001}]}"#);
        s.advance(0.0005);
        let p = std::f32::consts::PI;
        for a in 0..2 { let f = &mut s.faces[a]; let (d, off) = (f.d, f.off); for i in 0..d.len() { let g = [(i % d.x) as f32 + off[0], (i / d.x % d.y) as f32 + off[1]].map(|v| v / 32.0); f.v[i] = if a == 0 { (2.0 * p * g[0]).sin() * (2.0 * p * g[1]).cos() } else { -(2.0 * p * g[0]).cos() * (2.0 * p * g[1]).sin() }; } }
        let energy = |s: &GasSim| s.faces.iter().flat_map(|f| &f.v).map(|v| f64::from(v * v)).sum::<f64>();
        let a = energy(&s);
        s.fast = 1.0;
        s.advance(1.0);
        println!("energy left after a second: {:.3}", energy(&s) / a);
        assert!(energy(&s) / a > 0.72 && energy(&s) / a < 1.05);
    }

    #[test]
    fn an_explosion_swells_by_its_fuel_and_makes_no_smoke_from_nothing() {
        let mut s = sim(r#"{"low":[-6,0,-6],"size":[12,12,12],"cell":0.1875,"expand":20,"burn":12,"soot":1,"cool":0,"turbulence":0,"swirl":0,"gravity":[0,0,0],"sources":[{"shape":{"form":{"sphere":{"r":0.9}},"at":[0,6,0]},"fuel":1,"uneven":0,"to":0.03}]}"#);
        s.advance(0.031);
        let a = s.totals();
        s.advance(0.6);
        let b = s.totals();
        // All the fuel ends as smoke, and fills the space the gas has grown to.
        let held = b[0] * b[0] * 8.0 / s.q.iter().map(|c| f64::from(c[SMOKE]).powi(2)).sum::<f64>();
        let want = 20.0 * (a[2] + a[0]);
        // Edges mix with the air around, so it takes up some more.
        println!("fuel {:.0}, smoke {:.0} -> {:.0}, in {held:.0} cells of {want:.0}, {} steps, {:.0} m/s", a[2], a[0], b[0], s.steps, s.fast);
        assert!((b[0] / (a[2] + a[0]) - 1.0).abs() < 0.35);
        assert!(held > 0.8 * want && held < 4.0 * want);
    }

    #[test]
    fn fire_burns_its_fuel_and_gets_hot() {
        let mut s = sim(r#"{"low":[-0.6,0,-0.6],"size":[1.2,2.4,1.2],"cell":0.0375,"sources":[{"shape":{"form":{"cylinder":{"r":0.2,"half":0.05}},"at":[0,0.05,0]},"fuel":1}]}"#);
        s.advance(1.5);
        let hot = s.q.iter().fold(0.0f32, |a, b| a.max(b[HEAT]));
        let f = crate::Sim::frame(&s);
        println!("hottest {hot:.0} K above the air, totals {:?}, {} steps, fire {}, {} bytes", s.totals(), s.steps, f.facts["fire"], f.packed().len());
        assert!(hot > 900.0 && hot < 2600.0);
        // A pan of fuel 40 cm wide burns about a metre high (Heskestad 1983); its light comes mostly from the lower part.
        let mid = f.facts["fire"]["at"][1].as_f64().unwrap();
        assert!(mid > 0.1 && mid < 0.8, "{mid}");
    }

    #[test]
    fn the_same_every_time() {
        let run = || { let mut s = sim(r#"{"low":[-1,0,-1],"size":[2,2,2],"cell":0.0625,"wind":[1,0,0],"sources":[{"shape":{"form":{"sphere":{"r":0.2}},"at":[-0.4,0.4,0]},"smoke":1,"heat":200}],"solids":[{"form":{"sphere":{"r":0.25}},"at":[0.2,0.6,0]}]}"#); s.advance(0.8); s };
        let (a, b) = (run(), run());
        assert!(a.q == b.q);
        assert!(a.totals()[0] > 1.0);
        // Nothing inside the ball.
        let f = fine(a.d, 2);
        let inside = a.q.iter().enumerate().filter(|(i, c)| { let g = [(i % f.x) as f32, (i / f.x % f.y) as f32, (i / f.slab()) as f32].map(|v| (v + 0.5) / 2.0); len(sub(a.place(g), [0.2, 0.6, 0.0])) < 0.15 && c[0] > 0.01 }).count();
        assert_eq!(inside, 0);
    }
}
