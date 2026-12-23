//! Solids in convex pieces held together by bonds: they fall, touch, slide, break and come to rest. Contacts are solved with soft
//! constraints in small steps (Catto's "TGS soft"), friction limited together in both directions, warm started; bonds break by blasts, by
//! hits, and under the structure's own weight (a network of springs solved for rest).
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub struct Quick(u64);
impl Hasher for Quick { fn finish(&self) -> u64 { self.0 } fn write(&mut self, b: &[u8]) { for x in b { self.write_u64(u64::from(*x)); } } fn write_u64(&mut self, v: u64) { let h = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95); self.0 = h ^ (h >> 32); } fn write_u32(&mut self, v: u32) { self.write_u64(u64::from(v)); } fn write_usize(&mut self, v: usize) { self.write_u64(v as u64); } fn write_i64(&mut self, v: i64) { self.write_u64(v as u64); } }
type Fast<V> = BuildHasherDefault<V>;
type V3 = [f64; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn len(a: V3) -> f64 { dot(a, a).sqrt() }
fn on(r: &[f64; 9], v: V3) -> V3 { [r[0] * v[0] + r[1] * v[1] + r[2] * v[2], r[3] * v[0] + r[4] * v[1] + r[5] * v[2], r[6] * v[0] + r[7] * v[1] + r[8] * v[2]] }
fn off(r: &[f64; 9], v: V3) -> V3 { [r[0] * v[0] + r[3] * v[1] + r[6] * v[2], r[1] * v[0] + r[4] * v[1] + r[7] * v[2], r[2] * v[0] + r[5] * v[1] + r[8] * v[2]] }

pub struct Piece { pub solid: i32, pub fixed: bool, pub density: f64, pub strength: f64, pub friction: f64, pub bounce: f64, pub centre: V3, pub volume: f64, pub radius: f64, pub points: Vec<V3>, pub planes: Vec<[f64; 4]> }
pub struct Bond { pub a: usize, pub b: usize, pub area: f64, pub at: V3, pub normal: V3, pub strength: f64, pub until: f64 }
pub struct Blast { pub t: f64, pub at: V3, pub radius: f64, pub speed: f64, pub up: f64 }
pub struct Job { pub pieces: Vec<Piece>, /** Pieces of solids; behind them stand things that never move, then things moved from outside. */ pub own: usize, pub first_mover: usize, pub start: Vec<(V3, V3)>, pub bonds: Vec<Bond>, pub blasts: Vec<Blast>, pub frames: usize, pub fps: f64, pub rate: f64, pub steps: f64, pub gravity: f64, pub ground: Option<f64>, pub collapse: bool, /** Place and turn of every mover at every step and one after. */ pub movers: Vec<[f64; 7]> }
pub struct Event { pub t: f64, pub hit: bool, pub at: V3, pub velocity: V3, pub size: f64 }
#[derive(Default)]
pub struct Bake { pub poses: Vec<f32>, pub events: Vec<Event>, pub bodies: usize, pub broken: usize, pub deepest: f64 }

#[derive(Clone)]
struct Body { list: Vec<u32>, com: V3, pos: V3, q: [f64; 4], r: [f64; 9], v: V3, w: V3, im: f64, il: [f64; 9], iw: [f64; 9], still: f64, asleep: bool, mover: i32 }
/// A place where two bodies touch: seen from each body, how far apart, what pressed there last (kept for the next step).
#[derive(Clone, Copy, Default)]
struct Spot { a: V3, b: V3, sep: f64, vn0: f64, id: u32, j: [f32; 3], most: f32 }
/// Bodies `a` and `b` (0 is the ground) along `d[0]`, with two directions across it; its places are `from..from + count` of the list of spots.
#[derive(Clone, Copy)]
struct Contact { a: usize, b: usize, d: [V3; 3], mu: f64, e: f64, key: u64, hot: bool, from: usize, count: usize }
type F4 = [f32; 4];
/// Speed and turning of a body while a step is solved, small enough to stay near the processor.
#[derive(Clone, Copy, Default)]
struct Motion { v: F4, w: F4 }
/// What one direction at one spot does to the turning of both bodies: its leverage, and the turning a unit of push gives.
#[derive(Clone, Copy, Default)]
struct Lever { a: F4, b: F4, ia: F4, ib: F4 }
#[derive(Clone, Copy, Default)]
struct Press { lever: [Lever; 3], mass: [f32; 3], gap: f32, j: [f32; 3], most: f32 }
struct Pair { a: usize, b: usize, d: [F4; 3], ima: f32, imb: f32, mu: f32, hot: bool, from: usize, count: usize }

const SUB: usize = 4; const MARGIN: f64 = 0.012;
fn noise(x: f64, y: f64, z: f64) -> f64 {
    let hash = |a: f64, b: f64, c: f64| -> f64 { let n = (a as i32).wrapping_mul(374_761_393) ^ (b as i32).wrapping_mul(668_265_263) ^ (c as i32).wrapping_mul(1_274_126_177); let n = (n ^ ((n as u32) >> 13) as i32).wrapping_mul(1_103_515_245) as u32; f64::from(n ^ (n >> 16)) / 4_294_967_296.0 };
    let (i, j, k) = (x.floor(), y.floor(), z.floor()); let s = |t: f64| t * t * (3.0 - 2.0 * t); let (u, v, w) = (s(x - i), s(y - j), s(z - k)); let l = |a: f64, b: f64, t: f64| a + (b - a) * t; let g = |dx: f64, dy: f64, dz: f64| hash(i + dx, j + dy, k + dz); l(l(l(g(0.0, 0.0, 0.0), g(1.0, 0.0, 0.0), u), l(g(0.0, 1.0, 0.0), g(1.0, 1.0, 0.0), u), v), l(l(g(0.0, 0.0, 1.0), g(1.0, 0.0, 1.0), u), l(g(0.0, 1.0, 1.0), g(1.0, 1.0, 1.0), u), v), w)
}
impl Body {
    fn set_r(&mut self) { let [x, y, z, w] = self.q; self.r = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w), 2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w), 2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)]; }
    fn set_i(&mut self) { if self.im == 0.0 { return; } let (r, l) = (&self.r, &self.il); let mut t = [0.0; 9]; for i in 0..3 { for j in 0..3 { t[i * 3 + j] = r[i * 3] * l[j] + r[i * 3 + 1] * l[3 + j] + r[i * 3 + 2] * l[6 + j]; } } for i in 0..3 { for j in 0..3 { self.iw[i * 3 + j] = t[i * 3] * r[j * 3] + t[i * 3 + 1] * r[j * 3 + 1] + t[i * 3 + 2] * r[j * 3 + 2]; } } }
    fn world(&self, p: V3) -> V3 { let q = on(&self.r, sub(p, self.com)); [q[0] + self.pos[0], q[1] + self.pos[1], q[2] + self.pos[2]] }
    fn speed_at(&self, p: V3) -> V3 { let c = cross(self.w, sub(p, self.pos)); [self.v[0] + c[0], self.v[1] + c[1], self.v[2] + c[2]] }
}
/// Rest space of A into rest space of B.
fn relate(a: &Body, b: &Body) -> [f64; 12] { let t = sub(a.pos, b.pos); let mut m = [0.0; 12]; for i in 0..3 { for j in 0..3 { m[i * 4 + j] = b.r[i] * a.r[j] + b.r[3 + i] * a.r[3 + j] + b.r[6 + i] * a.r[6 + j]; } m[i * 4 + 3] = b.r[i] * t[0] + b.r[3 + i] * t[1] + b.r[6 + i] * t[2] + b.com[i] - m[i * 4] * a.com[0] - m[i * 4 + 1] * a.com[1] - m[i * 4 + 2] * a.com[2]; } m }
fn moved(m: &[f64; 12], p: V3) -> V3 { [m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3], m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7], m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11]] }
fn over(f: &[f64; 4], p: V3) -> f64 { f[0] * p[0] + f[1] * p[1] + f[2] * p[2] - f[3] }
/// A face of one piece as the other piece sees it.
fn seen(m: &[f64; 12], f: &[f64; 4]) -> [f64; 4] { [m[0] * f[0] + m[4] * f[1] + m[8] * f[2], m[1] * f[0] + m[5] * f[1] + m[9] * f[2], m[2] * f[0] + m[6] * f[1] + m[10] * f[2], f[3] - m[3] * f[0] - m[7] * f[1] - m[11] * f[2]] }
/// The face that separates best, and by how much: `m` takes the corners to where the faces are, `middle` is their middle there. No corner is
/// farther out than the middle, so a face the middle is well behind cannot win; the face the middle is farthest out from is the best guess.
fn facing(planes: &[[f64; 4]], pts: &[V3], m: &[f64; 12], middle: V3, margin: f64) -> (f64, usize) { let (mut best, mut which) = (-1e9, 0); let mut out = [0.0; 64]; let mut first = 0; for (i, f) in planes.iter().enumerate() { let s = over(f, middle); if i < 64 { out[i] = s; }
if s > over(&planes[first], middle) { first = i; } } for q in 0..=planes.len() { let f = if q == 0 { first } else { q - 1 }; if (q > 0 && f == first) || (f < 64 && out[f] <= best) { continue; } let g = seen(m, &planes[f]); let mut low = 1e9; for p in pts { let s = over(&g, *p); if s < low { low = s; if low < best { break; } } }
if low > best { best = low; which = f; if best > margin { break; } } } (best, which) }

