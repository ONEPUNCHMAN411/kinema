//! `kin land`: mountains, hills, canyons, coasts and islands with their rivers and lakes, worked out from uplift, rain and waves.
//!
//! - `make <kind | land.json> -o <folder> [--cells 1024] [--seed 1] [--check map.jpg]`: the ground, what covers it, rivers, lakes
//!   and swell for `loadLand` in a scene, and `height.png` (16 bit) for other programs.
use super::{get, io_err, positionals, usage, R};
use kinema_human::skin::Pic;
use kinema_land as land;
use serde_json::{json, Value};
use std::{fs, path::Path};
const USAGE: &str = "kin land make <mountains|hills|canyon|coast|island|land.json> -o <folder> [--cells 1024] [--seed 1] [--check map.jpg]";
fn err(m: String) -> Value { json!({"ok": false, "error": {"code": "LAND-SPEC", "message": m, "hint": "{\"kind\": \"coast\", \"size\": 2000, \"seed\": 4} is a whole spec", "fix_op": null, "doc": "kin skills show land"}}) }
pub fn cmd(argv: &[String]) -> R {
    let p = positionals(argv); let (Some("make"), Some(what)) = (p.get(1).map(String::as_str), p.get(2)) else { return Err(usage(USAGE)) };
    let out = get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage("-o names a folder"))?; let begun = std::time::Instant::now();
    let mut v: Value = if ["mountains", "hills", "canyon", "coast", "island"].contains(&what.as_str()) { json!({"kind": what}) } else { let t = fs::read_to_string(what).map_err(|_| err(format!("{what} is neither a kind of land nor a file")))?; serde_json::from_str(&t).map_err(|e| err(format!("{what}: {e}")))? };
    for k in ["cells", "seed"] { if let Some(n) = get(argv, &format!("--{k}")) { v[k] = json!(n.parse::<u32>().map_err(|_| usage(&format!("--{k} is a whole number")))?); } }
    let spec: land::Spec = serde_json::from_value(v.clone()).map_err(|e| err(e.to_string()))?; let l = land::make(spec).map_err(err)?; let d = Path::new(&out); fs::create_dir_all(d).map_err(|e| io_err(d, &e))?; let n = l.ground.n;
    // One file of plain numbers: heights, cover, lakes, and at a coast arrival, swell and distance.
    let mut b: Vec<u8> = Vec::with_capacity(n * n * 24); let mut layers = serde_json::Map::new(); let mut floats = |name: &str, f: &[f32], b: &mut Vec<u8>| { layers.insert(name.into(), json!({"at": b.len(), "type": "f32", "of": 1})); for v in f { b.extend_from_slice(&v.to_le_bytes()); } };
    floats("height", &l.ground.v, &mut b); if let Some(s) = &l.shore { floats("arrival", &s.arrival, &mut b); floats("swell", &s.swell, &mut b); floats("away", &s.away, &mut b); }
    layers.insert("cover".into(), json!({"at": b.len(), "type": "u8", "of": 4})); for c in &l.cover { b.extend_from_slice(c); } layers.insert("lakes".into(), json!({"at": b.len(), "type": "u8", "of": 1})); b.extend_from_slice(&l.lake_of);
    let (lo, hi) = l.ground.v.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v))); let r2 = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    let rivers: Vec<Value> = l.rivers.iter().map(|r| json!({"into": r.into, "points": r.points.iter().map(|p| json!([r2(p.x), r2(p.z), (f64::from(p.level) * 1000.0).round() / 1000.0, r2(p.wide), r2(p.deep), r2(p.speed), r2(p.flow), u8::from(p.drowned)])).collect::<Vec<_>>()})).collect();
    let lakes: Vec<Value> = l.lakes.iter().map(|k| json!({"level": k.level, "area": k.area.round(), "deepest": r2(k.deepest)})).collect(); let s = &l.spec;
    let places: Vec<Value> = l.places().iter().map(|p| json!({"name": p.name, "eye": p.eye.map(r2), "look": p.look.map(r2)})).collect(); let about = json!({"kind": "land", "size": s.size, "points": n, "lowest": lo, "highest": hi, "sea": l.sea, "swell": {"from": s.swell.from, "period": s.swell.period, "height": s.swell.height}, "seed": s.seed, "of": s.kind, "layers": layers, "places": places, "rivers": rivers, "lakes": lakes, "made_from": v});
    let put = |name: &str, b: &[u8]| { let f = d.join(name); fs::write(&f, b).map_err(|e| io_err(&f, &e)) }; put("land.bin", &b)?; put("land.json", about.to_string().as_bytes())?;
    let mut px = Vec::with_capacity(n * n * 2); for v in &l.ground.v { px.extend_from_slice(&(((v - lo) / (hi - lo) * 65535.0 + 0.5) as u16).to_be_bytes()); } let mut png = Vec::new(); { let mut e = png::Encoder::new(&mut png, n as u32, n as u32); e.set_color(png::ColorType::Grayscale); e.set_depth(png::BitDepth::Sixteen); e.write_header().and_then(|mut w| w.write_image_data(&px)).map_err(|e| err(e.to_string()))?; } put("height.png", &png)?;
    if let Some(c) = get(argv, "--check") { let f = map(&l).jpg(false, 92); fs::write(&c, f).map_err(|e| io_err(Path::new(&c), &e))?; }
    let long: f32 = l.rivers.iter().flat_map(|r| r.points.windows(2)).map(|w| (w[1].x - w[0].x).hypot(w[1].z - w[0].z)).sum(); let widest = l.rivers.iter().flat_map(|r| &r.points).map(|p| p.wide).fold(0.0, f32::max);
    Ok(json!({"ok": true, "folder": out, "size_metres": s.size, "points": n, "lowest": lo.round(), "highest": hi.round(), "rivers": l.rivers.len(), "river_km": r2(long / 1000.0), "widest_river": r2(widest), "lakes": lakes, "places": places, "took_seconds": (begun.elapsed().as_secs_f64() * 10.0).round() / 10.0}))
}
/// Seen from above, lit from the north-west, as a walker's map is.
fn map(l: &land::Land) -> Pic {
    let g = &l.ground; let n = g.n; let (lo, hi) = g.v.iter().fold((0f32, 1f32), |(a, b), v| (a.min(*v), b.max(*v))); let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn::<f32, 3, _>(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0));
    let mut v: Vec<[f32; 4]> = (0..n * n).map(|i| { let (x, y) = (i % n, i / n); let h = g.v[i]; let dx = (g.v[y * n + (x + 1).min(n - 1)] - g.v[y * n + x.max(1) - 1]) / (2.0 * g.cell); let dy = (g.v[(y + 1).min(n - 1) * n + x] - g.v[(y.max(1) - 1) * n + x]) / (2.0 * g.cell); let l1 = ((0.5 * dx + 0.5 * dy + 0.7) / (1.0 + dx * dx + dy * dy).sqrt()).max(0.03); let c = l.cover[i]; let q = |k: usize| f32::from(c[k]) / 255.0; let sl = dx.hypot(dy); let mut c = mix([0.16, 0.2, 0.08], [0.34, 0.3, 0.24], (sl - 0.35) * 3.0); c = mix(c, [0.4, 0.37, 0.33], q(1) * 0.8); c = mix(c, [0.62, 0.52, 0.36], q(3)); c = mix(c, [0.8, 0.82, 0.85], (h / hi - 0.72) * 6.0 * f32::from(hi > 500.0)); let mut c = c.map(|v| v * l1 * 1.5); if l.sea && h < 0.0 { let s = l.shore.as_ref().unwrap(); let wave = 0.5 + 0.5 * (s.arrival[i] * std::f32::consts::TAU / l.spec.swell.period).cos(); let k = (h / lo.min(-1.0)).powf(0.5); c = mix([0.1, 0.36, 0.38], [0.01, 0.06, 0.13], k).map(|v| v * (0.7 + 0.5 * wave * s.swell[i].min(2.0))); } if l.lake_of[i] > 0 { c = [0.02, 0.1, 0.16]; } [c[0], c[1], c[2], 1.0] }).collect();
    let half = (n - 1) as f32 / 2.0; for r in &l.rivers { for w in r.points.windows(2) { if w[0].drowned { continue; } let steps = ((w[1].x - w[0].x).hypot(w[1].z - w[0].z) / g.cell * 2.0).ceil().max(1.0) as usize; for k in 0..steps { let t = k as f32 / steps as f32; let (x, y) = ((w[0].x + t * (w[1].x - w[0].x)) / g.cell + half, (w[0].z + t * (w[1].z - w[0].z)) / g.cell + half); let rad = (w[0].wide / g.cell * 0.5).max(0.5); for b in (y - rad).round() as i32..=(y + rad).round() as i32 { for a in (x - rad).round() as i32..=(x + rad).round() as i32 { if a >= 0 && b >= 0 && a < n as i32 && b < n as i32 { v[b as usize * n + a as usize] = [0.03, 0.16, 0.28, 1.0]; } } } } } }
    Pic { w: n, h: n, v }
}
