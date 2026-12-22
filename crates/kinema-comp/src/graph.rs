//! The graph: parse and check once, then evaluate per frame.

use crate::exr::Exr;
use crate::image::{luma, merge, working, Image, Px, MODES};
use crate::roto;
use kinema_color::{cdl, lut::Cube, space, Convert, Space, SPACES};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc as Rc;

/// What one operation takes. `inputs` ending in `?` are optional.
struct Op {
    name: &'static str,
    inputs: &'static [&'static str],
    params: &'static [&'static str],
    about: &'static str,
}

const OPS: &[Op] = &[
    Op { name: "read", inputs: &[], params: &["path", "layer", "space", "offset", "hold", "alpha"], about: "an image or sequence (EXR, PNG, JPEG); `path` takes %06d for the frame, `layer` picks an EXR layer such as diffuse, space defaults to the file's own" },
    Op { name: "constant", inputs: &[], params: &["color", "alpha", "size"], about: "a solid colour [r, g, b], linear ACEScg" },
    Op { name: "ramp", inputs: &[], params: &["from", "to", "color0", "color1", "size"], about: "a linear gradient between two pixel positions" },
    Op { name: "roto", inputs: &["like?"], params: &["shapes", "shutter", "size"], about: "animated Bezier shapes as a matte, with feather and motion blur" },
    Op { name: "crypto", inputs: &[], params: &["path", "objects", "offset", "hold"], about: "a matte of named objects from a Cryptomatte EXR" },
    Op { name: "merge", inputs: &["a", "b", "mask?"], params: &["mode", "mix"], about: "a on top of b; mode is over, plus, multiply, screen, in, out, atop and more" },
    Op { name: "sum", inputs: &["in*"], params: &["gains"], about: "add light passes or light groups, each with its own gain (a number or [r, g, b])" },
    Op { name: "deep", inputs: &["card?"], params: &["layers", "offset", "hold", "at", "near", "far"], about: "pictures with depth (kc render --exr deep) put into one another: `layers` is a list of files, or {path, push: metres away, gain, matte: true to only hide what is behind}; `card` is a flat picture standing `at` so many metres, inside smoke if it is there; near and far cut out a slice" },
    Op { name: "grade", inputs: &["in", "mask?"], params: &["exposure", "slope", "offset", "power", "saturation", "contrast", "pivot", "temperature", "tint", "cdl"], about: "exposure in stops, ASC CDL, contrast about a pivot, white balance" },
    Op { name: "qualify", inputs: &["in"], params: &["hue", "hue_width", "sat", "lum", "soft"], about: "a matte of the pixels in a hue, saturation and luminance range, for a secondary grade" },
    Op { name: "hue_curves", inputs: &["in", "mask?"], params: &["hue_hue", "hue_sat", "hue_lum", "lum_sat", "sat_sat"], about: "change one colour and leave the rest: curves as [[x, y], ...]. Hue 0-360 (0 red, 120 green, 240 blue) to degrees of turn, to times saturation, to stops; lum_sat and sat_sat 0-1 to times saturation" },
    Op { name: "chroma_key", inputs: &["in", "garbage?", "core?"], params: &["screen", "color", "gain", "balance", "black", "white", "despill", "shrink", "soften"], about: "pull a green or blue screen; returns the subject, screen light removed, premultiplied" },
    Op { name: "luma_key", inputs: &["in"], params: &["low", "high", "invert"], about: "a matte from brightness" },
    Op { name: "difference_key", inputs: &["in", "clean"], params: &["low", "high"], about: "a matte of what differs from a clean plate" },
    Op { name: "matte", inputs: &["in", "matte"], params: &["invert"], about: "multiply an image by a matte" },
    Op { name: "invert", inputs: &["in"], params: &[], about: "1 minus a matte" },
    Op { name: "matte_size", inputs: &["in"], params: &["grow", "soften"], about: "grow (positive) or shrink a matte in pixels, then soften it" },
    Op { name: "blur", inputs: &["in", "mask?"], params: &["size", "size_y"], about: "Gaussian blur, radius (sigma) in pixels" },
    Op { name: "sharpen", inputs: &["in"], params: &["amount", "size"], about: "unsharp mask on luminance" },
    Op { name: "glow", inputs: &["in"], params: &["threshold", "size", "strength", "tint"], about: "light spill around highlights, summed over five widths" },
    Op { name: "defocus", inputs: &["in", "depth"], params: &["focus", "blur", "max"], about: "depth of field from a depth layer, with round highlights" },
    Op { name: "transform", inputs: &["in"], params: &["x", "y", "scale", "scale_y", "rotate", "pivot", "size"], about: "move (pixels), scale, rotate (degrees) about a pivot" },
    Op { name: "pin", inputs: &["in", "like?"], params: &["corners", "follow", "size"], about: "put a picture on four corners [[x, y] x 4] from top left clockwise, or on a surface from kin footage plane (`follow`)" },
    Op { name: "lens", inputs: &["in"], params: &["k1", "k2", "squeeze", "fringe", "undo"], about: "lens distortion, anamorphic squeeze and colour fringing; undo removes the same lens" },
    Op { name: "grain", inputs: &["in"], params: &["amount", "size", "color", "seed"], about: "film grain, strongest in the mid-tones" },
    Op { name: "convert", inputs: &["in"], params: &["from", "to"], about: "reinterpret colour: from one space to another" },
    Op { name: "lut", inputs: &["in"], params: &["path", "space", "mix"], about: "apply a .cube file in the space it was made for" },
    Op { name: "film", inputs: &["in"], params: &["stock", "push", "exposure", "halation", "grain", "seed"], about: "scene light through a film stock and its print, for the final image: negative_500t, negative_250d, negative_50d, slide_100, bw_400, bw_ortho" },
    Op { name: "tone", inputs: &["in"], params: &["exposure"], about: "AgX-style view: scene light to display light, for the final image" },
    Op { name: "clamp", inputs: &["in"], params: &["low", "high"], about: "limit values" },
];

/// Where files come from. The host decodes; the graph never touches the disk itself.
pub trait Source {
    /// An 8 or 16-bit picture as straight RGBA in 0..1.
    fn picture(&self, path: &str) -> Result<Image, String>;
    fn exr(&self, path: &str) -> Result<Rc<Exr>, String>;
    fn text(&self, path: &str) -> Result<String, String>;
    fn deep(&self, path: &str) -> Result<Rc<crate::deep::Deep>, String> { Err(format!("{path}: no deep pictures here")) }
}

struct Node {
    op: &'static Op,
    inputs: BTreeMap<String, Vec<usize>>,
    params: Map<String, Value>,
}

pub struct Graph {
    ids: Vec<String>,
    nodes: Vec<Node>,
    /// Evaluation order, inputs first.
    order: Vec<usize>,
    output: usize,
    size: Option<(usize, usize)>,
    pub warnings: Vec<Value>,
}

/// OKLab's angle for a hue as it is named on a colour wheel: red 0, yellow 60, green 120, cyan 180, blue 240, magenta 300.
fn name_hue(h: f64) -> f64 { const K: [(f64, f64); 7] = [(29.2, 0.0), (109.8, 60.0), (142.5, 120.0), (194.8, 180.0), (264.1, 240.0), (328.4, 300.0), (389.2, 360.0)]; let h = (h - 29.2).rem_euclid(360.0) + 29.2; let i = K.iter().rposition(|k| k.0 <= h).unwrap_or(0).min(5); K[i].1 + (h - K[i].0) / (K[i + 1].0 - K[i].0) * 60.0 }

/// A smooth curve through points that never swings past them; round for hues.
struct Curve { p: Vec<[f64; 2]>, m: Vec<f64> }
impl Curve {
    fn new(mut p: Vec<[f64; 2]>, neutral: f64, round: bool) -> Curve {
        p.sort_by(|a, b| a[0].total_cmp(&b[0]));
        p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9);
        // One point pulls its surroundings, 60 degrees either way, and leaves the rest alone.
        if round && p.len() == 1 { let q = p[0]; p = vec![[q[0] - 60.0, neutral], q, [q[0] + 60.0, neutral]]; p.push([q[0] + 180.0, neutral]); for k in &mut p { k[0] = k[0].rem_euclid(360.0); } p.sort_by(|a, b| a[0].total_cmp(&b[0])); }
        if round { let (a, b) = (p[p.len() - 1], p[0]); p.insert(0, [a[0] - 360.0, a[1]]); p.push([b[0] + 360.0, b[1]]); }
        let n = p.len();
        let d: Vec<f64> = (0..n.saturating_sub(1)).map(|i| (p[i + 1][1] - p[i][1]) / (p[i + 1][0] - p[i][0])).collect();
        let m = (0..n).map(|i| if n == 1 { 0.0 } else if i == 0 { d[0] } else if i == n - 1 { d[n - 2] } else if d[i - 1] * d[i] <= 0.0 { 0.0 } else { 2.0 * d[i - 1] * d[i] / (d[i - 1] + d[i]) }).collect();
        Curve { p, m }
    }
    fn at(&self, x: f64) -> f64 { let n = self.p.len(); let i = self.p.partition_point(|p| p[0] <= x); if i == 0 { return self.p[0][1]; } if i == n { return self.p[n - 1][1]; } let (a, b) = (self.p[i - 1], self.p[i]); let w = b[0] - a[0]; let t = (x - a[0]) / w; let (t2, t3) = (t * t, t * t * t); (2.0 * t3 - 3.0 * t2 + 1.0) * a[1] + (t3 - 2.0 * t2 + t) * w * self.m[i - 1] + (3.0 * t2 - 2.0 * t3) * b[1] + (t3 - t2) * w * self.m[i] }
}

