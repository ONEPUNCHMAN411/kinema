//! `kin assets verify`, `kin license` and the `kin credits --emit` files.
//!
//! Verify measures what a file shows without judgement: its digest, whether it decodes,
//! pixel size against the comps that use it, alpha, flat or near-black frames, exact and
//! near duplicates, the licence record and whether anything uses it. Burned-in text,
//! watermarks and NSFW content need recognisers this build does not have. They are named
//! in `not_measured` and never estimated.

use super::*;
use kinema_checks::Defect;
use kinema_doc::{Asset, Licence, Op};
use kinema_media::image::decode_image;
use kinema_media::video::VideoReader;
use kinema_media::Image;

/// Named by the asset spec and absent from this build.
pub(crate) const NOT_MEASURED: [&str; 5] = [
    "burned-in text (no OCR in this build)",
    "watermarks",
    "NSFW content",
    "licence URL resolution (no network in this build)",
    "fit between an asset and the scene it sits in",
];

/// The SPDX ids `kin license` and `kin asset add` accept. They must agree with
/// `licence_flags` in main.rs; a test checks that every id here is described there.
pub(crate) const ACCEPTED_SPDX: [&str; 15] = [
    "CC0-1.0",
    "public-domain",
    "CC-BY-4.0",
    "CC-BY-3.0",
    "CC-BY-SA-4.0",
    "CC-BY-SA-3.0",
    "CC-BY-NC-4.0",
    "CC-BY-NC-3.0",
    "CC-BY-ND-4.0",
    "MIT",
    "Apache-2.0",
    "BSD-3-Clause",
    "OFL-1.1",
    "OFL-1.0",
    "unknown",
];

/// Hamming distance under which two difference hashes count as near duplicates.
const NEAR_BITS: u32 = 5;

/// Where a finding is anchored: the first comp and layer that use the asset, if any.
type At = (String, Option<String>);

#[derive(Clone, Copy)]
struct Limits {
    min_width: Option<u32>,
    min_height: Option<u32>,
    need_alpha: bool,
    max_duration: Option<f64>,
}

/// One place an asset is drawn, or used as a matte.
struct Use {
    comp: String,
    layer: String,
    size: [u32; 2],
    matte: bool,
}

/// What `measure` needs to know about one asset.
struct Ctx<'a> {
    asset: &'a Asset,
    path: &'a Path,
    uses: &'a [Use],
    needs_alpha: bool,
    limits: Limits,
    at: &'a At,
}

/// An asset that was read, kept for the duplicate pass.
struct Seen {
    id: String,
    digest: String,
    hash: Option<u64>,
    at: At,
    used: bool,
}

/// Facts read from decoded RGBA. Luma is Rec.709 on sRGB code values; transparent pixels
/// are left out of the picture statistics because they show nothing.
struct Pixels {
    total: u64,
    transparent: u64,
    opaque: u64,
    measured: u64,
    lum_mean: f64,
    lum_range: f64,
}

fn finding(
    at: &At,
    code: &'static str,
    severity: &'static str,
    evidence: Value,
    hint: &str,
    fix_op: Option<Value>,
) -> Defect {
    Defect {
        code,
        severity,
        comp: at.0.clone(),
        layer: at.1.clone(),
        frame: None,
        evidence,
        hint: hint.to_string(),
        fix_op,
    }
}

fn remove_op(id: &str, reason: &str) -> Value {
    json!({"op": "remove-asset", "asset": id, "reason": reason})
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn unknown_asset(id: &str) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": "unknown-asset",
            "message": format!("no asset `{id}` in this document"),
            "hint": "asset ids are the keys of `assets` in doc.json; `kin asset add` records one",
            "fix_op": null,
            "doc": "docs/PLAN.md#assets",
            "offered": id,
        }
    })
}

fn unknown_spdx(spdx: &str) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": "unknown-licence",
            "message": format!("`{spdx}` is not a licence this build can describe"),
            "hint": format!("accepted ids: {}", ACCEPTED_SPDX.join(", ")),
            "fix_op": null,
            "doc": "docs/PLAN.md#assets",
            "offered": spdx,
            "accepted": ACCEPTED_SPDX,
        }
    })
}

fn parse_flag<T: std::str::FromStr>(argv: &[String], name: &str) -> Result<Option<T>, Value> {
    match get(argv, name) {
        None => Ok(None),
        Some(s) => s
            .parse::<T>()
            .map(Some)
            .map_err(|_| usage(&format!("{name} expects a number"))),
    }
}

/// Every place the document draws this asset, or uses it as a matte.
fn uses_of(doc: &Doc, id: &str) -> Vec<Use> {
    let mut out = Vec::new();
    for (cid, comp) in &doc.comps {
        for layer in &comp.layers {
            let as_matte = layer
                .mattes
                .as_ref()
                .map(|m| [m.alpha.as_deref(), m.luma.as_deref()].contains(&Some(id)))
                .unwrap_or(false);
            let as_source = layer.source.as_deref() == Some(id);
            if as_source || as_matte {
                out.push(Use {
                    comp: cid.clone(),
                    layer: layer.id.clone(),
                    size: comp.size,
                    matte: as_matte && !as_source,
                });
            }
        }
    }
    out
}

