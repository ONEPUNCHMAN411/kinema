//! `kin strip`: the frames around one moment, tiled into one contact strip, with the numbers a
//! flash check needs. It reads pixels, so it sees what the document checks cannot: a frame
//! that flashes white, or a frame that is blank.

use kinema_raster as raster;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

use super::{doc_err, flag_f64, get, io_err, usage, Project, Tier, R};

/// Thumbnails per row in the contact strip.
const COLUMNS: usize = 6;
/// Dark gap between thumbnails, so one frame's edge does not read as the next one's.
const GUTTER: u32 = 4;
/// A global mean-luminance step above this (0 to 1) is a flash.
const FLASH_STEP: f64 = 0.25;

pub fn cmd(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let around = flag_f64(argv, "--around")?
        .ok_or_else(|| usage("kin strip needs --around <seconds>, the moment to look at"))?;
    let scale = flag_f64(argv, "--scale")?.unwrap_or(0.2);
    let step: i64 = match get(argv, "--step") {
        Some(s) => s
            .parse()
            .map_err(|_| usage("--step expects a whole number of frames"))?,
        None => 2,
    };
    if step < 1 {
        return Err(usage("--step must be at least 1"));
    }
    let (lo, hi) = parse_range(get(argv, "--frames").unwrap_or("-12:12"))?;
    let out = get(argv, "-o")
        .or_else(|| get(argv, "--out"))
        .unwrap_or("strip.png")
        .to_string();

    let fps = doc.fps.as_f64();
    let count = doc.frame_count(&comp).map_err(|e| doc_err(&e))?;
    let center = (around * fps).round() as i64;
    let mut frames: Vec<u32> = Vec::new();
    let mut skipped: Vec<i64> = Vec::new();
    let mut k = lo;
    while k <= hi {
        let f = center + k;
        if f < 0 || (count > 0 && f >= i64::from(count)) {
            skipped.push(f);
        } else {
            frames.push(f as u32);
        }
        k += step;
    }
    if frames.is_empty() {
        return Err(usage("no frame falls inside --frames and the comp"));
    }

    let tier = Tier::from_args(argv)?;
    let mut thumbs: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(frames.len());
    for &f in &frames {
        let r = tier.pixels(&doc, &comp, f, scale)?;
        thumbs.push((r.width, r.height, r.pixels));
    }

    let lumas: Vec<f64> = thumbs.iter().map(|t| mean_luma(&t.2)).collect();
    let dead: Vec<u32> = frames
        .iter()
        .zip(&thumbs)
        .filter(|(_, t)| is_flat(&t.2))
        .map(|(f, _)| *f)
        .collect();
    // The largest step between two neighbouring samples, and the index of the later one.
    let mut largest: (f64, Option<usize>) = (0.0, None);
    for i in 1..lumas.len() {
        let s = (lumas[i] - lumas[i - 1]).abs();
        if s > largest.0 {
            largest = (s, Some(i));
        }
    }
    let flash = largest.0 > FLASH_STEP;
    let (flash_gap, flash_pair) = match largest.1 {
        Some(i) => (
            frames[i].abs_diff(frames[i - 1]),
            json!([frames[i - 1], frames[i]]),
        ),
        None => (0, Value::Null),
    };

    let (tw, th) = (thumbs[0].0, thumbs[0].1);
    let cols = thumbs.len().min(COLUMNS);
    let rows = thumbs.len().div_ceil(cols);
    let w = cols as u32 * tw + (cols as u32 - 1) * GUTTER;
    let h = rows as u32 * th + (rows as u32 - 1) * GUTTER;
    let mut canvas = raster::Canvas::new(w, h);
    for px in canvas.data.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[32, 32, 32, 255]);
    }
    for (i, (fw, fh, px)) in thumbs.iter().enumerate() {
        let ox = (i % cols) as u32 * (tw + GUTTER);
        let oy = (i / cols) as u32 * (th + GUTTER);
        let copy_w = (*fw).min(tw) as usize * 4;
        for y in 0..(*fh).min(th) {
            let src = (y * fw * 4) as usize;
            let dst = (((oy + y) * w + ox) * 4) as usize;
            canvas.data[dst..dst + copy_w].copy_from_slice(&px[src..src + copy_w]);
        }
    }
    let png = canvas
        .to_png()
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;

    let path = PathBuf::from(&out);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
    }
    fs::write(&path, &png).map_err(|e| io_err(&path, &e))?;

    Ok(json!({
        "ok": true,
        "comp": comp,
        "around": around,
        "fps": fps,
        "center_frame": center,
        "frames": frames,
        "times": frames.iter().map(|&f| doc.frame_time(f)).collect::<Vec<_>>(),
        "mean_luminance": lumas.iter().map(|l| round4(*l)).collect::<Vec<_>>(),
        "largest_luminance_step": round4(largest.0),
        "largest_step_between": flash_pair,
        "flash": flash,
        "flash_threshold": FLASH_STEP,
        "flash_gap_frames": flash_gap,
        "flash_note": if step > 1 {
            json!("sampled every --step frames: a flash shorter than the step can fall between samples; use --step 1 to see every frame")
        } else {
            Value::Null
        },
        "dead_frames": dead,
        "skipped": skipped,
        "step": step,
        "columns": cols,
        "rows": rows,
        "thumb": [tw, th],
        "size": [w, h],
        "tier": tier.name(),
        "out": out,
    }))
}

