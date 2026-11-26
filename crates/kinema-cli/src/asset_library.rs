//! `kin asset library`: an index over a shared asset library folder (UPGRADE-PLAN C6).
//!
//! - `kin asset library index [--library <dir>] [--thumbs]` walks the folder, reads each file's
//!   licence record, measures it (image size; model triangles, largest texture and extent; audio
//!   length), assigns tags and a tier, and writes `library.json` at the library root. `--thumbs`
//!   writes 256 px previews to `.thumbs/` (images here; models through `kc turntable`, the lineup
//!   studio, when Bun is available).
//! - `kin asset library search [words...] [--kind k] [--tier t] [--library <dir>]` searches it.
//! - `kin asset library tier <file> <hero|mid|background> [--library <dir>]` records a tier in the
//!   file's own record (`<file>.source.json`), which wins over the measured one.
//!
//! Licence records, nearest first: `<file>.source.json`, then `source.json` or
//! `kinema-source.json` in the file's folder or any parent up to the root (what `kin asset pull` and
//! hand downloads leave). The licence key is `spdx`, `licence` or `license`. Files without a record
//! are indexed as `missing` and listed under `problems`: nothing is guessed.
//!
//! The library defaults to `assets/library` under the working directory, or `KINEMA_LIBRARY`.
//! Big downloads live on the server (the PC is short of disk); the same command indexes them there.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::{get, io_err, usage, R};

pub const INDEX_FILE: &str = "library.json";
pub const SCHEMA: &str = "kinema.library/1";
const THUMB_PX: u32 = 256;
/// Images larger than this are not decoded for a thumbnail (a 21600 px map is about 1 GB of RGBA).
const THUMB_MAX_SIDE: u32 = 8192;

fn library_dir(argv: &[String]) -> PathBuf {
    get(argv, "--library")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("KINEMA_LIBRARY").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("assets/library"))
}

pub fn cmd(argv: &[String], pos: &[String]) -> R {
    let lib = library_dir(argv);
    match pos.get(2).map(String::as_str).unwrap_or("") {
        "index" => index_cmd(&lib, argv),
        "search" | "find" => search_cmd(&lib, argv, pos.get(3..).unwrap_or(&[])),
        "tier" => tier_cmd(&lib, pos),
        other => Err(usage(&format!(
            "kin asset library is index, search or tier, not `{other}`; try `kin asset library index --library assets/library`"
        ))),
    }
}

/// What kind of library file a path is, or None for files the index skips (records, docs, code).
pub fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "glb" | "gltf" | "obj" | "fbx" | "blend" | "usd" | "usdz" | "usdc" | "ply" | "stl" => "model",
        "hdr" | "exr" => "hdri",
        "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "bmp" | "tga" | "ktx2" => "image",
        "wav" | "flac" | "ogg" | "mp3" | "aif" | "aiff" => "audio",
        "mp4" | "mov" | "mkv" | "webm" => "video",
        "vdb" => "volume",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        "cube" => "lut",
        "bvh" => "motion",
        _ => return None,
    })
}

/// The licence record that applies to `file`: its own sidecar, else the nearest folder record.
fn record_for(root: &Path, file: &Path) -> Option<(PathBuf, Value)> {
    let own = PathBuf::from(format!("{}.source.json", file.display()));
    if let Some(v) = read_json(&own) {
        return Some((own, v));
    }
    // `name.source.json` beside `name.jpg` (hand downloads name the record after the stem).
    let stem = file.with_extension("source.json");
    if let Some(v) = read_json(&stem) {
        return Some((stem, v));
    }
    let mut dir = file.parent();
    while let Some(d) = dir {
        for name in ["source.json", "kinema-source.json"] {
            let p = d.join(name);
            if let Some(v) = read_json(&p) {
                return Some((p, v));
            }
        }
        // A record named after the folder, beside it (`GroundExplosion.source.json` next to
        // `GroundExplosion/`), as volume sets and downloaded packs are filed.
        if d != root {
            if let (Some(parent), Some(name)) = (d.parent(), d.file_name()) {
                let p = parent.join(format!("{}.source.json", name.to_string_lossy()));
                if let Some(v) = read_json(&p) {
                    return Some((p, v));
                }
            }
        }
        if d == root {
            break;
        }
        dir = d.parent();
    }
    None
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
}

