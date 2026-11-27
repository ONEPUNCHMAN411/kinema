//! `kin vfx`: the volume library and explosion timing (UPGRADE-PLAN E7).
//!
//! - `kin vfx library [search <words>] [--library <dir>]` indexes pre-simulated VDB sequences
//!   (JangaFX's CC0 sets and anything else): one entry per folder of `.vdb` frames, with the frame
//!   count and range, the file pattern, size on disk, the licence record and tags from the name.
//!   Pre-simulated volumes come first; Kinema only simulates when no volume fits (E7, speed 1).
//!   Default library: `KINEMA_VFX_LIBRARY`, else `~/blender_work/assets/vdb` (the server's).
//! - `kin vfx check <frames-dir> --fps <n>` measures an explosion render: the lit (or opaque) area
//!   per frame as an equivalent radius, its onset and peak, and warns VFX-EXPANSION when the radius
//!   needs more than `EXPANSION_MAX_S` after onset to reach 70% of its peak (simulated explosions
//!   that look slow and floaty fail this; the flash and first expansion happen within a few frames).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::{get, io_err, positionals, usage, R};

/// Seconds from onset to 70% of the peak radius (about 8 frames at 24-30 fps). [P] calibrate.
pub const EXPANSION_MAX_S: f64 = 0.3;
pub const EXPANSION_SHARE: f64 = 0.7;

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("") {
        "library" => library_cmd(argv, &pos),
        "check" => check_cmd(argv, &pos),
        "pyro-sim" => super::blender_tools::pyro_sim(argv),
        "liquid-sim" => super::blender_tools::liquid_sim(argv),
        other => Err(usage(&format!("vfx is library, check, pyro-sim or liquid-sim, not `{other}`; try `kin vfx library`, `kin vfx check <frames> --fps 24` or `kin vfx pyro-sim --out ring --emitter ring --radial 1.5`"))),
    }
}

fn library_root(argv: &[String]) -> PathBuf {
    if let Some(l) = get(argv, "--library") {
        return PathBuf::from(l);
    }
    if let Some(l) = std::env::var_os("KINEMA_VFX_LIBRARY") {
        return PathBuf::from(l);
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    home.join("blender_work").join("assets").join("vdb")
}

/// Words that describe a volume set, from its folder names.
fn tags_of(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = name.to_lowercase();
    for (needle, tag) in [
        ("explosion", "explosion"), ("implosion", "explosion"), ("blast", "explosion"), ("fire", "fire"),
        ("flame", "fire"), ("camp", "fire"), ("smoke", "smoke"), ("plume", "smoke"), ("chimney", "smoke"),
        ("dust", "dust"), ("shockwave", "shockwave"), ("cloud", "cloud"), ("tornado", "tornado"),
        ("devil", "tornado"), ("gasoline", "fire"), ("ground", "ground"), ("aerial", "air"), ("midair", "air"),
    ] {
        if lower.contains(needle) && !out.iter().any(|t| t == tag) {
            out.push(tag.to_string());
        }
    }
    out
}

/// One entry per folder that holds `.vdb` files.
pub fn index(root: &Path) -> Result<Value, Value> {
    if !root.is_dir() {
        return Err(usage(&format!("no volume library at `{}`; pass --library <dir> or set KINEMA_VFX_LIBRARY", root.display())));
    }
    let mut by_dir: BTreeMap<PathBuf, Vec<(String, u64)>> = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vdb")) {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                by_dir.entry(d.clone()).or_default().push((e.file_name().to_string_lossy().to_string(), size));
            }
        }
    }
    let mut sets = Vec::new();
    for (dir, mut files) in by_dir {
        files.sort();
        let rel = dir.strip_prefix(root).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
        let top = rel.split('/').next().unwrap_or(&rel).to_string();
        // Frame numbers: the last run of digits in each name.
        let nums: Vec<u64> = files.iter().filter_map(|(n, _)| last_number(n)).collect();
        // Padded names keep their width (####); names whose digit count varies are unpadded (<n>).
        let widths: std::collections::BTreeSet<usize> = files.iter().map(|(n, _)| digit_run(n)).collect();
        let pattern = files.first().map(|(n, _)| if widths.len() > 1 { unpadded_pattern(n) } else { frame_pattern(n) }).unwrap_or_default();
        let record = [root.join(format!("{top}.source.json")), dir.join("source.json"), root.join(&top).join("source.json")]
            .into_iter()
            .find_map(|p| fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()));
        let mut tags = tags_of(&rel);
        if let Some(Value::Array(extra)) = record.as_ref().and_then(|r| r.get("tags")) {
            for t in extra.iter().filter_map(Value::as_str) {
                if !tags.iter().any(|x| x == t) {
                    tags.push(t.to_string());
                }
            }
        }
        sets.push(json!({
            "name": top,
            "dir": rel,
            "frames": files.len(),
            "first": nums.iter().min(),
            "last": nums.iter().max(),
            "pattern": pattern,
            "bytes": files.iter().map(|f| f.1).sum::<u64>(),
            "licence": record.as_ref().and_then(|r| r.get("spdx").cloned()),
            "title": record.as_ref().and_then(|r| r.get("title").cloned()),
            "source": record.as_ref().and_then(|r| r.get("source_url").or_else(|| r.get("page")).cloned()),
            "tags": tags,
        }));
    }
    let unlicensed: Vec<Value> = sets.iter().filter(|s| s["licence"].is_null()).map(|s| s["dir"].clone()).collect();
    Ok(json!({ "ok": true, "root": root.display().to_string(), "sets": sets, "unlicensed": unlicensed }))
}

