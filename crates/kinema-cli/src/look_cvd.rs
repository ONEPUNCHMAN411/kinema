//! `kin look-cvd <frame.png>`: whether the frame's own colours survive colour-blindness.
//!
//! The six most common colours come from the existing palette extractor. Protanopia and
//! deuteranopia are simulated with the severity-1.0 matrices of Machado, Oliveira and Fernandes
//! (2009), "A Physiologically-based Model for Simulation of Color Vision Deficiency", applied in
//! linear RGB. A pair that is distinct normally (CIE76 delta E above 20) but collapses under a
//! simulation (delta E below 10) is a warning: the distinction the frame relies on is not there
//! for every viewer.

use kinema_doc::Rgba;
use kinema_palette::extract::{from_png, Options};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

use super::{get, io_err, positionals, usage, R};

/// Machado et al. 2009, severity 1.0, protanopia (red-blind). Row-major, linear RGB.
const PROTANOPIA: [[f64; 3]; 3] = [
    [0.152_286, 1.052_583, -0.204_868],
    [0.114_503, 0.786_281, 0.099_216],
    [-0.003_882, -0.048_116, 1.051_998],
];

/// Machado et al. 2009, severity 1.0, deuteranopia (green-blind). Row-major, linear RGB.
const DEUTERANOPIA: [[f64; 3]; 3] = [
    [0.367_322, 0.860_646, -0.227_968],
    [0.280_085, 0.672_501, 0.047_413],
    [-0.011_820, 0.042_940, 0.968_881],
];

fn linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn rgb_linear(c: Rgba) -> [f64; 3] {
    [
        linear(f64::from(c.r) / 255.0),
        linear(f64::from(c.g) / 255.0),
        linear(f64::from(c.b) / 255.0),
    ]
}

fn simulate(linear_rgb: [f64; 3], m: &[[f64; 3]; 3]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (i, row) in m.iter().enumerate() {
        out[i] = (row[0] * linear_rgb[0] + row[1] * linear_rgb[1] + row[2] * linear_rgb[2])
            .clamp(0.0, 1.0);
    }
    out
}

/// CIE Lab (D65) from linear RGB.
fn lab(linear_rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = linear_rgb;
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

fn delta_e(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (lab(a), lab(b));
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

fn round(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The warnings for a set of colours, largest share first. Pure, so the matrices and the
/// thresholds are testable without an image.
pub fn findings_for(colours: &[(Rgba, f64)]) -> Vec<Value> {
    let mut out = Vec::new();
    for i in 0..colours.len() {
        for j in (i + 1)..colours.len() {
            let (a, b) = (colours[i].0, colours[j].0);
            let (la, lb) = (rgb_linear(a), rgb_linear(b));
            let normal = delta_e(la, lb);
            if normal <= 20.0 {
                continue;
            }
            let protan = delta_e(simulate(la, &PROTANOPIA), simulate(lb, &PROTANOPIA));
            let deuter = delta_e(simulate(la, &DEUTERANOPIA), simulate(lb, &DEUTERANOPIA));
            let mut simulations = Vec::new();
            if protan < 10.0 {
                simulations.push("protanopia");
            }
            if deuter < 10.0 {
                simulations.push("deuteranopia");
            }
            if simulations.is_empty() {
                continue;
            }
            out.push(json!({
                "code": "CVD-CONTRAST",
                "severity": "warning",
                "pair": [a.to_hex(), b.to_hex()],
                "normal_delta_e": round(normal),
                "protanopia_delta_e": round(protan),
                "deuteranopia_delta_e": round(deuter),
                "simulations": simulations,
                "hint": "these two colours are distinct to most viewers but collapse under a colour-vision deficiency; separate them by lightness or shape as well as hue"
            }));
        }
    }
    out
}

fn image_path(pos: &[String]) -> Result<PathBuf, Value> {
    Ok(PathBuf::from(
        pos.get(1)
            .ok_or_else(|| usage("kin look-cvd <frame.png> [--pairs auto]"))?,
    ))
}

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let path = image_path(&pos)?;
    let pairs = get(argv, "--pairs").unwrap_or("auto");
    if pairs != "auto" {
        return Err(usage("--pairs is `auto`: every pair of the six most common colours is measured"));
    }
    let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
    let options = Options {
        clusters: 6,
        ..Options::default()
    };
    let extraction = from_png(&bytes, &options).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": e.code,
                "message": e.message,
                "hint": e.hint,
                "fix_op": null,
                "doc": ""
            }
        })
    })?;
    let colours: Vec<(Rgba, f64)> = extraction
        .clusters
        .iter()
        .map(|c| (c.color, c.share))
        .collect();
    let findings = findings_for(&colours);
    Ok(json!({
        "ok": true,
        "code": "CVD-CONTRAST",
        "file": path.display().to_string(),
        "colours": colours.iter().map(|(c, share)| json!({ "hex": c.to_hex(), "share": (share * 10_000.0).round() / 10_000.0 })).collect::<Vec<_>>(),
        "findings": findings,
        "warnings": findings.len(),
        "method": "Machado, Oliveira and Fernandes (2009) severity-1.0 matrices in linear RGB; CIE76 delta E in CIE Lab D65",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_and_green_collapse_under_deuteranopia() {
        // 255,0,0 and 0,200,0 are far apart normally but about 9 delta E apart under deuteranopia.
        let findings = findings_for(&[
            (Rgba::opaque(255, 0, 0), 0.5),
            (Rgba::opaque(0, 200, 0), 0.5),
        ]);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0]["code"], json!("CVD-CONTRAST"));
        assert!(findings[0]["normal_delta_e"].as_f64().unwrap() > 20.0);
        assert!(findings[0]["deuteranopia_delta_e"].as_f64().unwrap() < 10.0);
        assert!(findings[0]["simulations"]
            .as_array()
            .unwrap()
            .contains(&json!("deuteranopia")));
    }

    #[test]
    fn blue_and_yellow_stay_apart() {
        let findings = findings_for(&[
            (Rgba::opaque(0, 0, 255), 0.5),
            (Rgba::opaque(255, 255, 0), 0.5),
        ]);
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn an_image_reaches_the_same_answer() {
        let dir = std::env::temp_dir().join(format!("kin-cvd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("swatches.png");
        let (w, h) = (200u32, 100u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for x in 0..w {
            let c = if x < w / 2 {
                [255, 0, 0, 255]
            } else {
                [0, 200, 0, 255]
            };
            for _ in 0..h {
                rgba.extend_from_slice(&c);
            }
        }
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
        fs::write(&path, bytes).unwrap();
        let argv: Vec<String> = [
            "look-cvd".to_string(),
            path.display().to_string(),
        ]
        .to_vec();
        let out = cmd(&argv).unwrap();
        assert!(!out["findings"].as_array().unwrap().is_empty(), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }
}