fn first_str(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| match v.get(*k) {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(Value::Array(a)) => {
            let parts: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
            (!parts.is_empty()).then(|| parts.join(", "))
        }
        _ => None,
    })
}

/// ok, unknown, missing or personal (non-commercial: private scenes only, never a release).
fn licence_status(spdx: Option<&str>) -> &'static str {
    match spdx {
        None => "missing",
        Some(s) => match super::licence_flags(s) {
            Some((_, true, _, _)) => "ok",
            Some((_, false, _, _)) if s.trim().eq_ignore_ascii_case("unknown") => "unknown",
            Some(_) => "personal",
            None => "unknown",
        },
    }
}

/// Lower-case words from the record's tags, the folders under the root and the file name.
fn tags_for(root: &Path, file: &Path, record: Option<&Value>) -> Vec<String> {
    let mut tags = BTreeSet::new();
    let mut add = |s: &str| {
        for w in s.split(|c: char| !c.is_alphanumeric()) {
            let w = w.to_lowercase();
            if w.len() >= 2 && !w.chars().all(|c| c.is_ascii_digit()) {
                tags.insert(w);
            }
        }
    };
    if let Some(r) = record {
        if let Some(Value::Array(a)) = r.get("tags") {
            for t in a.iter().filter_map(Value::as_str) {
                add(t);
            }
        }
        if let Some(t) = first_str(r, &["title", "what", "name"]) {
            add(&t);
        }
    }
    if let Ok(rel) = file.strip_prefix(root) {
        for c in rel.parent().into_iter().flat_map(Path::components) {
            add(&c.as_os_str().to_string_lossy());
        }
    }
    if let Some(stem) = file.file_stem() {
        add(&stem.to_string_lossy());
    }
    tags.into_iter().collect()
}

/// Tier from measurements: the cheapest tier whose budget the file fits.
fn measured_tier(tris: Option<u64>, tex: u32) -> &'static str {
    for tier in ["background", "mid"] {
        let (max_tris, max_tex) = super::asset_check::tier_budget(tier);
        if tris.is_none_or(|t| t <= max_tris) && tex <= max_tex {
            return tier;
        }
    }
    "hero"
}

/// Measure one file. Returns the fields to merge into its index entry.
fn measure(path: &Path, kind: &str) -> Map<String, Value> {
    let mut m = Map::new();
    match kind {
        "model" => {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext == "glb" || ext == "gltf" {
                if let Ok(bytes) = fs::read(path) {
                    match super::asset_check::read_gltf(&bytes) {
                        Ok((doc, bin)) => {
                            let tris = super::asset_check::triangle_count(&doc);
                            let tex = super::asset_check::largest_texture(&doc, bin.as_deref());
                            m.insert("triangles".into(), json!(tris));
                            m.insert("texture_px".into(), json!(tex));
                            let extent = super::asset_check::check_gltf(&doc, bin.as_deref())
                                .into_iter()
                                .find(|f| f["code"] == "ASSET-SIZE")
                                .and_then(|f| f["extent"].as_f64());
                            if let Some(e) = extent.filter(|e| e.is_finite()) {
                                m.insert("extent".into(), json!((e * 1000.0).round() / 1000.0));
                            }
                        }
                        Err(e) => {
                            m.insert("unreadable".into(), json!(e));
                        }
                    }
                }
            }
        }
        "image" | "hdri" => {
            if let Some((w, h, fmt)) = read_head(path, 1 << 20).and_then(|b| image_dims(&b)) {
                m.insert("width".into(), json!(w));
                m.insert("height".into(), json!(h));
                m.insert("format".into(), json!(fmt));
            }
        }
        "audio" => {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext == "wav" {
                if let Some(w) = fs::read(path).ok().and_then(|b| kinema_audio::parse_wav(&b).ok()) {
                    m.insert("seconds".into(), json!((w.duration() * 1000.0).round() / 1000.0));
                    m.insert("channels".into(), json!(w.channels));
                    m.insert("sample_rate".into(), json!(w.sample_rate));
                }
            }
        }
        _ => {}
    }
    m
}

