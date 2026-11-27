//! `kin pass`: compositing-stage tools on rendered frame sequences and their render passes
//! (UPGRADE-PLAN P18; Nuke- and Resolve-type operations, Kinema's own code). The passes are the ones
//! `kc render --aovs depth,normal,id,albedo` writes next to the frames (`aov-<name>/frame-N.png`).
//!
//! - `kin pass relight <frames> --normal <dir> --albedo <dir> --light x,y,z [--color #rrggbb]
//!   [--intensity 0.6] [--rim 3] --out <dir>`: add a key (or, with `--rim`, a rim) light without
//!   re-rendering: albedo x max(0, n.l) x colour x intensity, in linear light; `--light` is a
//!   view-space direction towards the light (x right, y up, z towards the camera).
//! - `kin pass defocus <frames> --depth <dir> --focus <distance> [--blur 10] [--near 0.05]
//!   [--far 400] --out <dir>`: depth of field from the depth pass, a cheap alternative to rendered
//!   lens blur; blur radius in pixels = blur x |1 - focus / distance|, gathered so sharp foreground
//!   does not smear over the background.
//! - `kin pass deflicker <frames> [--window 7] --out <dir>`: evens out frame-to-frame brightness
//!   flicker (path-traced noise, auto exposure) by matching each frame's mean log luminance to its
//!   moving average; gains are limited to x0.75-x1.33 and reported.
//! - `kin pass matte <frames> --id <dir> (--pick x,y | --color #rrggbb) [--exposure stops]
//!   [--saturation 1] --out <dir>`: a matte for one object from the ID pass; with a grade it grades
//!   only that object, without one it writes the matte images.

use super::{get, io_err, positionals, usage, R};
use kinema_media::image::decode_image;
use kinema_media::Image;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const USAGE: &str = "kin pass relight|defocus|deflicker|matte <frames-dir> ... --out <dir> (see `kin capabilities`)";

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let sub = pos.get(1).map(String::as_str).unwrap_or("");
    let frames_dir = pos.get(2).ok_or_else(|| usage(USAGE))?;
    let out_dir = PathBuf::from(get(argv, "--out").or_else(|| get(argv, "-o")).ok_or_else(|| usage("kin pass needs --out <dir>"))?);
    let frames = frames_in(Path::new(frames_dir))?;
    if frames.is_empty() {
        return Err(usage(&format!("no PNG frames in {frames_dir}")));
    }
    fs::create_dir_all(&out_dir).map_err(|e| io_err(&out_dir, &e))?;
    match sub {
        "relight" => relight_cmd(argv, &frames, &out_dir),
        "defocus" => defocus_cmd(argv, &frames, &out_dir),
        "deflicker" => deflicker_cmd(argv, &frames, &out_dir),
        "matte" => matte_cmd(argv, &frames, &out_dir),
        other => Err(usage(&format!("pass is relight, defocus, deflicker or matte, not `{other}`"))),
    }
}

// ------------------------------------------------------------------------------------------ io

fn frames_in(dir: &Path) -> Result<Vec<PathBuf>, Value> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| io_err(dir, &e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .collect();
    v.sort();
    Ok(v)
}

fn load(p: &Path) -> Result<Image, Value> {
    let bytes = fs::read(p).map_err(|e| io_err(p, &e))?;
    decode_image(&bytes).map_err(|e| usage(&format!("{}: {}", p.display(), e.message)))
}

fn save(p: &Path, img: &Image) -> Result<(), Value> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| usage(&format!("png: {e}")))?;
        w.write_image_data(&img.rgba).map_err(|e| usage(&format!("png: {e}")))?;
    }
    fs::write(p, out).map_err(|e| io_err(p, &e))
}

/// The pass frame with the same file name as a beauty frame.
fn pass_frame(dir: &str, frame: &Path) -> Result<Image, Value> {
    let name = frame.file_name().ok_or_else(|| usage("bad frame path"))?;
    let img = load(&Path::new(dir).join(name))?;
    Ok(img)
}

fn same_size(a: &Image, b: &Image, what: &str) -> Result<(), Value> {
    if a.width != b.width || a.height != b.height {
        return Err(usage(&format!("the {what} pass is {}x{} but the frame is {}x{}", b.width, b.height, a.width, a.height)));
    }
    Ok(())
}