struct World<'a> { job: &'a mut Job, bodies: Vec<Body>, body_of: Vec<usize>, links: Vec<Vec<u32>>, live: Vec<Contact>, spots: Vec<Spot>, old: HashMap<u64, (u32, u32), Fast<Quick>>, was: Vec<Spot>, seps: HashMap<u64, u32, Fast<Quick>>, ahead: Vec<f64>, cp: Vec<(V3, f64, u32)>, dirty: Vec<usize>, out: Bake, t: f64 }
impl World<'_> {
    fn mass_of(&self, p: usize) -> f64 { self.job.pieces[p].volume * self.job.pieces[p].density }
    fn make(&self, list: Vec<u32>, from: Option<&Body>) -> Body {
        let ps = &self.job.pieces; let held = list.iter().any(|p| ps[*p as usize].fixed); let (mut com, mut mass) = ([0.0; 3], 0.0); for p in &list { let m = self.mass_of(*p as usize); mass += m; for k in 0..3 { com[k] += ps[*p as usize].centre[k] * m; } } for c in &mut com { *c /= mass; }
        let mut i = [0.0; 6]; for p in &list { let q = &ps[*p as usize]; let k = self.mass_of(*p as usize) / q.points.len() as f64; for pt in &q.points { let [x, y, z]: V3 = std::array::from_fn(|a| (pt[a] - q.centre[a]) * 0.77 + q.centre[a] - com[a]); i[0] += k * (y * y + z * z); i[1] += k * (x * x + z * z); i[2] += k * (x * x + y * y); i[3] -= k * x * y; i[4] -= k * x * z; i[5] -= k * y * z; } }
        let (a, b, c, d, e, f) = (i[0], i[3], i[4], i[1], i[5], i[2]); let det = a * (d * f - e * e) - b * (b * f - c * e) + c * (b * e - c * d); let il = if held || det == 0.0 { [0.0; 9] } else { let g = 1.0 / det; let (m, n, o) = ((c * e - b * f) * g, (b * e - c * d) * g, (b * c - a * e) * g); [(d * f - e * e) * g, m, n, m, (a * f - c * c) * g, o, n, o, (a * d - b * b) * g] };
        let mut b = Body { list, com, pos: com, q: [0.0, 0.0, 0.0, 1.0], r: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], v: [0.0; 3], w: [0.0; 3], im: if held { 0.0 } else { 1.0 / mass }, il, iw: [0.0; 9], still: 0.0, asleep: false, mover: -1 };
        if let Some(f) = from { let r = on(&f.r, sub(com, f.com)); b.pos = std::array::from_fn(|k| f.pos[k] + r[k]); b.q = f.q; b.r = f.r; if !held { let c = cross(f.w, r); b.v = std::array::from_fn(|k| f.v[k] + c[k]); b.w = f.w; } } b.set_i(); b
    }
    fn clusters(&self, set: &[u32]) -> Vec<Vec<u32>> { let mut left: HashSet<u32, Fast<Quick>> = set.iter().copied().collect(); let mut out = vec![]; for s in set { if !left.remove(s) { continue; } let mut c = vec![*s]; let mut i = 0; while i < c.len() { for l in &self.links[c[i] as usize] { let b = &self.job.bonds[*l as usize]; if b.until.is_finite() { continue; } let q = if b.a == c[i] as usize { b.b } else { b.a } as u32; if left.remove(&q) { c.push(q); } } i += 1; } out.push(c); } out }
    fn snap(&mut self, i: usize) { let b = &mut self.job.bonds[i]; if b.until.is_finite() { return; } b.until = self.t; let (a, at, size) = (b.a, b.at, b.area); self.out.broken += 1; let k = self.body_of[a]; if !self.dirty.contains(&k) { self.dirty.push(k); } let w = self.bodies[k].world(at); let velocity = self.bodies[k].speed_at(w); self.out.events.push(Event { t: self.t, hit: false, at: w, velocity, size }); }
    fn split(&mut self) { for k in std::mem::take(&mut self.dirty) { let mut parts = self.clusters(&self.bodies[k].list); if parts.len() == 1 { continue; } parts.sort_by_key(|p| std::cmp::Reverse(p.len())); let from = self.bodies[k].clone(); for (i, c) in parts.into_iter().enumerate() { let b = self.make(c, Some(&from)); if i == 0 { self.bodies[k] = b; } else { for p in &b.list { self.body_of[*p as usize] = self.bodies.len(); } self.bodies.push(b); } } } }
    /// Which bonds give way under the weight of what hangs on them.
    fn weigh(&mut self, k: usize) {
        let ids = self.bodies[k].list.clone(); let n = ids.len(); let slot: HashMap<u32, usize, Fast<Quick>> = ids.iter().enumerate().map(|(i, p)| (*p, i)).collect(); let held: Vec<bool> = ids.iter().map(|p| self.job.pieces[*p as usize].fixed).collect(); let mut es = vec![]; for p in &ids { for l in &self.links[*p as usize] { let c = &self.job.bonds[*l as usize]; if c.until.is_finite() || c.a != *p as usize { continue; } let far = len(sub(self.job.pieces[c.a].centre, self.job.pieces[c.b].centre)); es.push((slot[&(c.a as u32)], slot[&(c.b as u32)], c.area / far.max(0.01), *l as usize)); } }
        let (mut x, mut r, mut diag, mut z, mut d, mut ad) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]); for (i, j, k, _) in &es { diag[*i] += k; diag[*j] += k; } let (mut rz, mut total) = (0.0, 0.0); let safe = |v: f64| if v == 0.0 { 1.0 } else { v }; for i in 0..n { if held[i] { continue; } r[i] = self.mass_of(ids[i] as usize) * self.job.gravity; total += r[i]; z[i] = r[i] / safe(diag[i]); d[i] = z[i]; rz += r[i] * z[i]; }
        if total == 0.0 { return; } let stop = rz * 1e-8;
        for _ in 0..220 { if rz <= stop { break; } ad.fill(0.0); for (i, j, k, _) in &es { let f = k * (d[*i] - d[*j]); ad[*i] += f; ad[*j] -= f; } let mut dad = 0.0; for i in 0..n { if held[i] { ad[i] = 0.0; } dad += d[i] * ad[i]; }
        if dad <= 0.0 { break; } let a = rz / dad; let mut nz = 0.0; for i in 0..n { if held[i] { continue; } x[i] += a * d[i]; r[i] -= a * ad[i]; z[i] = r[i] / safe(diag[i]); nz += r[i] * z[i]; } let be = nz / rz; rz = nz; for i in 0..n { d[i] = z[i] + be * d[i]; } }
        let (mut worst, mut which, mut fail) = (1.0, None, vec![]); for (i, j, k, l) in &es { let c = &self.job.bonds[*l]; let gap = x[*i] - x[*j]; let down = c.normal[1].abs(); let squeezed = gap * (self.job.pieces[c.a].centre[1] - self.job.pieces[c.b].centre[1]) > 0.0 && down > 0.6; let limit = c.area * c.strength * if squeezed { 10.0 } else { 1.0 - 0.4 * (1.0 - down) }; let s = (k * gap).abs() / limit; if s > 1.6 { fail.push(*l); } else if s > worst { worst = s; which = Some(*l); } }
        if fail.is_empty() { fail.extend(which); } for l in fail { self.snap(l); }
    }
    fn touch(&mut self, pa: usize, pb: usize, margin: f64) {
        let (ka, kb) = (self.body_of[pa], self.body_of[pb]); let (p, q) = (&self.job.pieces[pa], &self.job.pieces[pb]); let (a, b) = (&self.bodies[ka], &self.bodies[kb]); let key = (pa * self.job.pieces.len() + pb) as u64; let ab = relate(a, b); let hint = self.seps.get(&key).map_or(0, |f| *f as usize); let hint = if hint < q.planes.len() { hint } else { 0 };
        // A ball around the piece is quicker to rule out than its corners.
        let (ca, r) = (moved(&ab, p.centre), p.radius + margin); if over(&q.planes[hint], ca) > r { return; }
        if let Some(f) = q.planes.iter().position(|f| over(f, ca) > r) { self.seps.insert(key, f as u32); return; } let ba = relate(b, a); let (cb, r) = (moved(&ba, q.centre), q.radius + margin); if p.planes.iter().any(|f| over(f, cb) > r) { return; } let (s1, f1) = facing(&q.planes, &p.points, &ab, ca, margin); if s1 > margin { self.seps.insert(key, f1 as u32); return; }
        let (s2, f2) = facing(&p.planes, &q.points, &ba, cb, margin); if s2 > margin { return; }
        // The face that separates most; points of the other piece near it, and its own corners inside the other piece.
        let swap = s2 > s1 + 1e-4; let (rp, inc, to, ip, f, back) = if swap { (p, &q.points, &ba, &q.planes, f2, &ab) } else { (q, &p.points, &ab, &p.planes, f1, &ba) }; let pl = &rp.planes; let face = pl[f]; let from = seen(to, &face); let cp = &mut self.cp; cp.clear(); let (mut deep, mut di) = (1e9, 0);
        for (i, x) in inc.iter().enumerate() { let s = over(&from, *x); if s < deep { deep = s; di = i; }
        if s > margin || cp.len() > 40 { continue; } let x = moved(to, *x); if pl.iter().enumerate().all(|(g, h)| g == f || over(h, x) <= 0.004) { cp.push((x, s, i as u32)); } } for (i, x) in rp.points.iter().enumerate() { if cp.len() >= 60 { break; }
        if over(&face, *x).abs() > 0.002 { continue; } let y = moved(back, *x); let mut most = -1e9f64; for g in ip { most = most.max(over(g, y)); if most >= 0.004 { break; } }
        if most < 0.004 { cp.push((*x, deep.max(most), 1024 + i as u32)); } }
        if cp.is_empty() { let mut x = moved(to, inc[di]); for _ in 0..4 { for (g, h) in pl.iter().enumerate() { if g == f { continue; } let s = over(h, x); if s > 0.0 { for k in 0..3 { x[k] -= s * h[k]; } } } } cp.push((x, deep, 4095)); }
        // Five are enough: the deepest, and those farthest from the ones kept.
        if cp.len() > 5 { let mut keep = vec![(0..cp.len()).min_by(|a, b| cp[*a].1.total_cmp(&cp[*b].1)).expect("some")]; while keep.len() < 5 { let far = |i: usize| keep.iter().map(|k| { let d = sub(cp[i].0, cp[*k].0); dot(d, d) }).fold(1e9, f64::min); let Some(b) = (0..cp.len()).map(|i| (far(i), i)).filter(|v| v.0 > 0.0).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1))) else { break }; keep.push(b.1); } keep.sort_unstable(); *cp = keep.iter().map(|k| cp[*k]).collect(); }
        let r = if swap { a } else { b }; let n = on(&r.r, [face[0], face[1], face[2]]); let n = if swap { n } else { n.map(|v| -v) }; let r = r.clone_frame(); self.emit(ka, kb, key, n, Some(r), pa, Some(pb));
    }
    fn emit(&mut self, ka: usize, kb: usize, key: u64, n: V3, frame: Option<(V3, V3, [f64; 9])>, pa: usize, pb: Option<usize>) {
        let (a, b) = (&self.bodies[ka], &self.bodies[kb]); let was = self.old.get(&key).map(|(i, n)| &self.was[*i as usize..(*i + *n) as usize]); let from = self.spots.len(); let (ma, mb) = (&self.job.pieces[pa], pb.map_or(&self.job.pieces[pa], |p| &self.job.pieces[p])); self.spots.extend(self.cp.iter().map(|(x, sep, id)| { let w = frame.map_or(*x, |(com, pos, r)| { let q = on(&r, sub(*x, com)); [q[0] + pos[0], q[1] + pos[1], q[2] + pos[2]] }); let mut s = Spot { a: off(&a.r, sub(w, a.pos)), b: if kb == 0 { w } else { off(&b.r, sub(w, b.pos)) }, sep: *sep, id: *id, ..Spot::default() }; if let Some(o) = was.and_then(|c| c.iter().find(|p| p.id == *id)) { s.j = o.j; } s })); let (t, u) = tangents(n); self.live.push(Contact { a: ka, b: kb, d: [n, t, u], mu: (ma.friction * mb.friction).sqrt(), e: ma.bounce.max(mb.bounce), key, hot: false, from, count: self.cp.len() });
    }
    fn on_ground(&mut self, p: usize, ground: f64) { let k = self.body_of[p]; let b = &self.bodies[k]; self.cp.clear(); for (i, x) in self.job.pieces[p].points.iter().enumerate() { let w = b.world(*x); let s = w[1] - ground; if s < MARGIN + self.ahead[p] && self.cp.len() < 8 { self.cp.push((w, s, i as u32)); } }
    if !self.cp.is_empty() { let n = self.job.pieces.len(); self.emit(k, 0, (n * n + p) as u64, [0.0, -1.0, 0.0], None, p, None); } }
}
impl Body { fn clone_frame(&self) -> (V3, V3, [f64; 9]) { (self.com, self.pos, self.r) } }