/// The map that puts a picture of w by h on four corners.
fn quad(w: f64, h: f64, q: [[f64; 2]; 4]) -> Option<[[f64; 3]; 3]> {
    let (d1, d2, d3) = ([q[1][0] - q[2][0], q[1][1] - q[2][1]], [q[3][0] - q[2][0], q[3][1] - q[2][1]], [q[0][0] - q[1][0] + q[2][0] - q[3][0], q[0][1] - q[1][1] + q[2][1] - q[3][1]]);
    let det = d1[0] * d2[1] - d2[0] * d1[1];
    if det.abs() < 1e-9 { return None; }
    let (g, k) = ((d3[0] * d2[1] - d2[0] * d3[1]) / det, (d1[0] * d3[1] - d3[0] * d1[1]) / det);
    Some([[(q[1][0] - q[0][0] + g * q[1][0]) / w, (q[3][0] - q[0][0] + k * q[3][0]) / h, q[0][0]], [(q[1][1] - q[0][1] + g * q[1][1]) / w, (q[3][1] - q[0][1] + k * q[3][1]) / h, q[0][1]], [g / w, k / h, 1.0]])
}

/// The operations, as data an agent can read.
pub fn describe() -> Value {
    json!({
        "ops": OPS.iter().map(|o| json!({"op": o.name, "inputs": o.inputs, "params": o.params, "about": o.about})).collect::<Vec<_>>(),
        "merge_modes": MODES,
        "spaces": SPACES.iter().map(|s| json!({"id": s.id, "about": s.about})).collect::<Vec<_>>(),
        "animate": {"keys": [[0, 0.0], [24, 1.0]], "ease": "linear or smooth"},
        "example": {"size": [1920, 1080], "output": "final", "nodes": [
            {"id": "beauty", "op": "read", "path": "exr/frame-%06d.exr"},
            {"id": "hero", "op": "crypto", "path": "exr/frame-%06d.exr", "objects": ["ship*"]},
            {"id": "warm", "op": "grade", "in": "beauty", "mask": "hero", "exposure": 0.5, "temperature": 0.2},
            {"id": "final", "op": "glow", "in": "warm", "strength": 0.2}
        ]}
    })
}

fn nearest<'a>(word: &str, all: impl Iterator<Item = &'a str>) -> String {
    let all: Vec<&str> = all.collect();
    let dist = |a: &str, b: &str| {
        let b: Vec<char> = b.chars().collect();
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.chars().enumerate() {
            let mut diag = row[0];
            row[0] = i + 1;
            for j in 0..b.len() {
                let next = (row[j + 1] + 1).min(row[j] + 1).min(diag + usize::from(ca != b[j]));
                diag = std::mem::replace(&mut row[j + 1], next);
            }
        }
        row[b.len()]
    };
    match all.iter().min_by_key(|c| dist(word, c)) {
        Some(c) if dist(word, c) <= 2 => format!("did you mean `{c}`?"),
        _ => format!("use one of: {}", all.join(", ")),
    }
}

impl Graph {
    pub fn parse(v: &Value) -> Result<Self, String> {
        let list = v["nodes"].as_array().filter(|n| !n.is_empty()).ok_or("the graph needs a `nodes` list")?;
        if let Some(k) = v.as_object().and_then(|o| o.keys().find(|k| !["nodes", "output", "size", "name", "note"].contains(&k.as_str()))) {
            return Err(format!("the graph has no field `{k}` (use nodes, output, size, name, note)"));
        }
        let mut ids: Vec<String> = Vec::new();
        for (i, n) in list.iter().enumerate() {
            let id = n["id"].as_str().filter(|s| !s.is_empty()).ok_or(format!("node {i} needs an `id`"))?;
            if ids.iter().any(|x| x == id) {
                return Err(format!("two nodes are called `{id}`"));
            }
            ids.push(id.into());
        }
        let find = |from: &str, slot: &str, v: &Value| -> Result<usize, String> {
            let name = v.as_str().ok_or(format!("node `{from}`: input `{slot}` is the id of another node"))?;
            ids.iter().position(|x| x == name).ok_or_else(|| format!("node `{from}`: input `{slot}` names `{name}`, which does not exist; {}", nearest(name, ids.iter().map(String::as_str))))
        };
        let mut nodes = Vec::new();
        for (n, id) in list.iter().zip(&ids) {
            let name = n["op"].as_str().ok_or(format!("node `{id}` needs an `op`"))?;
            let op = OPS.iter().find(|o| o.name == name).ok_or_else(|| format!("node `{id}`: no operation `{name}`; {}", nearest(name, OPS.iter().map(|o| o.name))))?;
            let slot = |s: &'static str| s.trim_end_matches(['?', '*']);
            let (mut inputs, mut params) = (BTreeMap::new(), Map::new());
            for (k, val) in n.as_object().expect("has fields") {
                if ["id", "op", "note"].contains(&k.as_str()) {
                } else if let Some(s) = op.inputs.iter().find(|s| slot(s) == k) {
                    let from = match val.as_array() {
                        Some(a) if s.ends_with('*') => a.iter().map(|v| find(id, k, v)).collect::<Result<_, _>>()?,
                        _ => vec![find(id, k, val)?],
                    };
                    inputs.insert(k.clone(), from);
                } else if op.params.contains(&k.as_str()) {
                    params.insert(k.clone(), val.clone());
                } else {
                    return Err(format!("node `{id}`: {name} has no `{k}`; {}", nearest(k, op.inputs.iter().map(|s| slot(s)).chain(op.params.iter().copied()))));
                }
            }
            if let Some(s) = op.inputs.iter().find(|s| !s.ends_with('?') && inputs.get(slot(s)).is_none_or(|v: &Vec<usize>| v.is_empty())) {
                return Err(format!("node `{id}`: {name} needs an input `{}`", slot(s)));
            }
            nodes.push(Node { op, inputs, params });
        }
        let output = match v.get("output") {
            Some(o) => find("output", "output", o)?,
            None => nodes.len() - 1,
        };
        // Depth-first from the output: gives the order, finds loops and what is never used.
        let mut state = vec![0u8; nodes.len()];
        let mut order = Vec::new();
        let mut stack = vec![(output, false)];
        while let Some((i, done)) = stack.pop() {
            if done {
                state[i] = 2;
                order.push(i);
                continue;
            }
            match state[i] {
                2 => continue,
                1 => return Err(format!("node `{}` is part of a loop", ids[i])),
                _ => state[i] = 1,
            }
            stack.push((i, true));
            for &from in nodes[i].inputs.values().flatten() {
                match state[from] {
                    0 => stack.push((from, false)),
                    1 => return Err(format!("nodes `{}` and `{}` are part of a loop", ids[i], ids[from])),
                    _ => {}
                }
            }
        }
        let warnings = (0..nodes.len()).filter(|&i| state[i] == 0).map(|i| json!({"code": "COMP-UNUSED", "node": ids[i], "message": "nothing uses this node", "fix": "connect it or remove it"})).collect();
        let size = match v.get("size") {
            None => None,
            Some(s) => Some(pair(s).ok_or("`size` is [width, height]")?),
        };
        Ok(Graph { ids, nodes, order, output, size, warnings })
    }

    pub fn output_name(&self) -> &str {
        &self.ids[self.output]
    }

    /// Every file pattern the graph reads.
    pub fn files(&self) -> Vec<&str> {
        self.order.iter().flat_map(|&i| { let p = &self.nodes[i].params; p.get("path").and_then(Value::as_str).into_iter().chain(p.get("layers").and_then(Value::as_array).into_iter().flatten().filter_map(|l| l.as_str().or(l["path"].as_str()))) }).collect()
    }

    /// Draw one frame. The result is premultiplied linear ACEScg.
    pub fn frame(&self, frame: f64, src: &dyn Source) -> Result<Rc<Image>, String> {
        let mut uses = vec![0usize; self.nodes.len()];
        self.order.iter().for_each(|&i| self.nodes[i].inputs.values().flatten().for_each(|&f| uses[f] += 1));
        let mut done: HashMap<usize, Rc<Image>> = HashMap::new();
        for &i in &self.order {
            let n = &self.nodes[i];
            let get = |slot: &str| n.inputs.get(slot).map(|v| Rc::clone(&done[&v[0]]));
            let all: Vec<Rc<Image>> = n.inputs.get("in").map(|v| v.iter().map(|f| Rc::clone(&done[f])).collect()).unwrap_or_default();
            let mut c = Call { p: &n.params, frame, size: self.size, src };
            let img = c.run(n.op.name, &get, &all).map_err(|e| format!("node `{}` at frame {frame}: {e}", self.ids[i]))?;
            done.insert(i, Rc::new(img));
            // Free pictures nobody else needs: graphs at 4K would not fit in memory otherwise.
            for &f in n.inputs.values().flatten() {
                uses[f] -= 1;
                if uses[f] == 0 && f != self.output {
                    done.remove(&f);
                }
            }
        }
        Ok(done.remove(&self.output).expect("the output was drawn"))
    }
}

fn pair(v: &Value) -> Option<(usize, usize)> {
    let a = v.as_array().filter(|a| a.len() == 2)?;
    let side = |v: &Value| v.as_u64().filter(|n| (1..=32_768).contains(n)).map(|n| n as usize);
    Some((side(&a[0])?, side(&a[1])?))
}

fn space_named(id: &str) -> Result<&'static Space, String> {
    space(id).ok_or_else(|| format!("no colour space `{id}`; {}", nearest(id, SPACES.iter().map(|s| s.id))))
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    if hi <= lo {
        return if v >= hi { 1.0 } else { 0.0 };
    }
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn unpremult(p: Px) -> Px {
    if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]] } else { p }
}

type Get<'a> = &'a dyn Fn(&str) -> Option<Rc<Image>>;

