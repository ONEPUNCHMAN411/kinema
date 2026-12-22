//! `kin comp`: the node compositor. Reads float passes (`kc render --exr`), draws a graph per frame.
//!
//! - `kin comp ops`: every operation, merge mode and colour space, with an example graph.
//! - `kin comp check <graph.json> [--frames a-b]`: names mistakes, unused nodes and missing files.
//! - `kin comp run <graph.json> --frames a-b --out <dir> [--view agx|aces2|plain] [--space srgb]
//!   [--bits 8|16] [--exr]`: PNG frames for viewing and encoding, and with `--exr` the float result too.
//! - `kin comp lens-solve <picture>... [--squeeze 2]`: the distortion of the lens that took it, for the `lens` node.

use super::{get, io_err, positionals, usage, R};
use kinema_color::{space, SPACES};
use kinema_comp::{exr, graph, Graph, Image, Source};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const USAGE: &str = "kin comp ops | check <graph.json> | run <graph.json> --frames a-b --out <dir> [--view agx|aces2|plain] [--space srgb] [--bits 8|16] [--exr] | lens-solve <picture>... [--squeeze n]";

fn err(code: &str, message: String, hint: &str) -> Value {
    json!({"ok": false, "code": code, "message": message, "hint": hint})
}

/// Files next to the graph. Keeps the pictures of the current frame, so ten nodes reading ten layers
/// of one EXR decode it once.
struct Disk {
    root: PathBuf,
    kept: Mutex<HashMap<String, Arc<exr::Exr>>>,
}

impl Disk {
    fn bytes(&self, p: &str) -> Result<Vec<u8>, String> {
        fs::read(self.root.join(p)).map_err(|e| format!("cannot read {}: {e}", self.root.join(p).display()))
    }
}

impl Source for Disk {
    fn picture(&self, p: &str) -> Result<Image, String> {
        let i = kinema_media::image::decode_image(&self.bytes(p)?).map_err(|e| format!("{p}: {}", e.message))?;
        let px = i.rgba.as_chunks::<4>().0.iter().map(|c| std::array::from_fn(|k| f32::from(c[k]) / 255.0)).collect();
        Ok(Image { w: i.width as usize, h: i.height as usize, px })
    }
    fn exr(&self, p: &str) -> Result<Arc<exr::Exr>, String> {
        if let Some(e) = self.kept.lock().expect("lock").get(p) {
            return Ok(Arc::clone(e));
        }
        let e = Arc::new(exr::read(&self.bytes(p)?).map_err(|e| format!("{p}: {e}"))?);
        self.kept.lock().expect("lock").insert(p.into(), Arc::clone(&e));
        Ok(e)
    }
    fn deep(&self, p: &str) -> Result<Arc<kinema_comp::deep::Deep>, String> { kinema_comp::deep::read(&self.bytes(p)?).map(Arc::new).map_err(|e| format!("{p}: {e}")) }
    fn text(&self, p: &str) -> Result<String, String> {
        String::from_utf8(self.bytes(p)?).map_err(|_| format!("{p} is not text"))
    }
}

fn frames(argv: &[String]) -> Result<Vec<i64>, Value> {
    let bad = || usage("--frames is a number or a range such as 0-47");
    let raw = get(argv, "--frames").unwrap_or("0");
    let (a, b) = raw.split_once('-').unwrap_or((raw, raw));
    let (a, b): (i64, i64) = (a.trim().parse().map_err(|_| bad())?, b.trim().parse().map_err(|_| bad())?);
    if a < 0 || b < a || b - a > 1_000_000 { Err(bad()) } else { Ok((a..=b).collect()) }
}

fn load(path: &str) -> Result<(Graph, Disk), Value> {
    let p = Path::new(path);
    let text = fs::read_to_string(p).map_err(|e| io_err(p, &e))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| err("COMP-GRAPH", format!("{path}: {e}"), "the graph is a JSON file; see `kin comp ops` for an example"))?;
    let g = Graph::parse(&v).map_err(|e| err("COMP-GRAPH", e, "run `kin comp ops` for every operation and its parameters"))?;
    let root = p.parent().map(Path::to_path_buf).unwrap_or_default();
    Ok((g, Disk { root, kept: Mutex::new(HashMap::new()) }))
}