fn tangents(n: V3) -> (V3, V3) { let t = if n[0].abs() > 0.6 { let l = (n[1] * n[1] + n[0] * n[0]).sqrt(); [-n[1] / l, n[0] / l, 0.0] } else { let l = (n[2] * n[2] + n[1] * n[1]).sqrt(); [0.0, -n[2] / l, n[1] / l] }; (t, cross(n, t)) }
/// How fast the two points part along a direction.
fn parting(a: &Body, b: &Body, ra: V3, rb: V3, d: V3) -> f64 { let (x, y) = (cross(a.w, ra), cross(b.w, rb)); (b.v[0] + y[0] - a.v[0] - x[0]) * d[0] + (b.v[1] + y[1] - a.v[1] - x[1]) * d[1] + (b.v[2] + y[2] - a.v[2] - x[2]) * d[2] }
fn arms(a: &Body, b: &Body, s: &Spot) -> (V3, V3) { (on(&a.r, s.a), on(&b.r, s.b)) }
fn gap(a: &Body, b: &Body, ra: V3, rb: V3, n: V3) -> f64 { (b.pos[0] + rb[0] - a.pos[0] - ra[0]) * n[0] + (b.pos[1] + rb[1] - a.pos[1] - ra[1]) * n[1] + (b.pos[2] + rb[2] - a.pos[2] - ra[2]) * n[2] }
fn two(l: &mut [Motion], a: usize, b: usize) -> (&mut Motion, &mut Motion) { let [x, y] = l.get_disjoint_mut([a, b]).expect("two bodies"); (x, y) }

