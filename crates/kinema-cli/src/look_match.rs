//! `kin look-match <a.png> <b.png>`: whether two shots could sit in the same film.
//!
//! It measures the things a colourist matches by eye: mean luma, the 5th and 95th percentile
//! (black level and highlights), mean Lab chroma and the mean a* and b*, grain, and sharpness.
//! The thresholds are first-pass numbers and are marked "to calibrate" in the output; they do not
//! pretend to be the owner's approved look.
//!
//! `--suggest` turns the differences into `post` (finish) settings that move B towards A: an EV
//! step, contrast, lift, saturation, white balance and tint. `--save-profile <out.json>` stores A's
//! measures as a tier look profile, and a profile JSON can stand in for A, so the browser preview,
//! the path tracer and Blender frames can all be matched to one reference look (UPGRADE-PLAN N1).

use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

use super::{io_err, positionals, usage, R};

const BLACK_LEVEL_MAX: f64 = 0.03;
const MEAN_LUMA_MAX: f64 = 0.08;
const LAB_AB_MAX: f64 = 4.0;
const GRAIN_REL_MAX: f64 = 0.50;

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luma(r: u8, g: u8, b: u8) -> f64 {
    (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)) / 255.0
}

fn lab(r: u8, g: u8, b: u8) -> [f64; 3] {
    let (r, g, b) = (
        srgb_to_linear(f64::from(r) / 255.0),
        srgb_to_linear(f64::from(g) / 255.0),
        srgb_to_linear(f64::from(b) / 255.0),
    );
    let x = 0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
    let z = 0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b;
    let (xn, yn, zn) = (0.950_47, 1.0, 1.088_83);
    let f = |t: f64| {
        if t > 0.008_856 {
            t.powf(1.0 / 3.0)
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x / xn), f(y / yn), f(z / zn));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}


/// Count isolated bright firefly spikes (UPGRADE-PLAN S8): interior pixels with luma >= 0.45
/// whose luminance exceeds 3.0x the median luminance of their 8 immediate neighbours.
pub fn count_fireflies(lumas: &[f64], w: usize, h: usize) -> (u64, f64) {
    if w < 3 || h < 3 || lumas.len() < w * h {
        return (0, 0.0);
    }
    let at = |x: usize, y: usize| lumas[y * w + x];
    let mut count = 0u64;
    let mut max_spike = 0.0f64;
    let mut ring = [0.0f64; 8];
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let c = at(x, y);
            if c < 0.45 {
                continue;
            }
            ring[0] = at(x - 1, y - 1);
            ring[1] = at(x, y - 1);
            ring[2] = at(x + 1, y - 1);
            ring[3] = at(x - 1, y);
            ring[4] = at(x + 1, y);
            ring[5] = at(x - 1, y + 1);
            ring[6] = at(x, y + 1);
            ring[7] = at(x + 1, y + 1);
            ring.sort_by(|a, b| a.total_cmp(b));
            let med = 0.5 * (ring[3] + ring[4]);
            let ratio = c / med.max(0.02);
            if ratio >= 3.0 {
                count += 1;
                if ratio > max_spike {
                    max_spike = ratio;
                }
            }
        }
    }
    (count, max_spike)
}

/// Nearest-rank percentile of a sorted slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

#[derive(Clone, Copy)]
struct Measures {
    mean_luma: f64,
    black_level: f64,
    highlights: f64,
    mean_chroma: f64,
    mean_a: f64,
    mean_b: f64,
    grain: f64,
    sharpness: f64,
    fireflies: u64,
}

