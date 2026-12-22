//! Forms: solids described by how far a point is from them, blended, carved, bent and repeated, then made into a mesh.
//!
//! A form is a tree in JSON. `{"round": 0.1}` parts and a `soft` joint give the melted look of clay; `soft: 0` keeps
//! edges sharp, and the mesh keeps them too (dual contouring, Ju and others 2002).
use kinema_sim::par;
use serde::Deserialize;

pub type V3 = [f32; 3];
pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, s: f32) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
pub fn mad(a: V3, b: V3, s: f32) -> V3 { [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s] }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn len(a: V3) -> f32 { dot(a, a).sqrt() }
pub fn unit(a: V3) -> V3 { let l = len(a); if l > 1e-20 { mul(a, 1.0 / l) } else { [0.0, 1.0, 0.0] } }

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Kind {
    /// Radius.
    Ball(f32),
    /// Full sizes.
    Box(V3),
    /// Radii.
    Egg(V3),
    /// Radius and height, along y.
    Rod(f32, f32),
    /// Radius below, above, and height.
    Cone(f32, f32, f32),
    /// Radius of the ring and of the tube, lying flat.
    Ring(f32, f32),
    /// Points with a radius each: limbs, handles, roots. Smooth through them.
    Tube(Vec<[f32; 4]>),
    /// An outline in x and y, and how deep it goes along z.
    Slab(Vec<[f32; 2]>, f32),
    /// An outline of radius and height turned about y.
    Turned(Vec<[f32; 2]>),
    /// Parts joined.
    All(Vec<()>),
    /// The first, less all the others.
    Cut(Vec<()>),
    /// Only what all have in common.
    Common(Vec<()>),
}