/// Size from the header: PNG, JPEG and BMP through kinema-media (no decode limit), Radiance HDR
/// from its resolution line, OpenEXR from its `dataWindow` attribute.
pub fn image_dims(bytes: &[u8]) -> Option<(u32, u32, &'static str)> {
    if let Ok(v) = kinema_media::image::image_size(bytes) {
        return Some(v);
    }
    if bytes.starts_with(b"#?") {
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        for line in text.lines() {
            let p: Vec<&str> = line.split_whitespace().collect();
            if p.len() == 4 && p[0].ends_with('Y') && p[2].ends_with('X') {
                if let (Ok(h), Ok(w)) = (p[1].parse(), p[3].parse()) {
                    return Some((w, h, "hdr"));
                }
            }
        }
        return None;
    }
    if bytes.starts_with(&[0x76, 0x2f, 0x31, 0x01]) {
        let key = b"dataWindow box2i ";
        let at = bytes.windows(key.len()).position(|w| w == key)? + key.len() + 4;
        let int = |o: usize| -> Option<i32> { Some(i32::from_le_bytes(bytes.get(at + o..at + o + 4)?.try_into().ok()?)) };
        let (x0, y0, x1, y1) = (int(0)?, int(4)?, int(8)?, int(12)?);
        return Some(((x1 - x0 + 1).max(0) as u32, (y1 - y0 + 1).max(0) as u32, "exr"));
    }
    None
}

fn read_head(path: &Path, n: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; n];
    let got = f.read(&mut buf).ok()?;
    buf.truncate(got);
    // Some JPEG encoders put the frame header after large metadata; read the whole file then.
    if image_dims(&buf).is_none() {
        return fs::read(path).ok();
    }
    Some(buf)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Build the index for `root`. Pure apart from reading files; `index_cmd` writes it.
