//! `kin review`: the whole film as one contact sheet, so a person (or an agent) can look at the
//! picture instead of trusting the checks.
//!
//! Every defect this project has shipped past a green `kin check` was visible in one glance: two
//! lines printed on top of each other, a card covering the type, a camera that never changes speed,
//! a title with no ending. None of them were visible in a summary. This verb exists so "look at it"
//! is a command that produces an artefact with the frame numbers attached.
//!
//! Output: a grid of evenly spaced thumbnails, each cell a composition frame, plus the JSON that
//! maps a cell to its frame and time. The cells are ordered left to right, top to bottom, with a
//! four-pixel gutter so one frame's edge is not mistaken for the next one's.
//!
//! It renders at a draft scale, so a 38 s film costs a few seconds rather than ten minutes.

use kinema_raster as raster;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

use super::{flag_f64, get, io_err, usage, Project, R, Tier};

/// Frames on one row of the sheet when the caller does not choose.
const DEFAULT_FRAMES: usize = 24;
const DEFAULT_COLUMNS: usize = 6;
const GUTTER: u32 = 4;

pub fn cmd(argv: &[String]) -> R {
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let count = doc.frame_count(&comp).map_err(|e| super::doc_err(&e))?;
    if count == 0 {
        return Err(usage("this comp has no frames to review"));
    }
    let want = flag_f64(argv, "--frames")?
        .map(|v| v.max(1.0) as usize)
        .unwrap_or(DEFAULT_FRAMES)
        .min(count as usize);
    let columns = flag_f64(argv, "--columns")?
        .map(|v| v.max(1.0) as usize)
        .unwrap_or(DEFAULT_COLUMNS)
        .min(want);
    let scale = flag_f64(argv, "--scale")?.unwrap_or(0.16).clamp(0.02, 1.0);
    let out = get(argv, "-o")
        .or_else(|| get(argv, "--out"))
        .unwrap_or("review.png")
        .to_string();

    // Evenly spaced, always including the first and last frame: the two a reviewer most often
    // forgets, and the two an ending is judged on.
    let mut frames: Vec<u32> = Vec::with_capacity(want);
    for i in 0..want {
        let f = if want == 1 {
            0
        } else {
            (i as f64 * (count as f64 - 1.0) / (want as f64 - 1.0)).round() as u32
        };
        if !frames.contains(&f) {
            frames.push(f);
        }
    }

    let tier = Tier::from_args(argv)?;
    let mut thumbs: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(frames.len());
    for &f in &frames {
        let r = tier.pixels(&doc, &comp, f, scale)?;
        thumbs.push((r.width, r.height, r.pixels));
    }
    let (tw, th) = (thumbs[0].0, thumbs[0].1);
    let cols = thumbs.len().min(columns);
    let rows = thumbs.len().div_ceil(cols);
    let w = cols as u32 * tw + (cols as u32).saturating_sub(1) * GUTTER;
    let h = rows as u32 * th + (rows as u32).saturating_sub(1) * GUTTER;
    let mut canvas = raster::Canvas::new(w, h);
    for px in canvas.data.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[24, 24, 24, 255]);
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

    let cells: Vec<Value> = frames
        .iter()
        .enumerate()
        .map(|(i, &f)| {
            json!({
                "cell": [i / cols, i % cols],
                "frame": f,
                "seconds": (doc.frame_time(f) * 1000.0).round() / 1000.0,
            })
        })
        .collect();

    Ok(json!({
        "ok": true,
        "comp": comp,
        "frames_in_comp": count,
        "fps": doc.fps.as_f64(),
        "sampled": frames.len(),
        "columns": cols,
        "rows": rows,
        "thumb": [tw, th],
        "size": [w, h],
        "cells": cells,
        "out": out,
        "tier": tier.name(),
        "next": "read the sheet with your own eyes: name what is wrong in each cell by frame, then `kin strip --around <seconds> --step 1` on the joins, then fix by frame number",
    }))
}
