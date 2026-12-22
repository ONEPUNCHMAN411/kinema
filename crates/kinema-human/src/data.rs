//! Reads the public-domain (CC0) MakeHuman and MPFB data: the base body, its shapes, rig, skins, hair and clothes.
//!
//! The folder is `~/.kinema/human` with `base` (MPFB's `data`), `assets` (the system assets), `face` (the 52 face
//! shapes) and `visemes`. Only the CC0 data is read; none of the programs those projects ship is used.
use crate::v::*;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub type Res<T> = Result<T, String>;
fn text(p: &Path) -> Res<String> { fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display())) }
pub fn json(p: &Path) -> Res<Value> { serde_json::from_str(&text(p)?).map_err(|e| format!("{}: {e}", p.display())) }

/// A mesh of faces with any number of corners. A corner is a point and a place in the picture.
#[derive(Clone, Default)]
pub struct Poly { pub points: Vec<V3>, pub uv: Vec<[f32; 2]>, pub faces: Vec<Vec<(u32, u32)>>, pub group: Vec<u16>, pub names: Vec<String> }
pub fn obj(p: &Path) -> Res<Poly> {
    let mut m = Poly::default(); let mut now = 0u16;
    for l in text(p)?.lines() {
        let mut w = l.split_ascii_whitespace();
        match w.next() {
            Some("v") => { let v: Vec<f32> = w.take(3).filter_map(|x| x.parse().ok()).collect(); if v.len() == 3 { m.points.push([v[0], v[1], v[2]]); } }
            Some("vt") => { let v: Vec<f32> = w.take(2).filter_map(|x| x.parse().ok()).collect(); if v.len() == 2 { m.uv.push([v[0], 1.0 - v[1]]); } }
            Some("g") => { let n = w.next().unwrap_or("").to_string(); now = m.names.iter().position(|x| *x == n).unwrap_or_else(|| { m.names.push(n); m.names.len() - 1 }) as u16; }
            Some("f") => { let f: Vec<(u32, u32)> = w.filter_map(|c| { let mut s = c.split('/'); let v = s.next()?.parse::<u32>().ok()? - 1; let t = s.next().and_then(|x| x.parse::<u32>().ok()).map_or(0, |x| x - 1); Some((v, t)) }).collect(); if f.len() > 2 { m.faces.push(f); m.group.push(now); } }
            _ => {}
        }
    }
    if m.uv.is_empty() { m.uv.push([0.0, 0.0]); }
    Ok(m)
}

/// A change of shape: which points move and by how much, in the units of the base (decimetres).
pub type Shape = Vec<(u32, V3)>;
fn shape_of(t: &str) -> Shape { t.lines().filter(|l| !l.starts_with('#')).filter_map(|l| { let mut w = l.split_ascii_whitespace(); let i = w.next()?.parse().ok()?; let mut n = || w.next()?.parse::<f32>().ok(); let d = [n()?, n()?, n()?]; (d != [0.0; 3]).then_some((i, d)) }).collect() }
pub fn shape(p: &Path) -> Res<Shape> {
    let raw = fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if p.extension().is_some_and(|e| e == "gz") {
        // A gzip member: ten bytes of header, a name when flagged, then deflate data.
        let mut at = 10; let flags = *raw.get(3).ok_or("empty shape")?; if flags & 4 != 0 { at += 2 + usize::from(raw[at]) + 256 * usize::from(raw[at + 1]); } for bit in [8, 16] { if flags & bit != 0 { while raw.get(at).is_some_and(|b| *b != 0) { at += 1; } at += 1; } } if flags & 2 != 0 { at += 2; }
        let out = miniz_oxide::inflate::decompress_to_vec(&raw[at.min(raw.len())..]).map_err(|e| format!("{}: {e:?}", p.display()))?;
        Ok(shape_of(&String::from_utf8_lossy(&out)))
    } else { Ok(shape_of(&String::from_utf8_lossy(&raw))) }
}