pub fn build_index(root: &Path) -> Result<Value, Value> {
    if !root.is_dir() {
        return Err(usage(&format!("no library folder at `{}`; pass --library <dir>", root.display())));
    }
    let mut files = Vec::new();
    walk(root, &mut files);
    let mut items = Vec::new();
    let mut problems = Vec::new();
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_tier: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_licence: BTreeMap<String, usize> = BTreeMap::new();
    for file in files {
        let Some(kind) = kind_of(&file) else { continue };
        let rel = file.strip_prefix(root).unwrap_or(&file).to_string_lossy().replace('\\', "/");
        let record = record_for(root, &file);
        let rec_val = record.as_ref().map(|r| &r.1);
        let spdx = rec_val.and_then(|r| first_str(r, &["spdx", "licence", "license"]));
        let status = licence_status(spdx.as_deref());
        let mut entry = measure(&file, kind);
        let tex = entry.get("texture_px").and_then(Value::as_u64).unwrap_or(0).max(
            entry.get("width").and_then(Value::as_u64).unwrap_or(0).max(entry.get("height").and_then(Value::as_u64).unwrap_or(0)),
        ) as u32;
        let tris = entry.get("triangles").and_then(Value::as_u64);
        let recorded_tier = rec_val
            .and_then(|r| r.get("tier"))
            .and_then(Value::as_str)
            .filter(|t| kinema_doc::model::ASSET_TIERS.contains(t))
            .map(str::to_string);
        let (tier, tier_source) = match (&recorded_tier, kind) {
            (Some(t), _) => (Some(t.clone()), "recorded"),
            (None, "model") if !entry.contains_key("unreadable") => (Some(measured_tier(tris, tex).to_string()), "measured"),
            (None, "image" | "hdri") if tex > 0 => (Some(measured_tier(None, tex).to_string()), "measured"),
            _ => (None, "none"),
        };
        let bytes = fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        entry.insert("path".into(), json!(rel));
        entry.insert("kind".into(), json!(kind));
        entry.insert("bytes".into(), json!(bytes));
        entry.insert("licence".into(), json!({
            "spdx": spdx,
            "status": status,
            "author": rec_val.and_then(|r| first_str(r, &["author", "authors", "credit"])),
            "source_url": rec_val.and_then(|r| first_str(r, &["source_url", "source", "page", "url"])),
            "record": record.as_ref().map(|r| r.0.strip_prefix(root).unwrap_or(&r.0).to_string_lossy().replace('\\', "/")),
        }));
        entry.insert("tier".into(), json!(tier));
        entry.insert("tier_source".into(), json!(tier_source));
        entry.insert("tags".into(), json!(tags_for(root, &file, rec_val)));
        if status != "ok" {
            problems.push(json!({ "path": rel, "problem": match status {
                "missing" => "no licence record: add <file>.source.json with spdx, author and source_url",
                "unknown" => "licence is unknown or not one this build can describe",
                _ => "non-commercial licence: personal scenes only, never a release",
            }}));
        }
        if entry.contains_key("unreadable") {
            problems.push(json!({ "path": rel, "problem": "the model could not be read" }));
        }
        *by_kind.entry(kind.to_string()).or_default() += 1;
        if let Some(t) = &tier {
            *by_tier.entry(t.clone()).or_default() += 1;
        }
        *by_licence.entry(status.to_string()).or_default() += 1;
        items.push(Value::Object(entry));
    }
    Ok(json!({
        "schema": SCHEMA,
        "root": root.display().to_string(),
        "generated_at": super::now(),
        "items": items,
        "summary": { "files": items.len(), "kinds": by_kind, "tiers": by_tier, "licences": by_licence },
        "problems": problems,
    }))
}

fn index_cmd(root: &Path, argv: &[String]) -> R {
    let mut index = build_index(root)?;
    if super::has(argv, "--thumbs") {
        let report = thumbnails(root, &mut index);
        index["thumbnails"] = report;
    }
    let path = root.join(INDEX_FILE);
    fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&index).unwrap_or_default()))
        .map_err(|e| io_err(&path, &e))?;
    Ok(json!({
        "ok": true,
        "index": path.display().to_string(),
        "summary": index["summary"],
        "problems": index["problems"],
        "thumbnails": index.get("thumbnails").cloned().unwrap_or(Value::Null),
    }))
}

/// A stable thumbnail name for a library path.
fn thumb_name(rel: &str) -> String {
    let h = blake3::hash(rel.as_bytes()).to_hex();
    format!("{}.png", &h[..16])
}

/// Box-filter `img` down so its longer side is `px`, as RGBA.
pub fn downscale(img: &kinema_media::Image, px: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (img.width.max(1), img.height.max(1));
    let s = (f64::from(px) / f64::from(w.max(h))).min(1.0);
    let tw = ((f64::from(w) * s).round() as u32).max(1);
    let th = ((f64::from(h) * s).round() as u32).max(1);
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for ty in 0..th {
        let y0 = (u64::from(ty) * u64::from(h) / u64::from(th)) as u32;
        let y1 = ((u64::from(ty + 1) * u64::from(h) / u64::from(th)) as u32).max(y0 + 1);
        for tx in 0..tw {
            let x0 = (u64::from(tx) * u64::from(w) / u64::from(tw)) as u32;
            let x1 = ((u64::from(tx + 1) * u64::from(w) / u64::from(tw)) as u32).max(x0 + 1);
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    let i = ((y * w + x) * 4) as usize;
                    for (a, v) in acc.iter_mut().zip(&img.rgba[i..i + 4]) {
                        *a += u64::from(*v);
                    }
                    n += 1;
                }
            }
            let o = ((ty * tw + tx) * 4) as usize;
            for (dst, sum) in out[o..o + 4].iter_mut().zip(acc) {
                *dst = (sum / n.max(1)) as u8;
            }
        }
    }
    (tw, th, out)
}

fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    fs::write(path, bytes).map_err(|e| e.to_string())
}

/// Write previews for images (here) and models (kc turntable, the neutral studio of the lineup).
fn thumbnails(root: &Path, index: &mut Value) -> Value {
    let dir = root.join(".thumbs");
    let _ = fs::create_dir_all(&dir);
    let (mut made, mut skipped, mut failed) = (0usize, 0usize, Vec::new());
    let bun = super::compose::locate_bun(std::env::var_os("KINEMA_BUN"), std::env::var_os("PATH")).ok();
    let kc = super::compose::locate_kc().ok();
    let Some(items) = index["items"].as_array_mut() else { return Value::Null };
    for item in items.iter_mut() {
        let rel = item["path"].as_str().unwrap_or("").to_string();
        let kind = item["kind"].as_str().unwrap_or("").to_string();
        let name = thumb_name(&rel);
        let out = dir.join(&name);
        if out.exists() {
            item["thumbnail"] = json!(format!(".thumbs/{name}"));
            continue;
        }
        let src = root.join(&rel);
        let result: Result<bool, String> = match kind.as_str() {
            "image" => {
                let side = item["width"].as_u64().unwrap_or(0).max(item["height"].as_u64().unwrap_or(0)) as u32;
                if side == 0 || side > THUMB_MAX_SIDE {
                    Ok(false)
                } else {
                    fs::read(&src)
                        .map_err(|e| e.to_string())
                        .and_then(|b| kinema_media::image::decode_image(&b).map_err(|e| e.message))
                        .and_then(|img| {
                            let (w, h, px) = downscale(&img, THUMB_PX);
                            write_png(&out, w, h, &px).map(|_| true)
                        })
                }
            }
            "model" if src.extension().is_some_and(|e| e == "glb" || e == "gltf") => match (&bun, &kc) {
                (Some(bun), Some(kc)) => turntable_thumb(bun, kc, &src, &out),
                _ => Ok(false),
            },
            _ => Ok(false),
        };
        match result {
            Ok(true) => {
                made += 1;
                item["thumbnail"] = json!(format!(".thumbs/{name}"));
            }
            Ok(false) => skipped += 1,
            Err(e) => failed.push(json!({ "path": rel, "error": e })),
        }
    }
    json!({ "made": made, "skipped": skipped, "failed": failed,
        "note": "images over 8192 px and kinds without a preview are skipped; models need Bun and kc (turntable)" })
}