struct Call<'a> {
    p: &'a Map<String, Value>,
    frame: f64,
    size: Option<(usize, usize)>,
    src: &'a dyn Source,
}

impl Call<'_> {
    fn value(&self, v: &Value, key: &str) -> Result<f64, String> {
        if let Some(n) = v.as_f64() {
            return Ok(n);
        }
        let bad = || format!("`{key}` is a number or {{\"keys\": [[frame, value], ...]}}");
        let mut keys: Vec<(f64, f64)> = v["keys"].as_array().filter(|k| !k.is_empty()).ok_or_else(bad)?.iter()
            .map(|k| Some((k[0].as_f64()?, k[1].as_f64()?))).collect::<Option<_>>().ok_or_else(bad)?;
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        let i = keys.partition_point(|k| k.0 <= self.frame);
        if i == 0 || i == keys.len() {
            return Ok(keys[i.min(keys.len() - 1)].1);
        }
        let (a, b) = (keys[i - 1], keys[i]);
        let t = (self.frame - a.0) / (b.0 - a.0);
        let t = match v["ease"].as_str().unwrap_or("linear") {
            "linear" => t,
            "smooth" => t * t * (3.0 - 2.0 * t),
            e => return Err(format!("`{key}`: ease is linear or smooth, not `{e}`")),
        };
        Ok(a.1 + (b.1 - a.1) * t)
    }

    fn num(&self, key: &str, default: f64) -> Result<f64, String> {
        self.p.get(key).map_or(Ok(default), |v| self.value(v, key))
    }

    /// One number for all three channels, or three.
    fn rgb(&self, key: &str, default: [f64; 3]) -> Result<[f64; 3], String> {
        match self.p.get(key) {
            None => Ok(default),
            Some(Value::Array(a)) if a.len() == 3 => Ok([self.value(&a[0], key)?, self.value(&a[1], key)?, self.value(&a[2], key)?]),
            Some(Value::Array(_)) => Err(format!("`{key}` is one number or [r, g, b]")),
            Some(v) => Ok([self.value(v, key)?; 3]),
        }
    }

    fn point(&self, key: &str, default: [f64; 2]) -> Result<[f64; 2], String> {
        match self.p.get(key) {
            None => Ok(default),
            Some(Value::Array(a)) if a.len() == 2 => Ok([self.value(&a[0], key)?, self.value(&a[1], key)?]),
            _ => Err(format!("`{key}` is [x, y]")),
        }
    }

    fn word<'b>(&'b self, key: &str, default: &'b str) -> Result<&'b str, String> {
        self.p.get(key).map_or(Ok(default), |v| v.as_str().ok_or(format!("`{key}` is text")))
    }

    fn flag(&self, key: &str) -> Result<bool, String> {
        self.p.get(key).map_or(Ok(false), |v| v.as_bool().ok_or(format!("`{key}` is true or false")))
    }

    fn canvas(&self) -> Result<(usize, usize), String> {
        match self.p.get("size") {
            Some(v) => pair(v).ok_or("`size` is [width, height]".into()),
            None => self.size.ok_or("needs a `size`, on the node or on the graph".into()),
        }
    }

    /// The file for this frame: `%d` or `%06d`, shifted by `offset`, or fixed with `hold`.
    fn path(&self) -> Result<String, String> {
        let p = self.word("path", "")?;
        if p.is_empty() {
            return Err("needs a `path`".into());
        }
        let f = if self.p.contains_key("hold") { self.num("hold", 0.0)? } else { self.frame + self.num("offset", 0.0)? };
        frame_path(p, f.round() as i64)
    }

    fn same(a: &Image, b: &Image, what: &str) -> Result<(), String> {
        if (a.w, a.h) == (b.w, b.h) { Ok(()) } else { Err(format!("{what} is {}x{} but the image is {}x{}; use transform with a size to match them", b.w, b.h, a.w, a.h)) }
    }

    /// Blend a result back over the input through an optional mask.
    fn masked(input: &Image, out: Image, mask: Option<Rc<Image>>) -> Result<Image, String> {
        let Some(m) = mask else { return Ok(out) };
        Self::same(input, &m, "the mask")?;
        Ok(Image::build(out.w, out.h, |x, y| {
            let (a, b, k) = (input.at(x, y), out.at(x, y), m.at(x, y)[3].clamp(0.0, 1.0));
            std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k)
        }))
    }

    fn run(&mut self, op: &str, get: Get<'_>, all: &[Rc<Image>]) -> Result<Image, String> {
        let input = all.first().cloned();
        let i = || input.as_deref().expect("checked when the graph was parsed");
        Ok(match op {
            "read" => self.read()?,
            "constant" => {
                let (w, h) = self.canvas()?;
                let (c, a) = (self.rgb("color", [0.0; 3])?, self.num("alpha", 1.0)?);
                Image::new(w, h, [(c[0] * a) as f32, (c[1] * a) as f32, (c[2] * a) as f32, a as f32])
            }
            "ramp" => {
                let (w, h) = self.canvas()?;
                let (a, b) = (self.point("from", [0.0, 0.0])?, self.point("to", [0.0, h as f64])?);
                let (c0, c1) = (self.rgb("color0", [0.0; 3])?, self.rgb("color1", [1.0; 3])?);
                let d = [b[0] - a[0], b[1] - a[1]];
                let len = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
                Image::build(w, h, |x, y| {
                    let t = (((x as f64 + 0.5 - a[0]) * d[0] + (y as f64 + 0.5 - a[1]) * d[1]) / len).clamp(0.0, 1.0);
                    let v = |k: usize| (c0[k] + (c1[k] - c0[k]) * t) as f32;
                    [v(0), v(1), v(2), 1.0]
                })
            }
            "roto" => {
                let (w, h) = match get("like") { Some(l) => (l.w, l.h), None => self.canvas()? };
                let shapes: Vec<roto::Shape> = self.p.get("shapes").and_then(Value::as_array).filter(|s| !s.is_empty()).ok_or("needs `shapes`")?.iter().map(|s| roto::Shape::load(s, &|p| self.src.text(p))).collect::<Result<_, _>>()?;
                roto::draw(&shapes, w, h, self.frame, self.num("shutter", 0.0)?)
            }
            "deep" => {
                let frame = if self.p.contains_key("hold") { self.num("hold", 0.0)? } else { self.frame + self.num("offset", 0.0)? }.round() as i64; let none = vec![]; let list = self.p.get("layers").and_then(Value::as_array).unwrap_or(&none);
                let files = list.iter().map(|l| self.src.deep(&frame_path(l.as_str().or(l["path"].as_str()).ok_or("each of `layers` is a file or {path: ...}")?, frame)?)).collect::<Result<Vec<_>, String>>()?;
                let parts = list.iter().zip(&files).map(|(l, d)| { let num = |k: &str, v: f64| l.get(k).map_or(Ok(v), |x| self.value(x, k)); let gain = match l.get("gain") { Some(Value::Array(a)) if a.len() == 3 => [self.value(&a[0], "gain")? as f32, self.value(&a[1], "gain")? as f32, self.value(&a[2], "gain")? as f32], _ => [num("gain", 1.0)? as f32; 3] }; Ok(crate::deep::Part { deep: d, push: num("push", 0.0)? as f32, gain, hold: l["matte"] == true }) }).collect::<Result<Vec<_>, String>>()?;
                let card = get("card"); if parts.is_empty() && card.is_none() { return Err("needs `layers`".into()); } let at = self.num("at", 1.0)? as f32; crate::deep::flatten(&parts, card.as_deref().map(|c| (c, at)), self.num("near", 0.0)? as f32, self.num("far", 1e30)? as f32)?
            }
            "crypto" => self.crypto()?,
            "merge" => {
                let (a, b) = (get("a").expect("checked"), get("b").expect("checked"));
                Self::same(&b, &a, "layer a")?;
                let mode = self.word("mode", "over")?;
                merge(mode, [0.0; 4], [0.0; 4]).ok_or_else(|| format!("no merge mode `{mode}`; {}", nearest(mode, MODES.iter().copied())))?;
                let mix = self.num("mix", 1.0)? as f32;
                let out = Image::build(b.w, b.h, |x, y| {
                    let (p, q) = (a.at(x, y), b.at(x, y));
                    let r = merge(mode, p, q).expect("checked");
                    std::array::from_fn(|c| q[c] + (r[c] - q[c]) * mix)
                });
                Self::masked(&b, out, get("mask"))?
            }
            "sum" => {
                let gains = match self.p.get("gains") {
                    None => vec![[1.0f32; 3]; all.len()],
                    Some(Value::Array(g)) if g.len() == all.len() => g.iter().map(|v| {
                        let one = |v: &Value| self.value(v, "gains").map(|n| n as f32);
                        match v { Value::Array(a) if a.len() == 3 => Ok([one(&a[0])?, one(&a[1])?, one(&a[2])?]), v => one(v).map(|n| [n; 3]) }
                    }).collect::<Result<_, String>>()?,
                    _ => return Err(format!("`gains` needs {} entries, one per input", all.len())),
                };
                all.iter().try_for_each(|a| Self::same(i(), a, "one input"))?;
                Image::build(i().w, i().h, |x, y| {
                    let mut s = [0.0f32; 4];
                    for (a, g) in all.iter().zip(&gains) {
                        let p = a.at(x, y);
                        (0..3).for_each(|c| s[c] += p[c] * g[c]);
                        s[3] = s[3].max(p[3]);
                    }
                    s
                })
            }
            "grade" => Self::masked(i(), self.grade(i())?, get("mask"))?,
            "qualify" => {
                let range = |k: &str, d: [f64; 2]| self.point(k, d).map(|v| v.map(|n| n as f32));
                let hue = self.p.get("hue").map(|v| self.value(v, "hue")).transpose()?.map(|h| h as f32);
                let (width, sat, lum, soft) = (self.num("hue_width", 30.0)? as f32, range("sat", [0.0, 10.0])?, range("lum", [0.0, 1e6])?, self.num("soft", 0.1)? as f32);
                i().map(|p| {
                    let u = unpremult(p);
                    let (hi, lo) = (u[0].max(u[1]).max(u[2]), u[0].min(u[1]).min(u[2]));
                    let (d, y) = (hi - lo, luma(u));
                    let s = if hi > 1e-6 { d / hi } else { 0.0 };
                    let mut k = smoothstep(sat[0] - soft, sat[0], s) * (1.0 - smoothstep(sat[1], sat[1] + soft, s));
                    k *= smoothstep(lum[0] * (1.0 - soft) - 1e-6, lum[0], y) * (1.0 - smoothstep(lum[1], lum[1] * (1.0 + soft), y));
                    if let Some(want) = hue {
                        let h = if d < 1e-6 { return [0.0; 4] } else if hi == u[0] { (u[1] - u[2]) / d } else if hi == u[1] { 2.0 + (u[2] - u[0]) / d } else { 4.0 + (u[0] - u[1]) / d };
                        let off = ((h * 60.0 - want + 540.0).rem_euclid(360.0) - 180.0).abs();
                        k *= 1.0 - smoothstep(width, width * (1.0 + soft * 5.0), off);
                    }
                    [k * p[3]; 4]
                })
            }
            "hue_curves" => Self::masked(i(), self.hue_curves(i())?, get("mask"))?,
            "chroma_key" => self.chroma_key(i(), get)?,
            "luma_key" => {
                let (lo, hi, inv) = (self.num("low", 0.0)? as f32, self.num("high", 1.0)? as f32, self.flag("invert")?);
                i().map(|p| { let k = smoothstep(lo, hi, luma(p)); [if inv { 1.0 - k } else { k }; 4] })
            }
            "difference_key" => {
                let clean = get("clean").expect("checked");
                Self::same(i(), &clean, "the clean plate")?;
                let (lo, hi) = (self.num("low", 0.02)? as f32, self.num("high", 0.1)? as f32);
                Image::build(i().w, i().h, |x, y| {
                    let (p, q) = (i().at(x, y), clean.at(x, y));
                    let d = (0..3).map(|c| (p[c] - q[c]).abs()).fold(0.0, f32::max) / (0.18 + luma(q).max(0.0)).sqrt();
                    [smoothstep(lo, hi, d); 4]
                })
            }
            "matte" => {
                let (m, inv) = (get("matte").expect("checked"), self.flag("invert")?);
                Self::same(i(), &m, "the matte")?;
                Image::build(i().w, i().h, |x, y| {
                    let k = m.at(x, y)[3].clamp(0.0, 1.0);
                    i().at(x, y).map(|v| v * if inv { 1.0 - k } else { k })
                })
            }
            "invert" => i().map(|p| [1.0 - p[3]; 4]),
            "matte_size" => matte_size(i(), self.num("grow", 0.0)?, self.num("soften", 0.0)?),
            "blur" => {
                let x = self.num("size", 5.0)?;
                Self::masked(i(), i().blur(x, self.num("size_y", x)?), get("mask"))?
            }
            "sharpen" => {
                let (amount, soft) = (self.num("amount", 0.5)? as f32, i().blur(self.num("size", 1.0)?, self.num("size", 1.0)?));
                Image::build(i().w, i().h, |x, y| {
                    let p = i().at(x, y);
                    let (l, s) = (luma(p), luma(soft.at(x, y)));
                    // A gain, not an offset: hue is kept and shadows do not go negative.
                    let g = if l > 1e-6 { ((l + amount * (l - s)) / l).clamp(0.25, 4.0) } else { 1.0 };
                    [p[0] * g, p[1] * g, p[2] * g, p[3]]
                })
            }
            "glow" => {
                let (th, size, k, tint) = (self.num("threshold", 1.0)? as f32, self.num("size", 12.0)?, self.num("strength", 0.25)? as f32, self.rgb("tint", [1.0; 3])?);
                let hot = i().map(|p| { let l = luma(p); let g = if l > 1e-6 { (l - th).max(0.0) / l } else { 0.0 }; [p[0] * g, p[1] * g, p[2] * g, 0.0] });
                let widths = [(0.5, 0.36), (1.0, 0.26), (2.2, 0.18), (5.0, 0.12), (11.0, 0.08)];
                let halos: Vec<(Image, f32)> = widths.iter().map(|&(s, w)| (hot.blur(size * s, size * s), w)).collect();
                Image::build(i().w, i().h, |x, y| {
                    let mut p = i().at(x, y);
                    for (h, w) in &halos {
                        let v = h.at(x, y);
                        (0..3).for_each(|c| p[c] += v[c] * w * k * tint[c] as f32);
                    }
                    p
                })
            }
            "defocus" => {
                let depth = get("depth").expect("checked");
                Self::same(i(), &depth, "the depth layer")?;
                let (focus, blur, max) = (self.num("focus", 5.0)? as f32, self.num("blur", 12.0)? as f32, self.num("max", 40.0)? as f32);
                defocus(i(), &depth, focus, blur, max.clamp(0.0, 120.0))
            }
            "transform" => {
                let (w, h) = if self.p.contains_key("size") { self.canvas()? } else { (i().w, i().h) };
                let piv = self.point("pivot", [i().w as f64 / 2.0, i().h as f64 / 2.0])?;
                let (dx, dy, sx) = (self.num("x", 0.0)?, self.num("y", 0.0)?, self.num("scale", 1.0)?);
                let sy = self.num("scale_y", sx)?;
                if sx.abs() < 1e-6 || sy.abs() < 1e-6 {
                    return Ok(Image::new(w, h, [0.0; 4]));
                }
                let (sin, cos) = self.num("rotate", 0.0)?.to_radians().sin_cos();
                // A new size keeps the pivot at the same relative place.
                let to = [piv[0] / i().w as f64 * w as f64 + dx, piv[1] / i().h as f64 * h as f64 + dy];
                i().warp(w, h, (1.0 / sx.abs().min(sy.abs())).max(1.0), |x, y| {
                    let (u, v) = (x - to[0], y - to[1]);
                    ((u * cos + v * sin) / sx + piv[0], (v * cos - u * sin) / sy + piv[1])
                })
            }
            "lens" => self.lens(i())?,
            "grain" => {
                let (amount, size, colour, seed) = (self.num("amount", 0.3)? as f32, self.num("size", 1.2)?, self.num("color", 0.3)? as f32, self.num("seed", 1.0)? as u64);
                grain(i(), amount, size, colour, seed, self.frame.round() as i64)
            }
            "convert" => i().convert(space_named(self.word("from", "acescg")?)?, space_named(self.word("to", "acescg")?)?),
            "lut" => {
                let cube = Cube::parse(&self.src.text(&self.path()?)?)?;
                let (s, mix) = (space_named(self.word("space", "acescct")?)?, self.num("mix", 1.0)?);
                let (there, back) = (Convert::new(working(), s), Convert::new(s, working()));
                i().on_colour(|v| { let o = back.rgb(cube.sample(there.rgb(v))); std::array::from_fn(|c| v[c] + (o[c] - v[c]) * mix) })
            }
            "pin" => {
                let (w, h) = match get("like") { Some(l) => (l.w, l.h), None => self.canvas()? };
                let q = match (self.p.get("follow").and_then(Value::as_str), self.p.get("corners").and_then(Value::as_array)) {
                    (Some(f), _) => roto::corners(&self.src.text(f)?, f, self.frame)?,
                    (None, Some(c)) if c.len() == 4 => { let mut o = [[0.0; 2]; 4]; for (o, c) in o.iter_mut().zip(c) { for (k, v) in o.iter_mut().enumerate() { *v = self.value(&c[k], "corners")?; } } o }
                    _ => return Err("needs `corners`, four [x, y], or `follow`, a file from kin footage plane".into()),
                };
                let (iw, ih) = (i().w as f64, i().h as f64);
                let m = roto::undo(&quad(iw, ih, q).ok_or("the four corners do not make a surface")?);
                let long = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
                let area = (iw / long(q[0], q[1]).min(long(q[3], q[2])).max(1.0)).max(ih / long(q[0], q[3]).min(long(q[1], q[2])).max(1.0));
                i().warp(w, h, area.max(1.01), |x, y| { let w = m[2][0] * x + m[2][1] * y + m[2][2]; if w * m[2][2] <= 0.0 && w <= 0.0 { return (-1e6, -1e6); } let p = roto::send(&m, [x, y]); (p[0], p[1]) })
            }
            "film" => {
                let id = self.word("stock", "negative_250d")?;
                let s = crate::film::STOCKS.iter().find(|s| s.id == id).ok_or_else(|| format!("no film stock `{id}`: {}", crate::film::STOCKS.iter().map(|s| s.id).collect::<Vec<_>>().join(", ")))?;
                let gain = self.num("exposure", 0.0)?.exp2();
                let (halo, grains) = (self.num("halation", 1.0)?, self.num("grain", 1.0)?);
                let develop = crate::film::develop(s, self.num("push", 0.0)?);
                let (to, back) = (Convert::new(working(), space_named("linear-srgb")?), Convert::new(space_named("linear-srgb")?, working()));
                let lit = crate::film::halo(i(), s.halo * halo);
                let seen = lit.on_colour(|v| back.rgb(develop(to.rgb(v.map(|c| c * gain)))));
                if grains > 0.0 { let k = i().w as f64 / 1920.0; grain(&seen, (s.grain * grains) as f32, s.grain_size * k.max(0.4), if id.starts_with("bw") { 0.0 } else { 0.35 }, self.num("seed", 1.0)? as u64, self.frame.round() as i64) } else { seen }
            }
            "tone" => {
                let gain = self.num("exposure", 0.0)?.exp2();
                let (to, back) = (Convert::new(working(), space_named("linear-srgb")?), Convert::new(space_named("linear-srgb")?, working()));
                i().on_colour(|v| back.rgb(agx(to.rgb(v.map(|c| c * gain)))))
            }
            "clamp" => { let (lo, hi) = (self.num("low", 0.0)? as f32, self.num("high", 1.0)? as f32); i().map(|p| p.map(|v| v.max(lo).min(hi))) }
            _ => unreachable!("OPS lists every operation"),
        })
    }

    /// Curves over hue, brightness and saturation, in a space where hue is even (OKLab).
    fn hue_curves(&self, i: &Image) -> Result<Image, String> {
        let curve = |k: &str, neutral: f64, round: bool| -> Result<Option<Curve>, String> { match self.p.get(k) { None => Ok(None), Some(v) => { let p: Vec<[f64; 2]> = v.as_array().and_then(|a| a.iter().map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?])).collect::<Option<_>>()).filter(|p: &Vec<[f64; 2]>| !p.is_empty()).ok_or_else(|| format!("`{k}` is a curve: [[x, y], ...]"))?; Ok(Some(Curve::new(p, neutral, round))) } } };
        let (hh, hs, hl, ls, ss) = (curve("hue_hue", 0.0, true)?, curve("hue_sat", 1.0, true)?, curve("hue_lum", 0.0, true)?, curve("lum_sat", 1.0, false)?, curve("sat_sat", 1.0, false)?);
        let (to, back) = (Convert::new(working(), space_named("linear-srgb")?), Convert::new(space_named("linear-srgb")?, working()));
        Ok(i.on_colour(|v| {
            let c = to.rgb(v);
            let l = [0.412_221_47 * c[0] + 0.536_332_54 * c[1] + 0.051_445_99 * c[2], 0.211_903_5 * c[0] + 0.680_699_55 * c[1] + 0.107_396_96 * c[2], 0.088_302_46 * c[0] + 0.281_718_84 * c[1] + 0.629_978_7 * c[2]].map(f64::cbrt);
            let (mut y, a, b) = (0.210_454_26 * l[0] + 0.793_617_79 * l[1] - 0.004_072_05 * l[2], 1.977_998_5 * l[0] - 2.428_592_2 * l[1] + 0.450_593_71 * l[2], 0.025_904_04 * l[0] + 0.782_771_77 * l[1] - 0.808_675_77 * l[2]);
            // Red at 0, green at 120, blue at 240, as people name them.
            let mut h = b.atan2(a).to_degrees();
            let mut k = a.hypot(b);
            let named = name_hue(h);
            // Greys have no hue: what is done to a hue fades out towards them.
            let own = (k / 0.05).min(1.0);
            let s = (k / 0.32).min(1.0);
            let mut times = 1.0;
            if let Some(q) = &hs { times *= 1.0 + (q.at(named) - 1.0) * own; }
            if let Some(q) = &ls { times *= q.at(y.clamp(0.0, 1.0)); }
            if let Some(q) = &ss { times *= q.at(s); }
            if let Some(q) = &hl { y *= (q.at(named) * own / 3.0).exp2(); k *= (q.at(named) * own / 3.0).exp2(); }
            if let Some(q) = &hh { h += q.at(named) * own; }
            k *= times.max(0.0);
            let (a, b) = (k * h.to_radians().cos(), k * h.to_radians().sin());
            let l = [y + 0.396_337_78 * a + 0.215_803_76 * b, y - 0.105_561_35 * a - 0.063_854_17 * b, y - 0.089_484_18 * a - 1.291_485_5 * b].map(|v| v * v * v);
            back.rgb([4.076_741_7 * l[0] - 3.307_711_6 * l[1] + 0.230_969_93 * l[2], -1.268_438 * l[0] + 2.609_757_4 * l[1] - 0.341_319_4 * l[2], -0.004_196_09 * l[0] - 0.703_418_6 * l[1] + 1.707_614_7 * l[2]])
        }))
    }

    fn read(&self) -> Result<Image, String> {
        let path = self.path()?;
        let named = self.p.get("space").map(|_| self.word("space", "")).transpose()?.map(space_named).transpose()?;
        if !path.to_ascii_lowercase().ends_with(".exr") {
            let img = self.src.picture(&path)?;
            let flat = self.word("alpha", "straight")? == "ignore";
            let c = Convert::new(named.unwrap_or(space_named("srgb")?), working());
            return Ok(img.map(|p| {
                let v = c.rgb([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
                let a = if flat { 1.0 } else { p[3] };
                [v[0] as f32 * a, v[1] as f32 * a, v[2] as f32 * a, a]
            }));
        }
        let f = self.src.exr(&path)?;
        let layer = self.word("layer", "")?;
        let prefix = if layer.is_empty() { String::new() } else { format!("{layer}.") };
        let get = |c: &str| f.channels.get(&format!("{prefix}{c}"));
        let known = || {
            let mut l: Vec<&str> = f.channels.keys().map(|k| k.rsplit_once('.').map_or(if k.len() == 1 && "RGBA".contains(k.as_str()) { "" } else { k }, |p| p.0)).collect();
            l.dedup();
            l.into_iter().map(|s| if s.is_empty() { "(none: the main picture)" } else { s }).collect::<Vec<_>>().join(", ")
        };
        if let (Some(r), Some(g), Some(b)) = (get("R"), get("G"), get("B")) {
            let from = match named {
                Some(s) => s,
                None => file_space(&f)?,
            };
            let a = get("A").filter(|_| self.word("alpha", "").unwrap_or("") != "ignore");
            let img = Image { w: f.width, h: f.height, px: (0..r.len()).map(|k| [r[k], g[k], b[k], a.map_or(1.0, |a| a[k])]).collect() };
            return Ok(img.convert(from, working()));
        }
        // Data layers keep their numbers: one channel is spread to all, two or three go to R, G, B.
        let xyz: Vec<&Vec<f32>> = ["X", "Y", "Z"].iter().filter_map(|c| get(c)).collect();
        let one = f.channels.get(layer).or_else(|| if layer == "depth" { f.channels.get("Z") } else { None });
        match (xyz.len(), one) {
            (_, Some(v)) => Ok(Image { w: f.width, h: f.height, px: v.iter().map(|&v| [v; 4]).collect() }),
            (2 | 3, _) => Ok(Image { w: f.width, h: f.height, px: (0..f.width * f.height).map(|k| [xyz[0][k], xyz[1][k], xyz.get(2).map_or(0.0, |z| z[k]), 1.0]).collect() }),
            _ => Err(format!("{path} has no layer `{layer}`; it holds: {}", known())),
        }
    }

    fn crypto(&self) -> Result<Image, String> {
        let path = self.path()?;
        let f = self.src.exr(&path)?;
        let manifest: Map<String, Value> = f.strings.iter().find(|(k, _)| k.starts_with("cryptomatte/") && k.ends_with("/manifest"))
            .and_then(|(_, v)| serde_json::from_str(v).ok()).ok_or(format!("{path} has no Cryptomatte manifest"))?;
        let want = self.p.get("objects").and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or("needs `objects`, a list of names (* matches anything)")?;
        let mut ids = Vec::new();
        for w in want {
            let w = w.as_str().ok_or("`objects` is a list of names")?;
            let hits: Vec<&String> = manifest.keys().filter(|k| wildcard(w, k)).collect();
            if hits.is_empty() {
                return Err(format!("no object matches `{w}`; {}", nearest(w, manifest.keys().map(String::as_str))));
            }
            for k in hits {
                let hex = manifest[k].as_str().and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("the Cryptomatte manifest is damaged")?;
                ids.push(f32::from_bits(hex));
            }
        }
        let mut m = vec![0.0f32; f.width * f.height];
        let stem = f.channels.keys().find_map(|k| k.strip_suffix("00.R").or(k.strip_suffix("00.r"))).ok_or("no Cryptomatte channels")?.to_string();
        for rank in 0..8 {
            for (id, cov) in [("R", "G"), ("B", "A")] {
                let ch = |c: &str| f.channels.get(&format!("{stem}{rank:02}.{c}")).or_else(|| f.channels.get(&format!("{stem}{rank:02}.{}", c.to_lowercase())));
                if let (Some(a), Some(b)) = (ch(id), ch(cov)) {
                    m.iter_mut().zip(a.iter().zip(b)).for_each(|(m, (a, b))| if ids.contains(a) { *m += b });
                }
            }
        }
        Ok(Image { w: f.width, h: f.height, px: m.into_iter().map(|v| [v.min(1.0); 4]).collect() })
    }

    fn grade(&self, img: &Image) -> Result<Image, String> {
        let from_file = match self.p.get("cdl") {
            None => cdl::Cdl::default(),
            Some(v) => cdl::parse(&self.src.text(v.as_str().ok_or("`cdl` is a file path")?)?)?.remove(0),
        };
        let g = cdl::Cdl {
            slope: self.rgb("slope", from_file.slope)?,
            offset: self.rgb("offset", from_file.offset)?,
            power: self.rgb("power", from_file.power)?,
            saturation: self.num("saturation", from_file.saturation)?,
            ..from_file
        };
        if g.power.iter().any(|&p| p <= 0.0) {
            return Err("`power` must be above 0".into());
        }
        let neutral = g.slope == [1.0; 3] && g.offset == [0.0; 3] && g.power == [1.0; 3];
        let (gain, contrast, pivot) = (self.num("exposure", 0.0)?.exp2(), self.num("contrast", 1.0)?, self.num("pivot", 0.18)?);
        let (t, m) = (self.num("temperature", 0.0)?, self.num("tint", 0.0)?);
        // Warm and magenta as opposing stops, normalised so a grey keeps its luminance.
        let wb = [(0.5 * t + 0.25 * m).exp2(), (-0.5 * m).exp2(), (-0.5 * t + 0.25 * m).exp2()];
        let y = 0.272_228_72 * wb[0] + 0.674_081_77 * wb[1] + 0.053_689_52 * wb[2];
        Ok(img.on_colour(|v| {
            let mut c: [f64; 3] = std::array::from_fn(|i| v[i] * gain * wb[i] / y);
            if contrast != 1.0 {
                // In stops about the pivot, on the largest channel ratio-preserving: no hue shifts.
                let l = f64::from(luma([c[0] as f32, c[1] as f32, c[2] as f32, 1.0]));
                if l > 1e-9 {
                    let k = (l / pivot).powf(contrast - 1.0);
                    c = c.map(|v| v * k);
                }
            }
            if neutral {
                let l = f64::from(luma([c[0] as f32, c[1] as f32, c[2] as f32, 1.0]));
                c.map(|v| l + (v - l) * g.saturation)
            } else {
                g.apply(c)
            }
        }))
    }

    fn chroma_key(&self, img: &Image, get: Get<'_>) -> Result<Image, String> {
        let s = match self.word("screen", "green")? { "green" => 1, "blue" => 2, "red" => 0, o => return Err(format!("`screen` is green, blue or red, not `{o}`")) };
        let bal = self.num("balance", 0.5)? as f32;
        let others = |c: Px| { let (a, b) = (c[(s + 1) % 3], c[(s + 2) % 3]); bal * a.max(b) + (1.0 - bal) * a.min(b) };
        let diff = |c: Px| c[s] - others(c);
        let screen = match self.p.get("color") {
            Some(_) => { let c = self.rgb("color", [0.0; 3])?; [c[0] as f32, c[1] as f32, c[2] as f32, 1.0] }
            None => {
                // The screen is the typical strongest-coloured pixel, not the single strongest one.
                let mut d: Vec<(f32, Px)> = img.px.iter().step_by((img.px.len() / 40_000).max(1)).map(|&p| (diff(p), p)).filter(|v| v.0.is_finite()).collect();
                d.sort_by(|a, b| b.0.total_cmp(&a.0));
                let top = &d[..(d.len() / 5).max(1)];
                let mid = top[top.len() / 2].0;
                let near: Vec<Px> = top.iter().filter(|v| (v.0 - mid).abs() <= 0.15 * mid.abs()).map(|v| v.1).collect();
                std::array::from_fn(|c| near.iter().map(|p| p[c]).sum::<f32>() / near.len().max(1) as f32)
            }
        };
        let full = diff(screen);
        if full < 0.01 {
            return Err(format!("no {} screen found (the strongest screen colour is {:.3}, {:.3}, {:.3}); set `color` or check the read node's `space`", ["red", "green", "blue"][s], screen[0], screen[1], screen[2]));
        }
        let gain = self.num("gain", 1.0)? as f32;
        let (black, white) = (self.num("black", 0.0)? as f32, self.num("white", 1.0)? as f32);
        let despill = self.num("despill", 1.0)? as f32;
        let mut key = img.map(|p| {
            let a = 1.0 - (diff(p) / full * gain).clamp(0.0, 1.0);
            [((a - black) / (white - black).max(1e-4)).clamp(0.0, 1.0); 4]
        });
        let (shrink, soften) = (self.num("shrink", 0.0)?, self.num("soften", 0.0)?);
        if shrink != 0.0 || soften != 0.0 {
            key = matte_size(&key, -shrink, soften);
        }
        let (garbage, core) = (get("garbage"), get("core"));
        for m in [&garbage, &core].into_iter().flatten() {
            Self::same(img, m, "the hold-out matte")?;
        }
        Ok(Image::build(img.w, img.h, |x, y| {
            let p = img.at(x, y);
            let mut a = key.at(x, y)[3];
            if let Some(c) = &core { a = a.max(c.at(x, y)[3]); }
            if let Some(g) = &garbage { a *= 1.0 - g.at(x, y)[3].clamp(0.0, 1.0); }
            // What the camera saw = subject x alpha + screen x (1 - alpha): take the screen back out.
            let mut o: Px = std::array::from_fn(|c| if c == 3 { a } else { (p[c] - screen[c] * (1.0 - a)).max(0.0) });
            if a <= 0.0 { return [0.0; 4]; }
            let limit = others(o);
            if o[s] > limit { o[s] += (limit - o[s]) * despill; }
            o
        }))
    }

    fn lens(&self, img: &Image) -> Result<Image, String> {
        let (k1, k2, squeeze, fringe) = (self.num("k1", 0.0)?, self.num("k2", 0.0)?, self.num("squeeze", 1.0)?, self.num("fringe", 0.0)?);
        if squeeze <= 0.0 {
            return Err("`squeeze` must be above 0 (2 for a 2x anamorphic)".into());
        }
        let undo = self.flag("undo")?;
        let (cx, cy) = (img.w as f64 / 2.0, img.h as f64 / 2.0);
        let r = cx.hypot(cy);
        // Undistorted radius to distorted radius, on a unit half-diagonal.
        let push = |v: f64, k1: f64| v * (1.0 + v * v * (k1 + v * v * k2));
        let pull = |d: f64, k1: f64| {
            let mut v = d;
            for _ in 0..12 {
                let slope = 1.0 + v * v * (3.0 * k1 + 5.0 * v * v * k2);
                v -= (push(v, k1) - d) / if slope.abs() < 0.1 { 0.1 } else { slope };
            }
            v
        };
        let at = |x: f64, y: f64, k1: f64| {
            let (u, v) = ((x - cx) / r, (y - cy) / r * squeeze);
            let d = u.hypot(v);
            if d < 1e-9 { return (x, y); }
            // Drawing the distorted picture asks where each distorted pixel came from, and back.
            let k = if undo { push(d, k1) } else { pull(d, k1) } / d;
            (cx + u * k * r, cy + v * k * r / squeeze)
        };
        if fringe == 0.0 {
            return Ok(img.warp(img.w, img.h, 1.0, |x, y| at(x, y, k1)));
        }
        let parts: Vec<Image> = [-fringe, 0.0, fringe].iter().map(|f| img.warp(img.w, img.h, 1.0, |x, y| at(x, y, k1 + f))).collect();
        Ok(Image::build(img.w, img.h, |x, y| { let g = parts[1].at(x, y); [parts[0].at(x, y)[0], g[1], parts[2].at(x, y)[2], g[3]] }))
    }
}

/// `%06d` or `%d` replaced by the frame. A pattern without one is a still.
pub fn frame_path(p: &str, frame: i64) -> Result<String, String> {
    let Some(at) = p.find('%') else { return Ok(p.into()) };
    let rest = &p[at + 1..];
    let end = rest.find('d').filter(|&e| rest[..e].chars().all(|c| c.is_ascii_digit())).ok_or(format!("`{p}`: write the frame number as %06d"))?;
    let width: usize = rest[..end].parse().unwrap_or(0);
    if frame < 0 {
        return Err(format!("`{p}` has no frame {frame}"));
    }
    Ok(format!("{}{frame:0width$}{}", &p[..at], &rest[end + 1..]))
}

fn wildcard(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !name.starts_with(first) || !name.ends_with(last) || name.len() < first.len() + last.len() {
        return false;
    }
    let mut mid = &name[first.len()..name.len() - last.len()];
    parts[1..parts.len() - 1].iter().all(|p| mid.find(p).map(|i| mid = &mid[i + p.len()..]).is_some())
}

/// The space an EXR's own primaries say it is in; linear sRGB when it does not say (the EXR default).
fn file_space(f: &Exr) -> Result<&'static Space, String> {
    let Some(c) = f.chromaticities else { return space_named("linear-srgb") };
    for (id, p) in [("acescg", [0.713, 0.293, 0.165, 0.830]), ("aces2065-1", [0.7347, 0.2653, 0.0, 1.0]), ("linear-srgb", [0.64, 0.33, 0.30, 0.60]), ("linear-rec2020", [0.708, 0.292, 0.170, 0.797]), ("linear-p3", [0.680, 0.320, 0.265, 0.690])] {
        if p.iter().zip(&c).all(|(a, b)| (a - b).abs() < 2e-3) {
            return space_named(id);
        }
    }
    Err("the EXR has unusual primaries; set `space` on the read node".into())
}