fn small(v: V3) -> F4 { [v[0] as f32, v[1] as f32, v[2] as f32, 0.0] }
fn wide(v: F4) -> V3 { [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])] }
#[inline(always)]
fn dot4(a: &F4, b: &F4) -> f32 { let p: F4 = std::array::from_fn(|i| a[i] * b[i]); (p[0] + p[2]) + (p[1] + p[3]) }
#[inline(always)]
fn add4(a: &mut F4, k: f32, b: &F4) { for i in 0..4 { a[i] += k * b[i]; } }
#[inline(always)]
fn parts(a: &Motion, b: &Motion, d: &F4, l: &Lever) -> f32 { let v: F4 = std::array::from_fn(|i| b.v[i] - a.v[i]); dot4(d, &v) + dot4(&l.b, &b.w) - dot4(&l.a, &a.w) }
#[inline(always)]
fn press(a: &mut Motion, b: &mut Motion, c: &Pair, k: usize, l: &Lever, j: f32) { add4(&mut a.v, -j * c.ima, &c.d[k]); add4(&mut a.w, -j, &l.ia); add4(&mut b.v, j * c.imb, &c.d[k]); add4(&mut b.w, j, &l.ib); }
struct Soft { rate: f32, mass: f32, imp: f32 }
/// Give back what pressed a moment ago.
fn warm(m: &mut [Motion], pairs: &[Pair], presses: &mut [Press]) { for c in pairs { let (a, b) = two(m, c.a, c.b); for s in &mut presses[c.from..c.from + c.count] { if c.hot { s.j = [0.0; 3]; continue; } for k in 0..3 { press(a, b, c, k, &s.lever[k], s.j[k]); } } } }
fn solve(m: &mut [Motion], pairs: &[Pair], presses: &mut [Press], soft: &Soft, h: f32, bias: bool) {
    for c in pairs { let (a, b) = two(m, c.a, c.b); for s in &mut presses[c.from..c.from + c.count] {
        let g = s.gap; let slide = |a: &mut Motion, b: &mut Motion, s: &mut Press| { let lim = c.mu * s.j[0]; let (w1, w2) = (s.j[1], s.j[2]); let mut j1 = w1 - s.mass[1] * parts(a, b, &c.d[1], &s.lever[1]); let mut j2 = w2 - s.mass[2] * parts(a, b, &c.d[2], &s.lever[2]); let l = (j1 * j1 + j2 * j2).sqrt(); if l > lim { j1 *= lim / l; j2 *= lim / l; } s.j[1] = j1; s.j[2] = j2; press(a, b, c, 1, &s.lever[1], j1 - w1); press(a, b, c, 2, &s.lever[2], j2 - w2); };
        // The last pass settles the pressing first, so that friction is limited by what really presses.
        if bias { slide(a, b, s); } let (mut e, mut ms, mut is) = (0.0, 1.0, 0.0); if g > 0.0 { e = g / h; } else if bias { e = (soft.rate * (g + 0.0005).min(0.0)).max(-3.0); ms = soft.mass; is = soft.imp; } let was = s.j[0]; let now = (was - s.mass[0] * ms * (parts(a, b, &c.d[0], &s.lever[0]) + e) - is * was).max(0.0); s.j[0] = now; s.most = s.most.max(now); press(a, b, c, 0, &s.lever[0], now - was); if !bias { slide(a, b, s); }
    } }
}