fn turntable_thumb(bun: &Path, kc: &Path, model: &Path, out: &Path) -> Result<bool, String> {
    let tmp = std::env::temp_dir().join(format!("kin-thumb-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let status = std::process::Command::new(bun)
        .arg(kc)
        .args(["turntable"])
        .arg(model)
        .args(["--out"])
        .arg(&tmp)
        .args(["--frames", "1"])
        .output()
        .map_err(|e| e.to_string())?;
    if !status.status.success() {
        return Err(String::from_utf8_lossy(&status.stderr).lines().last().unwrap_or("kc turntable failed").to_string());
    }
    let mut pngs = Vec::new();
    walk(&tmp, &mut pngs);
    let first = pngs.into_iter().find(|p| p.extension().is_some_and(|e| e == "png")).ok_or("kc turntable wrote no frame")?;
    let img = kinema_media::image::decode_image(&fs::read(&first).map_err(|e| e.to_string())?).map_err(|e| e.message)?;
    let (w, h, px) = downscale(&img, THUMB_PX);
    write_png(out, w, h, &px)?;
    let _ = fs::remove_dir_all(&tmp);
    Ok(true)
}

fn load_or_build(root: &Path) -> Result<Value, Value> {
    match read_json(&root.join(INDEX_FILE)) {
        Some(v) if v["schema"] == SCHEMA => Ok(v),
        _ => build_index(root),
    }
}

/// Items matching every word (in tags or path) and the kind and tier filters, best first.
pub fn search(index: &Value, words: &[String], kind: Option<&str>, tier: Option<&str>) -> Vec<Value> {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut hits: Vec<(usize, Value)> = Vec::new();
    for item in index["items"].as_array().cloned().unwrap_or_default() {
        if kind.is_some_and(|k| item["kind"] != k) || tier.is_some_and(|t| item["tier"] != t) {
            continue;
        }
        let tags: Vec<String> = item["tags"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let path = item["path"].as_str().unwrap_or("").to_lowercase();
        let mut score = 0usize;
        let mut all = true;
        for w in &words {
            if tags.iter().any(|t| t == w) {
                score += 3;
            } else if tags.iter().any(|t| t.contains(w.as_str())) || path.contains(w.as_str()) {
                score += 1;
            } else {
                all = false;
            }
        }
        if all {
            // A usable licence ranks above one that is not.
            if item["licence"]["status"] == "ok" {
                score += 1;
            }
            hits.push((score, item));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1["path"].as_str().cmp(&b.1["path"].as_str())));
    hits.into_iter().map(|h| h.1).collect()
}

fn search_cmd(root: &Path, argv: &[String], words: &[String]) -> R {
    let index = load_or_build(root)?;
    let hits = search(&index, words, get(argv, "--kind"), get(argv, "--tier"));
    Ok(json!({ "ok": true, "library": root.display().to_string(), "query": words, "count": hits.len(), "items": hits.into_iter().take(50).collect::<Vec<_>>() }))
}

fn tier_cmd(root: &Path, pos: &[String]) -> R {
    let (Some(rel), Some(tier)) = (pos.get(3), pos.get(4)) else {
        return Err(usage("kin asset library tier <file> <hero|mid|background>"));
    };
    if !kinema_doc::model::ASSET_TIERS.contains(&tier.as_str()) {
        return Err(usage("the tier is hero, mid or background"));
    }
    let file = root.join(rel);
    if !file.is_file() {
        return Err(usage(&format!("no file `{rel}` in the library at `{}`", root.display())));
    }
    let own = PathBuf::from(format!("{}.source.json", file.display()));
    // Start from the record that applies now, so the licence travels into the file's own record.
    let mut rec = read_json(&own).or_else(|| record_for(root, &file).map(|r| r.1)).unwrap_or_else(|| json!({}));
    rec["tier"] = json!(tier);
    fs::write(&own, format!("{}\n", serde_json::to_string_pretty(&rec).unwrap_or_default())).map_err(|e| io_err(&own, &e))?;
    Ok(json!({ "ok": true, "file": rel, "tier": tier, "record": own.display().to_string(),
        "next": "re-run kin asset library index to refresh library.json" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kin-library-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(path: &Path, w: u32, h: u32) {
        write_png(path, w, h, &vec![200u8; (w * h * 4) as usize]).unwrap();
    }

    #[test]
    fn records_tags_tiers_and_problems_are_indexed() {
        let root = temp("index");
        fs::create_dir_all(root.join("textures/rock")).unwrap();
        fs::create_dir_all(root.join("loose")).unwrap();
        png(&root.join("textures/rock/granite_wall.png"), 64, 32);
        fs::write(root.join("textures/source.json"), r#"{ "spdx": "CC0-1.0", "author": "Poly Haven", "tags": ["stone"] }"#).unwrap();
        png(&root.join("loose/mystery.png"), 16, 16);
        fs::write(root.join("loose/notes.md"), "not indexed").unwrap();
        fs::create_dir_all(root.join("vdb/Blast/frames")).unwrap();
        fs::write(root.join("vdb/Blast/frames/blast_0001.vdb"), b"VDB").unwrap();
        fs::write(root.join("vdb/Blast.source.json"), r#"{ "spdx": "CC0-1.0" }"#).unwrap();
        let index = build_index(&root).unwrap();
        assert_eq!(index["summary"]["files"], json!(3), "{index}");
        let blast = index["items"].as_array().unwrap().iter().find(|i| i["kind"] == "volume").unwrap();
        assert_eq!(blast["licence"]["record"], json!("vdb/Blast.source.json"));
        let items = index["items"].as_array().unwrap();
        let granite = items.iter().find(|i| i["path"] == "textures/rock/granite_wall.png").unwrap();
        assert_eq!(granite["licence"]["status"], json!("ok"));
        assert_eq!(granite["licence"]["record"], json!("textures/source.json"));
        assert_eq!(granite["width"], json!(64));
        assert_eq!(granite["tier"], json!("background"));
        let tags: Vec<&str> = granite["tags"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        for t in ["stone", "textures", "rock", "granite", "wall"] {
            assert!(tags.contains(&t), "{tags:?}");
        }
        assert_eq!(index["problems"].as_array().unwrap().len(), 1);
        assert_eq!(index["problems"][0]["path"], json!("loose/mystery.png"));
        let hits = search(&index, &["granite".into()], Some("image"), None);
        assert_eq!(hits.len(), 1);
        assert!(search(&index, &["granite".into()], Some("model"), None).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_recorded_tier_wins_and_licence_status_is_strict() {
        let root = temp("tier");
        png(&root.join("big.png"), 32, 32);
        fs::write(root.join("big.png.source.json"), r#"{ "licence": "CC-BY-NC-4.0", "tier": "hero" }"#).unwrap();
        let index = build_index(&root).unwrap();
        let item = &index["items"][0];
        assert_eq!(item["tier"], json!("hero"));
        assert_eq!(item["tier_source"], json!("recorded"));
        assert_eq!(item["licence"]["status"], json!("personal"));
        assert_eq!(licence_status(Some("WTFPL")), "unknown");
        assert_eq!(licence_status(None), "missing");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hdr_exr_and_stem_records_are_read() {
        assert_eq!(image_dims(b"#?RADIANCE
FORMAT=32-bit_rle_rgbe

-Y 1024 +X 2048
"), Some((2048, 1024, "hdr")));
        let mut exr = vec![0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
        exr.extend_from_slice(b"dataWindow box2i ");
        exr.extend_from_slice(&16u32.to_le_bytes());
        for v in [0i32, 0, 4095, 2047] {
            exr.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(image_dims(&exr), Some((4096, 2048, "exr")));
        let root = temp("stem");
        png(&root.join("map.png"), 8, 8);
        fs::write(root.join("map.source.json"), r#"{ "spdx": "public-domain" }"#).unwrap();
        let index = build_index(&root).unwrap();
        assert_eq!(index["items"][0]["licence"]["status"], json!("ok"));
        assert_eq!(index["items"][0]["licence"]["record"], json!("map.source.json"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn downscale_keeps_aspect_and_averages() {
        let img = kinema_media::Image { width: 512, height: 256, rgba: [255u8, 0, 0, 255, 0, 0, 255, 255].repeat(512 * 256 / 2) };
        let (w, h, px) = downscale(&img, 256);
        assert_eq!((w, h), (256, 128));
        // Alternating red and blue columns average to purple.
        assert!((i32::from(px[0]) - 127).abs() <= 1 && (i32::from(px[2]) - 127).abs() <= 1, "{:?}", &px[..4]);
    }
}
