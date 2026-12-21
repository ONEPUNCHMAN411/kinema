//! `kin asset check <model.glb|.gltf>` (gap audit S13, S14) and `kin detail <frames...>` (C7).
//!
//! Asset intake: catches what makes a model look wrong before it reaches a shot.
//! - PBR-RANGE: a non-metal base colour darker than 30-50 sRGB or brighter than 240 sRGB (Adobe's
//!   PBR guide, from measured data; Unreal's measured charcoal is about 39 sRGB, fresh snow about
//!   232); metalness that is neither near 0 nor near 1 without a texture to explain it
//! - ASSET-SCALE: an overall size under 1 cm or over 10 km (a model in the wrong units)
//! - ASSET-NORMALS: a primitive without normals; ASSET-UV: textures without texture coordinates
//! - ASSET-TEXTURE-SIZE: an embedded image over 16384 px (downsized on load, so it wastes memory)
//! - MESH-NONMANIFOLD, MESH-FLIPPED, MESH-INSIDE-OUT, MESH-MIRROR-SEAM, WEIGHT-DEAD: topology and
//!   skin weights, see `mesh_findings` (MESH-OPEN is info only)
//!
//! Detail density: per 64 x 64 tile of a rendered frame, the variance of the Laplacian (fine detail)
//! and the count of small bright points (light sources), compared with reference frames when given.
//! It reports and never fails until it is calibrated on frames the owner approves.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::{get, io_err, positionals, usage, R};

fn finding(code: &str, severity: &str, message: String) -> Value {
    json!({ "code": code, "severity": severity, "message": message })
}

/// The glTF JSON and the binary chunk of a .glb, or the JSON of a .gltf.
pub fn read_gltf(bytes: &[u8]) -> Result<(Value, Option<Vec<u8>>), String> {
    if bytes.len() >= 12 && &bytes[0..4] == b"glTF" {
        let mut off = 12;
        let mut json_doc = None;
        let mut bin = None;
        while off + 8 <= bytes.len() {
            let len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
            let kind = &bytes[off + 4..off + 8];
            let end = (off + 8 + len).min(bytes.len());
            let body = &bytes[off + 8..end];
            if kind == b"JSON" {
                json_doc = Some(serde_json::from_slice::<Value>(body).map_err(|e| format!("glb JSON chunk: {e}"))?);
            } else if kind == b"BIN\0" {
                bin = Some(body.to_vec());
            }
            off = end;
        }
        return json_doc.map(|j| (j, bin)).ok_or_else(|| "a .glb without a JSON chunk".to_string());
    }
    serde_json::from_slice::<Value>(bytes).map(|j| (j, None)).map_err(|e| format!("not glTF JSON: {e}"))
}

fn srgb8(linear: f64) -> f64 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    s * 255.0
}

/// Findings for one glTF document.
pub fn check_gltf(doc: &Value, bin: Option<&[u8]>) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, m) in doc["materials"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let name = m["name"].as_str().unwrap_or("").to_string();
        let label = if name.is_empty() { format!("material {i}") } else { format!("material {i} ({name})") };
        let pbr = &m["pbrMetallicRoughness"];
        let metal = pbr["metallicFactor"].as_f64().unwrap_or(1.0);
        let has_mr_tex = pbr.get("metallicRoughnessTexture").is_some();
        let has_color_tex = pbr.get("baseColorTexture").is_some();
        let factor: Vec<f64> = pbr["baseColorFactor"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_else(|| vec![1.0, 1.0, 1.0, 1.0]);
        if !has_mr_tex && metal > 0.2 && metal < 0.8 {
            out.push(finding("PBR-RANGE", "warning", format!("{label}: metalness {metal:.2} is neither metal nor non-metal; real surfaces are near 0 or 1")));
        }
        if !has_color_tex && metal < 0.5 && factor.len() >= 3 {
            // Luminance of the base colour, then to sRGB 0-255.
            let lum = 0.2126 * factor[0] + 0.7152 * factor[1] + 0.0722 * factor[2];
            let s = srgb8(lum);
            if s < 30.0 {
                out.push(finding("PBR-RANGE", "error", format!("{label}: base colour {s:.0} sRGB is darker than any real non-metal (charcoal is about 39)")));
            } else if s < 50.0 {
                out.push(finding("PBR-RANGE", "warning", format!("{label}: base colour {s:.0} sRGB is very dark for a non-metal (keep it above 30-50)")));
            } else if s > 240.0 {
                out.push(finding("PBR-RANGE", "error", format!("{label}: base colour {s:.0} sRGB is brighter than any real non-metal (fresh snow is about 232)")));
            }
        }
    }
    let accessors = doc["accessors"].as_array().cloned().unwrap_or_default();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let textured = doc["materials"].as_array().is_some_and(|ms| ms.iter().any(|m| m["pbrMetallicRoughness"].get("baseColorTexture").is_some() || m.get("normalTexture").is_some()));
    for (mi, mesh) in doc["meshes"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        for (pi, prim) in mesh["primitives"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            let attrs = &prim["attributes"];
            if attrs.get("NORMAL").is_none() {
                out.push(finding("ASSET-NORMALS", "warning", format!("mesh {mi} primitive {pi} has no normals; shading will be computed and may facet")));
            }
            let mat_textured = prim["material"].as_u64().and_then(|k| doc["materials"].get(k as usize)).is_some_and(|m| m["pbrMetallicRoughness"].get("baseColorTexture").is_some() || m.get("normalTexture").is_some());
            if mat_textured && attrs.get("TEXCOORD_0").is_none() {
                out.push(finding("ASSET-UV", "error", format!("mesh {mi} primitive {pi} uses textures but has no texture coordinates")));
            }
            if let Some(a) = attrs["POSITION"].as_u64().and_then(|k| accessors.get(k as usize)) {
                if let (Some(mn), Some(mx)) = (a["min"].as_array(), a["max"].as_array()) {
                    for k in 0..3 {
                        lo[k] = lo[k].min(mn.get(k).and_then(Value::as_f64).unwrap_or(0.0));
                        hi[k] = hi[k].max(mx.get(k).and_then(Value::as_f64).unwrap_or(0.0));
                    }
                }
            }
        }
    }
    let _ = textured;
    let extent = (0..3).map(|k| hi[k] - lo[k]).fold(0.0_f64, f64::max);
    if extent.is_finite() {
        if extent < 0.01 {
            out.push(finding("ASSET-SCALE", "warning", format!("the model is {extent:.4} units across (under 1 cm if units are metres): probably the wrong units")));
        } else if extent > 10_000.0 {
            out.push(finding("ASSET-SCALE", "warning", format!("the model is {extent:.0} units across (over 10 km if units are metres): probably the wrong units")));
        }
    }
    // Embedded images: read their size from the header only.
    if let Some(bin) = bin {
        let views = doc["bufferViews"].as_array().cloned().unwrap_or_default();
        for (ii, img) in doc["images"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            let Some(view) = img["bufferView"].as_u64().and_then(|k| views.get(k as usize)) else { continue };
            let off = view["byteOffset"].as_u64().unwrap_or(0) as usize;
            let len = view["byteLength"].as_u64().unwrap_or(0) as usize;
            let Some(bytes) = bin.get(off..off.saturating_add(len)) else { continue };
            if let Ok((w, h, fmt)) = kinema_media::image::image_info(bytes) {
                if w.max(h) > 16_384 {
                    out.push(finding("ASSET-TEXTURE-SIZE", "warning", format!("image {ii} is {w}x{h} {fmt}; over 16384 px it is downsized on load and wastes memory")));
                }
            }
        }
    }
    out.extend(mesh_findings(doc, bin));
    out.push(json!({ "code": "ASSET-SIZE", "severity": "info", "message": format!("extent {extent:.3} units"), "extent": extent }));
    out
}