fn lin(u: u8) -> f32 {
    let c = f32::from(u) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn parse3(s: &str, what: &str) -> Result<[f32; 3], Value> {
    let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if v.len() != 3 {
        return Err(usage(&format!("{what} needs three numbers, like 0.5,0.8,0.3")));
    }
    Ok([v[0], v[1], v[2]])
}

fn parse_hex(s: &str) -> Result<[u8; 3], Value> {
    let h = s.trim_start_matches('#');
    if h.len() != 6 {
        return Err(usage(&format!("colour `{s}` is not #rrggbb")));
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| usage(&format!("colour `{s}` is not #rrggbb")));
    Ok([b(0)?, b(2)?, b(4)?])
}

fn num(argv: &[String], flag: &str, default: f32) -> Result<f32, Value> {
    match get(argv, flag) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| usage(&format!("{flag} needs a number, not `{v}`"))),
    }
}

// ------------------------------------------------------------------------------------------ relight

pub struct Relight {
    /// View-space direction towards the light (normalised here).
    pub dir: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    /// Rim exponent: 0 = a key light, >0 = a rim light (grazing surfaces facing the light's side).
    pub rim: f32,
}

pub fn relight(beauty: &Image, normal: &Image, albedo: &Image, r: &Relight) -> Image {
    let l = {
        let n = (r.dir[0] * r.dir[0] + r.dir[1] * r.dir[1] + r.dir[2] * r.dir[2]).sqrt().max(1e-6);
        [r.dir[0] / n, r.dir[1] / n, r.dir[2] / n]
    };
    let mut out = beauty.rgba.clone();
    for i in 0..(beauty.width * beauty.height) as usize {
        let o = 4 * i;
        let n = [f32::from(normal.rgba[o]) / 127.5 - 1.0, f32::from(normal.rgba[o + 1]) / 127.5 - 1.0, f32::from(normal.rgba[o + 2]) / 127.5 - 1.0];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len < 0.5 {
            continue; // no surface (empty pass)
        }
        let n = [n[0] / len, n[1] / len, n[2] / len];
        let ndl = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).max(0.0);
        let k = if r.rim > 0.0 {
            // Rim: surfaces turned away from the camera, on the light's side.
            let side = {
                let a = (n[0] * l[0] + n[1] * l[1]).max(0.0);
                let b = (l[0] * l[0] + l[1] * l[1]).sqrt().max(1e-6);
                a / b
            };
            (1.0 - n[2].clamp(0.0, 1.0)).powf(r.rim) * side
        } else {
            ndl
        };
        if k <= 0.0 {
            continue;
        }
        for c in 0..3 {
            let v = lin(beauty.rgba[o + c]) + lin(albedo.rgba[o + c]) * k * r.color[c] * r.intensity;
            out[o + c] = srgb(v);
        }
    }
    Image { width: beauty.width, height: beauty.height, rgba: out }
}

fn relight_cmd(argv: &[String], frames: &[PathBuf], out_dir: &Path) -> R {
    let ndir = get(argv, "--normal").ok_or_else(|| usage("relight needs --normal <aov-normal dir>"))?;
    let adir = get(argv, "--albedo").ok_or_else(|| usage("relight needs --albedo <aov-albedo dir>"))?;
    let dir = parse3(get(argv, "--light").ok_or_else(|| usage("relight needs --light x,y,z (view space, towards the light)"))?, "--light")?;
    let c = parse_hex(get(argv, "--color").unwrap_or("#ffffff"))?;
    let r = Relight { dir, color: [lin(c[0]), lin(c[1]), lin(c[2])], intensity: num(argv, "--intensity", 0.6)?, rim: num(argv, "--rim", 0.0)? };
    for f in frames {
        let b = load(f)?;
        let n = pass_frame(ndir, f)?;
        let a = pass_frame(adir, f)?;
        same_size(&b, &n, "normal")?;
        same_size(&b, &a, "albedo")?;
        save(&out_dir.join(f.file_name().unwrap_or_default()), &relight(&b, &n, &a, &r))?;
    }
    Ok(json!({ "ok": true, "op": "relight", "frames": frames.len(), "out": out_dir.display().to_string(), "light": dir, "intensity": r.intensity, "rim": r.rim }))
}

// ------------------------------------------------------------------------------------------ defocus

/// Distance from a depth-pass pixel: log-encoded between near and far, packed base 256 into 24 bits
/// (d = (R x 65536 + G x 256 + B) / 16777215), as compose's `decodeDepth` reads it.
pub fn decode_depth(r: u8, g: u8, b: u8, near: f32, far: f32) -> f32 {
    let d = (f64::from(r) * 65536.0 + f64::from(g) * 256.0 + f64::from(b)) / 16_777_215.0;
    (f64::from(near) * (f64::from(far) / f64::from(near)).powf(d.min(1.0))) as f32
}