/// A form ready to be measured.
#[derive(Clone, Debug)]
pub struct Node { kind: Kind, at: V3, turn: [V3; 3], size: f32, round: f32, soft: f32, shell: f32, mirror: [bool; 3], repeat: Option<([u32; 3], V3)>, around: u32, twist: f32, bend: f32, rough: Option<(f32, f32, f32)>, /** Layers of roughness that are coarse enough to be seen. */ layers: f32, pub colour: Option<V3>, kids: Vec<Node>, /** Of the whole, for skipping what is far. */ mid: V3, reach: f32 }
const KINDS: [&str; 12] = ["ball", "box", "egg", "rod", "cone", "ring", "tube", "slab", "turned", "all", "cut", "common"];
const MODS: [&str; 14] = ["at", "turn", "size", "round", "soft", "shell", "mirror", "repeat", "step", "around", "twist", "bend", "rough", "colour"];
impl Node {
    pub fn read(v: &serde_json::Value) -> Result<Node, String> {
        let o = v.as_object().ok_or("a form is an object, like {\"ball\": 0.5, \"at\": [0, 1, 0]}")?; let names: Vec<&String> = o.keys().filter(|k| KINDS.contains(&k.as_str())).collect(); if names.len() != 1 { return Err(format!("a form needs one of {}; this has {}", KINDS.join(", "), o.keys().cloned().collect::<Vec<_>>().join(", "))); } if let Some(k) = o.keys().find(|k| !KINDS.contains(&k.as_str()) && !MODS.contains(&k.as_str())) { return Err(format!("{k} is not known; a form takes {}", MODS.join(", "))); }
        let name = names[0].as_str(); let body = &o[name]; let num = |k: &str, or: f32| -> Result<f32, String> { match o.get(k) { None => Ok(or), Some(x) => x.as_f64().map(|v| v as f32).ok_or(format!("{k} is a number")) } }; let vec3 = |x: &serde_json::Value, k: &str| -> Result<V3, String> { serde_json::from_value(x.clone()).map_err(|_| format!("{k} is three numbers")) };
        let mut kids = vec![]; let kind = if matches!(name, "all" | "cut" | "common") { for k in body.as_array().ok_or(format!("{name} takes a list of forms"))? { kids.push(Node::read(k)?); } if kids.is_empty() { return Err(format!("{name} is empty")); } match name { "all" => Kind::All(vec![]), "cut" => Kind::Cut(vec![]), _ => Kind::Common(vec![]) } } else { serde_json::from_value(serde_json::json!({name: body})).map_err(|e| format!("{name}: {e}"))? };
        let turn = o.get("turn").map_or(Ok([0.0; 3]), |x| vec3(x, "turn"))?.map(f32::to_radians); let (sx, cx) = turn[0].sin_cos(); let (sy, cy) = turn[1].sin_cos(); let (sz, cz) = turn[2].sin_cos(); let m = [[cy * cz, cy * sz, -sy], [sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy], [cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy]];
        let mirror = o.get("mirror").and_then(|x| x.as_str()).map_or([false; 3], |s| [s.contains('x'), s.contains('y'), s.contains('z')]); let repeat = match o.get("repeat") { None => None, Some(x) => Some((serde_json::from_value(x.clone()).map_err(|_| "repeat is three whole numbers")?, vec3(o.get("step").ok_or("repeat needs step")?, "step")?)) }; let rough = match o.get("rough") { None => None, Some(x) => { let r: V3 = vec3(x, "rough (height, size, sharpness)")?; Some((r[0], r[1], r[2])) } }; let colour = o.get("colour").map(|x| vec3(x, "colour")).transpose()?;
        let mut n = Node { kind, at: o.get("at").map_or(Ok([0.0; 3]), |x| vec3(x, "at"))?, turn: m, size: num("size", 1.0)?, round: num("round", 0.0)?, soft: num("soft", 0.0)?, shell: num("shell", 0.0)?, layers: 5.0, mirror, repeat, around: num("around", 0.0)? as u32, twist: num("twist", 0.0)?.to_radians(), bend: num("bend", 0.0)?.to_radians(), rough, colour, kids, mid: [0.0; 3], reach: 0.0 };
        if n.size <= 0.0 { return Err("size is above 0".into()); } let (lo, hi) = n.span(); n.mid = mul(add(lo, hi), 0.5); n.reach = len(sub(hi, lo)) * 0.5; if let Some(c) = n.colour { for k in &mut n.kids { k.tint(c); } if !n.kids.is_empty() { n.colour = None; } } Ok(n)
    }
    /// A colour for every part that has none of its own.
    fn tint(&mut self, c: V3) { if self.kids.is_empty() { self.colour.get_or_insert(c); } for k in &mut self.kids { k.tint(c); } }
    /// A box around it, generous.
    pub fn span(&self) -> (V3, V3) {
        let b = |h: V3| (mul(h, -1.0), h); let (mut lo, mut hi) = match &self.kind { Kind::Ball(r) => b([*r; 3]), Kind::Box(s) => b(mul(*s, 0.5)), Kind::Egg(r) => b(*r), Kind::Rod(r, h) => b([*r, h / 2.0, *r]), Kind::Cone(a, c, h) => b([a.max(*c), h / 2.0, a.max(*c)]), Kind::Ring(a, c) => b([a + c, *c, a + c]), Kind::Tube(p) => { let r = p.iter().map(|q| q[3]).fold(0.0, f32::max) * 1.2; p.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(l, h), q| (std::array::from_fn(|k| l[k].min(q[k] - r)), std::array::from_fn(|k| h[k].max(q[k] + r)))) } Kind::Slab(p, d) => { let (l, h) = p.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), q| ([l[0].min(q[0]), l[1].min(q[1])], [h[0].max(q[0]), h[1].max(q[1])])); ([l[0], l[1], -d / 2.0], [h[0], h[1], d / 2.0]) } Kind::Turned(p) => { let r = p.iter().map(|q| q[0].abs()).fold(0.0, f32::max); let (l, h) = p.iter().fold((f32::MAX, f32::MIN), |(l, h), q| (l.min(q[1]), h.max(q[1]))); ([-r, l, -r], [r, h, r]) }
            Kind::Cut(_) => self.kids[0].span(), Kind::All(_) | Kind::Common(_) => { let mut s = self.kids[0].span(); for k in &self.kids[1..] { let t = k.span(); for a in 0..3 { if matches!(self.kind, Kind::Common(_)) { s.0[a] = s.0[a].max(t.0[a]); s.1[a] = s.1[a].min(t.1[a]); } else { s.0[a] = s.0[a].min(t.0[a]); s.1[a] = s.1[a].max(t.1[a]); } } } s } };
        let more = self.round + self.soft * 0.5 + self.shell + self.rough.map_or(0.0, |r| r.0.abs()); lo = add(lo, [-more; 3]); hi = add(hi, [more; 3]); let corners = |lo: V3, hi: V3| -> Vec<V3> { (0..8).map(|i| std::array::from_fn(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] })).collect() }; let hug = |l: &[V3]| l.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), p| (std::array::from_fn(|k| a[k].min(p[k])), std::array::from_fn(|k| b[k].max(p[k]))));
        if self.twist != 0.0 || self.around > 0 || self.bend != 0.0 { let r = [lo, hi].iter().flat_map(|p| [p[0].abs(), p[2].abs()]).fold(0.0, f32::max) * 1.42; let y = if self.bend != 0.0 { hi[1].abs().max(lo[1].abs()) + r } else { 0.0 }; lo = [-r - y, lo[1] - y, -r]; hi = [r + y, hi[1] + y, r]; } if let Some((n, s)) = self.repeat { for k in 0..3 { let e = s[k].abs() * (n[k].max(1) - 1) as f32 / 2.0; lo[k] -= e; hi[k] += e; } } for k in 0..3 { if self.mirror[k] { let m = hi[k].abs().max(lo[k].abs()); lo[k] = -m; hi[k] = m; } }
        let l: Vec<V3> = corners(lo, hi).into_iter().map(|p| { let q = mul(p, self.size); add(self.at, [self.turn[0][0] * q[0] + self.turn[1][0] * q[1] + self.turn[2][0] * q[2], self.turn[0][1] * q[0] + self.turn[1][1] * q[1] + self.turn[2][1] * q[2], self.turn[0][2] * q[0] + self.turn[1][2] * q[1] + self.turn[2][2] * q[2]]) }).collect(); hug(&l)
    }
    /// Leaves out roughness finer than a mesh with cells of `step` can show.
    pub fn seen_at(&mut self, step: f32) { if let Some(r) = self.rough { self.layers = (r.1 * self.size / (3.0 * step)).max(0.01).log2().clamp(-1.0, 4.0) + 1.0; } for k in &mut self.kids { k.seen_at(step / self.size); } }
    /// Distance and colour at a point.
    pub fn at(&self, p: V3) -> (f32, V3) {
        let far = len(sub(p, self.mid)) - self.reach; if far > self.reach * 0.5 + 0.02 && self.rough.is_none() { return (far.max(self.reach * 0.25), self.colour.unwrap_or([0.8; 3])); }
        let d = sub(p, self.at); let mut q = [dot(self.turn[0], d), dot(self.turn[1], d), dot(self.turn[2], d)]; q = mul(q, 1.0 / self.size); for k in 0..3 { if self.mirror[k] { q[k] = q[k].abs(); } } if let Some((n, s)) = self.repeat { for k in 0..3 { if s[k] != 0.0 && n[k] > 1 { let m = (n[k] - 1) as f32 / 2.0; let i = ((q[k] / s[k] + m).round()).clamp(0.0, (n[k] - 1) as f32) - m; q[k] -= i * s[k]; } } }
        if self.around > 1 { let w = std::f32::consts::TAU / self.around as f32; let a = q[2].atan2(q[0]); let r = (q[0] * q[0] + q[2] * q[2]).sqrt(); let a = a - w * (a / w).round(); q = [r * a.cos(), q[1], r * a.sin()]; } let mut slack = 1.0; if self.twist != 0.0 { let a = self.twist * q[1]; let (s, c) = a.sin_cos(); let r = (q[0] * q[0] + q[2] * q[2]).sqrt(); q = [c * q[0] - s * q[2], q[1], s * q[0] + c * q[2]]; slack = 1.0 / (1.0 + (self.twist * r).powi(2)).sqrt(); }
        if self.bend != 0.0 { let k = self.bend; let (s, c) = (k * q[1]).sin_cos(); q = [c * q[0] - s * q[1], s * q[0] + c * q[1], q[2]]; slack *= 0.7; }
        let (mut d, mut col) = match &self.kind { Kind::All(_) => join(&self.kids, q, self.soft), Kind::Common(_) => self.kids.iter().map(|k| k.at(q)).reduce(|a, b| { let h = blend(-a.0, -b.0, self.soft); (-h.0, if a.0 > b.0 { a.1 } else { b.1 }) }).unwrap_or((1.0, [0.8; 3])), Kind::Cut(_) => { let a = self.kids[0].at(q); let b = join(&self.kids[1..], q, self.soft); let h = blend(-a.0, b.0, self.soft); (-h.0, if -b.0 > a.0 && self.kids[1].colour.is_some() { b.1 } else { a.1 }) } k => (plain(k, q), [0.8; 3]) };
        d -= self.round; if self.shell > 0.0 { d = d.abs() - self.shell; } if let Some((h, s, sharp)) = self.rough { if d.abs() < h.abs() * 3.0 + 0.05 { let n = fbm(mul(q, 1.0 / s), self.layers); let n = if sharp > 0.0 { n * (1.0 - sharp) + (1.0 - 2.0 * n.abs()) * sharp } else { n }; d -= h * n; slack *= 0.8; } } if let Some(c) = self.colour { col = c; } (d * self.size * slack, col)
    }
}
fn join(l: &[Node], q: V3, soft: f32) -> (f32, V3) { let mut a = l[0].at(q); for k in &l[1..] { let b = k.at(q); let (d, t) = blend(a.0, b.0, soft); a = (d, std::array::from_fn(|c| a.1[c] + (b.1[c] - a.1[c]) * t)); } a }
/// The nearer of two, melted together within `k`; and how much of the second it is.
fn blend(a: f32, b: f32, k: f32) -> (f32, f32) { if k <= 0.0 { return if a < b { (a, 0.0) } else { (b, 1.0) }; } let h = (k - (a - b).abs()).max(0.0) / k; let m = h * h * h * k / 6.0; let t = 0.5 * h * h; if a < b { (a - m, t) } else { (b - m, 1.0 - t) } }
fn edge(p: [f32; 2], l: &[[f32; 2]]) -> f32 { let mut d = f32::MAX; let mut inside = false; let n = l.len(); let mut j = n - 1; for i in 0..n { let (a, b) = (l[j], l[i]); let e = [b[0] - a[0], b[1] - a[1]]; let w = [p[0] - a[0], p[1] - a[1]]; let t = ((w[0] * e[0] + w[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-20)).clamp(0.0, 1.0); let q = [w[0] - e[0] * t, w[1] - e[1] * t]; d = d.min(q[0] * q[0] + q[1] * q[1]); if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] { inside = !inside; } j = i; } if inside { -d.sqrt() } else { d.sqrt() } }
fn plain(k: &Kind, p: V3) -> f32 {
    let two = |a: f32, b: f32| a.max(b).min(0.0) + (a.max(0.0).powi(2) + b.max(0.0).powi(2)).sqrt();
    match k { Kind::Ball(r) => len(p) - r, Kind::Box(s) => { let q: V3 = std::array::from_fn(|i| p[i].abs() - s[i] * 0.5); len(q.map(|x| x.max(0.0))) + q[0].max(q[1]).max(q[2]).min(0.0) } Kind::Egg(r) => { let a = len([p[0] / r[0], p[1] / r[1], p[2] / r[2]]); let b = len([p[0] / r[0] / r[0], p[1] / r[1] / r[1], p[2] / r[2] / r[2]]); if b < 1e-9 { -r[0].min(r[1]).min(r[2]) } else { a * (a - 1.0) / b } }
        Kind::Rod(r, h) => two((p[0] * p[0] + p[2] * p[2]).sqrt() - r, p[1].abs() - h / 2.0), Kind::Cone(a, b, h) => { let r = (p[0] * p[0] + p[2] * p[2]).sqrt(); edge([r, p[1]], &[[-a.max(*b), -h / 2.0], [*a, -h / 2.0], [*b, h / 2.0], [-a.max(*b), h / 2.0]]) } Kind::Ring(a, b) => { let r = (p[0] * p[0] + p[2] * p[2]).sqrt() - a; (r * r + p[1] * p[1]).sqrt() - b }
        Kind::Slab(l, d) => two(edge([p[0], p[1]], l), p[2].abs() - d / 2.0), Kind::Turned(l) => { let r = (p[0] * p[0] + p[2] * p[2]).sqrt(); let mut full: Vec<[f32; 2]> = l.clone(); let m: Vec<[f32; 2]> = l.iter().rev().map(|q| [-q[0], q[1]]).collect(); full.extend(m); edge([r, p[1]], &full) }
        Kind::Tube(l) => { let mut d = f32::MAX; let n = l.len(); if n == 1 { return len(sub(p, [l[0][0], l[0][1], l[0][2]])) - l[0][3]; } for i in 0..n - 1 { let g = |j: i64| l[j.clamp(0, n as i64 - 1) as usize]; let (a, b, c, e) = (g(i as i64 - 1), g(i as i64), g(i as i64 + 1), g(i as i64 + 2)); const M: usize = 6; let mut last = b; for s in 1..=M { let t = s as f32 / M as f32; let (t2, t3) = (t * t, t * t * t); let q: [f32; 4] = std::array::from_fn(|k| 0.5 * (2.0 * b[k] + (c[k] - a[k]) * t + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - e[k]) * t2 + (3.0 * b[k] - a[k] - 3.0 * c[k] + e[k]) * t3)); let (x, y) = ([last[0], last[1], last[2]], [q[0], q[1], q[2]]); let ax = sub(y, x); let u = (dot(sub(p, x), ax) / dot(ax, ax).max(1e-20)).clamp(0.0, 1.0); d = d.min(len(sub(p, mad(x, ax, u))) - (last[3] + (q[3] - last[3]) * u)); last = q; } } d }
        _ => f32::MAX }
}
fn hash(i: [i32; 3]) -> u32 { let mut h = (i[0] as u32).wrapping_mul(0x8DA6_B343) ^ (i[1] as u32).wrapping_mul(0xD816_3841) ^ (i[2] as u32).wrapping_mul(0xCB1A_B31F); h ^= h >> 15; h = h.wrapping_mul(0x2C1B_3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A_2D39); h ^ (h >> 15) }
pub fn noise(p: V3) -> f32 { let i = p.map(|x| x.floor() as i32); let f: V3 = std::array::from_fn(|k| p[k] - i[k] as f32); let w = f.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0)); let mut s = 0.0; for c in 0..8 { let o = [c & 1, (c >> 1) & 1, (c >> 2) & 1]; let h = hash([i[0] + o[0], i[1] + o[1], i[2] + o[2]]); let g = [((h & 1023) as f32) / 511.5 - 1.0, (((h >> 10) & 1023) as f32) / 511.5 - 1.0, (((h >> 20) & 1023) as f32) / 511.5 - 1.0]; let d = g[0] * (f[0] - o[0] as f32) + g[1] * (f[1] - o[1] as f32) + g[2] * (f[2] - o[2] as f32); s += d * (0..3).map(|k| if o[k] == 1 { w[k] } else { 1.0 - w[k] }).product::<f32>(); } s * 1.2 }
fn fbm(p: V3, layers: f32) -> f32 { let mut s = 0.0; let mut a = 0.5; let mut q = p; for i in 0..layers.ceil() as usize { s += a * (layers - i as f32).min(1.0) * noise(q); q = [q[1] * 2.03 + 3.1, q[2] * 2.03 + 1.7, q[0] * 2.03 + 5.3]; a *= 0.5; } s * 1.6 }

