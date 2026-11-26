//! `kin asset check <model.glb|.gltf>` (gap audit S13, S14) and `kin detail <frames...>` (C7).
//!
//! Asset intake: catches what makes a model look wrong before it reaches a shot.
//! - PBR-RANGE: a non-metal base colour darker than 30-50 sRGB or brighter than 240 sRGB (Adobe's
//!   PBR guide, from measured data; Unreal's measured charcoal is about 39 sRGB, fresh snow about
//!   232); metalness that is neither near 0 nor near 1 without a texture to explain it
//! - ASSET-SCALE: an overall size under 1 cm or over 10 km (a model in the wrong units)
//! - ASSET-NORMALS: a primitive without normals; ASSET-UV: textures without texture coordinates
//! - ASSET-TEXTURE-SIZE: an embedded image over 16384 px (downsized on load, so it wastes memory)
//!
//! Detail density: per 64 x 64 tile of a rendered frame, the variance of the Laplacian (fine detail)
//! and the count of small bright points (light sources), compared with reference frames when given.
//! It reports and never fails until it is calibrated on frames the owner approves.

use serde_json::{json, Value};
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
}