/// `kin comp lens-solve`: several pictures from one lens are averaged by how much edge each has.
fn lens_solve(argv: &[String]) -> R {
    let pos = positionals(argv);
    let files = pos.get(2..).filter(|f| !f.is_empty()).ok_or_else(|| usage("kin comp lens-solve <picture>... : frames with walls, windows or shelves near the edges"))?;
    let squeeze: f64 = get(argv, "--squeeze").map_or(Ok(1.0), str::parse).map_err(|_| usage("--squeeze is a number such as 2"))?;
    let disk = Disk { root: PathBuf::new(), kept: Mutex::default() };
    let (mut rows, mut k1, mut k2, mut weight) = (Vec::new(), 0.0, 0.0, 0.0);
    for f in files {
        let img = disk.picture(f).map_err(|e| err("READ_FAILED", e, "give PNG or JPEG frames"))?;
        match kinema_comp::lens::solve(&img, squeeze) {
            Ok(s) => { k1 += s.k1 * s.length; k2 += s.k2 * s.length; weight += s.length; rows.push(json!({"file": f, "k1": s.k1, "k2": s.k2, "edges": s.lines, "stray_px_before": s.before, "stray_px_after": s.after})); }
            Err(e) => rows.push(json!({"file": f, "problem": e})),
        }
    }
    if weight == 0.0 { return Err(err("NO_EDGES", "no picture had enough straight edges".into(), "use frames with walls, windows, shelves or a printed grid that reach towards the corners")); }
    let round = |v: f64| (v / weight * 1e5).round() / 1e5;
    Ok(json!({"ok": true, "k1": round(k1), "k2": round(k2), "squeeze": squeeze, "pictures": rows, "flatten": {"op": "lens", "k1": round(k1), "k2": round(k2), "squeeze": squeeze, "undo": true}, "bend_back": {"op": "lens", "k1": round(k1), "k2": round(k2), "squeeze": squeeze}}))
}

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match (pos.get(1).map(String::as_str), pos.get(2)) {
        (Some("ops"), _) => Ok(json!({"ok": true, "graph": graph::describe()})),
        (Some("check"), Some(p)) => check(argv, p),
        (Some("run"), Some(p)) => run(argv, p),
        (Some("lens-solve"), _) => lens_solve(argv),
        _ => Err(usage(USAGE)),
    }
}

fn check(argv: &[String], path: &str) -> R {
    let (g, disk) = load(path)?;
    let mut found = g.warnings.clone();
    for pattern in g.files() {
        // A `hold` or `offset` can point elsewhere; those fail with the node's name when drawn.
        for f in frames(argv)? {
            let Ok(file) = graph::frame_path(pattern, f) else { continue };
            if !disk.root.join(&file).exists() {
                found.push(json!({"code": "COMP-MISSING-FILE", "file": file, "message": "the graph reads this file, and it is not there", "fix": "render it, or correct the path (paths are relative to the graph file)"}));
                break;
            }
        }
    }
    Ok(json!({"ok": found.is_empty(), "output": g.output_name(), "findings": found}))
}