/// The main RGB(A) picture of an EXR, in the working space.
pub fn picture_of(f: &Exr, named: Option<&'static Space>) -> Result<Image, String> {
    let get = |c: &str| f.channels.get(c);
    let (Some(r), Some(g), Some(b)) = (get("R"), get("G"), get("B")) else { return Err("the EXR has no R, G, B picture".into()) };
    let from = named.map_or_else(|| file_space(f), Ok)?;
    let a = get("A");
    let img = Image { w: f.width, h: f.height, px: (0..r.len()).map(|k| [r[k], g[k], b[k], a.map_or(1.0, |a| a[k])]).collect() };
    Ok(img.convert(from, working()))
}

/// Grow or shrink by thresholding a blurred matte, which keeps corners round and edges soft.
fn matte_size(m: &Image, grow: f64, soften: f64) -> Image {
    let mut out = m.clone();
    if grow.abs() > 0.05 {
        let s = grow.abs();
        let soft = m.blur(s, s);
        // A straight edge, blurred with sigma s, crosses this level s pixels away from where it was.
        let level = if grow > 0.0 { 0.1587 } else { 0.8413 };
        let band = (0.5 * 0.242 / s) as f32;
        out = soft.map(|p| [smoothstep(level - band, level + band, p[3]); 4]);
    }
    if soften > 0.05 { out.blur(soften, soften) } else { out }
}