/// Budgets per tier as (triangles, largest texture side in px). [P] first-pass numbers to tune: a
/// hero ship fills the frame in close-up; a background tower is a few hundred pixels at most.
pub fn tier_budget(tier: &str) -> (u64, u32) {
    match tier {
        "background" => (50_000, 2048),
        "mid" => (300_000, 4096),
        _ => (2_000_000, 8192),
    }
}

/// Triangles drawn by every primitive of every mesh (indexed or not; triangle modes only).
pub fn triangle_count(doc: &Value) -> u64 {
    let accessors = doc["accessors"].as_array().cloned().unwrap_or_default();
    let count = |k: Option<u64>| -> u64 {
        k.and_then(|k| accessors.get(k as usize)).and_then(|a| a["count"].as_u64()).unwrap_or(0)
    };
    let mut tris = 0u64;
    for mesh in doc["meshes"].as_array().cloned().unwrap_or_default() {
        for prim in mesh["primitives"].as_array().cloned().unwrap_or_default() {
            let mode = prim["mode"].as_u64().unwrap_or(4);
            let n = if prim.get("indices").is_some() {
                count(prim["indices"].as_u64())
            } else {
                count(prim["attributes"]["POSITION"].as_u64())
            };
            tris += match mode {
                4 => n / 3,
                5 | 6 => n.saturating_sub(2),
                _ => 0,
            };
        }
    }
    tris
}

/// The largest side of any embedded image (GLB buffer views), 0 when none is embedded.
pub fn largest_texture(doc: &Value, bin: Option<&[u8]>) -> u32 {
    let Some(bin) = bin else { return 0 };
    let views = doc["bufferViews"].as_array().cloned().unwrap_or_default();
    let mut best = 0u32;
    for img in doc["images"].as_array().cloned().unwrap_or_default() {
        let Some(view) = img["bufferView"].as_u64().and_then(|k| views.get(k as usize)) else { continue };
        let off = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = view["byteLength"].as_u64().unwrap_or(0) as usize;
        let Some(bytes) = bin.get(off..off.saturating_add(len)) else { continue };
        if let Ok((w, h, _)) = kinema_media::image::image_info(bytes) {
            best = best.max(w.max(h));
        }
    }
    best
}

/// ASSET-BUDGET findings for a model against a tier, plus an info line with the measured numbers.
pub fn budget_findings(doc: &Value, bin: Option<&[u8]>, tier: &str) -> Vec<Value> {
    let (max_tris, max_tex) = tier_budget(tier);
    let tris = triangle_count(doc);
    let tex = largest_texture(doc, bin);
    let mut out = Vec::new();
    if tris > max_tris {
        out.push(finding("ASSET-BUDGET", "warning", format!("{tris} triangles is over the {tier} budget of {max_tris}: make a lower level of detail (kin asset scan-prep or lod())")));
    }
    if tex > max_tex {
        out.push(finding("ASSET-BUDGET", "warning", format!("a {tex} px texture is over the {tier} budget of {max_tex} px: downsize it or move the asset up a tier")));
    }
    out.push(json!({ "code": "ASSET-TIER-BUDGET", "severity": "info", "tier": tier,
        "triangles": tris, "triangle_budget": max_tris, "texture_px": tex, "texture_budget": max_tex,
        "status": "budgets are first-pass numbers to calibrate" }));
    out
}