/// Rec.709 luma of one RGBA pixel, 0 to 1.
fn luma(px: &[u8]) -> f64 {
    (0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])) / 255.0
}

fn pixels(img: &Image) -> Pixels {
    let mut s = Pixels {
        total: 0,
        transparent: 0,
        opaque: 0,
        measured: 0,
        lum_mean: 0.0,
        lum_range: 0.0,
    };
    let (mut sum, mut lo, mut hi) = (0.0f64, f64::MAX, f64::MIN);
    for px in img.rgba.as_chunks::<4>().0 {
        s.total += 1;
        match px[3] {
            0 => s.transparent += 1,
            255 => s.opaque += 1,
            _ => {}
        }
        if px[3] > 0 {
            let l = luma(px);
            sum += l;
            lo = lo.min(l);
            hi = hi.max(l);
            s.measured += 1;
        }
    }
    if s.measured > 0 {
        s.lum_mean = sum / s.measured as f64;
        s.lum_range = hi - lo;
    }
    s
}

/// `blank` for one flat colour (luma spread of 3 levels or less), `near-black` or
/// `near-white` for a mean beyond 0.04 or 0.96. None for a normal picture.
fn picture_flag(p: &Pixels) -> Option<&'static str> {
    if p.measured == 0 {
        None
    } else if p.lum_range <= 3.0 / 255.0 {
        Some("blank")
    } else if p.lum_mean < 0.04 {
        Some("near-black")
    } else if p.lum_mean > 0.96 {
        Some("near-white")
    } else {
        None
    }
}

/// 64-bit difference hash: 9 by 8 area-averaged luma, one bit per cell that is brighter
/// than its right-hand neighbour. Alpha is ignored.
fn dhash(img: &Image) -> u64 {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut cells = [[0.0f64; 9]; 8];
    for (ty, row) in cells.iter_mut().enumerate() {
        let (y0, y1) = cell_span(ty, 8, h);
        for (tx, cell) in row.iter_mut().enumerate() {
            let (x0, x1) = cell_span(tx, 9, w);
            let (mut sum, mut n) = (0.0f64, 0u32);
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += luma(&img.rgba[(y * w + x) * 4..]);
                    n += 1;
                }
            }
            *cell = if n == 0 { 0.0 } else { sum / f64::from(n) };
        }
    }
    let mut bits = 0u64;
    for row in &cells {
        for pair in row.windows(2) {
            bits = (bits << 1) | u64::from(pair[0] > pair[1]);
        }
    }
    bits
}

/// The half-open pixel span of cell `i` out of `cells`, never empty.
fn cell_span(i: usize, cells: usize, len: usize) -> (usize, usize) {
    let start = i * len / cells;
    let end = ((i + 1) * len / cells).max(start + 1).min(len);
    (start, end)
}

/// Frames to sample from a clip: the first, the middle and one near the end.
fn sample_times(duration: f64) -> Vec<f64> {
    if duration > 0.0 {
        vec![0.0, duration * 0.5, duration * 0.99]
    } else {
        vec![0.0]
    }
}

fn picture_findings(at: &At, sampled: usize, flags: &[&str], out: &mut Vec<Defect>) {
    for (code, name) in [
        ("ASSET-BLANK", "blank"),
        ("ASSET-NEAR-BLACK", "near-black"),
        ("ASSET-NEAR-WHITE", "near-white"),
    ] {
        let n = flags.iter().filter(|&&f| f == name).count();
        if n > 0 {
            out.push(finding(
                at,
                code,
                "warn",
                json!({"flagged": n, "sampled": sampled}),
                "a sampled frame is one flat colour, or nearly all black or white: check it is the picture you meant",
                None,
            ));
        }
    }
}

fn alpha_findings(px: &Pixels, need: bool, at: &At, out: &mut Vec<Defect>) {
    let n = px.total as f64;
    if px.transparent == px.total {
        let severity = if need { "error" } else { "warn" };
        out.push(finding(
            at,
            "ASSET-ALPHA-EMPTY",
            severity,
            json!({"transparent_fraction": 1.0}),
            "every pixel is fully transparent, so nothing would show",
            None,
        ));
    } else if px.opaque == px.total {
        if need {
            out.push(finding(
                at,
                "ASSET-NO-ALPHA",
                "error",
                json!({"opaque_fraction": 1.0}),
                "a matte or cutout needs transparency and this file is fully opaque: export a PNG with alpha",
                None,
            ));
        }
    } else if need {
        let t = px.transparent as f64 / n;
        let o = px.opaque as f64 / n;
        if t < 0.001 || o < 0.001 {
            out.push(finding(
                at,
                "ASSET-ALPHA-TRIVIAL",
                "warn",
                json!({"transparent_fraction": r3(t), "opaque_fraction": r3(o), "floor": 0.001}),
                "transparency or opacity covers under 0.1% of the frame, so it cannot cut anything out cleanly",
                None,
            ));
        }
    }
}