fn measures(img: &kinema_media::Image) -> Measures {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut lumas = Vec::with_capacity(w * h);
    let (mut chroma, mut a_sum, mut b_sum) = (0.0, 0.0, 0.0);
    for px in img.rgba.as_chunks::<4>().0 {
        lumas.push(luma(px[0], px[1], px[2]));
        let l = lab(px[0], px[1], px[2]);
        chroma += (l[1] * l[1] + l[2] * l[2]).sqrt();
        a_sum += l[1];
        b_sum += l[2];
    }
    let n = lumas.len().max(1) as f64;
    let mut sorted = lumas.clone();
    sorted.sort_by(f64::total_cmp);

    // Grain: the high-pass luma inside the mid-tones, so a black or blown area does not count.
    let mut grain_sum = 0.0;
    let mut grain_sq = 0.0;
    let mut grain_n = 0usize;
    let mut lap_sum = 0.0;
    let mut lap_sq = 0.0;
    let mut lap_n = 0usize;
    if w >= 3 && h >= 3 {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let at = |x: usize, y: usize| lumas[y * w + x];
                let c = at(x, y);
                let blur = (at(x - 1, y - 1)
                    + at(x, y - 1)
                    + at(x + 1, y - 1)
                    + at(x - 1, y)
                    + c
                    + at(x + 1, y)
                    + at(x - 1, y + 1)
                    + at(x, y + 1)
                    + at(x + 1, y + 1))
                    / 9.0;
                if (0.2..=0.8).contains(&blur) {
                    let hp = c - blur;
                    grain_sum += hp;
                    grain_sq += hp * hp;
                    grain_n += 1;
                }
                let lap = 4.0 * c - at(x - 1, y) - at(x + 1, y) - at(x, y - 1) - at(x, y + 1);
                lap_sum += lap;
                lap_sq += lap * lap;
                lap_n += 1;
            }
        }
    }
    let grain = if grain_n > 0 {
        let mean = grain_sum / grain_n as f64;
        (grain_sq / grain_n as f64 - mean * mean).max(0.0).sqrt()
    } else {
        0.0
    };
    let sharpness = if lap_n > 0 {
        let mean = lap_sum / lap_n as f64;
        (lap_sq / lap_n as f64 - mean * mean).max(0.0)
    } else {
        0.0
    };

    Measures {
        mean_luma: lumas.iter().sum::<f64>() / n,
        black_level: percentile(&sorted, 0.05),
        highlights: percentile(&sorted, 0.95),
        mean_chroma: chroma / n,
        mean_a: a_sum / n,
        mean_b: b_sum / n,
        grain,
        sharpness,
        fireflies: count_fireflies(&lumas, w, h).0,
    }
}

fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn json_of(m: &Measures) -> Value {
    json!({
        "mean_luma": round(m.mean_luma),
        "black_level": round(m.black_level),
        "highlights": round(m.highlights),
        "mean_chroma": round(m.mean_chroma),
        "mean_a": round(m.mean_a),
        "mean_b": round(m.mean_b),
        "grain": round(m.grain),
        "sharpness": round(m.sharpness),
        "fireflies": m.fireflies,
    })
}

fn from_json(v: &Value) -> Option<Measures> {
    let m = v.get("measures").unwrap_or(v);
    let f = |k: &str| m.get(k).and_then(Value::as_f64);
    Some(Measures {
        mean_luma: f("mean_luma")?,
        black_level: f("black_level")?,
        highlights: f("highlights")?,
        mean_chroma: f("mean_chroma")?,
        mean_a: f("mean_a")?,
        mean_b: f("mean_b")?,
        grain: f("grain").unwrap_or(0.0),
        sharpness: f("sharpness").unwrap_or(0.0),
        fireflies: m.get("fireflies").and_then(Value::as_u64).unwrap_or(0),
    })
}

/// A frame, or a saved look profile (`.json`) standing in for one.
fn load(path: &PathBuf) -> Result<Measures, Value> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let text = fs::read_to_string(path).map_err(|e| io_err(path, &e))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| {
            json!({ "ok": false, "error": { "code": "BAD_PROFILE", "message": e.to_string(), "hint": "pass a profile written by --save-profile", "fix_op": null, "doc": "" } })
        })?;
        return from_json(&v).ok_or_else(|| {
            json!({ "ok": false, "error": { "code": "BAD_PROFILE", "message": "profile has no measures", "hint": "pass a profile written by --save-profile", "fix_op": null, "doc": "" } })
        });
    }
    Ok(measures(&read(path)?))
}