pub fn defocus(beauty: &Image, depth: &Image, focus: f32, blur: f32, near: f32, far: f32) -> Image {
    let (w, h) = (beauty.width as i32, beauty.height as i32);
    let n = (w * h) as usize;
    let max_r = blur.max(0.0);
    let mut coc = vec![0f32; n];
    for (i, c) in coc.iter_mut().enumerate() {
        let d = decode_depth(depth.rgba[4 * i], depth.rgba[4 * i + 1], depth.rgba[4 * i + 2], near, far);
        *c = (max_r * (1.0 - focus / d.max(1e-6)).abs()).min(max_r);
    }
    let linv: Vec<f32> = beauty.rgba.iter().map(|&u| lin(u)).collect();
    // A fixed golden-angle spiral of offsets inside the unit disc.
    const S: usize = 48;
    let offs: Vec<(f32, f32)> = (0..S)
        .map(|k| {
            let r = ((k as f32 + 0.5) / S as f32).sqrt();
            let a = k as f32 * 2.399_963;
            (r * a.cos(), r * a.sin())
        })
        .collect();
    let mut out = beauty.rgba.clone();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let r = coc[i];
            if r < 0.5 {
                continue;
            }
            let mut acc = [linv[4 * i], linv[4 * i + 1], linv[4 * i + 2]];
            let mut wsum = 1.0;
            for (ox, oy) in &offs {
                let sx = (x as f32 + ox * r).round() as i32;
                let sy = (y as f32 + oy * r).round() as i32;
                if sx < 0 || sy < 0 || sx >= w || sy >= h {
                    continue;
                }
                let j = (sy * w + sx) as usize;
                let dist = (ox * ox + oy * oy).sqrt() * r;
                // A sample counts when its own blur reaches this pixel: a sharp foreground pixel does
                // not smear over the blurred background around it.
                let wt = (coc[j] - dist + 1.0).clamp(0.0, 1.0);
                if wt <= 0.0 {
                    continue;
                }
                for c in 0..3 {
                    acc[c] += linv[4 * j + c] * wt;
                }
                wsum += wt;
            }
            for c in 0..3 {
                out[4 * i + c] = srgb(acc[c] / wsum);
            }
        }
    }
    Image { width: beauty.width, height: beauty.height, rgba: out }
}

fn defocus_cmd(argv: &[String], frames: &[PathBuf], out_dir: &Path) -> R {
    let ddir = get(argv, "--depth").ok_or_else(|| usage("defocus needs --depth <aov-depth dir>"))?;
    let focus = num(argv, "--focus", f32::NAN)?;
    if !focus.is_finite() || focus <= 0.0 {
        return Err(usage("defocus needs --focus <distance in scene units>"));
    }
    let blur = num(argv, "--blur", 10.0)?;
    let near = num(argv, "--near", 0.05)?;
    let far = num(argv, "--far", 400.0)?;
    for f in frames {
        let b = load(f)?;
        let d = pass_frame(ddir, f)?;
        same_size(&b, &d, "depth")?;
        save(&out_dir.join(f.file_name().unwrap_or_default()), &defocus(&b, &d, focus, blur, near, far))?;
    }
    Ok(json!({ "ok": true, "op": "defocus", "frames": frames.len(), "out": out_dir.display().to_string(), "focus": focus, "blur_px": blur, "near": near, "far": far, "note": "near and far must match the camera that rendered the depth pass (CineCanvas: 0.05 and 400)" }))
}

// ------------------------------------------------------------------------------------------ deflicker

/// Mean log2 luminance (sampled every 4th pixel each way).
pub fn mean_log_luma(img: &Image) -> f32 {
    let mut s = 0.0f64;
    let mut n = 0u32;
    for y in (0..img.height).step_by(4) {
        for x in (0..img.width).step_by(4) {
            let o = 4 * (y * img.width + x) as usize;
            let l = 0.2126 * lin(img.rgba[o]) + 0.7152 * lin(img.rgba[o + 1]) + 0.0722 * lin(img.rgba[o + 2]);
            s += f64::from((l + 1e-4).log2());
            n += 1;
        }
    }
    (s / f64::from(n.max(1))) as f32
}