/// Pixel size against the comps that draw it: minimum size, cover scale and aspect.
/// The layer's own scale is not applied, so the scale is the cover fit at 100 percent.
fn dimensions(cx: &Ctx, w: u32, h: u32, out: &mut Vec<Defect>) {
    let at = cx.at;
    if let Some(min) = cx.limits.min_width.filter(|&min| w < min) {
        out.push(finding(
            at,
            "ASSET-TOO-SMALL",
            "error",
            json!({"axis": "width", "have": w, "min": min}),
            "the asset is narrower than the required minimum: supply a larger source",
            None,
        ));
    }
    if let Some(min) = cx.limits.min_height.filter(|&min| h < min) {
        out.push(finding(
            at,
            "ASSET-TOO-SMALL",
            "error",
            json!({"axis": "height", "have": h, "min": min}),
            "the asset is shorter than the required minimum: supply a larger source",
            None,
        ));
    }
    let scale =
        |u: &Use| (f64::from(u.size[0]) / f64::from(w)).max(f64::from(u.size[1]) / f64::from(h));
    let worst = cx
        .uses
        .iter()
        .map(|u| (scale(u), u))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((s, u)) = worst.filter(|(s, _)| *s > 1.0 + 1e-9) {
        out.push(finding(
            at,
            "ASSET-UPSCALE",
            "warn",
            json!({"scale": r3(s), "asset_size": [w, h], "comp": u.comp, "comp_size": u.size, "layer_scale_applied": false}),
            "covering the comp enlarges this asset past its own pixels: supply a larger source, or accept the softness knowingly",
            None,
        ));
    }
    if let Some(u) = cx.uses.first() {
        let a = f64::from(w) / f64::from(h);
        let c = f64::from(u.size[0]) / f64::from(u.size[1]);
        let crop = 1.0 - a.min(c) / a.max(c);
        if crop > 0.01 {
            out.push(finding(
                at,
                "ASSET-ASPECT-CROP",
                "info",
                json!({"asset_aspect": r3(a), "comp_aspect": r3(c), "cropped_fraction": r3(crop), "comp": u.comp}),
                "a cover fit crops this share of the longer side: choose the crop on purpose",
                None,
            ));
        }
    }
}

/// Reads one asset's file and records what it shows. Returns the still's difference
/// hash (for videos, the middle frame) for the duplicate pass.
fn measure(
    cx: &Ctx,
    bytes: &[u8],
    digest: &str,
    out: &mut Vec<Defect>,
    row: &mut Value,
) -> Option<u64> {
    let asset = cx.asset;
    let at = cx.at;
    row["digest"] = json!(digest);
    row["digest_ok"] = json!(asset.digest == digest);
    if asset.digest.is_empty() {
        out.push(finding(
            at,
            "ASSET-DIGEST-ABSENT",
            "warn",
            json!({"actual": digest}),
            "the record has no digest, so a swapped file would go unnoticed: re-record it with kin asset add",
            None,
        ));
    } else if asset.digest != digest {
        out.push(finding(
            at,
            "ASSET-DIGEST-MISMATCH",
            "error",
            json!({"recorded": asset.digest, "actual": digest}),
            "the file changed since it was recorded: re-record it with kin asset add, which writes the new digest",
            None,
        ));
    }
    let mut hash = None;
    match asset.kind.as_str() {
        "image" => match decode_image(bytes) {
            Err(e) => out.push(finding(
                at,
                "ASSET-UNDECODABLE",
                "error",
                json!({"code": e.code, "message": e.message}),
                "this build decodes PNG, JPEG and BMP stills: re-export the still in one of those",
                None,
            )),
            Ok(img) => {
                let px = pixels(&img);
                row["width"] = json!(img.width);
                row["height"] = json!(img.height);
                row["has_alpha"] = json!(px.opaque < px.total);
                hash = Some(dhash(&img));
                let flags: Vec<&str> = picture_flag(&px).into_iter().collect();
                picture_findings(at, 1, &flags, out);
                alpha_findings(&px, cx.needs_alpha, at, out);
                dimensions(cx, img.width, img.height, out);
            }
        },
        "video" => {
            if cx.needs_alpha {
                out.push(finding(
                    at,
                    "ASSET-NO-ALPHA",
                    "error",
                    json!({"kind": "video"}),
                    "a video carries no alpha: use a PNG sequence or a still with transparency for a matte or cutout",
                    None,
                ));
            }
            match VideoReader::open(cx.path) {
                Err(e) => out.push(finding(
                    at,
                    "ASSET-UNMEASURED",
                    "info",
                    json!({"code": e.code, "message": e.message}),
                    "video frames are not measured here (video decode needs Media Foundation on Windows); the digest, licence and use checks still ran",
                    None,
                )),
                Ok(mut reader) => {
                    let info = reader.info().clone();
                    let fps = f64::from(info.fps.0) / f64::from(info.fps.1.max(1));
                    let duration = info.duration_s;
                    row["width"] = json!(info.width);
                    row["height"] = json!(info.height);
                    row["duration_s"] = json!(r3(duration));
                    row["fps"] = json!(r3(fps));
                    row["frames"] = json!((duration * fps).round() as u64);
                    let times = sample_times(duration);
                    let mid = times.len() / 2;
                    let mut flags: Vec<&str> = Vec::new();
                    let mut sampled = 0usize;
                    for (i, t) in times.iter().enumerate() {
                        match reader.frame_at(*t) {
                            Ok(img) => {
                                sampled += 1;
                                flags.extend(picture_flag(&pixels(&img)));
                                if i == mid {
                                    hash = Some(dhash(&img));
                                }
                            }
                            Err(e) => {
                                out.push(finding(
                                    at,
                                    "ASSET-UNMEASURED",
                                    "info",
                                    json!({"at_s": r3(*t), "code": e.code, "message": e.message}),
                                    "a frame could not be read, so the picture checks are partial",
                                    None,
                                ));
                                break;
                            }
                        }
                    }
                    picture_findings(at, sampled, &flags, out);
                    if let Some(max) = cx.limits.max_duration.filter(|&m| duration > m) {
                        out.push(finding(
                            at,
                            "ASSET-TOO-LONG",
                            "error",
                            json!({"duration_s": r3(duration), "max_s": max}),
                            "shorten the clip, or raise the limit",
                            None,
                        ));
                    }
                    dimensions(cx, info.width, info.height, out);
                }
            }
        }
        other => {
            row["note"] = json!(format!(
                "kind `{other}` has no picture measures here; audio is measured by kin audio info and kin audio hear"
            ));
        }
    }
    hash
}