/// Lab b* of mid grey after `whiteBalanceGains(kelvin, 0)` (finish.ts), tabulated with the real
/// function; raising the Kelvin value warms the frame.
const WB_B: [(f64, f64); 19] = [
    (3000.0, -39.99), (3500.0, -25.92), (4000.0, -17.49), (4500.0, -11.83), (5000.0, -7.73),
    (5500.0, -4.58), (6000.0, -2.07), (6500.0, 0.0), (7000.0, 4.56), (7500.0, 6.89),
    (8000.0, 8.52), (8500.0, 9.75), (9000.0, 10.76), (9500.0, 11.59), (10000.0, 12.31),
    (10500.0, 12.94), (11000.0, 13.50), (11500.0, 14.00), (12000.0, 14.45),
];
/// Lab a* of mid grey per finish `tint` (positive is magenta).
const TINT_A: [(f64, f64); 9] = [
    (-1.0, -6.93), (-0.75, -5.38), (-0.5, -3.71), (-0.25, -1.92), (0.0, 0.0),
    (0.25, 2.07), (0.5, 4.31), (0.75, 6.74), (1.0, 9.39),
];

/// Inverse lookup in a table that rises monotonically in its second column.
fn invert(table: &[(f64, f64)], y: f64) -> f64 {
    let first = table[0];
    let last = table[table.len() - 1];
    if y <= first.1 {
        return first.0;
    }
    if y >= last.1 {
        return last.0;
    }
    for w in table.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if y >= y0 && y <= y1 {
            return x0 + (x1 - x0) * (y - y0) / (y1 - y0).max(1e-9);
        }
    }
    last.0
}

fn forward(table: &[(f64, f64)], x: f64) -> f64 {
    let first = table[0];
    let last = table[table.len() - 1];
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    for w in table.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x >= x0 && x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0).max(1e-9);
        }
    }
    last.1
}

/// Finish settings that move B (rendered at `wb`/`tint`) towards A. First-pass mapping: every
/// value is clamped to a safe range and the result should be re-measured after it is applied.
fn suggest(a: &Measures, b: &Measures, wb: f64, tint: f64) -> Value {
    let lin = srgb_to_linear;
    let ev = (lin(a.mean_luma).max(1e-4) / lin(b.mean_luma).max(1e-4)).log2().clamp(-3.0, 3.0);
    // Contrast in the finish is a power around mid grey, so it scales the log distance from the
    // mean to the highlights.
    let spread = |m: &Measures| (lin(m.highlights).max(1e-3) / lin(m.mean_luma).max(1e-3)).ln();
    let (sa, sb) = (spread(a), spread(b));
    let contrast = if sa > 0.05 && sb > 0.05 { (sa / sb).clamp(0.6, 1.6) } else { 1.0 };
    let lift = (lin(a.black_level) - lin(b.black_level)).clamp(-0.05, 0.05);
    let saturation = if b.mean_chroma > 0.5 { (a.mean_chroma / b.mean_chroma).clamp(0.5, 1.8) } else { 1.0 };
    let white_balance = invert(&WB_B, forward(&WB_B, wb) + (a.mean_b - b.mean_b)).round();
    let tint_new = invert(&TINT_A, forward(&TINT_A, tint) + (a.mean_a - b.mean_a));
    let mut post = serde_json::Map::new();
    let mut put = |k: &str, v: f64, neutral: f64, eps: f64| {
        if (v - neutral).abs() > eps {
            post.insert(k.to_string(), json!(round(v)));
        }
    };
    put("ev", ev, 0.0, 0.05);
    put("contrast", contrast, 1.0, 0.02);
    put("lift", lift, 0.0, 0.002);
    put("saturation", saturation, 1.0, 0.02);
    put("whiteBalance", white_balance, wb, 50.0);
    put("tint", tint_new, tint, 0.03);
    json!({
        "post": post,
        "applies_to": "b",
        "assumes": { "whiteBalance": wb, "tint": tint },
        "status": "to calibrate",
        "hint": "merge `post` into B's finish settings, render again and re-run look-match; repeat once if a warning remains"
    })
}

fn read(path: &PathBuf) -> Result<kinema_media::Image, Value> {
    let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
    kinema_media::image::decode_image(&bytes).map_err(|e| {
        json!({ "ok": false, "error": { "code": e.code, "message": e.message, "hint": "pass PNG, JPEG or BMP frames", "fix_op": null, "doc": "" } })
    })
}