fn run(argv: &[String], path: &str) -> R {
    let (g, disk) = load(path)?;
    let list = frames(argv)?;
    let out = PathBuf::from(get(argv, "--out").ok_or_else(|| usage("kin comp run needs --out <dir>"))?);
    let id = get(argv, "--space").unwrap_or("srgb");
    let to = space(id).ok_or_else(|| usage(&format!("no colour space `{id}`; use one of: {}", SPACES.iter().map(|s| s.id).collect::<Vec<_>>().join(", "))))?;
    let view = graph::View::named(get(argv, "--view").unwrap_or("agx"), to, None).map_err(|e| usage(&e))?;
    let view_id = view.id();
    let show = view.into_display(to, None).map_err(|e| usage(&e))?;
    let deep = match get(argv, "--bits").unwrap_or("8") { "8" => false, "16" => true, v => return Err(usage(&format!("--bits is 8 or 16, not `{v}`"))) };
    let float = argv.iter().any(|a| a == "--exr");
    fs::create_dir_all(&out).map_err(|e| io_err(&out, &e))?;
    let (mut size, mut worst, mut broken) = ((0, 0), (0.0f64, 0i64), Vec::new());
    for &f in &list {
        disk.kept.lock().expect("lock").clear();
        let img = g.frame(f as f64, &disk).map_err(|e| err("COMP-DRAW", e, "run `kin comp check` on the graph"))?;
        size = (img.w, img.h);
        let bad = img.px.iter().filter(|p| p.iter().any(|v| !v.is_finite())).count();
        if bad > 0 {
            broken.push(json!({"code": "COMP-NAN", "frame": f, "pixels": bad, "message": "the result has pixels that are not numbers; they were written black", "fix": "look for a division by a black pixel or a damaged input frame"}));
        }
        let clean = img.map(|p| if p.iter().all(|v| v.is_finite()) { p } else { [0.0; 4] });
        let seen = clean.on_colour(&show);
        let clipped = seen.px.iter().filter(|p| p[3] > 0.0 && p[..3].iter().any(|&v| v > p[3] * 1.0005)).count() as f64 / seen.px.len() as f64;
        if clipped > worst.0 {
            worst = (clipped, f);
        }
        let file = out.join(format!("frame-{f:06}.png"));
        fs::write(&file, png(&seen, deep, f as u64)?).map_err(|e| io_err(&file, &e))?;
        if float {
            let mut e = exr::Exr { width: clean.w, height: clean.h, chromaticities: Some([0.713, 0.293, 0.165, 0.83, 0.128, 0.044, 0.32168, 0.33767]), ..Default::default() };
            for (c, n) in ["R", "G", "B", "A"].iter().enumerate() {
                e.channels.insert((*n).into(), clean.px.iter().map(|p| p[c]).collect());
            }
            e.strings.insert("colorSpace".into(), "acescg".into());
            let file = out.join(format!("frame-{f:06}.exr"));
            fs::write(&file, exr::write(&e)).map_err(|e| io_err(&file, &e))?;
        }
    }
    let mut found = g.warnings.clone();
    found.extend(broken);
    if view_id == "plain" && worst.0 > 0.01 {
        found.push(json!({"code": "COMP-CLIP", "frame": worst.1, "share": worst.0, "message": "highlights are cut off flat: scene light above white was written without a view transform", "fix": "use --view agx, or a `tone` node"}));
    }
    Ok(json!({"ok": true, "out": out, "frames": list.len(), "size": [size.0, size.1], "view": view_id, "space": to.id, "bits": if deep { 16 } else { 8 }, "exr": float, "findings": found}))
}

/// Straight-alpha PNG. 8-bit output is dithered with a fixed pattern, so smooth skies do not band.
fn png(img: &Image, deep: bool, frame: u64) -> Result<Vec<u8>, Value> {
    let mut data = Vec::with_capacity(img.px.len() * if deep { 8 } else { 4 });
    for (i, p) in img.px.iter().enumerate() {
        let a = p[3].clamp(0.0, 1.0);
        let v: [f32; 4] = std::array::from_fn(|c| if c == 3 { a } else if a > 1e-6 { (p[c] / p[3]).clamp(0.0, 1.0) } else { 0.0 });
        if deep {
            v.iter().for_each(|&v| data.extend_from_slice(&((v * 65535.0).round() as u16).to_be_bytes()));
        } else {
            // Interleaved gradient noise (Jimenez), one value per pixel so greys stay grey.
            let (x, y) = ((i % img.w) as f64 + 5.588238 * (frame % 64) as f64, (i / img.w) as f64);
            let n = (52.982_918_9 * (0.067_110_56 * x + 0.005_837_15 * y).fract()).fract() as f32 - 0.5;
            data.extend(v.iter().enumerate().map(|(c, &v)| (v * 255.0 + if c == 3 { 0.0 } else { n * 0.999 }).round().clamp(0.0, 255.0) as u8));
        }
    }
    let mut out = Vec::new();
    let fail = |e: png::EncodingError| usage(&format!("png: {e}"));
    let mut enc = png::Encoder::new(&mut out, img.w as u32, img.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(if deep { png::BitDepth::Sixteen } else { png::BitDepth::Eight });
    let mut w = enc.write_header().map_err(fail)?;
    w.write_image_data(&data).map_err(fail)?;
    drop(w);
    Ok(out)
}
