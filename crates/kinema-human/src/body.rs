//! A body from a few numbers: age, build, height, features; then a smoother mesh, a skeleton and the shapes of the face.
use crate::data::*;
use crate::v::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Spec {
    /// 0 woman, 1 man. Years. Metres.
    pub gender: f32, pub age: f32, pub height: Option<f32>,
    /// 0 to 1, 0.5 is average.
    pub muscle: f32, pub weight: f32, pub proportions: f32, pub chest: f32,
    /// Where the family comes from; shares of `african`, `asian`, `european`.
    pub from: BTreeMap<String, f32>,
    /// A number gives a face of its own; `variety` is how far it may lie from the average, 1 is ordinary.
    pub face: Option<u64>, pub variety: f32,
    /// Single features, -1 to 1: `nose-hump`, `eye-scale`, `mouth-upperlip-volume`... `kin human list features` names them.
    pub features: BTreeMap<String, f32>,
    pub skin: Skin, pub eyes: Eyes, pub hair: Option<crate::hair::Style>, pub beard: Option<crate::hair::Beard>, pub brows: Option<String>, pub brow_colour: Option<String>,
    pub clothes: Vec<Wear>,
    /// Keeps the body whole beneath the clothes, for cutting other clothes to its shape.
    pub whole: bool,
    /// Times the mesh is made finer: 1 for film, 0 for a crowd.
    pub detail: u32,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Skin { /** Lighter below 0, darker above, -1 to 1. */ pub tone: f32, /** Warmer or redder. */ pub blush: f32, pub freckles: f32, /** Lines and folds; by age when not given. */ pub lines: Option<f32>, pub oily: f32, /** Side of the pictures in points. */ pub size: usize }
impl Default for Skin { fn default() -> Self { Skin { tone: 0.0, blush: 0.0, freckles: 0.0, lines: None, oily: 0.5, size: 4096 } } }
#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Eyes { pub colour: String, pub pupil: f32 }
impl Default for Eyes { fn default() -> Self { Eyes { colour: "brown".into(), pupil: 0.36 } } }
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum Wear { Name(String), Full { name: String, #[serde(default)] tint: Option<[f32; 3]> } }
impl Wear { pub fn name(&self) -> &str { match self { Wear::Name(n) | Wear::Full { name: n, .. } => n } } pub fn tint(&self) -> Option<[f32; 3]> { match self { Wear::Full { tint, .. } => *tint, Wear::Name(_) => None } } }
impl Default for Spec {
    fn default() -> Self { Spec { gender: 0.5, age: 30.0, height: None, muscle: 0.5, weight: 0.5, proportions: 0.6, chest: 0.5, from: BTreeMap::new(), face: None, variety: 1.0, features: BTreeMap::new(), skin: Skin::default(), eyes: Eyes::default(), hair: None, beard: None, brows: None, brow_colour: None, clothes: vec![], whole: false, detail: 1 } }
}
pub const PEOPLE: [&str; 3] = ["african", "asian", "european"];
impl Spec {
    pub fn check(&self) -> Res<()> {
        for (k, v) in &self.from { if !PEOPLE.contains(&k.as_str()) { return Err(format!("from: {k} is not one of {}", PEOPLE.join(", "))); } if *v < 0.0 { return Err(format!("from: {k} is below 0")); } }
        for (n, v, a, b) in [("gender", self.gender, 0.0, 1.0), ("age", self.age, 1.0, 90.0), ("muscle", self.muscle, 0.0, 1.0), ("weight", self.weight, 0.0, 1.0), ("proportions", self.proportions, 0.0, 1.0), ("chest", self.chest, 0.0, 1.0), ("height", self.height.unwrap_or(1.7), 0.4, 2.4)] { if !(a..=b).contains(&v) { return Err(format!("{n} is {v}; it goes from {a} to {b}")); } }
        if self.detail > 2 { return Err("detail is 0, 1 or 2".into()); }
        if ![1024, 2048, 4096, 8192].contains(&self.skin.size) { return Err("skin.size is 1024, 2048, 4096 or 8192".into()); }
        Ok(())
    }
    /// Shares of the three peoples, adding to 1.
    pub fn mix(&self) -> [f32; 3] { let g: V3 = std::array::from_fn(|k| self.from.get(PEOPLE[k]).copied().unwrap_or(0.0)); let s = g[0] + g[1] + g[2]; if s > 0.0 { mul(g, 1.0 / s) } else { [1.0 / 3.0; 3] } }
    fn years(&self) -> f32 { if self.age < 25.0 { (self.age - 1.0) / 48.0 } else { (self.age - 25.0) / 130.0 + 0.5 } }
}

/// Shares of the two stops a value lies between.
fn stops(v: f32, names: &[&'static str]) -> Vec<(&'static str, f32)> { let n = names.len() - 1; let x = v.clamp(0.0, 1.0) * n as f32; let i = (x as usize).min(n - 1); let t = x - i as f32; [(names[i], 1.0 - t), (names[i + 1], t)].into_iter().filter(|(_, w)| *w > 1e-4).collect() }

struct Sum { points: Vec<V3> }
impl Sum { fn put(&mut self, s: &Shape, w: f32) { for (i, d) in s { let p = &mut self.points[*i as usize]; *p = mad(*p, *d, w); } } }

fn macros(d: &Data, s: &Spec, tall: f32, with: &mut dyn FnMut(&str, f32) -> Res<()>) -> Res<()> {
    let _ = d; let years = s.years(); let ages: Vec<(&str, f32)> = if years < 0.1875 { stops(years / 0.1875, &["baby", "child"]) } else if years < 0.5 { stops((years - 0.1875) / 0.3125, &["child", "young"]) } else { stops((years - 0.5) * 2.0, &["young", "old"]) };
    let sexes = stops(s.gender, &["female", "male"]); let m = s.mix(); let muscles = stops(s.muscle, &["minmuscle", "averagemuscle", "maxmuscle"]); let weights = stops(s.weight, &["minweight", "averageweight", "maxweight"]);
    for (g, wg) in &sexes { for (a, wa) in &ages {
        for (k, f) in ["african", "asian", "caucasian"].iter().enumerate() { if m[k] > 0.0 { with(&format!("macrodetails/{f}-{g}-{a}"), m[k] * wg * wa)?; } }
        for (mu, wm) in &muscles { for (we, ww) in &weights { let w = wg * wa * wm * ww; let b = format!("{g}-{a}-{mu}-{we}");
            with(&format!("macrodetails/universal-{b}"), w)?;
            let p = s.proportions * 2.0 - 1.0; if p.abs() > 1e-3 { with(&format!("macrodetails/proportions/{b}-{}proportions", if p > 0.0 { "ideal" } else { "uncommon" }), w * p.abs())?; }
            if tall.abs() > 1e-3 { with(&format!("macrodetails/height/{b}-{}height", if tall > 0.0 { "max" } else { "min" }), w * tall.abs())?; }
            if *g == "female" { for (c, wc) in stops(s.chest, &["mincup", "averagecup", "maxcup"]) { for (f, wf) in stops(0.55, &["minfirmness", "averagefirmness", "maxfirmness"]) { with(&format!("breast/{b}-{c}-{f}"), w * wc * wf)?; } } }
        } }
    } } Ok(())
}

const PAIRS: [(&str, &str); 9] = [("decr", "incr"), ("down", "up"), ("in", "out"), ("backward", "forward"), ("concave", "convex"), ("square", "round"), ("pointed", "triangle"), ("compress", "uncompress"), ("l", "r")];
/// Every feature that can be set, with the files behind it.
pub fn features(d: &Data) -> Res<BTreeMap<String, (String, Option<(String, String)>)>> {
    let mut out = BTreeMap::new(); if let serde_json::Value::Object(m) = json(&d.at.join("base/targets/target.json"))? { for (dir, v) in m { if dir == "genitals" || dir == "measure" { continue; } for c in v["categories"].as_array().into_iter().flatten() { let Some(n) = c["name"].as_str() else { continue };
        if let Some((a, b)) = PAIRS.iter().find(|(a, b)| n.ends_with(&format!("-{a}-{b}"))) { out.insert(n[..n.len() - a.len() - b.len() - 2].to_string(), (dir.clone(), Some((a.to_string(), b.to_string())))); } else { out.insert(n.to_string(), (dir.clone(), None)); } } } }
    Ok(out)
}
fn feature(d: &Data, name: &str, at: &(String, Option<(String, String)>), v: f32) -> Res<Vec<Shape>> {
    let end = match &at.1 { Some((a, b)) => format!("-{}", if v < 0.0 { a } else { b }), None => String::new() }; let mut l = vec![];
    for side in ["", "l-", "r-"] { let n = format!("{}/{side}{name}{end}", at.0); if d.has(&n) { l.push(d.target(&n)?); } }
    if l.is_empty() { Err(format!("feature {name}: no shape for {v}")) } else { Ok(l) }
}
/// Features that make one face differ from the next, with how far they usually stray.
const FACE: [(&str, f32); 40] = [("nose-hump", 0.6), ("nose-width1", 0.5), ("nose-width2", 0.5), ("nose-width3", 0.45), ("nose-point", 0.5), ("nose-point-width", 0.45), ("nose-scale-vert", 0.4), ("nose-scale-depth", 0.4), ("nose-greek", 0.4), ("nose-curve", 0.4), ("nose-base", 0.4), ("nose-flaring", 0.4), ("nose-trans", 0.0), ("mouth-scale-horiz", 0.45), ("mouth-upperlip-volume", 0.5), ("mouth-lowerlip-volume", 0.5), ("mouth-upperlip-height", 0.4), ("mouth-lowerlip-height", 0.4), ("mouth-cupidsbow", 0.5), ("mouth-angles", 0.3), ("chin-width", 0.5), ("chin-height", 0.35), ("chin-prominent", 0.45), ("chin-bones", 0.4), ("chin-cleft", 0.25), ("chin-prognathism", 0.25), ("cheek-bones", 0.45), ("cheek-volume", 0.4), ("cheek-inner", 0.4), ("eye-scale", 0.35), ("eye-height2", 0.35), ("eye-corner1", 0.4), ("eye-corner2", 0.35), ("eye-push1", 0.35), ("eyebrows-angle", 0.45), ("eyebrows-trans-down-up", 0.0), ("forehead-scale-vert", 0.35), ("forehead-temple", 0.4), ("head-scale-horiz", 0.35), ("head-scale-depth", 0.3)];
const UNEVEN: [&str; 14] = ["asym-brown-1", "asym-brown-2", "asym-cheek-1", "asym-cheek-2", "asym-eye-1", "asym-eye-3", "asym-eye-5", "asym-jaw-1", "asym-jaw-2", "asym-mouth-1", "asym-mouth-2", "asym-nose-1", "asym-nose-3", "asym-temple-1"];

/// The body's points in metres, standing on the floor, with all helper points of the base.
pub fn points(d: &Data, s: &Spec) -> Res<Vec<V3>> {
    let mut held: HashMap<String, Shape> = HashMap::new();
    let mut still = Sum { points: vec![[0.0; 3]; d.base.points.len()] }; let known = features(d)?;
    if let Some(seed) = s.face { let mut r = Dice::new(seed); for (n, w) in FACE { let v = (r.bell() * w * s.variety).clamp(-1.0, 1.0); if let Some(at) = known.get(n) { if v.abs() > 0.02 && w > 0.0 { for x in feature(d, n, at, v)? { still.put(&x, v.abs()); } } } } for n in UNEVEN { let v = (r.bell() * 0.35 * s.variety).clamp(-0.8, 0.8); if let Some(at) = known.get(n) { for x in feature(d, n, at, v)? { still.put(&x, v.abs()); } } } }
    for (n, v) in &s.features { let at = known.get(n).ok_or_else(|| { let mut near: Vec<&String> = known.keys().filter(|k| k.split('-').any(|p| n.contains(p))).collect(); near.truncate(12); format!("no feature called {n}; near it: {}", near.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(", ")) })?; if *v != 0.0 { for x in feature(d, n, at, *v)? { still.put(&x, v.abs().min(2.0)); } } }
    let body = &d.groups["body"]; let mut at = |tall: f32| -> Res<Vec<V3>> { let mut m = Sum { points: d.base.points.clone() }; macros(d, s, tall, &mut |n, w| { if !held.contains_key(n) { let part = n.contains("breast/") || n.contains("proportions/") || n.contains("height/"); held.insert(n.to_string(), if part && !d.has(n) { vec![] } else { d.target(n)? }); } m.put(&held[n], w); Ok(()) })?; for (p, q) in m.points.iter_mut().zip(&still.points) { *p = add(*p, *q); } Ok(m.points) };
    let size = |p: &[V3]| { let (mut a, mut b) = (f32::MAX, f32::MIN); for i in body { let y = p[*i as usize][1]; a = a.min(y); b = b.max(y); } (b - a, a) };
    let mut out = at(0.0)?;
    if let Some(h) = s.height { let (mut a, mut b) = (-1.0f32, 1.0f32); for _ in 0..7 { let m = 0.5 * (a + b); if size(&at(m)?).0 * 0.1 < h { a = m; } else { b = m; } } out = at(0.5 * (a + b))?; let k = h / (size(&out).0 * 0.1); for p in &mut out { *p = mul(*p, k); } }
    let (_, low) = size(&out); Ok(out.into_iter().map(|p| [p[0] * 0.1, (p[1] - low) * 0.1, p[2] * 0.1]).collect())
}

// ---------------------------------------------------------------- a smoother mesh

/// Which old points each new point is made of.
pub type Rows = Vec<Vec<(u32, f32)>>;
/// One round of Catmull and Clark's rule: faces are cut in four and the corners rounded; seams of the picture stay.
pub fn finer(m: &Poly) -> (Poly, Rows) {
    let n = m.points.len(); let mut edges: HashMap<(u32, u32), (u32, Vec<u32>)> = HashMap::new(); let mut list = vec![]; let mut faces_at = vec![0u32; n];
    for (fi, f) in m.faces.iter().enumerate() { for k in 0..f.len() { let (a, b) = (f[k].0, f[(k + 1) % f.len()].0); faces_at[a as usize] += 1; let key = (a.min(b), a.max(b)); let e = edges.entry(key).or_insert_with(|| { list.push(key); (list.len() as u32 - 1, vec![]) }); e.1.push(fi as u32); } }
    let nf = m.faces.len() as u32; let base_f = n as u32; let base_e = base_f + nf; let mut rows: Vec<HashMap<u32, f32>> = vec![HashMap::new(); n + nf as usize + list.len()];
    for (fi, f) in m.faces.iter().enumerate() { let w = 1.0 / f.len() as f32; for c in f { *rows[n + fi].entry(c.0).or_default() += w; } }
    let mut rim: Vec<Vec<u32>> = vec![vec![]; n]; let mut sum: Vec<HashMap<u32, f32>> = vec![HashMap::new(); n]; let mut ends = vec![0u32; n];
    for (i, key) in list.iter().enumerate() { let around = &edges[key].1; let r = n + nf as usize + i;
        if around.len() == 2 { for v in [key.0, key.1] { *rows[r].entry(v).or_default() += 0.25; } for f in around { let l = m.faces[*f as usize].len() as f32; for c in &m.faces[*f as usize] { *rows[r].entry(c.0).or_default() += 0.25 / l; } } } else { for v in [key.0, key.1] { *rows[r].entry(v).or_default() += 0.5; } rim[key.0 as usize].push(key.1); rim[key.1 as usize].push(key.0); }
        for (a, b) in [(key.0, key.1), (key.1, key.0)] { ends[a as usize] += 1; let s = &mut sum[a as usize]; *s.entry(a).or_default() += 0.5; *s.entry(b).or_default() += 0.5; } }
    let mut mean: Vec<HashMap<u32, f32>> = vec![HashMap::new(); n]; for f in &m.faces { let w = 1.0 / f.len() as f32; for c in f { for o in f { *mean[c.0 as usize].entry(o.0).or_default() += w; } } }
    for v in 0..n { let r = &mut rows[v]; if !rim[v].is_empty() { if rim[v].len() == 2 { r.insert(v as u32, 0.75); for o in &rim[v] { *r.entry(*o).or_default() += 0.125; } } else { r.insert(v as u32, 1.0); } continue; } let k = faces_at[v] as f32; if k < 1.0 { r.insert(v as u32, 1.0); continue; } let e = ends[v] as f32; for (o, w) in &mean[v] { *r.entry(*o).or_default() += w / k / k; } for (o, w) in &sum[v] { *r.entry(*o).or_default() += 2.0 * w / e / k; } *r.entry(v as u32).or_default() += (k - 3.0) / k; }
    let mut uv = m.uv.clone(); let mut mids: HashMap<(u32, u32), u32> = HashMap::new(); let mut out = Poly { names: m.names.clone(), ..Poly::default() };
    for (fi, f) in m.faces.iter().enumerate() { let mut c = [0.0f32; 2]; for k in f { for x in 0..2 { c[x] += m.uv[k.1 as usize][x] / f.len() as f32; } } let mid = uv.len() as u32; uv.push(c); let l = f.len();
        let half: Vec<(u32, u32)> = (0..l).map(|k| { let (a, b) = (f[k], f[(k + 1) % l]); let t = *mids.entry((a.1.min(b.1), a.1.max(b.1))).or_insert_with(|| { let (p, q) = (m.uv[a.1 as usize], m.uv[b.1 as usize]); uv.push([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5]); uv.len() as u32 - 1 }); (base_e + edges[&(a.0.min(b.0), a.0.max(b.0))].0, t) }).collect();
        for k in 0..l { out.faces.push(vec![f[k], half[k], (base_f + fi as u32, mid), half[(k + l - 1) % l]]); out.group.push(m.group.get(fi).copied().unwrap_or(0)); } }
    out.uv = uv; let rows: Rows = rows.into_iter().map(|r| { let mut l: Vec<(u32, f32)> = r.into_iter().filter(|(_, w)| w.abs() > 1e-7).collect(); l.sort_by_key(|x| x.0); l }).collect(); out.points = through(&rows, &m.points); (out, rows)
}
pub fn through(rows: &Rows, v: &[V3]) -> Vec<V3> { rows.iter().map(|r| { let mut p = [0.0; 3]; for (i, w) in r { p = mad(p, v[*i as usize], *w); } p }).collect() }

// ---------------------------------------------------------------- the skeleton

pub struct Bone { pub name: String, pub parent: Option<usize>, pub at: V3, pub end: V3 }
/// Each point's bones and shares.
pub type Hold = Vec<Vec<(u16, f32)>>;
const FINGERS: [&str; 5] = ["Thumb", "Index", "Middle", "Ring", "Little"];
fn plan() -> Vec<(String, String, String)> {
    let mut l: Vec<(String, String, String)> = [("hips", "", "root"), ("spine", "hips", "spine05"), ("spine2", "spine", "spine04"), ("chest", "spine2", "spine03"), ("chest2", "chest", "spine02"), ("upperChest", "chest2", "spine01"), ("neck", "upperChest", "neck01"), ("neck2", "neck", "neck02"), ("neck3", "neck2", "neck03"), ("head", "neck3", "head"), ("leftEye", "head", "eye.L"), ("rightEye", "head", "eye.R")].iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
    for (side, x) in [("left", "L"), ("right", "R")] {
        let mut put = |n: &str, p: &str, s: &str| { let p = if ["upperChest", "hips"].contains(&p) { p.to_string() } else { format!("{side}{p}") }; l.push((format!("{side}{n}"), p, format!("{s}.{x}"))); };
        for (n, p, s) in [("Shoulder", "upperChest", "clavicle"), ("UpperArm", "Shoulder", "upperarm01"), ("UpperArmRoot", "UpperArm", "upperarm01"), ("LowerArm", "UpperArm", "lowerarm01"), ("LowerArmTwist", "LowerArm", "lowerarm02"), ("Hand", "LowerArm", "wrist"), ("UpperLeg", "hips", "upperleg01"), ("UpperLegRoot", "UpperLeg", "upperleg01"), ("LowerLeg", "UpperLeg", "lowerleg01"), ("Foot", "LowerLeg", "foot"), ("Toes", "Foot", "toe2-1")] { put(n, p, s); }
        for (i, f) in FINGERS.iter().enumerate() { let parts = if i == 0 { ["Metacarpal", "Proximal", "Distal"] } else { ["Proximal", "Intermediate", "Distal"] }; for k in 0..3 { put(&format!("{f}{}", parts[k]), &if k == 0 { "Hand".to_string() } else { format!("{f}{}", parts[k - 1]) }, &format!("finger{}-{}", i + 1, k + 1)); } }
    }
    l
}
/// Which of our bones takes over a bone of the source rig.
fn heir(b: &str) -> String {
    let (n, side) = match b.rsplit_once('.') { Some((n, "L")) => (n, "left"), Some((n, "R")) => (n, "right"), _ => (b, "") };
    let own = match n { "root" | "pelvis" => return "hips".into(), "spine05" => return "spine".into(), "spine04" => return "spine2".into(), "spine03" => return "chest".into(), "spine02" | "breast" => return "chest2".into(), "spine01" => return "upperChest".into(), "neck01" => return "neck".into(), "neck02" => return "neck2".into(), "neck03" => return "neck3".into(), "clavicle" | "shoulder01" => "Shoulder", "upperarm01" => "UpperArmRoot", "upperarm02" => "UpperArm", "lowerarm01" => "LowerArm", "lowerarm02" => "LowerArmTwist", "upperleg01" => "UpperLegRoot", "upperleg02" => "UpperLeg", "lowerleg01" | "lowerleg02" => "LowerLeg", "foot" => "Foot", "wrist" => "Hand", _ if n.starts_with("metacarpal") => "Hand", _ if n.starts_with("toe") => "Toes", _ => "" };
    if !own.is_empty() { return format!("{side}{own}"); }
    if let Some(r) = n.strip_prefix("finger") { let i = (r.as_bytes()[0] - b'1') as usize; let k = (r.as_bytes()[2] - b'1') as usize; let parts = if i == 0 { ["Metacarpal", "Proximal", "Distal"] } else { ["Proximal", "Intermediate", "Distal"] }; return format!("{side}{}{}", FINGERS[i], parts[k]); }
    "head".into()
}
pub fn skeleton(d: &Data, p: &[V3]) -> Res<(Vec<Bone>, Hold)> {
    let rig = json(&d.at.join("base/rigs/standard/rig.default.json"))?; let rig = if rig["bones"].is_object() { rig["bones"].clone() } else { rig };
    let mean = |l: &[u32]| { let mut s = [0.0; 3]; for i in l { s = add(s, p[*i as usize]); } mul(s, 1.0 / l.len().max(1) as f32) };
    let spot = |b: &str, end: &str| -> Res<V3> { let e = &rig[b][end]; Ok(match e["strategy"].as_str() { Some("CUBE") => mean(d.groups.get(e["cube_name"].as_str().unwrap_or("")).ok_or(format!("{b}: no joint"))?), Some("VERTEX") => p[e["vertex_index"].as_u64().unwrap_or(0) as usize], Some("MEAN") => mean(&e["vertex_indices"].as_array().into_iter().flatten().map(|x| x.as_u64().unwrap_or(0) as u32).collect::<Vec<_>>()), _ => return Err(format!("the rig has no {b}")) }) };
    let mut bones: Vec<Bone> = vec![]; let plan = plan();
    for (n, parent, src) in &plan {
        let mut at = spot(src, "head")?; let mut end = spot(src, "tail")?; let s = src.rsplit_once('.').map_or("", |x| x.1);
        match n.trim_start_matches("left").trim_start_matches("right") { "UpperArm" => end = spot(&format!("lowerarm01.{s}"), "head")?, "LowerArm" => end = spot(&format!("wrist.{s}"), "head")?, "UpperLeg" => end = spot(&format!("lowerleg01.{s}"), "head")?, "LowerLeg" => end = spot(&format!("foot.{s}"), "head")?, "Hand" => end = spot(&format!("finger3-1.{s}"), "head")?,
            "Toes" => { let l: Vec<V3> = (1..=5).map(|k| spot(&format!("toe{k}-1.{s}"), "head")).collect::<Res<_>>()?; let e: Vec<V3> = (1..=3).map(|k| spot(&format!("toe{k}-{}.{s}", if k == 1 { 2 } else { 3 }), "tail")).collect::<Res<_>>()?; at = mul(l.iter().fold([0.0; 3], |a, b| add(a, *b)), 0.2); end = mul(e.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / 3.0); } "hips" => { let (l, r) = (spot("upperleg01.L", "head")?, spot("upperleg01.R", "head")?); let m = mix(l, r, 0.5); let up = spot("spine05", "head")?; at = [0.0, mix(m, up, 0.5)[1], mix(m, up, 0.5)[2]]; end = up; } _ => {} }
        bones.push(Bone { name: n.clone(), parent: plan.iter().position(|x| x.0 == *parent), at, end });
    }
    for i in 0..bones.len() { if bones[i].name.ends_with("Foot") { if let Some(t) = bones.iter().find(|b| b.name == bones[i].name.replace("Foot", "Toes")).map(|b| b.at) { bones[i].end = t; } } }
    let w = json(&d.at.join("base/rigs/standard/weights.default.json"))?; let mut hold: Hold = vec![vec![]; p.len()];
    if let Some(m) = w["weights"].as_object() { for (b, l) in m { let h = heir(b); let j = bones.iter().position(|x| x.name == h).ok_or(format!("no bone {h}"))? as u16; for e in l.as_array().into_iter().flatten() { let (i, w) = (e[0].as_u64().unwrap_or(0) as usize, e[1].as_f64().unwrap_or(0.0) as f32); if i < hold.len() && w > 0.0 { match hold[i].iter_mut().find(|x| x.0 == j) { Some(x) => x.1 += w, None => hold[i].push((j, w)) } } } } }
    for h in &mut hold { let s: f32 = h.iter().map(|x| x.1).sum(); for x in h.iter_mut() { x.1 /= s.max(1e-9); } }
    Ok((bones, hold))
}
pub fn hold_through(rows: &Rows, h: &Hold) -> Hold { rows.iter().map(|r| { let mut l: Vec<(u16, f32)> = vec![]; for (i, w) in r { for (b, x) in &h[*i as usize] { match l.iter_mut().find(|e| e.0 == *b) { Some(e) => e.1 += w * x, None => l.push((*b, w * x)) } } } l }).collect() }
/// The four strongest, adding to 1.
pub fn four(l: &[(u16, f32)]) -> ([u16; 4], [f32; 4]) { let mut l: Vec<(u16, f32)> = l.iter().copied().filter(|x| x.1 > 1e-4).collect(); l.sort_by(|a, b| b.1.total_cmp(&a.1)); l.truncate(4); let s: f32 = l.iter().map(|x| x.1).sum(); let mut j = [0; 4]; let mut w = [0.0; 4]; if s <= 0.0 { w[0] = 1.0; return (j, w); } for (k, x) in l.iter().enumerate() { j[k] = x.0; w[k] = x.1 / s; } (j, w) }

/// Shapes of the face: the 52 of the usual set, and the 15 of the mouth in speech.
pub fn faces(d: &Data) -> Res<Vec<(String, Shape)>> {
    let mut l = vec![]; for dir in ["face", "visemes"] { let mut f: Vec<std::path::PathBuf> = std::fs::read_dir(d.at.join(dir)).map_err(|e| format!("{dir}: {e}"))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "target")).collect(); f.sort(); for p in f { let n = p.file_stem().unwrap_or_default().to_string_lossy().to_string(); if n == "viseme_sil" { continue; } l.push((n, shape(&p)?)); } } Ok(l)
}