/// The whole movement, frame by frame: place and turn of every piece.
pub fn run(job: &mut Job) -> Bake {
    let n = job.pieces.len(); let own = job.own; let dt = 1.0 / job.steps; let h = dt / SUB as f64; let (frames, fps, rate, grav, ground, collapse) = (job.frames, job.fps, job.rate, job.gravity, job.ground, job.collapse); let mut links = vec![vec![]; n]; for (i, b) in job.bonds.iter().enumerate() { links[b.a].push(i as u32); links[b.b].push(i as u32); } let movers = n - job.first_mover; let first_mover = job.first_mover; job.blasts.sort_by(|a, b| a.t.total_cmp(&b.t));
    let nobody = Body { list: vec![], com: [0.0; 3], pos: [0.0; 3], q: [0.0, 0.0, 0.0, 1.0], r: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], v: [0.0; 3], w: [0.0; 3], im: 0.0, il: [0.0; 9], iw: [0.0; 9], still: 0.0, asleep: false, mover: -1 };
    let mut w = World { job, bodies: vec![nobody], body_of: vec![0; n], links, live: vec![], spots: vec![], old: HashMap::default(), was: vec![], seps: HashMap::default(), ahead: vec![0.0; n], cp: vec![], dirty: vec![], out: Bake { poses: vec![0.0; own * 7 * frames], ..Bake::default() }, t: 0.0 };
    for k in 0..w.job.start.len() { let mine: Vec<u32> = (0..own).filter(|p| w.job.pieces[*p].solid == k as i32).map(|p| p as u32).collect(); for c in w.clusters(&mine) { let mut b = w.make(c, None); if b.im > 0.0 { (b.v, b.w) = w.job.start[k]; } for p in &b.list { w.body_of[*p as usize] = w.bodies.len(); } w.bodies.push(b); } } for p in own..n { let mut b = w.make(vec![p as u32], None); if p >= first_mover { b.mover = (p - first_mover) as i32; b.com = [0.0; 3]; } w.body_of[p] = w.bodies.len(); w.bodies.push(b); }
    let om = 2.0 * std::f64::consts::PI * 30f64.min(0.25 / h); let zeta = 10.0; let a1 = 2.0 * zeta + h * om; let a2 = h * om * a1; let a3 = 1.0 / (1.0 + a2); let soft = Soft { rate: (om / a1) as f32, mass: (a2 * a3) as f32, imp: a3 as f32 }; let (mut motion, mut pairs, mut presses): (Vec<Motion>, Vec<Pair>, Vec<Press>) = (vec![], vec![], vec![]);
    let total = (((frames - 1) as f64 / fps) * rate * w.job.steps).ceil() as usize + 1; let mut next = 0; let mut bi = 0; let mut settle = true; let mut centre = vec![[0.0; 3]; n]; let mean = w.job.pieces[..own].iter().map(|p| p.radius).sum::<f64>() / own.max(1) as f64; let cell = (mean * 2.2).max(0.05); let mut deepest = 0.0f64;
    let record = |w: &mut World<'_>, f: usize| { for p in 0..own { let b = &w.bodies[w.body_of[p]]; let c = on(&b.r, b.com); let at = (f * own + p) * 7; for k in 0..3 { w.out.poses[at + k] = (b.pos[k] - c[k]) as f32; } for k in 0..4 { w.out.poses[at + 3 + k] = b.q[k] as f32; } } };
    for step in 0..=total {
        let t = step as f64 * dt; let shown = t / rate; w.t = shown; while next < frames && shown >= next as f64 / fps - 1e-9 { record(&mut w, next); next += 1; }
        if next >= frames { break; }
        while bi < w.job.blasts.len() && w.job.blasts[bi].t * rate <= t + 1e-9 {
            let (c, radius, speed, up) = { let b = &w.job.blasts[bi]; (b.at, b.radius, b.speed, b.up) }; bi += 1; for i in 0..w.job.bonds.len() { let b = &w.job.bonds[i]; if b.until.is_finite() { continue; } let x = w.bodies[w.body_of[b.a]].world(b.at); if len(sub(x, c)) < radius * (0.75 + 0.5 * noise(x[0] * 3.0, x[1] * 3.0, x[2] * 3.0)) { w.snap(i); } } w.split();
            for b in &mut w.bodies { if b.im == 0.0 { continue; } let d = [b.pos[0] - c[0], b.pos[1] - c[1] + up * radius, b.pos[2] - c[2]]; let l = len(d); if l > radius * 3.0 { continue; } let size = (1.0 / b.im / 2400.0).cbrt(); let k = speed * ((radius / l.max(radius * 0.4)).powi(2) * 1.2).min(1.0) * (0.35 / (size + 0.12)).min(1.6); let d = d.map(|v| v / l.max(1e-9)); for q in 0..3 { b.v[q] += d[q] * k; } b.w[0] += d[2] * k * 0.6; b.w[2] -= d[0] * k * 0.6; b.w[1] += (noise(l * 9.0, k, 1.0) - 0.5) * k; b.asleep = false; b.still = 0.0; } settle = true;
        }
        for b in &mut w.bodies { if b.mover < 0 { continue; } let (x, y) = (w.job.movers[step * movers + b.mover as usize], w.job.movers[(step + 1) * movers + b.mover as usize]); b.pos = [x[0], x[1], x[2]]; b.q = [x[3], x[4], x[5], x[6]]; b.set_r(); b.v = std::array::from_fn(|i| (y[i] - x[i]) / dt); let (p, q) = ([y[3], y[4], y[5], y[6]], [-x[3], -x[4], -x[5], x[6]]); let mut d = [p[3] * q[0] + p[0] * q[3] + p[1] * q[2] - p[2] * q[1], p[3] * q[1] - p[0] * q[2] + p[1] * q[3] + p[2] * q[0], p[3] * q[2] + p[0] * q[1] - p[1] * q[0] + p[2] * q[3], p[3] * q[3] - p[0] * q[0] - p[1] * q[1] - p[2] * q[2]]; if d[3] < 0.0 { d = d.map(|v| -v); } b.w = std::array::from_fn(|i| 2.0 * d[i] / dt); }
        // Neighbours from a grid whose cells are as wide as a usual piece; two pieces are compared only in the first cell they share.
        for p in 0..n { let b = &w.bodies[w.body_of[p]]; centre[p] = b.world(w.job.pieces[p].centre); w.ahead[p] = ((len(b.v) + len(b.w) * w.job.pieces[p].radius) * dt).min(0.25); } std::mem::swap(&mut w.was, &mut w.spots); w.spots.clear(); w.old.clear(); for c in w.live.drain(..) { w.old.insert(c.key, (c.from as u32, c.count as u32)); }
        let reach: Vec<f64> = (0..n).map(|p| w.job.pieces[p].radius + MARGIN + w.ahead[p]).collect(); let active: Vec<bool> = (0..n).map(|p| { let b = &w.bodies[w.body_of[p]]; (b.im > 0.0 && !b.asleep) || b.mover >= 0 }).collect(); let mut index: HashMap<i64, usize, Fast<Quick>> = HashMap::default(); let mut cells: Vec<([i64; 3], Vec<u32>)> = vec![]; let mut low = vec![[0i64; 3]; n]; let mut big = vec![]; for p in 0..n { if w.job.pieces[p].radius > cell * 6.0 { big.push(p); continue; } let lo: [i64; 3] = std::array::from_fn(|k| ((centre[p][k] - reach[p]) / cell).floor() as i64); low[p] = lo; let hi: [i64; 3] = std::array::from_fn(|k| ((centre[p][k] + reach[p]) / cell).floor() as i64); for i in lo[0]..=hi[0] { for j in lo[1]..=hi[1] { for k in lo[2]..=hi[2] { let q = ((i + 1024) * 2048 + j + 1024) * 2048 + k + 1024; let c = *index.entry(q).or_insert_with(|| { cells.push(([i, j, k], vec![])); cells.len() - 1 }); cells[c].1.push(p as u32); } } } }
        let mut close: Vec<(usize, usize)> = vec![]; let mut test = |w: &World<'_>, p: usize, q: usize| { let (a, b) = (p.min(q), p.max(q)); if (!active[a] && !active[b]) || w.body_of[a] == w.body_of[b] { return; } let (x, y) = (&w.bodies[w.body_of[a]], &w.bodies[w.body_of[b]]); if x.im == 0.0 && y.im == 0.0 && x.mover < 0 && y.mover < 0 { return; } let d = sub(centre[a], centre[b]); if dot(d, d) > (reach[a] + reach[b]).powi(2) { return; } close.push((a, b)); };
        for (at, l) in &cells { for i in 0..l.len() { for j in i + 1..l.len() { let (p, q) = (l[i] as usize, l[j] as usize); if (0..3).all(|k| low[p][k].max(low[q][k]) == at[k]) { test(&w, p, q); } } } } for (i, p) in big.iter().enumerate() { for q in 0..n { if !big[..=i].contains(&q) { test(&w, *p, q); } } } for (a, b) in close { let m = MARGIN + w.ahead[a] + w.ahead[b]; w.touch(a, b, m); }
        if let Some(g) = ground { for p in 0..own { let b = &w.bodies[w.body_of[p]]; if b.im > 0.0 && !b.asleep && centre[p][1] - w.job.pieces[p].radius < g + MARGIN + w.ahead[p] { w.on_ground(p, g); } } }
        // What sleeps wakes when something moving touches it.
        for i in 0..w.live.len() { let (a, b) = (w.live[i].a, w.live[i].b); if b == 0 { continue; } let quick = |b: &Body| len(b.v) + 0.3 * len(b.w) > 0.35; let (qa, qb) = (quick(&w.bodies[a]), quick(&w.bodies[b])); if w.bodies[a].asleep && qb { w.bodies[a].asleep = false; w.bodies[a].still = 0.0; }
        if w.bodies[b].asleep && qa { w.bodies[b].asleep = false; w.bodies[b].still = 0.0; } }
        let saved: Vec<f64> = w.bodies.iter().map(|b| b.im).collect(); for b in &mut w.bodies { if b.asleep { b.im = 0.0; } }
        { let (bodies, live, spots) = (&mut w.bodies, &mut w.live, &mut w.spots); let hf = h as f32; pairs.clear(); presses.clear();
            for c in live.iter_mut() { let (a, b) = (&bodies[c.a], &bodies[c.b]); for s in &mut spots[c.from..c.from + c.count] { let (x, y) = arms(a, b, s); s.vn0 = parting(a, b, x, y, c.d[0]); s.sep -= gap(a, b, x, y, c.d[0]); let v = [parting(a, b, x, y, [1.0, 0.0, 0.0]), parting(a, b, x, y, [0.0, 1.0, 0.0]), parting(a, b, x, y, [0.0, 0.0, 1.0])]; if len(v) > 0.7 { c.hot = true; } presses.push(Press { j: s.j, ..Press::default() }); } pairs.push(Pair { a: c.a, b: c.b, d: c.d.map(small), ima: a.im as f32, imb: b.im as f32, mu: c.mu as f32, hot: c.hot, from: c.from, count: c.count }); }
            motion.clear(); motion.extend(bodies.iter().map(|b| Motion { v: small(b.v), w: small(b.w) }));
            for _ in 0..SUB {
                for (b, m) in bodies.iter_mut().zip(&mut motion) { if b.im > 0.0 { m.v[1] -= (grav * h) as f32; let damp = (1.0 - hf * 0.12).min(90.0 / dot4(&m.w, &m.w).sqrt().max(1.0)); for v in &mut m.w { *v *= damp; } b.set_i(); } }
                for c in live.iter() { let (a, b) = (&bodies[c.a], &bodies[c.b]); for (s, p) in spots[c.from..c.from + c.count].iter().zip(&mut presses[c.from..c.from + c.count]) { let (ra, rb) = arms(a, b, s); for k in 0..3 { let (x, y) = (cross(ra, c.d[k]), cross(rb, c.d[k])); let (ix, iy) = (if a.im > 0.0 { on(&a.iw, x) } else { [0.0; 3] }, if b.im > 0.0 { on(&b.iw, y) } else { [0.0; 3] }); let v = a.im + b.im + dot(x, ix) + dot(y, iy); p.mass[k] = if v > 0.0 { (1.0 / v) as f32 } else { 0.0 }; p.lever[k] = Lever { a: small(x), b: small(y), ia: small(ix), ib: small(iy) }; } p.gap = (s.sep + gap(a, b, ra, rb, c.d[0])) as f32; } }
                warm(&mut motion, &pairs, &mut presses); solve(&mut motion, &pairs, &mut presses, &soft, hf, true);
                for (b, m) in bodies.iter_mut().zip(&motion) { if b.im == 0.0 && b.mover < 0 { continue; } let (v, o) = (wide(m.v), wide(m.w)); for i in 0..3 { b.pos[i] += h * v[i]; } let [x, y, z, s] = b.q; let f = h / 2.0; b.q = [x + f * (o[0] * s + o[1] * z - o[2] * y), y + f * (o[1] * s + o[2] * x - o[0] * z), z + f * (o[2] * s + o[0] * y - o[1] * x), s + f * (-o[0] * x - o[1] * y - o[2] * z)]; let l = b.q.iter().map(|v| v * v).sum::<f64>().sqrt(); b.q = b.q.map(|v| v / l); b.set_r(); }
                // Places that were apart have moved; those already touching stay touching.
                for c in live.iter() { let (a, b) = (&bodies[c.a], &bodies[c.b]); for (s, p) in spots[c.from..c.from + c.count].iter().zip(&mut presses[c.from..c.from + c.count]) { if p.gap > 0.0 { let (x, y) = arms(a, b, s); p.gap = (s.sep + gap(a, b, x, y, c.d[0])) as f32; } } }
                solve(&mut motion, &pairs, &mut presses, &soft, hf, false);
            }
            for (c, p) in live.iter().zip(&pairs) { if c.e <= 0.0 { continue; } let (a, b) = two(&mut motion, c.a, c.b); for (s, q) in spots[c.from..c.from + c.count].iter().zip(&mut presses[c.from..c.from + c.count]) { if s.vn0 > -1.0 || q.most <= 0.0 { continue; } let was = q.j[0]; let now = (was - q.mass[0] * (parts(a, b, &p.d[0], &q.lever[0]) + (c.e * s.vn0) as f32)).max(0.0); q.j[0] = now; press(a, b, p, 0, &q.lever[0], now - was); } }
            for (s, p) in spots.iter_mut().zip(&presses) { s.j = p.j; s.most = p.most; } for (b, m) in bodies.iter_mut().zip(&motion) { if b.im > 0.0 { b.v = wide(m.v); b.w = wide(m.w); } }
            for (b, im) in bodies.iter_mut().zip(saved) { b.im = im; } }
        // What the contacts did: hard hits break bonds and are told of, for sound and dust.
        let mut hit_by = vec![0.0; own]; let nn = (n * n) as u64; for c in &w.live {
            let pts = &w.spots[c.from..c.from + c.count]; let j: f64 = pts.iter().map(|s| f64::from(s.most)).sum(); let (pa, pb) = if c.key >= nn { ((c.key - nn) as usize, None) } else { ((c.key / n as u64) as usize, Some((c.key % n as u64) as usize)) }; let fast = pts.iter().map(|s| s.vn0).fold(0.0, f64::min); let struck = pb.and_then(|b| if pa >= first_mover { Some((b, pa)) } else if b >= first_mover { Some((pa, b)) } else { None }).filter(|(p, _)| *p < own && w.bodies[w.body_of[*p]].im == 0.0 && !w.job.pieces[*p].fixed && fast < -0.2 && pts.iter().any(|s| s.sep < 0.01 - fast * dt));
            if let Some((p, m)) = struck { let area: f64 = w.links[p].iter().map(|l| &w.job.bonds[*l as usize]).filter(|b| !b.until.is_finite()).map(|b| b.area).sum(); let q = &w.job.pieces[p]; hit_by[p] += q.strength * area * h * (1.01 + fast * fast / 12.0); w.out.events.push(Event { t: shown, hit: true, at: w.bodies[w.body_of[p]].world(q.centre), velocity: w.bodies[w.body_of[m]].v, size: q.volume * q.density * -fast }); }
            let (a, b) = (&w.bodies[c.a], &w.bodies[c.b]); if fast < -0.6 { if pa < own { hit_by[pa] += j; }
            if let Some(p) = pb.filter(|p| *p < own) { hit_by[p] += j; }
            if j > 4.0 && fast < -1.2 { let r = on(&a.r, pts[0].a); w.out.events.push(Event { t: shown, hit: true, at: [a.pos[0] + r[0], a.pos[1] + r[1], a.pos[2] + r[2]], velocity: a.v, size: j }); } }
            if b.mover < 0 { for s in pts { let (x, y) = arms(a, b, s); deepest = deepest.min(s.sep + gap(a, b, x, y, c.d[0])); } }
        }
        for p in 0..own { if hit_by[p] == 0.0 { continue; } let area: f64 = w.links[p].iter().map(|l| &w.job.bonds[*l as usize]).filter(|b| !b.until.is_finite()).map(|b| b.area).sum(); if area == 0.0 { continue; } let pressure = hit_by[p] / h / area; let strength = w.job.pieces[p].strength; if pressure <= strength { continue; } let mut wave = vec![p]; let mut done: HashSet<usize, Fast<Quick>> = wave.iter().copied().collect(); let mut left = ((pressure / strength).log2() / 1.6).min(4.0); let mut ring = 0; while left > 0.0 && ring < 4 { let mut more = vec![]; for q in &wave { for l in w.links[*q].clone() { let l = l as usize; let b = &w.job.bonds[l]; if b.until.is_finite() { continue; } let to = if b.a == *q { b.b } else { b.a }; if ring == 0 || noise(l as f64 * 1.7, f64::from(ring), 3.0) < left * 0.6 { w.snap(l); }
        if done.insert(to) { more.push(to); } } } wave = more; ring += 1; left -= 1.0; } }
        if !w.dirty.is_empty() { w.split(); settle = true; }
        if collapse && settle && step % 2 == 0 { let before = w.out.broken; for k in 1..w.bodies.len() { let b = &w.bodies[k]; if b.im == 0.0 && b.mover < 0 && b.list.len() > 1 && !b.asleep { w.weigh(k); } }
        if !w.dirty.is_empty() { w.split(); } settle = w.out.broken != before; }
        for b in &mut w.bodies { if b.im == 0.0 || b.asleep { continue; } let e = len(b.v) + 0.3 * len(b.w); b.still = if e < 0.09 { b.still + dt } else { 0.0 }; if b.still > 0.4 { b.asleep = true; b.v = [0.0; 3]; b.w = [0.0; 3]; } }
    }
    while next < frames { record(&mut w, next); next += 1; } let mut out = w.out; out.bodies = w.bodies.len() - 1 - (n - own); out.deepest = -deepest; out
}