fn warning(measure: &str, a: f64, b: f64, threshold: f64, detail: Value) -> Value {
    json!({
        "code": "TIER-MATCH",
        "severity": "warning",
        "measure": measure,
        "a": round(a),
        "b": round(b),
        "difference": round((b - a).abs()),
        "threshold": threshold,
        "status": "to calibrate",
        "detail": detail,
        "hint": "match the two shots on this measure, or make the difference a deliberate cut"
    })
}

const USAGE: &str = "kin look-match <a.png|profile.json> <b.png> [--suggest] [--wb <kelvin>] [--tint <t>] [--save-profile <out.json>]";

fn flag_value<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    argv.iter().position(|a| a == name).and_then(|i| argv.get(i + 1)).map(String::as_str)
}

pub fn cmd(argv: &[String]) -> R {
    // Flag values are not positionals.
    let mut rest: Vec<String> = Vec::new();
    let mut skip = false;
    for a in argv {
        if skip {
            skip = false;
            continue;
        }
        if matches!(a.as_str(), "--wb" | "--tint" | "--save-profile") {
            skip = true;
            continue;
        }
        rest.push(a.clone());
    }
    let pos = positionals(&rest);
    let a_path = PathBuf::from(pos.get(1).ok_or_else(|| usage(USAGE))?);
    let a = load(&a_path)?;
    let mut saved = Value::Null;
    if let Some(out) = flag_value(argv, "--save-profile") {
        let profile = json!({ "kind": "kinema-look-profile", "source": a_path.display().to_string(), "measures": json_of(&a) });
        let out = PathBuf::from(out);
        fs::write(&out, serde_json::to_string_pretty(&profile).unwrap_or_default()).map_err(|e| io_err(&out, &e))?;
        saved = json!(out.display().to_string());
        if pos.get(2).is_none() {
            return Ok(json!({ "ok": true, "saved_profile": saved, "measures": json_of(&a) }));
        }
    }
    let b_path = PathBuf::from(pos.get(2).ok_or_else(|| usage(USAGE))?);
    let b = load(&b_path)?;
    let mut findings = Vec::new();
    if (b.mean_luma - a.mean_luma).abs() > MEAN_LUMA_MAX {
        findings.push(warning("mean_luma", a.mean_luma, b.mean_luma, MEAN_LUMA_MAX, json!({})));
    }
    if (b.black_level - a.black_level).abs() > BLACK_LEVEL_MAX {
        findings.push(warning("black_level", a.black_level, b.black_level, BLACK_LEVEL_MAX, json!({})));
    }
    if (b.mean_a - a.mean_a).abs() > LAB_AB_MAX {
        findings.push(warning("mean_a", a.mean_a, b.mean_a, LAB_AB_MAX, json!({})));
    }
    if (b.mean_b - a.mean_b).abs() > LAB_AB_MAX {
        findings.push(warning("mean_b", a.mean_b, b.mean_b, LAB_AB_MAX, json!({})));
    }
    let grain_rel = (b.grain - a.grain).abs() / a.grain.max(b.grain).max(1e-9);
    if grain_rel > GRAIN_REL_MAX {
        findings.push(warning("grain", a.grain, b.grain, GRAIN_REL_MAX, json!({ "relative": round(grain_rel) })));
    }
    Ok(json!({
        "ok": true,
        "code": "TIER-MATCH",
        "a": { "file": a_path.display().to_string(), "measures": json_of(&a) },
        "b": { "file": b_path.display().to_string(), "measures": json_of(&b) },
        "differences": {
            "mean_luma": round(b.mean_luma - a.mean_luma),
            "black_level": round(b.black_level - a.black_level),
            "highlights": round(b.highlights - a.highlights),
            "mean_chroma": round(b.mean_chroma - a.mean_chroma),
            "mean_a": round(b.mean_a - a.mean_a),
            "mean_b": round(b.mean_b - a.mean_b),
            "grain_relative": round(grain_rel),
            "sharpness": round(b.sharpness - a.sharpness),
        },
        "thresholds": {
            "black_level": BLACK_LEVEL_MAX,
            "mean_luma": MEAN_LUMA_MAX,
            "lab_ab": LAB_AB_MAX,
            "grain_relative": GRAIN_REL_MAX,
            "status": "to calibrate"
        },
        "warnings": findings.len(),
        "findings": findings,
        "suggest": if argv.iter().any(|x| x == "--suggest") {
            let num = |k: &str, d: f64| flag_value(argv, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
            suggest(&a, &b, num("--wb", 6500.0), num("--tint", 0.0))
        } else {
            Value::Null
        },
        "saved_profile": saved,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-match-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &PathBuf, w: u32, h: u32, mut px: impl FnMut(u32, u32) -> [u8; 3]) {
        let mut data = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&px(x, y));
            }
        }
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&data).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn run(a: &PathBuf, b: &PathBuf) -> Value {
        let argv: Vec<String> = ["look-match".to_string(), a.display().to_string(), b.display().to_string()].to_vec();
        cmd(&argv).unwrap()
    }

    fn base(x: u32, y: u32) -> [u8; 3] {
        let v = (40 + (x * 3 + y * 2) % 160) as u8;
        [v, v.saturating_add(10), v.saturating_add(20)]
    }

    #[test]
    fn an_image_matches_itself() {
        let dir = scratch("self");
        let a = dir.join("a.png");
        write(&a, 64, 64, base);
        let out = run(&a, &a);
        assert!(out["findings"].as_array().unwrap().is_empty(), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_brightened_copy_warns_on_luma() {
        let dir = scratch("bright");
        let a = dir.join("a.png");
        let b = dir.join("b.png");
        write(&a, 64, 64, base);
        write(&b, 64, 64, |x, y| {
            let p = base(x, y);
            [p[0].saturating_add(30), p[1].saturating_add(30), p[2].saturating_add(30)]
        });
        let out = run(&a, &b);
        let measures: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["measure"].as_str().unwrap()).collect();
        assert!(measures.contains(&"mean_luma"), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn suggest_brightens_a_dark_copy_and_warms_a_cool_one() {
        let dir = scratch("suggest");
        let a = dir.join("a.png");
        let b = dir.join("b.png");
        write(&a, 64, 64, base);
        // B: darker and bluer.
        write(&b, 64, 64, |x, y| {
            let p = base(x, y);
            [(f32::from(p[0]) * 0.6) as u8, (f32::from(p[1]) * 0.62) as u8, (f32::from(p[2]) * 0.75) as u8]
        });
        let argv: Vec<String> = ["look-match", &a.display().to_string(), &b.display().to_string(), "--suggest"].iter().map(|s| s.to_string()).collect();
        let out = cmd(&argv).unwrap();
        let post = &out["suggest"]["post"];
        assert!(post["ev"].as_f64().unwrap() > 0.3, "{out}");
        assert!(post["whiteBalance"].as_f64().unwrap() > 6500.0, "{out}");
        // A profile saved from A stands in for A.
        let prof = dir.join("hero.json");
        let argv: Vec<String> = ["look-match", &a.display().to_string(), "--save-profile", &prof.display().to_string()].iter().map(|s| s.to_string()).collect();
        cmd(&argv).unwrap();
        let out2 = run(&prof, &a);
        assert!(out2["findings"].as_array().unwrap().is_empty(), "{out2}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_wb_tables_invert() {
        assert!((invert(&WB_B, forward(&WB_B, 8200.0)) - 8200.0).abs() < 1.0);
        assert!((invert(&TINT_A, forward(&TINT_A, -0.4)) + 0.4).abs() < 1e-6);
    }

    #[test]
    fn a_noisy_copy_warns_on_grain() {
        let dir = scratch("grain");
        let a = dir.join("a.png");
        let b = dir.join("b.png");
        write(&a, 64, 64, |_, _| [128, 128, 128]);
        let mut seed = 7u64;
        write(&b, 64, 64, move |_, _| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let n = ((seed >> 33) % 41) as i32 - 20;
            let v = (128 + n).clamp(0, 255) as u8;
            [v, v, v]
        });
        let out = run(&a, &b);
        let measures: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["measure"].as_str().unwrap()).collect();
        assert!(measures.contains(&"grain"), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fireflies_detects_isolated_spikes() {
        let mut lumas = vec![0.12; 16 * 16];
        assert_eq!(count_fireflies(&lumas, 16, 16).0, 0);
        lumas[5 * 16 + 5] = 1.0;
        lumas[8 * 16 + 11] = 0.98;
        let (n, spike) = count_fireflies(&lumas, 16, 16);
        assert_eq!(n, 2);
        assert!(spike > 5.0);
    }
}