pub fn cmd_check(argv: &[String]) -> R {
    let pos = positionals(argv);
    let file = pos.get(2).ok_or_else(|| usage("kin asset check <model.glb|model.gltf>"))?;
    let path = Path::new(file);
    let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
    let (doc, bin) = read_gltf(&bytes).map_err(|e| json!({ "ok": false, "error": { "code": "asset-unreadable", "message": e, "hint": "pass a .glb or .gltf", "fix_op": null, "doc": "docs/UPGRADE-PLAN.md#workstream-s" } }))?;
    let mut findings = check_gltf(&doc, bin.as_deref());
    if let Some(tier) = super::get(argv, "--tier") {
        if !kinema_doc::model::ASSET_TIERS.contains(&tier) {
            return Err(usage("--tier is hero, mid or background"));
        }
        findings.extend(budget_findings(&doc, bin.as_deref(), tier));
    }
    let errors = findings.iter().filter(|f| f["severity"] == json!("error")).count();
    let warnings = findings.iter().filter(|f| f["severity"] == json!("warning")).count();
    Ok(json!({ "ok": errors == 0, "file": file, "errors": errors, "warnings": warnings, "findings": findings }))
}

// ---------------------------------------------------------------------------------------------
// Detail density (C7)

/// Per 64 x 64 tile: (Laplacian variance of luma, bright small points).
pub fn tile_detail(rgba: &[u8], w: usize, h: usize) -> Vec<(f64, u32)> {
    let luma = |x: usize, y: usize| -> f64 {
        let i = (y * w + x) * 4;
        0.2126 * f64::from(rgba[i]) + 0.7152 * f64::from(rgba[i + 1]) + 0.0722 * f64::from(rgba[i + 2])
    };
    let mut out = Vec::new();
    let t = 64;
    let mut ty = 0;
    while ty + t <= h {
        let mut tx = 0;
        while tx + t <= w {
            let mut sum = 0.0;
            let mut sum2 = 0.0;
            let mut n = 0.0;
            let mut points = 0u32;
            for y in ty.max(1)..(ty + t).min(h - 1) {
                for x in tx.max(1)..(tx + t).min(w - 1) {
                    let c = luma(x, y);
                    let lap = 4.0 * c - luma(x - 1, y) - luma(x + 1, y) - luma(x, y - 1) - luma(x, y + 1);
                    sum += lap;
                    sum2 += lap * lap;
                    n += 1.0;
                    // A small bright point: much brighter than its 4 neighbours.
                    if c > 200.0 && lap > 160.0 {
                        points += 1;
                    }
                }
            }
            let var = if n > 0.0 { sum2 / n - (sum / n).powi(2) } else { 0.0 };
            out.push((var, points));
            tx += t;
        }
        ty += t;
    }
    out
}

fn frame_stats(path: &Path) -> Result<Value, Value> {
    let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
    let img = kinema_media::image::decode_image(&bytes).map_err(|e| json!({ "ok": false, "error": { "code": e.code, "message": e.message, "hint": "pass PNG or JPEG frames", "fix_op": null, "doc": "" } }))?;
    let tiles = tile_detail(&img.rgba, img.width as usize, img.height as usize);
    let mut vars: Vec<f64> = tiles.iter().map(|t| t.0).collect();
    vars.sort_by(f64::total_cmp);
    let pct = |p: f64| vars.get(((vars.len() as f64 - 1.0) * p).round() as usize).copied().unwrap_or(0.0);
    let bare = vars.iter().filter(|v| **v < 20.0).count() as f64 / vars.len().max(1) as f64;
    let points: u32 = tiles.iter().map(|t| t.1).sum();
    Ok(json!({ "file": path, "tiles": tiles.len(), "detail_p25": pct(0.25), "detail_p50": pct(0.5), "detail_p75": pct(0.75), "bare_share": bare, "light_points": points }))
}