/// `kin assets verify [<asset-id>...] [--min-width N] [--min-height N] [--need-alpha]
/// [--max-duration S]`. With no ids every asset is checked; duplicates are judged among
/// the assets that were checked.
pub(crate) fn verify(project: &Project, doc: &Doc, argv: &[String], ids: &[String]) -> R {
    let limits = Limits {
        min_width: parse_flag(argv, "--min-width")?,
        min_height: parse_flag(argv, "--min-height")?,
        need_alpha: has(argv, "--need-alpha"),
        max_duration: parse_flag(argv, "--max-duration")?,
    };
    let selected: Vec<String> = if ids.is_empty() {
        doc.assets.keys().cloned().collect()
    } else {
        for id in ids {
            if !doc.assets.contains_key(id) {
                return Err(unknown_asset(id));
            }
        }
        ids.to_vec()
    };

    let mut findings: Vec<Defect> = Vec::new();
    let mut rows: Vec<Value> = Vec::new();
    let mut seen: Vec<Seen> = Vec::new();
    for id in &selected {
        let Some(asset) = doc.assets.get(id) else {
            continue;
        };
        let uses = uses_of(doc, id);
        let at: At = match uses.first() {
            Some(u) => (u.comp.clone(), Some(u.layer.clone())),
            None => (String::new(), None),
        };
        let needs_alpha = limits.need_alpha || uses.iter().any(|u| u.matte);
        let mut out: Vec<Defect> = Vec::new();
        let mut row = json!({
            "id": id,
            "kind": asset.kind,
            "path": asset.path,
            "used_by": uses.iter().map(|u| json!({"comp": u.comp, "layer": u.layer, "matte": u.matte})).collect::<Vec<_>>(),
        });
        let path = video::asset_path(project, &asset.path);
        match fs::read(&path) {
            Err(e) => out.push(finding(
                &at,
                "ASSET-MISSING",
                "error",
                json!({"path": path.display().to_string(), "os_error": e.to_string()}),
                "the file is not at this path: restore it, or re-record it with kin asset add",
                None,
            )),
            Ok(bytes) => {
                let digest = deps::hash_bytes(&bytes);
                let cx = Ctx {
                    asset,
                    path: &path,
                    uses: &uses,
                    needs_alpha,
                    limits,
                    at: &at,
                };
                let hash = measure(&cx, &bytes, &digest, &mut out, &mut row);
                seen.push(Seen {
                    id: id.clone(),
                    digest,
                    hash,
                    at: at.clone(),
                    used: !uses.is_empty(),
                });
            }
        }
        if let Some(lic) = &asset.licence {
            licence_findings(asset, lic, &at, &mut out);
            row["licence_spdx"] = json!(lic.spdx);
        } else {
            out.push(finding(
                &at,
                "LICENCE-MISSING",
                "error",
                json!({}),
                "no licence record: add one with kin license <id> --spdx <id> --url <url> --author <name>",
                None,
            ));
        }
        if uses.is_empty() {
            out.push(finding(
                &at,
                "ASSET-UNUSED",
                "warn",
                json!({}),
                "no layer uses this asset as its source or matte, yet it would still be credited; remove it",
                Some(remove_op(id, "unused asset")),
            ));
        }
        findings.append(&mut out);
        rows.push(row);
    }

    for (i, a) in seen.iter().enumerate() {
        if let Some(first) = seen[..i].iter().find(|b| b.digest == a.digest) {
            let (fix, hint) = if a.used {
                (
                    None,
                    format!(
                        "`{}` is the same file as `{}`: point its layers at `{}`, then remove it",
                        a.id, first.id, first.id
                    ),
                )
            } else {
                (
                    Some(remove_op(&a.id, &format!("duplicate of {}", first.id))),
                    format!(
                        "same file as `{}`, and nothing uses it: remove it",
                        first.id
                    ),
                )
            };
            findings.push(finding(
                &a.at,
                "ASSET-DUPLICATE",
                "warn",
                json!({"duplicate_of": first.id, "digest": a.digest, "used": a.used}),
                &hint,
                fix,
            ));
            continue;
        }
        let Some(ha) = a.hash else {
            continue;
        };
        for b in &seen[..i] {
            let Some(hb) = b.hash else {
                continue;
            };
            let d = (ha ^ hb).count_ones();
            if d <= NEAR_BITS {
                findings.push(finding(
                    &a.at,
                    "ASSET-NEAR-DUPLICATE",
                    "info",
                    json!({"near_of": b.id, "hamming": d, "threshold": NEAR_BITS}),
                    "the 64-bit difference hashes are within 5 bits: they may be the same picture twice",
                    None,
                ));
            }
        }
    }

    let count = |sev: &str| findings.iter().filter(|f| f.severity == sev).count();
    Ok(json!({
        "ok": true,
        "pass": count("error") == 0,
        "scope": if ids.is_empty() { "document" } else { "selected" },
        "checked": selected.len(),
        "limits": {
            "min_width": limits.min_width,
            "min_height": limits.min_height,
            "need_alpha": limits.need_alpha,
            "max_duration": limits.max_duration,
        },
        "counts": {"error": count("error"), "warn": count("warn"), "info": count("info")},
        "assets": rows,
        "findings": findings.iter().map(Defect::to_json).collect::<Vec<_>>(),
        "not_measured": NOT_MEASURED,
        "not_measured_note": "named by the asset spec but not implemented in this build; absent rather than estimated",
    }))
}