/// Gains that bring each frame's mean log luminance to its centred moving average.
pub fn deflicker_gains(means: &[f32], window: usize) -> Vec<f32> {
    let half = window.max(1) / 2;
    (0..means.len())
        .map(|i| {
            let a = i.saturating_sub(half);
            let b = (i + half + 1).min(means.len());
            let avg = means[a..b].iter().sum::<f32>() / (b - a) as f32;
            2f32.powf(avg - means[i]).clamp(0.75, 1.33)
        })
        .collect()
}

pub fn apply_gain(img: &Image, gain: f32) -> Image {
    let mut out = img.rgba.clone();
    for i in 0..(img.width * img.height) as usize {
        for c in 0..3 {
            out[4 * i + c] = srgb(lin(img.rgba[4 * i + c]) * gain);
        }
    }
    Image { width: img.width, height: img.height, rgba: out }
}

fn deflicker_cmd(argv: &[String], frames: &[PathBuf], out_dir: &Path) -> R {
    let window = num(argv, "--window", 7.0)?.max(1.0) as usize;
    let mut means = Vec::with_capacity(frames.len());
    for f in frames {
        means.push(mean_log_luma(&load(f)?));
    }
    let gains = deflicker_gains(&means, window);
    for (f, g) in frames.iter().zip(&gains) {
        save(&out_dir.join(f.file_name().unwrap_or_default()), &apply_gain(&load(f)?, *g))?;
    }
    let spread = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
    let after: Vec<f32> = means.iter().zip(&gains).map(|(m, g)| m + g.log2()).collect();
    Ok(json!({ "ok": true, "op": "deflicker", "frames": frames.len(), "out": out_dir.display().to_string(), "window": window,
        "gains": gains.iter().map(|g| (g * 1000.0).round() / 1000.0).collect::<Vec<_>>(),
        "mean_log_luma_spread_before": (spread(&means) * 1000.0).round() / 1000.0, "after": (spread(&after) * 1000.0).round() / 1000.0 }))
}

// ------------------------------------------------------------------------------------------ matte

/// 1 where the ID pass has `color` (within 2 per channel), else 0.
pub fn id_matte(id: &Image, color: [u8; 3]) -> Vec<f32> {
    (0..(id.width * id.height) as usize)
        .map(|i| {
            let o = 4 * i;
            let close = (0..3).all(|c| (i32::from(id.rgba[o + c]) - i32::from(color[c])).abs() <= 2);
            if close { 1.0 } else { 0.0 }
        })
        .collect()
}

pub fn grade_in_matte(img: &Image, matte: &[f32], stops: f32, saturation: f32) -> Image {
    let gain = 2f32.powf(stops);
    let mut out = img.rgba.clone();
    for (i, &m) in matte.iter().enumerate() {
        if m <= 0.0 {
            continue;
        }
        let o = 4 * i;
        let rgb = [lin(img.rgba[o]) * gain, lin(img.rgba[o + 1]) * gain, lin(img.rgba[o + 2]) * gain];
        let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        for c in 0..3 {
            let g = l + (rgb[c] - l) * saturation;
            let v = lin(img.rgba[o + c]) * (1.0 - m) + g * m;
            out[o + c] = srgb(v);
        }
    }
    Image { width: img.width, height: img.height, rgba: out }
}