#[derive(Default, Clone)]
pub struct Mesh { pub points: Vec<V3>, pub faces: Vec<[u32; 3]>, pub colour: Vec<V3>, pub uv: Vec<[f32; 2]> }
/// A mesh of a form with `cells` along its longest side. Sharp edges and corners stay sharp.
pub fn mesh(f: &Node, cells: usize) -> Mesh {
    let (lo, hi) = f.span(); let size = sub(hi, lo); let step = size[0].max(size[1]).max(size[2]) / cells.max(8) as f32; let mut own = f.clone(); own.seen_at(step); let f = &own; let lo = sub(lo, [step * 1.5; 3]); let n: [usize; 3] = std::array::from_fn(|k| (size[k] / step).ceil() as usize + 4); let slab = n[0] * n[1]; let at = |x: usize, y: usize, z: usize| [lo[0] + x as f32 * step, lo[1] + y as f32 * step, lo[2] + z as f32 * step];
    let mut v = vec![0.0f32; slab * n[2]]; par::chunks(&mut v, slab, |z, s| { let mut y = 0; while y < n[1] { let mut x = 0; while x < n[0] { let d = f.at(at(x, y, z)).0; s[y * n[0] + x] = d; // Far from the surface whole runs need no second look.
        let jump = ((d.abs() / step * 0.6) as usize).min(n[0] - x - 1); for k in 1..=jump { s[y * n[0] + x + k] = if d > 0.0 { d } else { d }; } x += jump + 1; } y += 1; } });
    let corner = |x: usize, y: usize, z: usize| v[z * slab + y * n[0] + x]; let slope = |p: V3| { let h = step * 0.05; unit(std::array::from_fn(|k| { let mut a = p; a[k] += h; let mut b = p; b[k] -= h; f.at(a).0 - f.at(b).0 })) };
    // One point in every cell the surface goes through, where the planes of its crossings meet.
    let layers: Vec<Vec<(usize, V3)>> = par::map(n[2] - 1, |z| { let mut out = vec![]; for y in 0..n[1] - 1 { for x in 0..n[0] - 1 { let c: [f32; 8] = std::array::from_fn(|i| corner(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2 & 1))); let neg = c.iter().filter(|d| **d < 0.0).count(); if neg == 0 || neg == 8 { continue; } let mut planes: Vec<(V3, V3)> = vec![]; for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] { if (c[a] < 0.0) == (c[b] < 0.0) { continue; } let q = |i: usize| at(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2 & 1)); let (mut p, mut r) = (q(a), q(b)); let mut dp = c[a]; for _ in 0..7 { let m = mul(add(p, r), 0.5); let d = f.at(m).0; if (d < 0.0) == (dp < 0.0) { p = m; dp = d; } else { r = m; } } let m = mul(add(p, r), 0.5); planes.push((m, slope(m))); }
        let mid = mul(planes.iter().fold([0.0; 3], |a, p| add(a, p.0)), 1.0 / planes.len() as f32); let mut a = [[0.0f32; 3]; 3]; let mut b = [0.0f32; 3]; for (p, m) in &planes { let e = dot(*m, sub(*p, mid)); for i in 0..3 { for j in 0..3 { a[i][j] += m[i] * m[j]; } b[i] += m[i] * e; } } for (i, r) in a.iter_mut().enumerate() { r[i] += 0.02; } let det = |m: [[f32; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]); let d = det(a); let s: V3 = std::array::from_fn(|k| { let mut m = a; for r in 0..3 { m[r][k] = b[r]; } det(m) / d }); let o = at(x, y, z); let p: V3 = std::array::from_fn(|k| (mid[k] + s[k]).clamp(o[k] - step * 0.05, o[k] + step * 1.05)); out.push((z * slab + y * n[0] + x, p)); } } out });
    let mut m = Mesh::default(); let mut id = std::collections::HashMap::new(); for l in layers { for (k, p) in l { id.insert(k, m.points.len() as u32); m.points.push(p); } }
    for z in 1..n[2] - 1 { for y in 1..n[1] - 1 { for x in 1..n[0] - 1 { let a = corner(x, y, z); for (k, b) in [corner(x + 1, y, z), corner(x, y + 1, z), corner(x, y, z + 1)].into_iter().enumerate() { if (a < 0.0) == (b < 0.0) { continue; } let c = |i: usize, j: usize| -> Option<u32> { let (x, y, z) = match k { 0 => (x, y - i, z - j), 1 => (x - j, y, z - i), _ => (x - i, y - j, z) }; id.get(&(z * slab + y * n[0] + x)).copied() }; let (Some(p), Some(q), Some(r), Some(s)) = (c(1, 1), c(0, 1), c(0, 0), c(1, 0)) else { continue }; let mut f4 = [p, q, r, s]; if a >= 0.0 { f4.reverse(); } let g = |i: usize| m.points[f4[i] as usize]; if len(sub(g(0), g(2))) <= len(sub(g(1), g(3))) { m.faces.push([f4[0], f4[1], f4[2]]); m.faces.push([f4[0], f4[2], f4[3]]); } else { m.faces.push([f4[0], f4[1], f4[3]]); m.faces.push([f4[1], f4[2], f4[3]]); } } } } }
    m.faces.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]); m.colour = par::map(m.points.len(), |i| f.at(m.points[i]).1); m
}
