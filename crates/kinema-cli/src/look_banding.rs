//! `kin look-banding <frame.png>`: 8-bit staircases in the smooth dark parts of a frame.
//!
//! A band is a run of one 8-bit code value at least 12 px long next to a run that differs by
//! exactly one code. In a smooth dark gradient those runs are the visible steps. The check only
//! looks where a 3 x 3 Laplacian says the frame is smooth and where luma is under 0.35, because
//! texture and highlights hide or excuse the step. Above 20% of those pixels in staircases is a
//! warning.

use serde_json::json;
use std::fs;
use std::path::PathBuf;

use super::{io_err, positionals, usage, R};

const DARK_BELOW: f64 = 0.35;
const SMOOTH_LAPLACIAN: f64 = 0.02;
const MIN_RUN: usize = 12;
const BANDING_SHARE: f64 = 0.20;

fn luma(r: u8, g: u8, b: u8) -> f64 {
    (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)) / 255.0
}

/// Mark every pixel that belongs to a staircase, horizontally and vertically.
fn staircase_mask(codes: &[u8], w: usize, h: usize) -> Vec<bool> {
    let mut mask = vec![false; w * h];
    // Horizontal runs.
    for y in 0..h {
        let mut runs: Vec<(usize, usize, u8)> = Vec::new();
        let mut start = 0usize;
        for x in 1..=w {
            if x == w || codes[y * w + x] != codes[y * w + start] {
                if x - start >= MIN_RUN {
                    runs.push((start, x, codes[y * w + start]));
                }
                start = x;
            }
        }
        for pair in runs.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.2.abs_diff(b.2) == 1 {
                for x in a.0..a.1 {
                    mask[y * w + x] = true;
                }
                for x in b.0..b.1 {
                    mask[y * w + x] = true;
                }
            }
        }
    }
    // Vertical runs.
    for x in 0..w {
        let mut runs: Vec<(usize, usize, u8)> = Vec::new();
        let mut start = 0usize;
        for y in 1..=h {
            if y == h || codes[y * w + x] != codes[start * w + x] {
                if y - start >= MIN_RUN {
                    runs.push((start, y, codes[start * w + x]));
                }
                start = y;
            }
        }
        for pair in runs.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.2.abs_diff(b.2) == 1 {
                for y in a.0..a.1 {
                    mask[y * w + x] = true;
                }
                for y in b.0..b.1 {
                    mask[y * w + x] = true;
                }
            }
        }
    }
    mask
}

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let path = PathBuf::from(
        pos.get(1)
            .ok_or_else(|| usage("kin look-banding <frame.png>"))?,
    );
    let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
    let img = kinema_media::image::decode_image(&bytes).map_err(|e| {
        json!({ "ok": false, "error": { "code": e.code, "message": e.message, "hint": "pass PNG, JPEG or BMP frames", "fix_op": null, "doc": "" } })
    })?;
    let (w, h) = (img.width as usize, img.height as usize);
    let mut lumas = Vec::with_capacity(w * h);
    let mut codes = Vec::with_capacity(w * h);
    for px in img.rgba.as_chunks::<4>().0 {
        let l = luma(px[0], px[1], px[2]);
        lumas.push(l);
        codes.push((l * 255.0).round().clamp(0.0, 255.0) as u8);
    }
    let mask = staircase_mask(&codes, w, h);
    let mut smooth_dark = 0usize;
    let mut in_staircase = 0usize;
    if w >= 3 && h >= 3 {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let c = lumas[y * w + x];
                if c >= DARK_BELOW {
                    continue;
                }
                let lap = 4.0 * c
                    - lumas[(y - 1) * w + x]
                    - lumas[(y + 1) * w + x]
                    - lumas[y * w + x - 1]
                    - lumas[y * w + x + 1];
                if lap.abs() > SMOOTH_LAPLACIAN {
                    continue;
                }
                smooth_dark += 1;
                if mask[y * w + x] {
                    in_staircase += 1;
                }
            }
        }
    }
    let share = if smooth_dark > 0 {
        in_staircase as f64 / smooth_dark as f64
    } else {
        0.0
    };
    let mut findings = Vec::new();
    if share > BANDING_SHARE {
        findings.push(json!({
            "code": "BANDING",
            "severity": "warning",
            "measure": "staircase_share",
            "value": (share * 10_000.0).round() / 10_000.0,
            "threshold": BANDING_SHARE,
            "hint": "dither the gradient before the 8-bit quantise, or lift the shadows so the step lands where the eye is not looking"
        }));
    }
    Ok(json!({
        "ok": true,
        "code": "BANDING",
        "file": path.display().to_string(),
        "share": (share * 10_000.0).round() / 10_000.0,
        "smooth_dark_pixels": smooth_dark,
        "staircase_pixels": in_staircase,
        "thresholds": {
            "dark_below": DARK_BELOW,
            "smooth_laplacian": SMOOTH_LAPLACIAN,
            "min_run_px": MIN_RUN,
            "banding_share": BANDING_SHARE
        },
        "findings": findings,
        "warnings": findings.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-banding-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_gray(path: &PathBuf, w: u32, h: u32, mut value: impl FnMut(u32, u32) -> u8) {
        let mut data = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                let v = value(x, y);
                data.extend_from_slice(&[v, v, v]);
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

    fn run(path: &PathBuf) -> Value {
        let argv: Vec<String> = ["look-banding".to_string(), path.display().to_string()].to_vec();
        cmd(&argv).unwrap()
    }

    #[test]
    fn a_dark_eight_bit_gradient_warns() {
        let dir = scratch("gradient");
        let path = dir.join("gradient.png");
        // Two sawtooths of 79 code steps over 960 px: runs of about 12 px, right at the detector's
        // minimum, so the dither in the second test can actually break them.
        write_gray(&path, 1920, 32, |x, _| {
            (10.0 + (x % 960) as f64 * 79.0 / 959.0).round() as u8
        });
        let out = run(&path);
        let codes: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"BANDING"), "{out}");
        assert!(out["share"].as_f64().unwrap() > 0.2, "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn triangular_dither_before_quantising_removes_the_staircase() {
        let dir = scratch("dither");
        let path = dir.join("dither.png");
        let mut seed = 11u64;
        let mut noise = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let a = ((seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0;
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let b = ((seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0;
            (a + b) * 0.25
        };
        write_gray(&path, 1920, 32, |x, _| {
            (10.0 + (x % 960) as f64 * 79.0 / 959.0 + noise())
                .round()
                .clamp(0.0, 255.0) as u8
        });
        let out = run(&path);
        assert!(out["findings"].as_array().unwrap().is_empty(), "{out}");
        assert!(out["share"].as_f64().unwrap() <= 0.2, "{out}");
        let _ = fs::remove_dir_all(&dir);
    }
}