/// Something worn: every point hangs on three points of the body.
pub struct Fit { pub name: String, pub mesh: Poly, pub on: Vec<([u32; 3], V3, V3)>, scale: [Option<(u32, u32, f32)>; 3], pub hides: Vec<u32>, pub material: HashMap<String, String>, pub dir: PathBuf }
impl Fit {
    pub fn read(p: &Path) -> Res<Fit> {
        let dir = p.parent().unwrap_or(Path::new(".")).to_path_buf(); let t = text(p)?; let mut f = Fit { name: p.file_stem().unwrap_or_default().to_string_lossy().into(), mesh: Poly::default(), on: vec![], scale: [None; 3], hides: vec![], material: HashMap::new(), dir: dir.clone() }; let mut part = 0;
        for l in t.lines() {
            let w: Vec<&str> = l.split_ascii_whitespace().collect(); let Some(first) = w.first() else { continue }; if first.starts_with('#') { continue; }
            match *first {
                "obj_file" => f.mesh = obj(&dir.join(w.get(1).copied().unwrap_or("")))?,
                "material" => { if let Ok(m) = text(&dir.join(w.get(1).copied().unwrap_or(""))) { for l in m.lines() { if let Some((k, v)) = l.split_once(' ') { f.material.insert(k.into(), v.trim().into()); } } } }
                "x_scale" | "y_scale" | "z_scale" if w.len() >= 4 => { let k = match *first { "x_scale" => 0, "y_scale" => 1, _ => 2 }; if let (Ok(a), Ok(b), Ok(d)) = (w[1].parse(), w[2].parse(), w[3].parse()) { f.scale[k] = Some((a, b, d)); } }
                "verts" => part = 1, "delete_verts" => part = 2, "weights" => part = 3,
                _ if part == 1 => { if w.len() >= 9 { let n = |i: usize| w[i].parse::<f32>().unwrap_or(0.0); f.on.push(([n(0) as u32, n(1) as u32, n(2) as u32], [n(3), n(4), n(5)], [n(6), n(7), n(8)])); } else if let Ok(i) = first.parse::<u32>() { f.on.push(([i, i, i], [1.0, 0.0, 0.0], [0.0; 3])); } }
                _ if part == 2 => { let mut i = 0; while i < w.len() { if let Ok(a) = w[i].parse::<u32>() { if w.get(i + 1) == Some(&"-") { if let Some(Ok(b)) = w.get(i + 2).map(|x| x.parse::<u32>()) { f.hides.extend(a..=b); } i += 3; continue; } f.hides.push(a); } i += 1; } }
                _ => {}
            }
        }
        if f.on.len() != f.mesh.points.len() { return Err(format!("{}: {} places for {} points", p.display(), f.on.len(), f.mesh.points.len())); }
        Ok(f)
    }
    /// Where its points are on this body.
    pub fn put(&self, body: &[V3]) -> Vec<V3> {
        let s: V3 = std::array::from_fn(|k| self.scale[k].map_or(1.0, |(a, b, d)| (body[a as usize][k] - body[b as usize][k]).abs() / d));
        self.on.iter().map(|(i, w, o)| { let mut p = [o[0] * s[0], o[1] * s[1], o[2] * s[2]]; for k in 0..3 { p = mad(p, body[i[k] as usize], w[k]); } p }).collect()
    }
    /// What a change of the body does to it.
    pub fn moved(&self, dense: &[V3]) -> Shape { self.on.iter().enumerate().filter_map(|(j, (i, w, _))| { let mut p = [0.0; 3]; for k in 0..3 { p = mad(p, dense[i[k] as usize], w[k]); } (len(p) > 1e-6).then_some((j as u32, p)) }).collect() }
}

pub struct Data { pub at: PathBuf, pub base: Poly, pub groups: HashMap<String, Vec<u32>> }
impl Data {
    pub fn open(at: &Path) -> Res<Data> {
        let base = obj(&at.join("base/3dobjs/base.obj"))?; let mut groups = HashMap::new();
        if let Value::Object(m) = json(&at.join("base/mesh_metadata/basemesh_vertex_groups.json"))? { for (k, v) in m { let mut l = vec![]; for r in v.as_array().into_iter().flatten() { let (a, b) = (r[0].as_u64().unwrap_or(0) as u32, r[1].as_u64().unwrap_or(0) as u32); l.extend(a..=b); } groups.insert(k, l); } }
        Ok(Data { at: at.to_path_buf(), base, groups })
    }
    pub fn target(&self, name: &str) -> Res<Shape> { shape(&self.at.join(format!("base/targets/{name}.target.gz"))) }
    pub fn has(&self, name: &str) -> bool { self.at.join(format!("base/targets/{name}.target.gz")).is_file() }
    /// The names in a folder of the assets.
    pub fn list(&self, kind: &str) -> Vec<String> { let mut l: Vec<String> = fs::read_dir(self.at.join("assets").join(kind)).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into()).collect(); l.sort(); l }
    pub fn fit(&self, kind: &str, name: &str) -> Res<Fit> {
        let d = self.at.join("assets").join(kind).join(name);
        let f = fs::read_dir(&d).map_err(|_| format!("no {kind} called {name}; there are: {}", self.list(kind).join(", ")))?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "mhclo")).ok_or(format!("{} holds no .mhclo", d.display()))?;
        Fit::read(&f)
    }
}