fn defocus(img: &Image, depth: &Image, focus: f32, blur: f32, max: f32) -> Image {
    let coc = |z: f32| if z <= 0.0 { blur.min(max) } else { (blur * (1.0 - focus / z).abs()).min(max) };
    Image::build(img.w, img.h, |x, y| {
        let z0 = depth.at(x, y)[0];
        let c0 = coc(z0);
        let (mut sum, mut total) = ([0.0f32; 4], 0.0f32);
        // Sunflower disc; foreground blur spreads over sharp pixels, background blur never does.
        let rings = (max * max * 0.35).clamp(24.0, 160.0) as usize;
        for i in 0..rings {
            let r = max * ((i as f32 + 0.5) / rings as f32).sqrt();
            let a = i as f32 * 2.399_963_1;
            let (sx, sy) = (x as f32 + a.cos() * r, y as f32 + a.sin() * r);
            let (ix, iy) = ((sx.round() as i64).clamp(0, img.w as i64 - 1) as usize, (sy.round() as i64).clamp(0, img.h as i64 - 1) as usize);
            let z = depth.at(ix, iy)[0];
            let mut c = coc(z);
            if z > z0 || z <= 0.0 { c = c.min(c0 * 2.0); }
            let k = (c - r + 1.0).clamp(0.0, 1.0) / (c * c).max(1.0);
            let p = img.at(ix, iy);
            (0..4).for_each(|n| sum[n] += p[n] * k);
            total += k;
        }
        let own = 1.0 / (c0 * c0).max(1.0);
        let p = img.at(x, y);
        std::array::from_fn(|n| (sum[n] + p[n] * own) / (total + own))
    })
}