fn last_number(name: &str) -> Option<u64> {
    let stem = name.rsplit_once('.').map(|x| x.0).unwrap_or(name);
    let digits: String = stem.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

fn digit_run(name: &str) -> usize {
    let stem = name.rsplit_once('.').map(|x| x.0).unwrap_or(name);
    stem.chars().rev().take_while(|c| c.is_ascii_digit()).count()
}

fn unpadded_pattern(name: &str) -> String {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let n = digit_run(name);
    format!("{}<n>.{ext}", &stem[..stem.len() - n])
}

fn frame_pattern(name: &str) -> String {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let n = stem.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    format!("{}{}.{ext}", &stem[..stem.len() - n], "#".repeat(n))
}

fn library_cmd(argv: &[String], pos: &[String]) -> R {
    let root = library_root(argv);
    let mut idx = index(&root)?;
    if pos.get(2).map(String::as_str) == Some("search") {
        let words: Vec<String> = pos.get(3..).unwrap_or(&[]).iter().map(|w| w.to_lowercase()).collect();
        let keep: Vec<Value> = idx["sets"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| {
                let hay = format!("{} {}", s["dir"].as_str().unwrap_or(""), s["tags"]).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect();
        idx["sets"] = json!(keep);
        idx["query"] = json!(words);
    }
    Ok(idx)
}

/// Fraction of the frame that the effect covers: opaque pixels when the frame has alpha, else
/// pixels clearly brighter than the frame's border (the background).
pub fn coverage(img: &kinema_media::Image) -> f64 {
    let px = img.rgba.as_chunks::<4>().0.iter();
    let n = (img.width as usize * img.height as usize).max(1);
    let has_alpha = img.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 250);
    if has_alpha {
        return px.filter(|p| p[3] > 12).count() as f64 / n as f64;
    }
    let lum = |p: &[u8]| 0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
    let (w, h) = (img.width as usize, img.height as usize);
    let mut border = Vec::new();
    for x in 0..w {
        border.push(lum(&img.rgba[x * 4..x * 4 + 4]));
        let i = ((h - 1) * w + x) * 4;
        border.push(lum(&img.rgba[i..i + 4]));
    }
    border.sort_by(f64::total_cmp);
    let bg = border.get(border.len() / 2).copied().unwrap_or(0.0);
    let thr = (bg + 20.0).max(28.0);
    px.filter(|p| lum(&p[..]) > thr).count() as f64 / n as f64
}

/// The expansion verdict from per-frame coverage.
pub fn expansion(cov: &[f64], fps: f64) -> Value {
    let radius: Vec<f64> = cov.iter().map(|c| (c / std::f64::consts::PI).sqrt()).collect();
    let peak = radius.iter().cloned().fold(0.0, f64::max);
    if peak <= 0.0 {
        return json!({ "ok": true, "note": "no effect found in the frames", "radius": radius });
    }
    let onset = radius.iter().position(|r| *r > peak * 0.02).unwrap_or(0);
    let peak_at = radius.iter().position(|r| *r >= peak).unwrap_or(0);
    let reach = radius.iter().position(|r| *r >= peak * EXPANSION_SHARE).unwrap_or(peak_at);
    let secs = (reach.saturating_sub(onset)) as f64 / fps;
    let ok = secs <= EXPANSION_MAX_S + 1e-9;
    let mut out = json!({
        "ok": ok,
        "onset_frame": onset,
        "peak_frame": peak_at,
        "reach_70_frame": reach,
        "seconds_to_70": (secs * 1000.0).round() / 1000.0,
        "limit_s": EXPANSION_MAX_S,
        "status": "threshold to calibrate on real reference",
        "radius": radius.iter().map(|r| (r * 10000.0).round() / 10000.0).collect::<Vec<_>>(),
    });
    if !ok {
        out["finding"] = json!({ "code": "VFX-EXPANSION", "severity": "warning",
            "message": format!("the effect needs {secs:.2} s after onset to reach 70% of its size; a real blast does it within about {EXPANSION_MAX_S} s"),
            "hint": "more energy, not a retime: hotter source, more fuel speed, a bigger source, faster solver time scale at the start (E7)" });
    }
    out
}

fn check_cmd(argv: &[String], pos: &[String]) -> R {
    let dir = PathBuf::from(pos.get(2).ok_or_else(|| usage("kin vfx check <frames-dir> --fps <n>"))?);
    let fps: f64 = get(argv, "--fps").ok_or_else(|| usage("kin vfx check needs --fps"))?.parse().map_err(|_| usage("--fps takes a number"))?;
    let frames = super::qc::list_frames(&dir)?;
    let mut cov = Vec::with_capacity(frames.len());
    for (_, p) in &frames {
        let bytes = fs::read(p).map_err(|e| io_err(p, &e))?;
        let img = kinema_media::image::decode_image(&bytes).map_err(|e| json!({ "ok": false, "error": { "code": e.code, "message": e.message, "hint": e.hint, "fix_op": null, "doc": "" } }))?;
        cov.push(coverage(&img));
    }
    let mut out = expansion(&cov, fps);
    out["frames"] = json!(frames.len());
    out["code"] = json!("VFX-EXPANSION");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_blast_passes_and_a_floaty_one_warns() {
        // 24 fps: fast reaches full size in 4 frames; floaty grows linearly over 40.
        let fast: Vec<f64> = (0..48).map(|f| if f < 2 { 0.0 } else { (0.3 * ((f - 2) as f64 / 4.0).min(1.0)).powi(2) * std::f64::consts::PI }).collect();
        assert_eq!(expansion(&fast, 24.0)["ok"], json!(true));
        let slow: Vec<f64> = (0..48).map(|f| (0.3 * (f as f64 / 40.0).min(1.0)).powi(2) * std::f64::consts::PI).collect();
        let v = expansion(&slow, 24.0);
        assert_eq!(v["ok"], json!(false), "{v}");
        assert_eq!(v["finding"]["code"], json!("VFX-EXPANSION"));
    }

    #[test]
    fn coverage_reads_alpha_or_brightness() {
        let mut rgba = vec![0u8; 10 * 10 * 4];
        for i in 0..25 {
            rgba[i * 4 + 3] = 255;
        }
        let img = kinema_media::Image { width: 10, height: 10, rgba };
        assert!((coverage(&img) - 0.25).abs() < 1e-9);
        let mut rgba = [10u8, 10, 10, 255].repeat(100);
        for i in 40..60 {
            rgba[i * 4..i * 4 + 3].copy_from_slice(&[250, 200, 120]);
        }
        let img = kinema_media::Image { width: 10, height: 10, rgba };
        assert!((coverage(&img) - 0.2).abs() < 1e-9);
    }

    #[test]
    fn sets_are_indexed_by_folder_with_licence_and_tags() {
        let root = std::env::temp_dir().join(format!("kin-vfx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("GroundExplosion/vdb")).unwrap();
        for f in 3..8 {
            fs::write(root.join(format!("GroundExplosion/vdb/GroundExplosion_{f:04}.vdb")), b"VDB").unwrap();
        }
        fs::write(root.join("GroundExplosion.source.json"), r#"{"spdx":"CC0-1.0","title":"Ground Explosion","tags":["embergen"]}"#).unwrap();
        let idx = index(&root).unwrap();
        let s = &idx["sets"][0];
        assert_eq!(s["frames"], json!(5));
        assert_eq!(s["first"], json!(3));
        assert_eq!(s["last"], json!(7));
        assert_eq!(s["pattern"], json!("GroundExplosion_####.vdb"));
        assert_eq!(s["licence"], json!("CC0-1.0"));
        let tags: Vec<&str> = s["tags"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        assert!(tags.contains(&"explosion") && tags.contains(&"ground") && tags.contains(&"embergen"), "{tags:?}");
        let _ = fs::remove_dir_all(&root);
    }
}