/// Licence findings: a record must exist, name a known SPDX id, and carry the author and
/// source URL when credit is required. An unknown licence is reported, never guessed.
fn licence_findings(asset: &Asset, lic: &Licence, at: &At, out: &mut Vec<Defect>) {
    if !lic.is_known() {
        out.push(finding(
            at,
            "LICENCE-UNKNOWN",
            "warn",
            json!({"spdx": lic.spdx}),
            "the licence is unknown: a release render refuses it. Set it with kin license; it is never guessed",
            None,
        ));
    } else if licence_flags(&lic.spdx).is_none() {
        out.push(finding(
            at,
            "LICENCE-SPDX-UNRECOGNISED",
            "warn",
            json!({"spdx": lic.spdx, "accepted": ACCEPTED_SPDX}),
            "this build cannot describe that licence: use an accepted id, or set it to unknown",
            None,
        ));
    }
    if lic.attribution_required
        && (lic.author.trim().is_empty() || lic.source_url.trim().is_empty())
    {
        out.push(finding(
            at,
            "LICENCE-CREDIT-INCOMPLETE",
            "error",
            json!({"author_set": !lic.author.trim().is_empty(), "source_url_set": !lic.source_url.trim().is_empty(), "credit_line": lic.credit_line(asset)}),
            "the licence asks for credit, so the author and source URL must be recorded: kin license <id> --author <name> --url <url>",
            None,
        ));
    }
}

/// `kin license <asset-id>` shows the licence datablock. With `--spdx`, `--credit`, `--url`,
/// `--author` or `--attribution-required` it sets it through the set-asset op, journaled
/// like `kin asset add`.
pub(crate) fn cmd_license(argv: &[String]) -> R {
    let pos = positionals(argv);
    let Some(id) = pos.get(1) else {
        return Err(usage(
            "kin license <asset-id> [--spdx <id>] [--credit <text>] [--url <url>] [--author <name>] [--attribution-required]",
        ));
    };
    let project = Project::open(argv)?;
    let mut doc = project.load()?;
    let Some(asset) = doc.assets.get(id).cloned() else {
        return Err(unknown_asset(id));
    };
    let touched = [
        "--spdx",
        "--credit",
        "--url",
        "--author",
        "--attribution-required",
    ]
    .iter()
    .any(|f| has(argv, f));
    if !touched {
        return Ok(licence_view(&asset, false));
    }

    let before = asset.licence.clone();
    let mut lic = before.clone().unwrap_or_else(|| Licence {
        spdx: "unknown".into(),
        source_url: String::new(),
        author: String::new(),
        retrieved_at: today(),
        attribution_required: false,
        commercial_ok: false,
        derivatives_ok: false,
        share_alike: false,
        model_release: false,
        credit: None,
    });
    if let Some(spdx) = get(argv, "--spdx") {
        let Some((attribution, commercial, derivatives, share_alike)) = licence_flags(spdx) else {
            return Err(unknown_spdx(spdx));
        };
        lic.spdx = spdx.trim().to_string();
        lic.attribution_required = attribution;
        lic.commercial_ok = commercial;
        lic.derivatives_ok = derivatives;
        lic.share_alike = share_alike;
    }
    if let Some(v) = get(argv, "--url") {
        lic.source_url = v.trim().to_string();
    }
    if let Some(v) = get(argv, "--author") {
        lic.author = v.trim().to_string();
    }
    if let Some(v) = get(argv, "--credit") {
        lic.credit = Some(v.trim().to_string()).filter(|s| !s.is_empty());
    }
    if has(argv, "--attribution-required") {
        lic.attribution_required = true;
    }
    if lic.attribution_required && (lic.author.is_empty() || lic.source_url.is_empty()) {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "credit-incomplete",
                "message": format!("`{}` requires attribution, so an author and a source URL are required", lic.spdx),
                "hint": "pass --author and --url",
                "fix_op": null,
                "doc": "docs/PLAN.md#assets",
            }
        }));
    }
    if before.as_ref() == Some(&lic) {
        return Ok(licence_view(&asset, false));
    }

    let mut updated = asset.clone();
    updated.licence = Some(lic.clone());
    let reason = "set the licence datablock";
    let op = Op::SetAsset {
        asset: updated.clone(),
        reason: reason.into(),
    };
    let res = doc.apply(&op).map_err(|e| doc_err(&e))?;
    project.append_journal(&json!({
        "seq": doc.version,
        "at": now(),
        "actor": actor(),
        "op": op,
        "reason": reason,
        "inverse": res.inverse,
        "doc_after": deps::hash_doc(&doc),
    }))?;
    project.save(&doc)?;
    let mut out = licence_view(&updated, true);
    out["from"] = json!(before);
    Ok(out)
}