/// `a:b` frame offsets, both inclusive: `-12:12`.
fn parse_range(s: &str) -> Result<(i64, i64), Value> {
    let (a, b) = s
        .split_once(':')
        .ok_or_else(|| usage("--frames expects two offsets a:b, for example -12:12"))?;
    let lo: i64 = a
        .trim()
        .parse()
        .map_err(|_| usage("--frames: the first offset is not a whole number"))?;
    let hi: i64 = b
        .trim()
        .parse()
        .map_err(|_| usage("--frames: the second offset is not a whole number"))?;
    if hi < lo {
        return Err(usage(
            "--frames: the second offset must not be below the first",
        ));
    }
    Ok((lo, hi))
}

/// Mean Rec. 709 luma of straight RGBA pixels, from 0 (black) to 1 (white).
fn mean_luma(px: &[u8]) -> f64 {
    let n = (px.len() / 4).max(1) as f64;
    px.as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            (0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])) / 255.0
        })
        .sum::<f64>()
        / n
}

/// A frame is blank when every pixel is the same colour.
fn is_flat(px: &[u8]) -> bool {
    px.len() >= 4 && px.as_chunks::<4>().0.iter().all(|p| p == &px[..4])
}

fn round4(x: f64) -> f64 {
    (x * 10000.0).round() / 10000.0
}

#[cfg(test)]
mod tests {
    use crate::dispatch;
    use serde_json::{json, Value};
    use std::fs;

    fn call(args: &[&str]) -> Result<Value, Value> {
        let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        dispatch(&argv)
    }

    fn scratch(name: &str) -> String {
        let mut p = std::env::temp_dir();
        p.push(format!("kinema-strip-{name}-{}", std::process::id()));
        p.to_string_lossy().to_string()
    }

    fn fresh(name: &str) -> String {
        let root = scratch(name);
        let _ = fs::remove_dir_all(&root);
        call(&["new", &root]).unwrap();
        root
    }

    #[test]
    fn a_one_frame_white_flash_is_reported() {
        let root = fresh("flash");
        let ops = json!([
            {"op": "insert-layer", "comp": "main", "layer": {"id": "flash", "kind": "solid", "start": 1.0, "duration": 0.03, "solid": {"color": "#ffffff"}}, "reason": "test: one white frame"}
        ]);
        let ops_path = format!("{root}/flash.json");
        fs::write(&ops_path, ops.to_string()).unwrap();
        call(&["apply", "--project", &root, "--ops", &ops_path]).unwrap();

        let out = format!("{root}/strip.png");
        let r = call(&[
            "strip",
            "--project",
            &root,
            "--comp",
            "main",
            "--around",
            "1.0",
            "--frames",
            "-2:2",
            "--step",
            "1",
            "--scale",
            "0.1",
            "-o",
            &out,
        ])
        .unwrap();
        assert_eq!(r["frames"].as_array().unwrap().len(), 5, "{r}");
        assert_eq!(r["flash"], true, "{r}");
        assert_eq!(r["flash_gap_frames"], 1, "{r}");
        assert!(r["largest_luminance_step"].as_f64().unwrap() > 0.25, "{r}");
        assert!(
            fs::metadata(&out).unwrap().len() > 0,
            "the strip is written"
        );
        assert!(r["dead_frames"].as_array().unwrap().is_empty(), "{r}");
    }

    #[test]
    fn a_frame_of_one_flat_colour_is_dead_and_negative_frames_are_skipped() {
        let root = fresh("dead");
        let out = format!("{root}/dead.png");
        // The starter's first frames show only its background, one flat colour.
        let r = call(&[
            "strip",
            "--project",
            &root,
            "--comp",
            "main",
            "--around",
            "0.0",
            "--frames",
            "-2:2",
            "--step",
            "1",
            "--scale",
            "0.1",
            "-o",
            &out,
        ])
        .unwrap();
        assert_eq!(r["dead_frames"], json!([0, 1, 2]), "{r}");
        assert_eq!(r["skipped"], json!([-2, -1]), "{r}");
        assert_eq!(r["frames"], json!([0, 1, 2]), "{r}");
    }

    #[test]
    fn a_bad_range_is_a_typed_error() {
        let root = fresh("range");
        let out = format!("{root}/x.png");
        let e = call(&[
            "strip",
            "--project",
            &root,
            "--around",
            "0.0",
            "--frames",
            "5:-5",
            "-o",
            &out,
        ])
        .unwrap_err();
        assert_eq!(e["error"]["code"], "usage", "{e}");
    }
}
