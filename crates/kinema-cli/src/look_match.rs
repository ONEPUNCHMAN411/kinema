//! `kin look-match <a.png> <b.png>`: whether two shots could sit in the same film.
//!
//! It measures the things a colourist matches by eye: mean luma, the 5th and 95th percentile
//! (black level and highlights), mean Lab chroma and the mean a* and b*, grain, and sharpness.
//! The thresholds are first-pass numbers and are marked "to calibrate" in the output; they do not
//! pretend to be the owner's approved look.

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

/// Nearest-rank percentile of a sorted slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

struct Measures {
    mean_luma: f64,
    black_level: f64,
    highlights: f64,
    mean_chroma: f64,
    mean_a: f64,
    mean_b: f64,
    grain: f64,
    sharpness: f64,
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

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let a_path = PathBuf::from(pos.get(1).ok_or_else(|| usage("kin look-match <a.png> <b.png>"))?);
    let b_path = PathBuf::from(pos.get(2).ok_or_else(|| usage("kin look-match <a.png> <b.png>"))?);
    let a = measures(&read(&a_path)?);
    let b = measures(&read(&b_path)?);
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
        "findings": findings,
        "warnings": findings.len(),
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
}