/// The licence as data, in plain language, with the credit line and the release verdict.
fn licence_view(asset: &Asset, changed: bool) -> Value {
    let (plain, credit, release_ok) = match &asset.licence {
        None => ("no licence record".to_string(), Value::Null, false),
        Some(l) if !l.is_known() => (
            "licence unknown: not guessed, and a release render refuses it".to_string(),
            Value::Null,
            false,
        ),
        Some(l) => {
            let yn = |b: bool| if b { "yes" } else { "no" };
            let text = format!(
                "{}: attribution {}, commercial use {}, derivatives {}, share-alike {}{}",
                l.spdx,
                if l.attribution_required {
                    "required"
                } else {
                    "not required"
                },
                yn(l.commercial_ok),
                yn(l.derivatives_ok),
                yn(l.share_alike),
                if l.model_release {
                    "; model release on file"
                } else {
                    ""
                }
            );
            (text, json!(l.credit_line(asset)), l.commercial_ok)
        }
    };
    json!({
        "ok": true,
        "id": asset.id,
        "changed": changed,
        "licence": asset.licence,
        "plain": plain,
        "credit_line": credit,
        "release_ok": release_ok,
        "accepted_spdx": ACCEPTED_SPDX,
    })
}

/// `kin credits --emit <dir>`: writes credits.json (the report plus the end-slate answer)
/// and credits.txt, a plain-text credit list for a video description. It writes files
/// only and never builds an end slate. Returns the keys to merge into the report.
pub(crate) fn emit_credits(dir: &Path, doc: &Doc, report: &Value) -> Result<Value, Value> {
    fs::create_dir_all(dir).map_err(|e| io_err(dir, &e))?;
    let needing: Vec<&str> = doc
        .assets
        .iter()
        .filter(|(_, a)| a.licence.as_ref().is_some_and(|l| l.attribution_required))
        .map(|(id, _)| id.as_str())
        .collect();
    let end_slate_required = !needing.is_empty();
    let reason = if end_slate_required {
        format!(
            "{} asset(s) require attribution: {}",
            needing.len(),
            needing.join(", ")
        )
    } else {
        "no asset requires attribution".to_string()
    };

    let mut json_report = report.clone();
    json_report["end_slate_required"] = json!(end_slate_required);
    json_report["end_slate_reason"] = json!(reason);
    let json_path = dir.join("credits.json");
    let body = serde_json::to_string_pretty(&json_report).unwrap_or_default();
    fs::write(&json_path, format!("{body}\n")).map_err(|e| io_err(&json_path, &e))?;

    let mut credited = Vec::new();
    let mut quiet = Vec::new();
    for (id, asset) in &doc.assets {
        match asset.licence.as_ref().and_then(|l| l.credit_line(asset)) {
            Some(line) => credited.push(format!("- {line}")),
            None => quiet.push(id.as_str()),
        }
    }
    let mut text = String::new();
    if report["release_ok"] != json!(true) {
        text.push_str("NOT RELEASE READY: an asset lacks a known licence or a commercial grant. See credits.json.\n");
    }
    if doc.assets.is_empty() {
        text.push_str("No third-party assets are used.\n");
    }
    if !credited.is_empty() {
        text.push_str("Credits\n");
        for line in &credited {
            text.push_str(line);
            text.push('\n');
        }
    }
    if !quiet.is_empty() {
        text.push_str(&format!("No attribution required: {}\n", quiet.join(", ")));
    }
    let txt_path = dir.join("credits.txt");
    fs::write(&txt_path, text).map_err(|e| io_err(&txt_path, &e))?;

    Ok(json!({
        "emitted": [json_path.display().to_string(), txt_path.display().to_string()],
        "end_slate_required": end_slate_required,
        "end_slate_reason": reason,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> String {
        let mut p = std::env::temp_dir();
        p.push(format!("kinema-assets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p.to_string_lossy().to_string()
    }

    fn call(args: &[&str]) -> Result<Value, Value> {
        let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        crate::dispatch(&argv)
    }

    /// A 16 by 16 RGBA still whose luma runs left to right, or the reverse.
    fn gradient(reverse: bool) -> Image {
        let mut rgba = Vec::new();
        for _y in 0..16u32 {
            for x in 0..16u32 {
                let v: u8 = if reverse {
                    255 - (x * 16) as u8
                } else {
                    (x * 16) as u8
                };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Image {
            width: 16,
            height: 16,
            rgba,
        }
    }

    fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("png header");
            writer.write_image_data(rgba).expect("png data");
        }
        out
    }

    #[test]
    fn the_hash_matches_itself_and_flips_when_the_picture_reverses() {
        let a = dhash(&gradient(false));
        assert_eq!(
            a,
            dhash(&gradient(false)),
            "the same picture hashes the same"
        );
        assert_eq!((a ^ dhash(&gradient(true))).count_ones(), 64);
    }

    #[test]
    fn a_flat_frame_is_blank_and_a_dark_one_is_near_black() {
        let flat = Image {
            width: 4,
            height: 4,
            rgba: [40, 40, 40, 255].repeat(16),
        };
        assert_eq!(picture_flag(&pixels(&flat)), Some("blank"));
        // Black everywhere but one pixel: not one colour, but the mean is near black.
        let mut rgba = [0, 0, 0, 255].repeat(16);
        rgba[..4].copy_from_slice(&[40, 40, 40, 255]);
        let dark = Image {
            width: 4,
            height: 4,
            rgba,
        };
        assert_eq!(picture_flag(&pixels(&dark)), Some("near-black"));
        assert_eq!(picture_flag(&pixels(&gradient(false))), None);
    }

    #[test]
    fn alpha_is_counted_and_transparent_pixels_do_not_count_as_picture() {
        let mut rgba = [200, 0, 0, 255].repeat(8);
        rgba.extend([0, 0, 0, 0].repeat(8));
        let p = pixels(&Image {
            width: 4,
            height: 4,
            rgba,
        });
        assert_eq!((p.transparent, p.opaque), (8, 8));
        assert_eq!(p.measured, 8, "only the opaque half is measured");
    }

    #[test]
    fn public_domain_is_accepted_wherever_the_flags_table_accepts_it() {
        // licence_flags takes "public-domain" and its aliases; the accepted list must say so too,
        // or `kin license --spdx public-domain` is refused while `kin asset add` records it.
        assert!(ACCEPTED_SPDX.contains(&"public-domain"));
        for alias in ["public-domain", "pd", "pdm-1.0"] {
            assert!(licence_flags(alias).is_some(), "`{alias}` must be described");
        }
        assert_eq!(licence_flags("public-domain"), Some((false, true, true, false)));
    }

    #[test]
    fn licence_ids_are_all_described_by_the_flags_table() {
        for id in ACCEPTED_SPDX {
            assert!(
                licence_flags(id).is_some(),
                "`{id}` is accepted but not described"
            );
        }
    }

    #[test]
    fn a_credit_string_overrides_the_default_line() {
        let asset = Asset {
            tier: None,
            id: "hero".into(),
            kind: "image".into(),
            path: "assets/hero.png".into(),
            digest: String::new(),
            licence: None,
            compose: None,
            media: None,
        };
        let lic = Licence {
            spdx: "CC-BY-4.0".into(),
            source_url: "https://example.test/a".into(),
            author: "Someone".into(),
            retrieved_at: "2026-11-12".into(),
            attribution_required: true,
            commercial_ok: true,
            derivatives_ok: true,
            share_alike: false,
            model_release: false,
            credit: Some("Hero photo: Someone, CC BY 4.0".into()),
        };
        assert_eq!(
            lic.credit_line(&asset).as_deref(),
            Some("Hero photo: Someone, CC BY 4.0")
        );
    }

    #[test]
    fn verify_flags_missing_duplicate_unused_and_small_assets_and_names_what_it_skips() {
        let root = scratch("verify");
        let _ = fs::create_dir_all(format!("{root}/assets"));
        call(&["new", &root]).expect("new project");
        let bright = png(16, 16, &gradient(false).rgba);
        fs::write(format!("{root}/assets/a.png"), &bright).unwrap();
        fs::write(format!("{root}/assets/b.png"), &bright).unwrap();
        let flat = png(4, 4, &[90, 90, 90, 255].repeat(16));
        fs::write(format!("{root}/assets/flat.png"), &flat).unwrap();
        for (file, id) in [("a.png", "a"), ("b.png", "b"), ("flat.png", "flat")] {
            call(&[
                "asset",
                "add",
                &format!("{root}/assets/{file}"),
                "--id",
                id,
                "--spdx",
                "CC0-1.0",
                "--project",
                &root,
            ])
            .expect("asset add");
        }
        // `a` is drawn in the comp; `b` is an exact copy under another id and unused.
        let doc_path = format!("{root}/doc.json");
        let mut doc: Value = serde_json::from_str(&fs::read_to_string(&doc_path).unwrap()).unwrap();
        // Reuse the starter's own layer and point it at `a`, so the layer shape stays valid.
        let mut layer = doc["comps"]["main"]["layers"][0].clone();
        layer["id"] = json!("pic");
        layer["source"] = json!("a");
        doc["comps"]["main"]["layers"] = json!([layer]);
        fs::write(&doc_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();

        let r = call(&["assets", "verify", "--project", &root, "--min-width", "32"])
            .expect("verify runs");
        let codes: Vec<&str> = r["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"ASSET-DUPLICATE"), "{codes:?}");
        assert!(codes.contains(&"ASSET-UNUSED"), "{codes:?}");
        assert!(codes.contains(&"ASSET-TOO-SMALL"), "{codes:?}");
        assert!(codes.contains(&"ASSET-BLANK"), "{codes:?}");
        assert_eq!(r["pass"], json!(false), "a too-small asset is an error");
        let not = r["not_measured"].as_array().unwrap();
        assert!(not
            .iter()
            .any(|v| v.as_str().unwrap().contains("watermarks")));
        assert!(not.iter().any(|v| v.as_str().unwrap().contains("NSFW")));
        assert!(not
            .iter()
            .any(|v| v.as_str().unwrap().contains("burned-in")));
    }

    #[test]
    fn verify_refuses_an_unknown_asset_id_with_a_typed_error() {
        let root = scratch("verify-unknown");
        let _ = fs::create_dir_all(&root);
        call(&["new", &root]).expect("new project");
        let err = call(&["assets", "verify", "nope", "--project", &root]).unwrap_err();
        assert_eq!(err["error"]["code"], "unknown-asset");
    }

    #[test]
    fn license_sets_and_reads_back_through_the_op_and_refuses_unknown_ids() {
        let root = scratch("license");
        let _ = fs::create_dir_all(format!("{root}/assets"));
        call(&["new", &root]).expect("new project");
        fs::write(
            format!("{root}/assets/a.png"),
            png(2, 2, &[1, 2, 3, 255].repeat(4)),
        )
        .unwrap();
        call(&[
            "asset",
            "add",
            &format!("{root}/assets/a.png"),
            "--id",
            "a",
            "--project",
            &root,
        ])
        .expect("asset add");

        let err = call(&["license", "a", "--spdx", "WTFPL", "--project", &root]).unwrap_err();
        assert_eq!(err["error"]["code"], "unknown-licence");
        assert!(err["error"]["accepted"]
            .as_array()
            .unwrap()
            .contains(&json!("CC0-1.0")));

        let set = call(&[
            "license",
            "a",
            "--spdx",
            "CC-BY-4.0",
            "--url",
            "https://example.test/a",
            "--author",
            "Jane",
            "--credit",
            "Photo by Jane, CC BY 4.0",
            "--project",
            &root,
        ])
        .expect("license set");
        assert_eq!(set["changed"], json!(true));
        assert_eq!(set["credit_line"], json!("Photo by Jane, CC BY 4.0"));

        let shown = call(&["license", "a", "--project", &root]).expect("license show");
        assert_eq!(shown["licence"]["spdx"], json!("CC-BY-4.0"));
        assert_eq!(shown["changed"], json!(false));

        // A release render also needs the craft layer, so the fixture writes the brief.
        let doc = Project::at(PathBuf::from(&root)).load().expect("the project loads");
        kinema_checks::skills::scaffold_brief(&doc, Path::new(&root), "a licence test")
            .expect("the brief is written");
        let credits = call(&["credits", "--project", &root]).expect("credits");
        assert_eq!(credits["release_ok"], json!(true), "{credits}");
    }

    #[test]
    fn credits_emit_writes_both_files_and_reports_the_end_slate() {
        let root = scratch("emit");
        let _ = fs::create_dir_all(format!("{root}/assets"));
        call(&["new", &root]).expect("new project");
        fs::write(
            format!("{root}/assets/a.png"),
            png(2, 2, &[1, 2, 3, 255].repeat(4)),
        )
        .unwrap();
        call(&[
            "asset",
            "add",
            &format!("{root}/assets/a.png"),
            "--id",
            "a",
            "--spdx",
            "CC-BY-4.0",
            "--source-url",
            "https://example.test/a",
            "--author",
            "Jane",
            "--project",
            &root,
        ])
        .expect("asset add");
        let out_dir = format!("{root}/out");
        let r = call(&["credits", "--project", &root, "--emit", &out_dir]).expect("emit");
        assert_eq!(r["end_slate_required"], json!(true));
        let txt = fs::read_to_string(format!("{out_dir}/credits.txt")).unwrap();
        assert!(txt.contains("Jane"), "{txt}");
        let js: Value =
            serde_json::from_str(&fs::read_to_string(format!("{out_dir}/credits.json")).unwrap())
                .unwrap();
        assert_eq!(js["end_slate_required"], json!(true));
        // Without --emit the report keeps its old keys and gains none of the new ones.
        let plain = call(&["credits", "--project", &root]).expect("credits");
        assert!(plain.get("end_slate_required").is_none());
    }
}
