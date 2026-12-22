//! `kin material`: surfaces made from layers, as pictures any renderer reads.
//!
//! - `list`: the ready ones.
//! - `show <name>`: one as JSON, to start from.
//! - `make <name | surface.json> -o <folder> [--size 2048] [--check sheet.jpg]`: colour, normal, rough, metal, shade and height,
//!   and a MaterialX file (`surface.mtlx`) that Blender, Houdini, Maya and Unreal open.
use super::{get, io_err, positionals, usage, R};
use kinema_human::skin::Pic;
use kinema_surface as surface;
use serde_json::{json, Value};
use std::{fs, path::Path};
const USAGE: &str = "kin material list | show <name> | make <name|surface.json> -o <folder> [--size 2048]";
fn err(m: String) -> Value { json!({"ok": false, "error": {"code": "MATERIAL-SPEC", "message": m, "hint": "kin material show brick prints one to start from", "fix_op": null, "doc": "kin skills show surfaces"}}) }
pub fn cmd(argv: &[String]) -> R {
    let p = positionals(argv); match (p.get(1).map(String::as_str), p.get(2)) {
        (Some("list"), _) => Ok(json!({"ok": true, "surfaces": surface::READY.map(|r| r.0)})), (Some("show"), Some(n)) => surface::ready(n).map(|v| json!({"ok": true, "surface": v})).ok_or_else(|| err(format!("no surface called {n}; there are {}", surface::READY.map(|r| r.0).join(", ")))),
        (Some("make"), Some(n)) => {
            let out = get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage("-o names a folder"))?; let size = get(argv, "--size").map_or(Ok(2048), str::parse::<usize>).ok().filter(|s| [256, 512, 1024, 2048, 4096, 8192].contains(s)).ok_or_else(|| usage("--size is 256 to 8192, doubling"))?;
            let v = match surface::ready(n) { Some(v) => v, None => { let t = fs::read_to_string(n).map_err(|_| err(format!("{n} is neither a ready surface ({}) nor a file", surface::READY.map(|r| r.0).join(", "))))?; serde_json::from_str(&t).map_err(|e| err(format!("{n}: {e}")))? } }; let s = surface::Surface::read(&v).map_err(err)?; let begun = std::time::Instant::now(); let m = s.make(size); let d = Path::new(out); fs::create_dir_all(d).map_err(|e| io_err(d, &e))?;
            let pic = |f: &dyn Fn(usize) -> [f32; 3]| Pic { w: size, h: size, v: (0..size * size).map(|i| { let c = f(i); [c[0], c[1], c[2], 1.0] }).collect() }; let (lo, hi) = m.height.iter().fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(*h), b.max(*h))); let one = |x: f32| [x, x, x];
            for (name, b) in [("colour.jpg", pic(&|i| m.colour[i]).jpg(false, 94)), ("normal.jpg", pic(&|i| m.normal[i]).jpg(true, 95)), ("orm.jpg", pic(&|i| [m.shade[i], m.rough[i], m.metal[i]]).jpg(true, 94)), ("height.jpg", pic(&|i| one((m.height[i] - lo) / (hi - lo).max(1e-9))).jpg(true, 96))] { let f = d.join(name); fs::write(&f, b).map_err(|e| io_err(&f, &e))?; }
            let about = json!({"kind": "surface", "wide": s.wide, "height": hi - lo, "colour": "colour.jpg", "normal": "normal.jpg", "orm": "orm.jpg", "heights": "height.jpg", "made_from": v}); let f = d.join("surface.json"); fs::write(&f, about.to_string()).map_err(|e| io_err(&f, &e))?;
            let image = |n: &str, kind: &str, file: &str, space: &str| format!("  <image name=\"{n}\" type=\"{kind}\"><input name=\"file\" type=\"filename\" value=\"{file}\" colorspace=\"{space}\"/><input name=\"texcoord\" type=\"vector2\" nodename=\"place\"/></image>\n"); let x = format!("<?xml version=\"1.0\"?>\n<materialx version=\"1.38\" colorspace=\"lin_rec709\">\n  <texcoord name=\"uv\" type=\"vector2\"/>\n  <multiply name=\"place\" type=\"vector2\"><input name=\"in1\" type=\"vector2\" nodename=\"uv\"/><input name=\"in2\" type=\"vector2\" value=\"1, 1\"/></multiply>\n{}{}{}  <normalmap name=\"bumps\" type=\"vector3\"><input name=\"in\" type=\"vector3\" nodename=\"normals\"/></normalmap>\n  <extract name=\"rough\" type=\"float\"><input name=\"in\" type=\"color3\" nodename=\"orm\"/><input name=\"index\" type=\"integer\" value=\"1\"/></extract>\n  <extract name=\"metal\" type=\"float\"><input name=\"in\" type=\"color3\" nodename=\"orm\"/><input name=\"index\" type=\"integer\" value=\"2\"/></extract>\n  <standard_surface name=\"surface\" type=\"surfaceshader\"><input name=\"base\" type=\"float\" value=\"1\"/><input name=\"base_color\" type=\"color3\" nodename=\"colour\"/><input name=\"specular_roughness\" type=\"float\" nodename=\"rough\"/><input name=\"metalness\" type=\"float\" nodename=\"metal\"/><input name=\"normal\" type=\"vector3\" nodename=\"bumps\"/></standard_surface>\n  <surfacematerial name=\"material\" type=\"material\"><input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"surface\"/></surfacematerial>\n</materialx>\n", image("colour", "color3", "colour.jpg", "srgb_texture"), image("orm", "color3", "orm.jpg", "lin_rec709"), image("normals", "vector3", "normal.jpg", "lin_rec709")); let f = d.join("surface.mtlx"); fs::write(&f, x).map_err(|e| io_err(&f, &e))?;
            Ok(json!({"ok": true, "folder": out, "size": size, "wide_metres": s.wide, "height_mm": (f64::from(hi - lo) * 100_000.0).round() / 100.0, "took_seconds": (begun.elapsed().as_secs_f64() * 10.0).round() / 10.0}))
        }
        _ => Err(usage(USAGE)),
    }
}