pub fn cmd_detail(argv: &[String]) -> R {
    let pos = positionals(argv);
    let frames: Vec<&String> = pos.iter().skip(1).collect();
    if frames.is_empty() {
        return Err(usage("kin detail <frame.png>... [--ref <ref.png>]"));
    }
    let mut rows = Vec::new();
    for f in &frames {
        rows.push(frame_stats(Path::new(f.as_str()))?);
    }
    let mean = |rows: &[Value], k: &str| rows.iter().filter_map(|r| r[k].as_f64()).sum::<f64>() / rows.len().max(1) as f64;
    let mut out = json!({ "ok": true, "code": "DETAIL-DENSITY", "frames": rows, "mean_detail_p50": mean(&rows, "detail_p50"), "mean_bare_share": mean(&rows, "bare_share"), "mean_light_points": mean(&rows, "light_points"), "note": "reported, not failed, until calibrated on frames the owner approves" });
    if let Some(r) = get(argv, "--ref") {
        let refs = vec![frame_stats(Path::new(r))?];
        let ratio = mean(&rows, "detail_p50") / mean(&refs, "detail_p50").max(1e-9);
        out["reference"] = json!(refs);
        out["detail_vs_reference"] = json!(ratio);
        out["light_points_vs_reference"] = json!(mean(&rows, "light_points") / mean(&refs, "light_points").max(1.0));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Mesh topology and skin weights (MESH-*, WEIGHT-DEAD)

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn dist(a: V3, b: V3) -> f64 {
    dot(sub(a, b), sub(a, b)).sqrt()
}

/// One accessor's values as f64, `n` components per element.
struct Acc {
    n: usize,
    vals: Vec<f64>,
}

/// Reads an accessor through its bufferView from the GLB binary chunk. Sparse, external or
/// out-of-bounds data is an Err that the caller reports as info: malformed input never panics.
fn read_accessor(doc: &Value, bin: Option<&[u8]>, idx: usize) -> Result<Acc, String> {
    let a = doc["accessors"].get(idx).ok_or("accessor index out of range")?;
    if a.get("sparse").is_some() {
        return Err("sparse accessor".into());
    }
    let count = a["count"].as_u64().ok_or("accessor without count")? as usize;
    let n = match a["type"].as_str() {
        Some("SCALAR") => 1,
        Some("VEC3") => 3,
        Some("VEC4") => 4,
        _ => return Err("unsupported accessor type".into()),
    };
    let ctype = a["componentType"].as_u64().unwrap_or(0);
    let csize = match ctype {
        5126 | 5125 => 4,
        5123 => 2,
        5121 => 1,
        _ => return Err(format!("unsupported component type {ctype}")),
    };
    let normalized = a["normalized"].as_bool().unwrap_or(false);
    let bv = a["bufferView"].as_u64().ok_or("accessor without bufferView")? as usize;
    let view = doc["bufferViews"].get(bv).ok_or("bufferView index out of range")?;
    if view["buffer"].as_u64().unwrap_or(0) != 0 || doc["buffers"][0].get("uri").is_some() {
        return Err("external buffer".into());
    }
    let bin = bin.ok_or("no binary chunk")?;
    let view_start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let view_end = view_start + view["byteLength"].as_u64().unwrap_or(0) as usize;
    let elem = csize * n;
    let stride = view["byteStride"].as_u64().map_or(elem, |s| s as usize);
    if stride < elem {
        return Err("byteStride smaller than the element".into());
    }
    let start = view_start + a["byteOffset"].as_u64().unwrap_or(0) as usize;
    if count > 0 {
        let last = (count - 1)
            .checked_mul(stride)
            .and_then(|x| x.checked_add(start))
            .and_then(|x| x.checked_add(elem))
            .ok_or("accessor size overflows")?;
        if last > view_end.min(bin.len()) {
            return Err("accessor runs past its bufferView or the binary chunk".into());
        }
    }
    let mut vals = Vec::with_capacity(count * n);
    for e in 0..count {
        for c in 0..n {
            let o = start + e * stride + c * csize;
            let b = &bin[o..o + csize];
            vals.push(match ctype {
                5126 => f64::from(f32::from_le_bytes(b.try_into().unwrap())),
                5125 => f64::from(u32::from_le_bytes(b.try_into().unwrap())),
                5123 => {
                    let x = f64::from(u16::from_le_bytes(b.try_into().unwrap()));
                    if normalized { x / 65535.0 } else { x }
                }
                _ => {
                    let x = f64::from(b[0]);
                    if normalized { x / 255.0 } else { x }
                }
            });
        }
    }
    Ok(Acc { n, vals })
}

fn mesh_finding(code: &str, severity: &str, mesh: usize, message: String, mut extra: Value) -> Value {
    let mut f = finding(code, severity, message);
    f["mesh"] = json!(mesh);
    if let (Some(dst), Some(src)) = (f.as_object_mut(), extra.as_object_mut()) {
        for (k, v) in std::mem::take(src) {
            dst.insert(k, v);
        }
    }
    f
}

fn skip(out: &mut Vec<Value>, mi: usize, pi: usize, why: &str) {
    out.push(mesh_finding("MESH-SKIP", "info", mi, format!("mesh {mi} primitive {pi} not checked: {why}"), json!({ "primitive": pi })));
}

/// One triangle primitive's vertices (mesh space), optional per-vertex normals and local triangles.
struct PrimData {
    pos: Vec<V3>,
    nrm: Vec<Option<V3>>,
    tris: Vec<[usize; 3]>,
}

/// Reads one primitive. Anything unreadable is reported as info and the primitive is left out of
/// the topology check; WEIGHT-DEAD is reported here, from the weights of every vertex.
fn read_primitive(doc: &Value, bin: Option<&[u8]>, prim: &Value, mi: usize, pi: usize, out: &mut Vec<Value>) -> Option<PrimData> {
    let attrs = &prim["attributes"];
    if prim["mode"].as_u64().unwrap_or(4) != 4 {
        skip(out, mi, pi, "not a triangle list");
        return None;
    }
    if prim["extensions"].get("KHR_draco_mesh_compression").is_some() {
        skip(out, mi, pi, "Draco-compressed");
        return None;
    }
    let Some(pk) = attrs["POSITION"].as_u64() else {
        skip(out, mi, pi, "no POSITION attribute");
        return None;
    };
    let pos: Vec<V3> = match read_accessor(doc, bin, pk as usize) {
        Ok(a) if a.n == 3 => a.vals.as_chunks::<3>().0.to_vec(),
        Ok(_) => {
            skip(out, mi, pi, "POSITION is not VEC3");
            return None;
        }
        Err(e) => {
            skip(out, mi, pi, &e);
            return None;
        }
    };
    let nv = pos.len();
    // Normals are optional: an unreadable one is reported and the flip check skips this primitive.
    let nrm: Vec<Option<V3>> = match attrs["NORMAL"].as_u64() {
        None => vec![None; nv],
        Some(k) => match read_accessor(doc, bin, k as usize) {
            Ok(a) if a.n == 3 && a.vals.len() == nv * 3 => a.vals.as_chunks::<3>().0.iter().map(|&c| Some(c)).collect(),
            _ => {
                skip(out, mi, pi, "NORMAL not readable, flip check skipped");
                vec![None; nv]
            }
        },
    };
    if let Some(k) = attrs["WEIGHTS_0"].as_u64() {
        match read_accessor(doc, bin, k as usize) {
            Ok(w) if w.n == 4 && w.vals.len() == nv * 4 => {
                let dead = w.vals.as_chunks::<4>().0.iter().filter(|c| c.iter().sum::<f64>() < 1e-3).count();
                if dead > 0 {
                    let share = dead as f64 / nv as f64;
                    out.push(mesh_finding(
                        "WEIGHT-DEAD",
                        "warning",
                        mi,
                        format!("mesh {mi} primitive {pi}: {dead} of {nv} vertices ({:.1}%) have no skin weight and will not follow the rig", share * 100.0),
                        json!({ "primitive": pi, "dead_vertices": dead, "vertices": nv, "share": share }),
                    ));
                }
            }
            _ => skip(out, mi, pi, "WEIGHTS_0 not readable"),
        }
    }
    let idx: Vec<usize> = match prim["indices"].as_u64() {
        None => (0..nv).collect(),
        Some(k) => match read_accessor(doc, bin, k as usize) {
            Ok(a) if a.n == 1 => a.vals.iter().map(|v| *v as usize).collect(),
            _ => {
                skip(out, mi, pi, "indices not readable");
                return None;
            }
        },
    };
    if idx.iter().any(|&i| i >= nv) {
        skip(out, mi, pi, "an index is past the vertex count");
        return None;
    }
    Some(PrimData { pos, nrm, tris: idx.as_chunks::<3>().0.to_vec() })
}

/// Points in cells of side `cell`, for "is any point within `tol`" queries with `tol <= cell`.
struct Grid {
    cell: f64,
    cells: HashMap<[i64; 3], Vec<V3>>,
}

impl Grid {
    fn key(p: V3, cell: f64) -> [i64; 3] {
        p.map(|c| (c / cell).floor() as i64)
    }

    fn new(pts: &[V3], cell: f64) -> Grid {
        let mut cells: HashMap<[i64; 3], Vec<V3>> = HashMap::new();
        for p in pts {
            cells.entry(Self::key(*p, cell)).or_default().push(*p);
        }
        Grid { cell, cells }
    }

    fn near(&self, p: V3, tol: f64) -> bool {
        let k = Self::key(p, self.cell);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let c = [k[0] + dx, k[1] + dy, k[2] + dz];
                    if self.cells.get(&c).is_some_and(|list| list.iter().any(|q| dist(*q, p) <= tol)) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Mesh findings for every mesh of a glTF document. Triangle primitives of a mesh are checked
/// together, in mesh space, after welding vertices that coincide within 1e-5 of the bounding diagonal.
pub fn mesh_findings(doc: &Value, bin: Option<&[u8]>) -> Vec<Value> {
    let mut out = Vec::new();
    for (mi, mesh) in doc["meshes"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let mut pos: Vec<V3> = Vec::new();
        let mut nrm: Vec<Option<V3>> = Vec::new();
        let mut tris: Vec<[usize; 3]> = Vec::new();
        for (pi, prim) in mesh["primitives"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            if let Some(p) = read_primitive(doc, bin, prim, mi, pi, &mut out) {
                let base = pos.len();
                pos.extend(p.pos);
                nrm.extend(p.nrm);
                tris.extend(p.tris.iter().map(|t| t.map(|v| v + base)));
            }
        }
        topology(mi, &pos, &nrm, &tris, &mut out);
    }
    out
}

fn topology(mi: usize, pos: &[V3], nrm: &[Option<V3>], tris: &[[usize; 3]], out: &mut Vec<Value>) {
    if tris.is_empty() {
        return;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in pos {
        for (k, &c) in p.iter().enumerate() {
            lo[k] = lo[k].min(c);
            hi[k] = hi[k].max(c);
        }
    }
    let diag = dist(hi, lo);
    if !diag.is_finite() || diag <= 0.0 {
        out.push(mesh_finding("MESH-SKIP", "info", mi, format!("mesh {mi} has no extent, so its topology was not checked"), json!({})));
        return;
    }

    // Weld: vertices in the same 1e-5 x diagonal cell are one vertex.
    let cell = 1e-5 * diag;
    let mut seen: HashMap<[i64; 3], usize> = HashMap::new();
    let mut wpos: Vec<V3> = Vec::new();
    let remap: Vec<usize> = pos
        .iter()
        .map(|p| {
            let key = p.map(|c| (c / cell).round() as i64);
            *seen.entry(key).or_insert_with(|| {
                wpos.push(*p);
                wpos.len() - 1
            })
        })
        .collect();
    let wtris: Vec<[usize; 3]> = tris
        .iter()
        .map(|t| t.map(|v| remap[v]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect();

    // Edges by how many triangles use them.
    let mut uses: HashMap<(usize, usize), u32> = HashMap::new();
    for t in &wtris {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut multi: Vec<(usize, usize)> = Vec::new();
    for (&e, &c) in &uses {
        if c == 1 {
            open.push(e);
        } else if c > 2 {
            multi.push(e);
        }
    }
    open.sort_unstable();
    multi.sort_unstable();
    if !multi.is_empty() {
        let examples: Vec<Value> = multi.iter().take(5).map(|&(a, _)| json!(wpos[a])).collect();
        out.push(mesh_finding(
            "MESH-NONMANIFOLD",
            "warning",
            mi,
            format!("mesh {mi}: {} edges are shared by more than two triangles", multi.len()),
            json!({ "edges": multi.len(), "examples": examples }),
        ));
    }
    if !open.is_empty() {
        out.push(mesh_finding("MESH-OPEN", "info", mi, format!("mesh {mi}: {} boundary (open) edges", open.len()), json!({ "open_edges": open.len() })));
    }

    // Winding against the stored normals: the face normal should point with the average vertex normal.
    let mut checked = 0usize;
    let mut flipped = 0usize;
    for t in tris {
        let (Some(n0), Some(n1), Some(n2)) = (nrm[t[0]], nrm[t[1]], nrm[t[2]]) else { continue };
        let geo = cross(sub(pos[t[1]], pos[t[0]]), sub(pos[t[2]], pos[t[0]]));
        let avg = [n0[0] + n1[0] + n2[0], n0[1] + n1[1] + n2[1], n0[2] + n1[2] + n2[2]];
        if dot(geo, geo) == 0.0 || dot(avg, avg) == 0.0 {
            continue;
        }
        checked += 1;
        if dot(geo, avg) < 0.0 {
            flipped += 1;
        }
    }
    if checked > 0 {
        let share = flipped as f64 / checked as f64;
        if share > 0.005 {
            out.push(mesh_finding(
                "MESH-FLIPPED",
                "warning",
                mi,
                format!("mesh {mi}: {flipped} of {checked} triangles ({:.1}%) face against their vertex normals", share * 100.0),
                json!({ "flipped": flipped, "checked": checked, "share": share }),
            ));
        }
    }

    // A closed mesh with a negative signed volume is inside out as a whole.
    if open.is_empty() && !wtris.is_empty() {
        let volume = wtris.iter().map(|t| dot(wpos[t[0]], cross(wpos[t[1]], wpos[t[2]]))).sum::<f64>() / 6.0;
        if volume < 0.0 {
            out.push(mesh_finding(
                "MESH-INSIDE-OUT",
                "warning",
                mi,
                format!("mesh {mi} is closed with a negative signed volume: the whole mesh is inside out"),
                json!({ "volume": volume }),
            ));
        }
    }

    // Mirror seam: a mirror-symmetric mesh with open edges lying on x = 0 was mirrored without merge.
    if !open.is_empty() {
        let tol_m = 1e-3 * diag;
        let tol_s = 1e-4 * diag;
        let grid = Grid::new(&wpos, tol_m);
        let step = (wpos.len() / 4000).max(1);
        let sample: Vec<V3> = wpos.iter().step_by(step).copied().collect();
        let hits = sample.iter().filter(|p| grid.near([-p[0], p[1], p[2]], tol_m)).count();
        if hits * 10 >= sample.len() * 9 {
            let seam = open.iter().filter(|&&(a, b)| wpos[a][0].abs() <= tol_s && wpos[b][0].abs() <= tol_s).count();
            if seam > 0 {
                out.push(mesh_finding(
                    "MESH-MIRROR-SEAM",
                    "warning",
                    mi,
                    format!("mesh {mi} is mirror-symmetric about x = 0 but has {seam} open edges on that plane: the halves were joined without a merge"),
                    json!({ "seam_edges": seam }),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbr_range_flags_pure_black_and_white_and_half_metal() {
        let doc = json!({ "materials": [
            { "name": "black", "pbrMetallicRoughness": { "baseColorFactor": [0.0, 0.0, 0.0, 1.0], "metallicFactor": 0.0 } },
            { "name": "snow", "pbrMetallicRoughness": { "baseColorFactor": [0.81, 0.81, 0.81, 1.0], "metallicFactor": 0.0 } },
            { "name": "white", "pbrMetallicRoughness": { "baseColorFactor": [1.0, 1.0, 1.0, 1.0], "metallicFactor": 0.0 } },
            { "name": "half", "pbrMetallicRoughness": { "baseColorFactor": [0.5, 0.5, 0.5, 1.0], "metallicFactor": 0.5 } }
        ]});
        let f = check_gltf(&doc, None);
        let msgs: Vec<String> = f.iter().filter(|x| x["code"] == json!("PBR-RANGE")).map(|x| x["message"].as_str().unwrap().to_string()).collect();
        assert!(msgs.iter().any(|m| m.contains("(black)") && m.contains("darker")));
        assert!(msgs.iter().any(|m| m.contains("(white)") && m.contains("brighter")));
        assert!(!msgs.iter().any(|m| m.contains("(snow)")), "fresh snow (232 sRGB) is in range: {msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("(half)") && m.contains("metalness")));
    }

    #[test]
    fn scale_and_missing_attributes_are_reported() {
        let doc = json!({
            "accessors": [ { "min": [0.0, 0.0, 0.0], "max": [50000.0, 1.0, 1.0] } ],
            "materials": [ { "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } } ],
            "meshes": [ { "primitives": [ { "attributes": { "POSITION": 0 }, "material": 0 } ] } ]
        });
        let codes: Vec<String> = check_gltf(&doc, None).iter().map(|x| x["code"].as_str().unwrap().to_string()).collect();
        for c in ["ASSET-SCALE", "ASSET-NORMALS", "ASSET-UV"] {
            assert!(codes.contains(&c.to_string()), "{c} missing from {codes:?}");
        }
    }

    #[test]
    fn detail_tiles_separate_flat_from_busy() {
        let w = 128;
        let h = 64;
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let v = if x >= 64 && (x + y) % 2 == 0 { 255 } else { 40 };
                let i = (y * w + x) * 4;
                px[i] = v;
                px[i + 1] = v;
                px[i + 2] = v;
                px[i + 3] = 255;
            }
        }
        let t = tile_detail(&px, w, h);
        assert_eq!(t.len(), 2);
        // The flat tile only sees the busy one along its shared border column.
        assert!(t[0].0 * 50.0 < t[1].0, "flat {t:?}");
        assert!(t[1].0 > 1000.0, "busy tile {t:?}");
    }

    #[test]
    fn budgets_count_triangles_against_the_tier() {
        let doc = json!({
            "accessors": [ { "count": 300_000 }, { "count": 60_000 } ],
            "meshes": [ { "primitives": [ { "attributes": { "POSITION": 1 }, "indices": 0 } ] } ]
        });
        assert_eq!(triangle_count(&doc), 100_000);
        let bg = budget_findings(&doc, None, "background");
        assert!(bg.iter().any(|f| f["code"] == "ASSET-BUDGET"), "{bg:?}");
        let mid = budget_findings(&doc, None, "mid");
        assert!(!mid.iter().any(|f| f["code"] == "ASSET-BUDGET"), "{mid:?}");
        assert_eq!(tier_budget("hero"), (2_000_000, 8192));
    }

    type Tri = ([[f64; 3]; 3], [f64; 3]);

    /// Little-endian accessors for hand-built glTF documents, one bufferView each.
    #[derive(Default)]
    struct TestBin {
        bin: Vec<u8>,
        views: Vec<Value>,
        accs: Vec<Value>,
    }

    impl TestBin {
        fn add(&mut self, ctype: u64, ty: &str, count: usize, bytes: &[u8]) -> usize {
            while !self.bin.len().is_multiple_of(4) {
                self.bin.push(0);
            }
            let off = self.bin.len();
            self.bin.extend_from_slice(bytes);
            self.views.push(json!({ "buffer": 0, "byteOffset": off, "byteLength": bytes.len() }));
            self.accs.push(json!({ "bufferView": self.views.len() - 1, "componentType": ctype, "type": ty, "count": count }));
            self.accs.len() - 1
        }

        fn floats(&mut self, ty: &str, vals: &[f64]) -> usize {
            let comps = match ty {
                "SCALAR" => 1,
                "VEC3" => 3,
                _ => 4,
            };
            let bytes: Vec<u8> = vals.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect();
            self.add(5126, ty, vals.len() / comps, &bytes)
        }

        fn shorts(&mut self, vals: &[u16]) -> usize {
            let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
            self.add(5123, "SCALAR", vals.len(), &bytes)
        }

        fn doc(&self, prims: Value) -> Value {
            json!({
                "buffers": [{ "byteLength": self.bin.len() }],
                "bufferViews": self.views.clone(),
                "accessors": self.accs.clone(),
                "meshes": [{ "primitives": prims }]
            })
        }
    }

    /// A non-indexed triangle soup with one normal per triangle, repeated on its corners.
    fn tri_doc(tris: &[Tri]) -> (Value, Vec<u8>) {
        let pos: Vec<f64> = tris.iter().flat_map(|(t, _)| t.iter().flatten().copied()).collect();
        let nrm: Vec<f64> = tris.iter().flat_map(|(_, n)| [*n, *n, *n]).flatten().collect();
        let mut b = TestBin::default();
        let p = b.floats("VEC3", &pos);
        let n = b.floats("VEC3", &nrm);
        let doc = b.doc(json!([{ "attributes": { "POSITION": p, "NORMAL": n } }]));
        (doc, b.bin)
    }

    fn soup(tris: &[[[f64; 3]; 3]]) -> Vec<Tri> {
        tris.iter().map(|t| (*t, [0.0, 0.0, 1.0])).collect()
    }

    /// Outward-wound triangles of the cube [-1, 1]^3, each with its outward face normal.
    fn cube() -> Vec<Tri> {
        let mut out = Vec::new();
        for a in 0..3 {
            for s in [-1.0, 1.0] {
                let mut n = [0.0; 3];
                n[a] = s;
                let (u, v) = ((a + 1) % 3, (a + 2) % 3);
                let corner = |cu: f64, cv: f64| {
                    let mut p = [0.0; 3];
                    p[a] = s;
                    p[u] = cu;
                    p[v] = cv;
                    p
                };
                let q = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
                for mut t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                    if dot(cross(sub(t[1], t[0]), sub(t[2], t[0])), n) < 0.0 {
                        t.swap(1, 2);
                    }
                    out.push((t, n));
                }
            }
        }
        out
    }

    /// The box [-1, 1] x [0, 1] x [0, 1] with its y = 0 side open, split at x = 0 into two halves.
    /// The right half is moved by `gap` along x: a non-zero gap leaves an open seam at x = 0.
    fn open_box(gap: f64) -> Vec<[[f64; 3]; 3]> {
        let mut quads: Vec<[[f64; 3]; 4]> = Vec::new();
        for (lo, hi, dx) in [(-1.0, 0.0, 0.0), (0.0, 1.0, gap)] {
            let x = |v: f64| v + dx;
            quads.push([[x(lo), 1.0, 0.0], [x(hi), 1.0, 0.0], [x(hi), 1.0, 1.0], [x(lo), 1.0, 1.0]]);
            quads.push([[x(lo), 0.0, 0.0], [x(hi), 0.0, 0.0], [x(hi), 1.0, 0.0], [x(lo), 1.0, 0.0]]);
            quads.push([[x(lo), 0.0, 1.0], [x(hi), 0.0, 1.0], [x(hi), 1.0, 1.0], [x(lo), 1.0, 1.0]]);
        }
        quads.push([[-1.0, 0.0, 0.0], [-1.0, 1.0, 0.0], [-1.0, 1.0, 1.0], [-1.0, 0.0, 1.0]]);
        let e = 1.0 + gap;
        quads.push([[e, 0.0, 0.0], [e, 1.0, 0.0], [e, 1.0, 1.0], [e, 0.0, 1.0]]);
        quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect()
    }

    fn codes(f: &[Value]) -> Vec<String> {
        f.iter().map(|x| x["code"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn closed_cube_has_no_mesh_warnings() {
        let (doc, bin) = tri_doc(&cube());
        let f = mesh_findings(&doc, Some(&bin));
        assert!(f.iter().all(|x| x["severity"] == json!("info")), "{f:?}");
    }

    #[test]
    fn one_reversed_triangle_is_flipped() {
        let mut c = cube();
        c[0].0.swap(1, 2);
        let (doc, bin) = tri_doc(&c);
        let got = codes(&mesh_findings(&doc, Some(&bin)));
        assert!(got.contains(&"MESH-FLIPPED".to_string()), "{got:?}");
        assert!(!got.contains(&"MESH-INSIDE-OUT".to_string()), "{got:?}");
    }

    #[test]
    fn fully_inside_out_cube_is_reported() {
        let inside: Vec<Tri> = cube()
            .into_iter()
            .map(|(mut t, n)| {
                t.swap(1, 2);
                (t, [-n[0], -n[1], -n[2]])
            })
            .collect();
        let (doc, bin) = tri_doc(&inside);
        let got = codes(&mesh_findings(&doc, Some(&bin)));
        assert!(got.contains(&"MESH-INSIDE-OUT".to_string()), "{got:?}");
    }

    #[test]
    fn three_triangles_on_one_edge_are_nonmanifold() {
        let tris = soup(&[
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, -1.0, 0.0]],
        ]);
        let (doc, bin) = tri_doc(&tris);
        let f = mesh_findings(&doc, Some(&bin));
        let nm = f.iter().find(|x| x["code"] == json!("MESH-NONMANIFOLD")).expect("MESH-NONMANIFOLD");
        assert_eq!(nm["edges"], json!(1));
        assert_eq!(nm["severity"], json!("warning"));
    }

    #[test]
    fn open_seam_on_the_mirror_plane_is_flagged_and_a_merged_seam_is_not() {
        let (doc, bin) = tri_doc(&soup(&open_box(2e-4)));
        let got = codes(&mesh_findings(&doc, Some(&bin)));
        assert!(got.contains(&"MESH-MIRROR-SEAM".to_string()), "{got:?}");
        let (doc, bin) = tri_doc(&soup(&open_box(0.0)));
        let got = codes(&mesh_findings(&doc, Some(&bin)));
        assert!(!got.contains(&"MESH-MIRROR-SEAM".to_string()), "{got:?}");
    }

    #[test]
    fn unweighted_vertices_are_dead() {
        let mut b = TestBin::default();
        let corners: Vec<f64> = (0u32..8).flat_map(|i| [(i & 1) as f64, ((i >> 1) & 1) as f64, ((i >> 2) & 1) as f64]).collect();
        let p = b.floats("VEC3", &corners);
        let w: Vec<f64> = (0u32..8).flat_map(|i| if i < 5 { [1.0, 0.0, 0.0, 0.0] } else { [0.0; 4] }).collect();
        let wi = b.floats("VEC4", &w);
        let ix = b.shorts(&[0, 1, 2, 3, 4, 5, 6, 7, 0]);
        let doc = b.doc(json!([{ "attributes": { "POSITION": p, "WEIGHTS_0": wi }, "indices": ix }]));
        let f = mesh_findings(&doc, Some(&b.bin));
        let dead = f.iter().find(|x| x["code"] == json!("WEIGHT-DEAD")).expect("WEIGHT-DEAD");
        assert_eq!(dead["dead_vertices"], json!(3));
        assert_eq!(dead["severity"], json!("warning"));
    }

    #[test]
    fn malformed_accessor_is_skipped_without_panicking() {
        let mut b = TestBin::default();
        let p = b.floats("VEC3", &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        b.accs[p]["count"] = json!(1000);
        let doc = b.doc(json!([{ "attributes": { "POSITION": p } }]));
        let f = mesh_findings(&doc, Some(&b.bin));
        assert!(f.iter().any(|x| x["code"] == json!("MESH-SKIP") && x["severity"] == json!("info")), "{f:?}");
        assert!(f.iter().all(|x| x["severity"] == json!("info")), "{f:?}");
    }
}