fn hash(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}

fn grain(img: &Image, amount: f32, size: f64, colour: f32, seed: u64, frame: i64) -> Image {
    let cct = Convert::new(working(), space("acescct").expect("exists"));
    let back = Convert::new(space("acescct").expect("exists"), working());
    let noise = Image::build(img.w, img.h, |x, y| {
        std::array::from_fn(|c| {
            let h = hash(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (frame as u64) << 40 ^ (y as u64) << 20 ^ (x as u64) ^ (c as u64) << 60);
            let (u, v) = (((h >> 32) as f64 + 0.5) / 4_294_967_296.0, ((h & 0xffff_ffff) as f64) / 4_294_967_296.0);
            ((-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()) as f32
        })
    });
    let s = (size / 2.0).max(0.0);
    // Blurring lowers the noise power; this restores it, so size does not change strength.
    let (soft, gain) = if s > 0.3 { (noise.blur(s, s), (2.0 * std::f64::consts::PI.sqrt() * s) as f32) } else { (noise, 1.0) };
    // Noise in stops brightens the average; this much less keeps it where it was.
    let power = f64::from(amount * 0.05).powi(2) * f64::from((1.0 - colour).powi(2) + colour * colour);
    let bias = 17.52 * std::f64::consts::LN_2 * power / 2.0;
    Image::build(img.w, img.h, |x, y| {
        let (p, n) = (img.at(x, y), soft.at(x, y));
        let k = if p[3] > 1e-6 { p[3] } else { 1.0 };
        let v = cct.rgb([f64::from(p[0] / k), f64::from(p[1] / k), f64::from(p[2] / k)]);
        let o = back.rgb(std::array::from_fn(|c| {
            // Response peaks near mid grey (0.41 in ACEScct) and fades in deep shadow and highlight.
            let r = (-((v[c] - 0.41) / 0.22).powi(2)).exp();
            let k = 0.25 + 0.75 * r;
            v[c] + f64::from(amount * 0.05 * gain * (n[3] * (1.0 - colour) + n[c] * colour)) * k - bias * k * k
        }));
        [o[0] as f32 * k, o[1] as f32 * k, o[2] as f32 * k, p[3]]
    })
}

/// How scene light becomes a finished picture on one display.
pub enum View {
    /// Values as they are, clipped by the file.
    Plain,
    /// The house look, SDR only.
    Agx,
    /// ACES 2.0 for SDR or HDR.
    Aces2(Box<kinema_color::aces2::Aces2>),
}

impl View {
    /// `agx`, `aces2` or `plain`. `peak` is the display's brightness in cd/m2, for ACES 2.0 in HDR.
    pub fn named(name: &str, to: &'static Space, peak: Option<f64>) -> Result<Self, String> {
        Ok(match name {
            "plain" => View::Plain,
            "agx" => View::Agx,
            "aces2" => {
                let limit = match to.id { "display-p3" | "p3-d65-gamma26" => "linear-p3", id if id.starts_with("rec2") && peak.is_some() => "linear-rec2020", _ => "linear-srgb" };
                View::Aces2(Box::new(kinema_color::aces2::Aces2::new(space_named(limit)?, peak.unwrap_or(100.0))))
            }
            v => return Err(format!("the view is agx, aces2 or plain, not `{v}`")),
        })
    }

    pub fn id(&self) -> &'static str {
        match self { View::Plain => "plain", View::Agx => "agx", View::Aces2(_) => "aces2" }
    }

    /// A colour function from ACEScg to `to`'s code values.
    pub fn into_display(self, to: &'static Space, peak: Option<f64>) -> Result<Box<dyn Fn([f64; 3]) -> [f64; 3] + Sync>, String> {
        let srgb = space_named("linear-srgb")?;
        Ok(match self {
            View::Plain => { let c = Convert::new(working(), to); Box::new(move |v| c.rgb(v)) }
            View::Agx => { let (a, b) = (Convert::new(working(), srgb), Convert::new(srgb, to)); Box::new(move |v| b.rgb(agx(a.rgb(v)))) }
            View::Aces2(t) => {
                let limit = match to.id { "display-p3" | "p3-d65-gamma26" => "linear-p3", id if id.starts_with("rec2") && peak.is_some() => "linear-rec2020", _ => "linear-srgb" };
                let c = Convert::new(space_named(limit)?, to);
                // In HDR files 1.0 is 203 cd/m2; the transform's 1.0 is 100.
                let k = if peak.is_some() { 100.0 / kinema_color::DIFFUSE_WHITE_NITS } else { 1.0 };
                Box::new(move |v| c.rgb(t.apply(v).map(|x| x * k)))
            }
        })
    }
}