fn matte_cmd(argv: &[String], frames: &[PathBuf], out_dir: &Path) -> R {
    let idir = get(argv, "--id").ok_or_else(|| usage("matte needs --id <aov-id dir>"))?;
    let first_id = pass_frame(idir, &frames[0])?;
    let color = match (get(argv, "--color"), get(argv, "--pick")) {
        (Some(c), _) => parse_hex(c)?,
        (None, Some(p)) => {
            let v: Vec<u32> = p.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() != 2 || v[0] >= first_id.width || v[1] >= first_id.height {
                return Err(usage("--pick needs x,y inside the frame (pixels from the top left)"));
            }
            let o = 4 * (v[1] * first_id.width + v[0]) as usize;
            [first_id.rgba[o], first_id.rgba[o + 1], first_id.rgba[o + 2]]
        }
        _ => return Err(usage("matte needs --pick x,y (a pixel of the object) or --color #rrggbb (its ID colour)")),
    };
    let stops = num(argv, "--exposure", 0.0)?;
    let sat = num(argv, "--saturation", 1.0)?;
    let grading = stops != 0.0 || sat != 1.0;
    let mut coverage = Vec::new();
    for f in frames {
        let id = pass_frame(idir, f)?;
        let m = id_matte(&id, color);
        coverage.push((m.iter().sum::<f32>() / m.len().max(1) as f32 * 10000.0).round() / 10000.0);
        let out = if grading {
            let b = load(f)?;
            same_size(&b, &id, "id")?;
            grade_in_matte(&b, &m, stops, sat)
        } else {
            let mut rgba = Vec::with_capacity(m.len() * 4);
            for v in &m {
                let u = (v * 255.0) as u8;
                rgba.extend_from_slice(&[u, u, u, 255]);
            }
            Image { width: id.width, height: id.height, rgba }
        };
        save(&out_dir.join(f.file_name().unwrap_or_default()), &out)?;
    }
    Ok(json!({ "ok": true, "op": "matte", "frames": frames.len(), "out": out_dir.display().to_string(), "color": format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]), "graded": grading, "coverage": coverage }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, rgb: [u8; 3]) -> Image {
        Image { width: w, height: h, rgba: (0..w * h).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect() }
    }

    #[test]
    fn relight_brightens_what_faces_the_light_only() {
        let beauty = flat(2, 1, [60, 60, 60]);
        // Left pixel faces +x (towards the light), right faces -x.
        let normal = Image { width: 2, height: 1, rgba: vec![255, 128, 128, 255, 0, 128, 128, 255] };
        let albedo = flat(2, 1, [200, 200, 200]);
        let out = relight(&beauty, &normal, &albedo, &Relight { dir: [1.0, 0.0, 0.0], color: [1.0; 3], intensity: 0.5, rim: 0.0 });
        assert!(out.rgba[0] > 100);
        assert_eq!(out.rgba[4], 60);
    }

    #[test]
    fn defocus_keeps_the_focus_plane_sharp_and_blurs_the_far_plane() {
        // Left half at the focus distance, right half far away; a bright dot in each.
        let (w, h) = (40u32, 20u32);
        let mut beauty = flat(w, h, [20, 20, 20]);
        for (x, y) in [(10u32, 10u32), (30, 10)] {
            let o = 4 * (y * w + x) as usize;
            beauty.rgba[o..o + 3].copy_from_slice(&[255, 255, 255]);
        }
        let enc = |dist: f32| {
            let d = ((dist / 0.05).ln() / (400f32 / 0.05).ln()) * 16_777_215.0;
            let v = d.round() as u32;
            [(v >> 16) as u8, ((v >> 8) & 255) as u8, (v & 255) as u8]
        };
        let (near, far) = (enc(2.0), enc(50.0));
        let depth = Image { width: w, height: h, rgba: (0..w * h).flat_map(|i| { let c = if i % w < w / 2 { near } else { far }; [c[0], c[1], c[2], 255] }).collect() };
        assert!((decode_depth(near[0], near[1], near[2], 0.05, 400.0) - 2.0).abs() < 1e-3);
        let out = defocus(&beauty, &depth, 2.0, 6.0, 0.05, 400.0);
        let px = |x: u32, y: u32| out.rgba[4 * (y * w + x) as usize];
        assert_eq!(px(10, 10), 255, "the in-focus dot stays sharp");
        assert!(px(30, 10) < 200, "the far dot spreads out");
        assert!(px(33, 10) > 20, "and its light reaches its neighbours");
    }

    #[test]
    fn deflicker_evens_out_a_bright_frame() {
        let means = [-3.0, -3.0, -2.0, -3.0, -3.0];
        let g = deflicker_gains(&means, 5);
        assert!(g[2] < 0.85);
        let after: Vec<f32> = means.iter().zip(&g).map(|(m, g)| m + g.log2()).collect();
        let spread = after.iter().cloned().fold(f32::MIN, f32::max) - after.iter().cloned().fold(f32::MAX, f32::min);
        assert!(spread < 0.6, "{after:?}");
    }

    #[test]
    fn matte_selects_one_id_and_grades_only_it() {
        let id = Image { width: 2, height: 1, rgba: vec![10, 200, 30, 255, 90, 90, 90, 255] };
        let m = id_matte(&id, [11, 199, 30]);
        assert_eq!(m, vec![1.0, 0.0]);
        let img = flat(2, 1, [100, 100, 100]);
        let out = grade_in_matte(&img, &m, 1.0, 1.0);
        assert!(out.rgba[0] > 120);
        assert_eq!(out.rgba[4], 100);
    }
}
