//! `kin shape`: models made from numbers, and models made clean.
//!
//! - `make <form.json> -o x.glb [--cells 160]`: a solid from balls, boxes, tubes, outlines... melted together, carved, bent, repeated.
//! - `tidy <in.glb> -o out.glb`: a clean copy of any still model.
//!
//! Both take `--even <size>` (triangles of one size) or `--faces <n>` (fewer, shape kept), `--unwrap`, and `--bake <1024|2048|4096>`,
//! which puts the look and the fine shape of the original in pictures on the clean one.
use super::{get, has, io_err, positionals, usage, R};
use kinema_human::skin::Pic;
use kinema_mesh::{form, glb, tidy, unwrap};
use serde_json::{json, Value};
use std::{fs, path::Path};

const USAGE: &str = "kin shape make <form.json> | tidy <in.glb> -o out.glb [--cells n] [--even size | --faces n] [--unwrap] [--bake 2048]";
fn err(code: &str, m: String, hint: &str) -> Value { json!({"ok": false, "error": {"code": code, "message": m, "hint": hint, "fix_op": null, "doc": "kin skills show shapes"}}) }
pub fn cmd(argv: &[String]) -> R {
    let p = positionals(argv); let (Some(verb), Some(file)) = (p.get(1), p.get(2)) else { return Err(usage(USAGE)) }; let out = get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage("-o names the .glb"))?; let begun = std::time::Instant::now();
    let num = |k: &str| get(argv, k).map(|v| v.parse::<f32>().ok().filter(|v| *v > 0.0).ok_or_else(|| usage(&format!("{k} is a number above 0")))).transpose(); let bake = num("--bake")?.map(|v| v as usize); if bake.is_some_and(|b| ![512, 1024, 2048, 4096, 8192].contains(&b)) { return Err(usage("--bake is 512, 1024, 2048, 4096 or 8192")); }
    let source = match verb.as_str() {
        "make" => { let t = if file.trim_start().starts_with('{') { file.clone() } else { fs::read_to_string(file).map_err(|e| io_err(Path::new(file), &e))? }; let v: Value = serde_json::from_str(&t).map_err(|e| err("SHAPE-FORM", format!("{file}: {e}"), "a form is JSON"))?; let (rough, metal) = (v["gloss"].as_f64().map_or(0.7, |g| 1.0 - g as f32), v["metal"].as_f64().unwrap_or(0.0) as f32); let mut v = v; if let Some(o) = v.as_object_mut() { o.remove("gloss"); o.remove("metal"); } let n = form::Node::read(&v).map_err(|e| err("SHAPE-FORM", e, "kin skills show shapes lists the parts"))?; let cells = num("--cells")?.map_or(160, |c| c as usize); if cells > 900 { return Err(usage("--cells goes up to 900")); } let m = form::mesh(&n, cells); if m.faces.is_empty() { return Err(err("SHAPE-EMPTY", "nothing is left of this form".into(), "is everything carved away?")); } glb::Model { skin: vec![0; m.faces.len()], mesh: m, looks: vec![glb::Look1 { colour: [1.0; 3], picture: None, rough, metal }] } }
        "tidy" => glb::read(&fs::read(file).map_err(|e| io_err(Path::new(file), &e))?).map_err(|e| err("SHAPE-READ", format!("{file}: {e}"), "a .glb of still triangles"))?,
        _ => return Err(usage(USAGE)),
    };
    let fine = &source.mesh; let size = fine.points.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), p| (std::array::from_fn(|k| a[k].min(p[k])), std::array::from_fn(|k| b[k].max(p[k])))); let wide = (0..3).map(|k| size.1[k] - size.0[k]).fold(0.0, f32::max);
    let (even, faces) = (num("--even")?, num("--faces")?); let clean = match (even, faces) { (Some(_), Some(_)) => return Err(usage("either --even or --faces")), (Some(s), None) => { if wide / s > 1500.0 { return Err(usage("--even is too small for this model")); } tidy::even(fine, s, 40.0) } (None, Some(n)) => tidy::fewer(&tidy::weld(fine, wide * 1e-6), n as usize), _ => if verb == "make" { form::Mesh { points: fine.points.clone(), faces: fine.faces.clone(), colour: fine.colour.clone(), uv: vec![] } } else { tidy::weld(fine, wide * 1e-6) } };
    let mut note = json!({}); let bytes = if has(argv, "--unwrap") || bake.is_some() {
        let px = bake.unwrap_or(2048); let (u, _, q) = unwrap::unwrap(&clean, 58.0, px); note = json!({"pieces": q.pieces, "used": (q.used * 100.0).round() / 100.0, "stretch": (q.stretch * 1000.0).round() / 1000.0});
        if let Some(px) = bake { let pics: Vec<Option<Pic>> = source.looks.iter().map(|l| l.picture.as_ref().and_then(|b| kinema_media::image::decode_image(b).ok()).map(|i| Pic { w: i.width as usize, h: i.height as usize, v: i.rgba.chunks_exact(4).map(|c| { let l = |k: usize| kinema_human::skin::lin(f32::from(c[k]) / 255.0); [l(0), l(1), l(2), f32::from(c[3]) / 255.0] }).collect() })).collect();
            let look = |f: u32, w: [f32; 3]| -> [f32; 3] { let t = fine.faces[f as usize]; let s = source.skin[f as usize] as usize; let mix = |g: &dyn Fn(usize) -> f32| (0..3).map(|k| g(t[k] as usize) * w[k]).sum::<f32>(); let mut c: [f32; 3] = std::array::from_fn(|k| source.looks[s].colour[k] * if fine.colour.is_empty() { 1.0 } else { mix(&|i| fine.colour[i][k]) }); if let Some(p) = &pics[s] { let q = p.at(mix(&|i| fine.uv[i][0]), mix(&|i| fine.uv[i][1])); for k in 0..3 { c[k] *= q[k]; } } c };
            let b = unwrap::bake(fine, &look, &u, px, even.unwrap_or(wide * 0.02).max(wide * 0.006)); let l = &source.looks[source.skin[0] as usize]; let pic = |v: Vec<[f32; 4]>| Pic { w: px, h: px, v }; let c = pic(b.colour.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect()).jpg(false, 93); let n = pic(b.bumps.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect()).jpg(true, 94); let o = pic(b.shade.iter().map(|s| [*s, l.rough, l.metal, 1.0]).collect()).jpg(true, 90); glb::write(&u, l.rough, l.metal, Some([("image/jpeg", c), ("image/jpeg", n), ("image/jpeg", o)])) } else { glb::write(&u, source.looks[0].rough, source.looks[0].metal, None) }
    } else { glb::write(&clean, source.looks[0].rough, source.looks[0].metal, None) };
    if let Some(d) = Path::new(out).parent() { fs::create_dir_all(d).ok(); } fs::write(out, &bytes).map_err(|e| io_err(Path::new(out), &e))?; Ok(json!({"ok": true, "file": out, "bytes": bytes.len(), "faces": clean.faces.len(), "from_faces": fine.faces.len(), "size": (0..3).map(|k| ((size.1[k] - size.0[k]) * 1000.0).round() / 1000.0).collect::<Vec<_>>(), "unwrapped": note, "took_seconds": (begun.elapsed().as_secs_f64() * 10.0).round() / 10.0}))
}