/// The finish stage's AgX-style curve (three/finish.ts `agxTone`): scene-linear to display-linear sRGB.
pub fn agx(rgb: [f64; 3]) -> [f64; 3] {
    let y = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let c = rgb.map(|v| v.max(0.0));
    let l = y(c);
    let s = c.map(|v| {
        let t = (((l + (v - l) * 0.82).max(1e-9) / 0.18).log2() + 12.0) / 16.5;
        let t = t.clamp(0.0, 1.0);
        let (p, q) = (t.powf(2.6), (1.0 - t).powi(2));
        p / (p + 6.885 * q)
    });
    let m = y(s);
    s.map(|v| (m + (v - m) * 1.12).clamp(0.0, 1.0).powf(2.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Files(HashMap<String, Rc<Exr>>, HashMap<String, Image>);
    impl Source for Files {
        fn picture(&self, p: &str) -> Result<Image, String> { self.1.get(p).cloned().ok_or(format!("no {p}")) }
        fn exr(&self, p: &str) -> Result<Rc<Exr>, String> { self.0.get(p).cloned().ok_or(format!("no {p}")) }
        fn text(&self, p: &str) -> Result<String, String> { Err(format!("no {p}")) }
    }
    fn none() -> Files { Files(HashMap::new(), HashMap::new()) }
    fn draw(v: Value, f: &Files) -> Result<Rc<Image>, String> { Graph::parse(&v)?.frame(0.0, f) }
    fn close(a: Px, b: Px, e: f32) { (0..4).for_each(|i| assert!((a[i] - b[i]).abs() < e, "{a:?} is not {b:?}")); }

    #[test]
    fn mistakes_are_named_before_anything_is_drawn() {
        let err = |v: Value| Graph::parse(&v).err().expect("an error");
        assert!(err(json!({"nodes": [{"id": "a", "op": "blurr"}]})).contains("did you mean `blur`"));
        assert!(err(json!({"nodes": [{"id": "a", "op": "constant", "colour": 1}]})).contains("did you mean `color`"));
        assert!(err(json!({"nodes": [{"id": "a", "op": "blur"}]})).contains("needs an input `in`"));
        assert!(err(json!({"nodes": [{"id": "a", "op": "blur", "in": "b"}, {"id": "b", "op": "blur", "in": "a"}]})).contains("loop"));
        assert!(err(json!({"nodes": [{"id": "a", "op": "blur", "in": "a"}]})).contains("loop"));
        let g = Graph::parse(&json!({"output": "a", "nodes": [{"id": "a", "op": "constant"}, {"id": "b", "op": "constant"}]})).unwrap();
        assert_eq!(g.warnings[0]["node"], "b");
    }

    #[test]
    fn a_node_used_twice_and_a_deep_chain_both_work() {
        let mut nodes = vec![json!({"id": "n0", "op": "constant", "color": [0.1, 0.1, 0.1], "size": [4, 4]})];
        for i in 1..=6 {
            nodes.push(json!({"id": format!("n{i}"), "op": "sum", "in": [format!("n{}", i - 1), format!("n{}", i - 1)]}));
        }
        close(draw(json!({"nodes": nodes}), &none()).unwrap().at(1, 1), [6.4, 6.4, 6.4, 1.0], 1e-5);
    }

    #[test]
    fn keyed_numbers_animate() {
        let g = Graph::parse(&json!({"size": [2, 2], "nodes": [{"id": "a", "op": "constant", "color": {"keys": [[10, 0.0], [20, 1.0]]}}]})).unwrap();
        for (f, want) in [(0.0, 0.0), (10.0, 0.0), (15.0, 0.5), (30.0, 1.0)] {
            assert!((g.frame(f, &none()).unwrap().at(0, 0)[0] - want).abs() < 1e-6);
        }
    }

    #[test]
    fn a_green_screen_gives_back_the_subject_and_its_alpha() {
        let green = [0.08f32, 0.55, 0.12];
        // Exact where the subject has no more green than its other channels' average.
        let grey = key_ramp(green, [0.4, 0.35, 0.3]);
        for x in 0..120 {
            let a = ramp(x);
            close(grey.at(x, 3), [0.4 * a, 0.35 * a, 0.3 * a, a], 0.01);
        }
        // Warm skin keys solid, keeps its colour, and no edge pixel is left greener than the skin.
        let skin = key_ramp(green, [0.5, 0.35, 0.3]);
        close(skin.at(110, 3), [0.5, 0.35, 0.3, 1.0], 1e-4);
        assert!((0..60).all(|x| skin.at(x, 3)[3] < 0.01));
        assert!((0..120).map(|x| skin.at(x, 3)).filter(|p| p[3] > 0.02).all(|p| p[1] / p[0] < 0.85));
        let wrong = json!({"nodes": [{"id": "r", "op": "constant", "color": [0.5, 0.4, 0.4], "size": [8, 8]}, {"id": "k", "op": "chroma_key", "in": "r"}]});
        assert!(draw(wrong, &none()).unwrap_err().contains("no green screen"));
    }

    /// Coverage across the test picture: half screen, then a ramp such as hair, smoke or motion blur.
    fn ramp(x: usize) -> f32 {
        ((x as f32 - 60.0) / 40.0).clamp(0.0, 1.0)
    }

    fn key_ramp(green: [f32; 3], subject: [f32; 3]) -> Rc<Image> {
        let mut e = Exr { width: 120, height: 8, chromaticities: Some([0.713, 0.293, 0.165, 0.83, 0.128, 0.044, 0.32168, 0.33767]), ..Exr::default() };
        for (c, n) in ["R", "G", "B"].iter().enumerate() {
            e.channels.insert((*n).into(), (0..960).map(|i| { let a = ramp(i % 120); subject[c] * a + green[c] * (1.0 - a) }).collect());
        }
        let f = Files(HashMap::from([("s.exr".into(), Rc::new(e))]), HashMap::new());
        draw(json!({"nodes": [{"id": "r", "op": "read", "path": "s.exr"}, {"id": "k", "op": "chroma_key", "in": "r"}]}), &f).unwrap()
    }

    #[test]
    fn a_lens_can_be_put_on_and_taken_off() {
        let base = json!({"id": "s", "op": "roto", "size": [200, 120], "shapes": [{"points": [[30, 20], [90, 30], [80, 90], [25, 80]], "feather": 6}]});
        let lens = |undo: bool, from: &str, id: &str| json!({"id": id, "op": "lens", "in": from, "k1": 0.12, "k2": 0.03, "undo": undo});
        let a = draw(json!({"nodes": [base]}), &none()).unwrap();
        let b = draw(json!({"nodes": [base, lens(false, "s", "d"), lens(true, "d", "u")]}), &none()).unwrap();
        let worst = a.px.iter().zip(&b.px).map(|(p, q)| (p[3] - q[3]).abs()).fold(0.0, f32::max);
        assert!(worst < 0.03, "{worst}");
        let d = draw(json!({"nodes": [base, lens(false, "s", "d")]}), &none()).unwrap();
        assert!(a.px.iter().zip(&d.px).any(|(p, q)| (p[3] - q[3]).abs() > 0.2));
    }

    #[test]
    fn growing_a_matte_moves_its_edge_by_that_many_pixels() {
        let edge = |grow: f64| {
            let m = draw(json!({"nodes": [{"id": "s", "op": "roto", "size": [200, 60], "shapes": [{"points": [[-50, -50], [100, -50], [100, 150], [-50, 150]]}]}, {"id": "g", "op": "matte_size", "in": "s", "grow": grow}]}), &none()).unwrap();
            (0..200).map(|x| f64::from(m.at(x, 30)[3])).sum::<f64>()
        };
        for g in [-10.0, -3.0, 2.0, 12.0] {
            assert!((edge(g) - 100.0 - g).abs() < 0.6, "{g}: {}", edge(g));
        }
    }

    #[test]
    fn grading_through_a_mask_only_touches_the_mask() {
        let g = json!({"size": [20, 4], "nodes": [{"id": "c", "op": "constant", "color": [0.2, 0.2, 0.2]},
            {"id": "m", "op": "roto", "shapes": [{"points": [[0, 0], [10, 0], [10, 4], [0, 4]]}]}, {"id": "g", "op": "grade", "in": "c", "mask": "m", "exposure": 1}]});
        let o = draw(g, &none()).unwrap();
        close(o.at(2, 2), [0.4, 0.4, 0.4, 1.0], 1e-5);
        close(o.at(15, 2), [0.2, 0.2, 0.2, 1.0], 1e-6);
    }

    #[test]
    fn grain_is_repeatable_and_keeps_the_average() {
        let g = |seed: u32| json!({"size": [160, 160], "nodes": [{"id": "c", "op": "constant", "color": [0.18, 0.18, 0.18]}, {"id": "g", "op": "grain", "in": "c", "amount": 0.5, "seed": seed}]});
        let a = draw(g(1), &none()).unwrap();
        assert_eq!(a, draw(g(1), &none()).unwrap());
        assert_ne!(a, draw(g(2), &none()).unwrap());
        let mean = a.px.iter().map(|p| f64::from(p[1])).sum::<f64>() / a.px.len() as f64;
        assert!((mean - 0.18).abs() < 0.004, "{mean}");
    }

    #[test]
    fn one_colour_changes_and_the_rest_stays() {
        let g = |c: [f64; 3], p: Value| { let mut n = json!({"id": "h", "op": "hue_curves", "in": "c"}); for (k, v) in p.as_object().unwrap() { n[k] = v.clone(); } draw(json!({"size": [4, 4], "nodes": [{"id": "c", "op": "constant", "color": c}, n]}), &none()).unwrap().px[0] };
        let (red, blue, grey) = ([0.5, 0.06, 0.04], [0.05, 0.08, 0.5], [0.3, 0.3, 0.3]);
        let p = json!({"hue_sat": [[0, 0.2]]});
        let (r, b, q) = (g(red, p.clone()), g(blue, p.clone()), g(grey, p));
        assert!(r[0] - r[2] < 0.25, "{r:?}");
        for c in 0..3 { assert!((f64::from(b[c]) - blue[c]).abs() < 2e-3 && (f64::from(q[c]) - 0.3).abs() < 1e-4, "{b:?} {q:?}"); }
        // Blue to cyan, and brighter by a stop.
        let t = g(blue, json!({"hue_hue": [[240, -50]]}));
        assert!(t[1] > 1.6 * 0.08, "{t:?}");
        let l = g(blue, json!({"hue_lum": [[240, 1]]}));
        assert!((f64::from(l[2]) / 0.5 - 2.0).abs() < 0.1, "{l:?}");
        assert!((name_hue(29.2)).abs() < 1e-9 && (name_hue(-95.9) - 240.0).abs() < 0.1);
    }

    #[test]
    fn a_picture_sits_on_its_four_corners() {
        let g = json!({"size": [100, 80], "nodes": [{"id": "c", "op": "ramp", "from": [0, 0], "to": [100, 0], "color0": [0, 0, 0], "color1": [1, 1, 1]}, {"id": "p", "op": "pin", "in": "c", "corners": [[20, 10], [80, 20], [70, 70], [25, 60]]}]});
        let i = draw(g, &none()).unwrap();
        assert!(i.at(5, 5)[3] == 0.0 && i.at(50, 40)[3] > 0.99 && i.at(24, 14)[0] < 0.12 && i.at(75, 28)[0] > 0.85, "{:?} {:?}", i.at(24, 14), i.at(75, 28));
        let m = quad(100.0, 80.0, [[20.0, 10.0], [80.0, 20.0], [70.0, 70.0], [25.0, 60.0]]).unwrap();
        let q = roto::send(&m, [100.0, 80.0]);
        assert!((q[0] - 70.0).abs() < 1e-9 && (q[1] - 70.0).abs() < 1e-9);
    }

    #[test]
    fn film_is_a_node() {
        let g = |s: &str| draw(json!({"size": [64, 36], "nodes": [{"id": "c", "op": "constant", "color": [0.18, 0.18, 0.18]}, {"id": "f", "op": "film", "in": "c", "stock": s, "grain": 0}]}), &none());
        let a = g("negative_500t").unwrap().px[0];
        assert!((a[0] - a[2]).abs() < 0.004 && a[1] > 0.08 && a[1] < 0.14, "{a:?}");
        assert!(g("kodachrome").unwrap_err().contains("slide_100"));
    }

    #[test]
    fn frame_numbers_and_wildcards() {
        assert_eq!(frame_path("a/f-%06d.exr", 42).unwrap(), "a/f-000042.exr");
        assert_eq!(frame_path("a/f-%d.exr", 42).unwrap(), "a/f-42.exr");
        assert_eq!(frame_path("still.png", 42).unwrap(), "still.png");
        assert!(frame_path("a%xb", 1).is_err() && frame_path("%04d", -1).is_err());
        assert!(wildcard("ship*", "ship_left") && wildcard("*wing*", "left_wing_2") && !wildcard("ship", "ship2") && !wildcard("aa*aa", "aaa"));
    }
}
