//! `kin qc`: measurements on a rendered PNG sequence.
//!
//! `qc flash` is the WCAG 2.3.1 general flash check. It reads the frames a bake writes
//! (`frame-NNNNNN.png`, or `frame_NNNNNN.png` from `kin render`), downsamples each frame to a
//! 64 x 36 grid of mean linear luminance, and counts opposing full-frame transitions. A frame
//! flashes when the cells that changed by at least 0.10 in linear luminance (with the darker of
//! the pair below 0.80) cover at least 11.1% of the frame: the WCAG reference area of
//! 341 x 256 px on 1024 x 768, about 10 degrees of view. More than three flashes in any sliding
//! one-second window is an error.
//!
//! The red-flash threshold is deliberately not implemented here. It is a separate clause of
//! WCAG 2.3.1 with its own luminance and area figures; the official W3C text must be read before
//! that threshold is added, rather than guessing it from the general-flash numbers.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

use super::{get, io_err, positionals, usage, R};

/// The analysis grid. A cell is the mean linear luminance of the pixels it covers.
const GRID_W: usize = 64;
const GRID_H: usize = 36;
/// A cell changed when the luminance step is at least this much.
const STEP: f64 = 0.10;
/// A transition only counts when the darker side is below this luminance.
const DARK_BELOW: f64 = 0.80;
/// The changed area that makes a frame a flash (WCAG 2.3.1: 341 x 256 on 1024 x 768).
const FLASH_AREA: f64 = 0.111;
/// More flashes than this in one second is an error.
const MAX_FLASHES_PER_SECOND: usize = 3;

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(1).map(String::as_str).unwrap_or("") {
        "flash" => flash(argv, &pos),
        "frames" => frames(argv, &pos),
        other => Err(usage(&format!(
            "qc is flash or frames, not `{other}`; try `kin qc flash <frames-dir> --fps 30`"
        ))),
    }
}

/// A frame number from `frame-000123.png` or `frame_00123.png`.
fn frame_number(name: &str) -> Option<u32> {
    let stem = name.strip_suffix(".png").or_else(|| name.strip_suffix(".PNG"))?;
    let digits = stem
        .strip_prefix("frame-")
        .or_else(|| stem.strip_prefix("frame_"))?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Every frame in the folder, by number. A gap is left for `qc frames` to report.
pub fn list_frames(dir: &Path) -> Result<Vec<(u32, PathBuf)>, Value> {
    let rd = fs::read_dir(dir).map_err(|e| io_err(dir, &e))?;
    let mut frames = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(n) = frame_number(&name) {
            frames.push((n, entry.path()));
        }
    }
    frames.sort_by_key(|(n, _)| *n);
    if frames.is_empty() {
        return Err(usage(&format!(
            "no frame-NNNNNN.png files in `{}`",
            dir.display()
        )));
    }
    Ok(frames)
}

fn decode(path: &Path) -> Result<kinema_media::Image, Value> {
    let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
    kinema_media::image::decode_image(&bytes).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": e.code,
                "message": e.message,
                "hint": "qc reads PNG, JPEG or BMP frames; re-export the sequence as PNG",
                "fix_op": null,
                "doc": ""
            }
        })
    })
}

/// sRGB encoded value (0-1) to linear light.
fn linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Mean linear luminance per cell of the fixed grid.
fn grid_of(img: &kinema_media::Image) -> Vec<f64> {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut sums = vec![0.0f64; GRID_W * GRID_H];
    let mut counts = vec![0u32; GRID_W * GRID_H];
    if w == 0 || h == 0 {
        return sums;
    }
    for y in 0..h {
        let cy = (y * GRID_H / h).min(GRID_H - 1);
        for x in 0..w {
            let cx = (x * GRID_W / w).min(GRID_W - 1);
            let i = (y * w + x) * 4;
            let r = linear(f64::from(img.rgba[i]) / 255.0);
            let g = linear(f64::from(img.rgba[i + 1]) / 255.0);
            let b = linear(f64::from(img.rgba[i + 2]) / 255.0);
            let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let cell = cy * GRID_W + cx;
            sums[cell] += l;
            counts[cell] += 1;
        }
    }
    for (s, c) in sums.iter_mut().zip(counts.iter()) {
        if *c > 0 {
            *s /= f64::from(*c);
        }
    }
    sums
}

/// The changed area and its direction: (up area, down area) as fractions of the frame.
fn transition(a: &[f64], b: &[f64]) -> (f64, f64) {
    let mut up = 0usize;
    let mut down = 0usize;
    for (l0, l1) in a.iter().zip(b.iter()) {
        if (l1 - l0).abs() >= STEP && l0.min(*l1) < DARK_BELOW {
            if l1 > l0 {
                up += 1;
            } else {
                down += 1;
            }
        }
    }
    let n = a.len().max(1) as f64;
    (up as f64 / n, down as f64 / n)
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// `kin qc flash <frames-dir> --fps <n>`.
fn flash(argv: &[String], pos: &[String]) -> R {
    let dir = PathBuf::from(
        pos.get(2)
            .ok_or_else(|| usage("kin qc flash <frames-dir> --fps <n>"))?,
    );
    let fps: f64 = get(argv, "--fps")
        .ok_or_else(|| usage("kin qc flash needs --fps <n>"))?
        .parse()
        .map_err(|_| usage("--fps expects a number, e.g. --fps 30"))?;
    if !(fps.is_finite() && fps > 0.0) {
        return Err(usage("--fps must be above zero"));
    }
    let frames = list_frames(&dir)?;
    let mut grids = Vec::with_capacity(frames.len());
    for (_, path) in &frames {
        grids.push(grid_of(&decode(path)?));
    }

    // A flash is an up transition followed by a down one, or the reverse. A same-direction
    // transition does not make a flash on its own, so only opposing pairs are counted.
    let mut events: Vec<(u32, bool)> = Vec::new();
    for (k, pair) in grids.windows(2).enumerate() {
        let (up, down) = transition(&pair[0], &pair[1]);
        if up + down >= FLASH_AREA {
            events.push((frames[k + 1].0, up >= down));
        }
    }
    // Keep the transitions that reverse direction (the first one always counts): a run of
    // same-direction steps is one change, not several. A flash is a PAIR of opposing
    // transitions, so a window's flash count is its opposing transitions halved. Counting every
    // reversal as a whole flash would fail sequences at half the WCAG rate.
    let mut opposing: Vec<u32> = Vec::new();
    let mut last: Option<bool> = None;
    for (frame, up) in &events {
        if last != Some(*up) {
            opposing.push(*frame);
        }
        last = Some(*up);
    }

    let last_frame = frames.last().map(|(n, _)| *n).unwrap_or(0);
    let max_transitions = 2 * MAX_FLASHES_PER_SECOND;
    let mut windows: Vec<Value> = Vec::new();
    let mut worst = (0.0f64, 0usize);
    let mut open: Option<(f64, usize)> = None;
    // One-second windows in whole frames: float second edges let rounding pull a frame in.
    let window = (fps.round() as u32).max(1);
    for start in 0..=last_frame {
        let a = start as f64 / fps;
        let count = opposing.iter().filter(|f| **f >= start && **f < start + window).count();
        if count > worst.1 {
            worst = (a, count);
        }
        // Merge consecutive failing window starts into one reported span with its peak.
        if count > max_transitions {
            open = Some(match open {
                Some((s, peak)) => (s, peak.max(count)),
                None => (a, count),
            });
        } else if let Some((s, peak)) = open.take() {
            windows.push(json!({ "start_s": round(s), "flashes": peak as f64 / 2.0, "transitions": peak }));
        }
    }
    if let Some((s, peak)) = open {
        windows.push(json!({ "start_s": round(s), "flashes": peak as f64 / 2.0, "transitions": peak }));
    }

    Ok(json!({
        "ok": worst.1 <= max_transitions,
        "code": "FLASH-SAFETY",
        "fps": fps,
        "frames": frames.len(),
        "windows": windows,
        "worst": { "start_s": round(worst.0), "flashes": worst.1 as f64 / 2.0, "transitions": worst.1 },
        "thresholds": {
            "step": STEP,
            "darker_below": DARK_BELOW,
            "flash_area": FLASH_AREA,
            "max_per_second": MAX_FLASHES_PER_SECOND,
            "red_flash": "not implemented: the official W3C red-flash threshold must be read before it is added"
        }
    }))
}

/// SMPTE-style HH:MM:SS:FF for a frame at `fps`.
fn timecode(frame: u32, fps: f64) -> String {
    let total = f64::from(frame) / fps;
    let h = (total / 3600.0).floor() as u32;
    let m = ((total / 60.0).floor() as u32) % 60;
    let s = total.floor() as u32 % 60;
    let ff = ((total - total.floor()) * fps).round() as u32;
    format!("{h:02}:{m:02}:{s:02}:{ff:02}")
}

fn finding(code: &str, severity: &str, frame: u32, fps: f64, message: String, extra: Value) -> Value {
    let mut out = json!({
        "code": code,
        "severity": severity,
        "frame": frame,
        "timecode": timecode(frame, fps),
        "message": message,
    });
    if let (Some(dst), Some(src)) = (out.as_object_mut(), extra.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    out
}

/// Mean Rec.709 luma of an 8-bit RGBA frame, 0-255.
fn mean_luma(img: &kinema_media::Image) -> f64 {
    let n = (img.width as usize * img.height as usize).max(1);
    let mut sum = 0.0f64;
    for px in img.rgba.as_chunks::<4>().0 {
        sum += 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    }
    sum / n as f64
}

/// `kin qc frames <frames-dir> --fps <n> [--audio <wav>]`.
fn frames(argv: &[String], pos: &[String]) -> R {
    let dir = PathBuf::from(
        pos.get(2)
            .ok_or_else(|| usage("kin qc frames <frames-dir> --fps <n> [--audio <wav>]"))?,
    );
    let fps: f64 = get(argv, "--fps")
        .ok_or_else(|| usage("kin qc frames needs --fps <n>"))?
        .parse()
        .map_err(|_| usage("--fps expects a number, e.g. --fps 30"))?;
    if !(fps.is_finite() && fps > 0.0) {
        return Err(usage("--fps must be above zero"));
    }
    let frames = list_frames(&dir)?;
    let mut findings = Vec::new();

    // Gaps first: a missing frame is a structural error, whatever the frames that remain show.
    let mut expected = 0u32;
    for (n, _) in &frames {
        if *n > expected {
            findings.push(finding(
                "QC-GAP",
                "error",
                expected,
                fps,
                format!("frames {expected}-{} are missing", n - 1),
                json!({ "from": expected, "to": n - 1, "missing": n - expected }),
            ));
        }
        expected = n.saturating_add(1);
    }

    let mut previous: Option<String> = None;
    let mut run_start = 0u32;
    let mut run_len = 0usize;
    let mut run_black = false;
    let push_run = |findings: &mut Vec<Value>, start: u32, len: usize, black: bool| {
        if len >= 3 && !black {
            findings.push(finding(
                "QC-FROZEN",
                "warning",
                start,
                fps,
                format!("frames {start}-{} are byte-identical and not black", start + len as u32 - 1),
                json!({ "frames": len, "from": start, "to": start + len as u32 - 1 }),
            ));
        }
    };
    for (n, path) in &frames {
        let img = decode(path)?;
        let mean = mean_luma(&img);
        if mean < 2.0 {
            findings.push(finding(
                "QC-BLACK",
                "error",
                *n,
                fps,
                format!("frame {n} is black (mean luma {mean:.2})"),
                json!({ "mean_luma": (mean * 100.0).round() / 100.0 }),
            ));
        }
        let digest = blake3::hash(&img.rgba).to_hex().to_string();
        let black = mean < 2.0;
        match &previous {
            Some(prev) if prev == &digest && run_black == black => run_len += 1,
            _ => {
                if previous.is_some() {
                    push_run(&mut findings, run_start, run_len, run_black);
                }
                run_start = *n;
                run_len = 1;
                run_black = black;
                previous = Some(digest);
            }
        }
    }
    if previous.is_some() {
        push_run(&mut findings, run_start, run_len, run_black);
    }

    if let Some(audio_path) = get(argv, "--audio") {
        let path = PathBuf::from(audio_path);
        let bytes = fs::read(&path).map_err(|e| io_err(&path, &e))?;
        let wav = kinema_audio::parse_wav(&bytes)
            .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
        match kinema_audio::integrated_lufs(&wav) {
            Some(lufs) if (lufs - (-14.0)).abs() <= 1.0 => {}
            Some(lufs) => findings.push(finding(
                "QC-LOUDNESS",
                "warning",
                0,
                fps,
                format!("integrated loudness {lufs:.1} LUFS is outside -14 +/- 1 LUFS"),
                json!({ "lufs": (lufs * 10.0).round() / 10.0, "target": -14.0, "tolerance": 1.0 }),
            )),
            None => findings.push(finding(
                "QC-LOUDNESS",
                "warning",
                0,
                fps,
                "integrated loudness could not be measured (silent or too short)".into(),
                json!({ "lufs": Value::Null, "target": -14.0, "tolerance": 1.0 }),
            )),
        }
        match kinema_audio::hear::true_peak_dbtp(&wav) {
            Some(tp) if tp <= -1.0 => {}
            Some(tp) => findings.push(finding(
                "QC-TRUEPEAK",
                "warning",
                0,
                fps,
                format!("true peak {tp:.2} dBTP is above -1 dBTP"),
                json!({ "true_peak_dbtp": (tp * 100.0).round() / 100.0, "limit": -1.0 }),
            )),
            None => {}
        }
        if wav.channels == 2 {
            let stereo = kinema_audio::integrated_lufs(&wav);
            let mono = kinema_audio::Wav {
                sample_rate: wav.sample_rate,
                channels: 1,
                bits: wav.bits,
                format: wav.format,
                samples: wav
                    .samples
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| (p[0] + p[1]) * 0.5)
                    .collect(),
            };
            let mono_lufs = kinema_audio::integrated_lufs(&mono);
            // BS.1770 sums the power of both channels, so an identical L/R pair reads about
            // 3.01 dB louder than either channel alone. A mono sum of the same pair is one
            // channel, so subtract that inherent gain before calling the difference a loss;
            // what remains is the phase cancellation the check is for.
            const STEREO_SUM_GAIN_DB: f64 = 3.0103;
            let loss = match (stereo, mono_lufs) {
                (Some(s), Some(m)) => Some(s - (m + STEREO_SUM_GAIN_DB)),
                (Some(_), None) => Some(f64::INFINITY),
                _ => None,
            };
            if let Some(loss) = loss.filter(|l| *l > 3.0) {
                findings.push(finding(
                    "QC-MONO",
                    "warning",
                    0,
                    fps,
                    format!("the mono sum loses {loss:.1} dB of loudness against the stereo mix"),
                    json!({ "loss_db": if loss.is_finite() { json!((loss * 10.0).round() / 10.0) } else { Value::Null }, "limit_db": 3.0 }),
                ));
            }
        }
        // The picture's length is its timeline (frame 0 to the last frame number), so missing
        // frames, already reported as QC-GAP, do not also shorten the expected audio.
        let span = frames.last().map_or(0, |(n, _)| *n as usize + 1);
        let expected_s = span as f64 / fps;
        if (wav.duration() - expected_s).abs() > 1.0 / fps {
            findings.push(finding(
                "QC-DURATION",
                "warning",
                0,
                fps,
                format!("audio is {:.3} s for {expected_s:.3} s of frames", wav.duration()),
                json!({ "audio_s": (wav.duration() * 1000.0).round() / 1000.0, "frames_s": (expected_s * 1000.0).round() / 1000.0, "one_frame_s": 1.0 / fps }),
            ));
        }
    }

    let errors = findings.iter().filter(|f| f["severity"] == json!("error")).count();
    let warnings = findings.len() - errors;
    Ok(json!({
        "ok": errors == 0,
        "errors": errors,
        "warnings": warnings,
        "findings": findings,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-qc-flash-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_png(dir: &Path, n: u32, w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) {
        let mut data = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&pixel(x, y));
            }
        }
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(&data).unwrap();
        }
        fs::write(dir.join(format!("frame-{n:06}.png")), bytes).unwrap();
    }

    fn run(dir: &Path, fps: f64) -> Value {
        let argv: Vec<String> = [
            "qc".to_string(),
            "flash".to_string(),
            dir.display().to_string(),
            "--fps".to_string(),
            fps.to_string(),
        ]
        .to_vec();
        cmd(&argv).unwrap()
    }

    fn run_frames(dir: &Path, fps: f64, audio: Option<&Path>) -> Value {
        let mut argv = vec![
            "qc".to_string(),
            "frames".to_string(),
            dir.display().to_string(),
            "--fps".to_string(),
            fps.to_string(),
        ];
        if let Some(a) = audio {
            argv.push("--audio".into());
            argv.push(a.display().to_string());
        }
        cmd(&argv).unwrap()
    }

    fn write_wav(path: &Path, wav: &kinema_audio::Wav) {
        let bytes = kinema_audio::wavwrite::write_wav(wav, 32).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn sine(rate: u32, secs: f64, hz: f64, amp: f64, phase: f64, channels: u16) -> kinema_audio::Wav {
        let n = (secs * f64::from(rate)) as usize;
        let mut samples = Vec::with_capacity(n * usize::from(channels));
        for i in 0..n {
            let v = (amp * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate) + phase).sin()) as f32;
            for _ in 0..channels {
                samples.push(v);
            }
        }
        kinema_audio::Wav {
            sample_rate: rate,
            channels,
            bits: 32,
            format: kinema_audio::SampleFormat::Float,
            samples,
        }
    }

    fn varying_frames(dir: &Path, count: u32) {
        for n in 0..count {
            let v = (120 + n % 20) as u8;
            write_png(dir, n, 64, 36, move |_, _| [v, v, v]);
        }
    }

    #[test]
    fn black_and_gap_are_errors() {
        let dir = scratch("black-gap");
        write_png(&dir, 0, 64, 36, |_, _| [100, 100, 100]);
        write_png(&dir, 1, 64, 36, |_, _| [0, 0, 0]);
        write_png(&dir, 3, 64, 36, |_, _| [140, 140, 140]);
        let out = run_frames(&dir, 30.0, None);
        assert_eq!(out["ok"], json!(false), "{out}");
        let codes: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"QC-BLACK"), "{out}");
        assert!(codes.contains(&"QC-GAP"), "{out}");
        assert!(out["findings"].as_array().unwrap().iter().any(|f| f["code"] == "QC-BLACK" && f["severity"] == "error"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_three_frame_hold_is_frozen() {
        let dir = scratch("frozen");
        for n in 0..6u32 {
            let v = if (1..=3).contains(&n) { 100 } else { 120 + n as u8 };
            write_png(&dir, n, 64, 36, move |_, _| [v, v, v]);
        }
        let out = run_frames(&dir, 30.0, None);
        let frozen: Vec<&Value> = out["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "QC-FROZEN").collect();
        assert_eq!(frozen.len(), 1, "{out}");
        assert_eq!(frozen[0]["severity"], json!("warning"));
        assert_eq!(frozen[0]["frames"], json!(3));
        assert_eq!(frozen[0]["timecode"], json!("00:00:00:01"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_codes_fire_on_their_own_faults() {
        let dir = scratch("audio");
        varying_frames(&dir, 30);
        let loud = dir.join("loud.wav");
        write_wav(&loud, &sine(48_000, 1.0, 1000.0, 0.5, 0.0, 2));
        let out = run_frames(&dir, 30.0, Some(&loud));
        let codes: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"QC-LOUDNESS"), "{out}");

        let peak = dir.join("peak.wav");
        write_wav(&peak, &sine(48_000, 1.0, 12_000.0, 0.95, std::f64::consts::FRAC_PI_4, 2));
        let out = run_frames(&dir, 30.0, Some(&peak));
        let codes: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"QC-TRUEPEAK"), "{out}");

        let mono = dir.join("mono.wav");
        write_wav(&mono, &sine(48_000, 1.0, 1000.0, 0.5, 0.0, 2));
        // Out of phase: the stereo file has loudness, the mono sum is silence.
        let mut w = kinema_audio::parse_wav(&fs::read(&mono).unwrap()).unwrap();
        for frame in w.samples.as_chunks_mut::<2>().0 {
            frame[1] = -frame[0];
        }
        write_wav(&mono, &w);
        let out = run_frames(&dir, 30.0, Some(&mono));
        let codes: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"QC-MONO"), "{out}");

        let short = dir.join("short.wav");
        write_wav(&short, &sine(48_000, 0.5, 1000.0, 0.5, 0.0, 2));
        let out = run_frames(&dir, 30.0, Some(&short));
        let codes: Vec<&str> = out["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"QC-DURATION"), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_clean_sequence_with_a_minus_fourteen_lufs_sine_passes() {
        let dir = scratch("clean");
        varying_frames(&dir, 30);
        let audio = dir.join("clean.wav");
        // Two identical channels: BS.1770 sums them, so a stereo sine at amplitude A reads
        // about 20 log10(A) LUFS. 0.2 is -14 LUFS.
        let wav = sine(48_000, 1.0, 1000.0, 0.2, 0.0, 2);
        let measured = kinema_audio::integrated_lufs(&wav).expect("a measured sine");
        assert!((measured - (-14.0)).abs() <= 1.0, "test sine is {measured} LUFS");
        write_wav(&audio, &wav);
        let out = run_frames(&dir, 30.0, Some(&audio));
        assert_eq!(out["ok"], json!(true), "{out}");
        assert_eq!(out["errors"], json!(0), "{out}");
        assert_eq!(out["warnings"], json!(0), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fast_full_frame_toggling_fails() {
        let dir = scratch("fast");
        for n in 0..60u32 {
            let white = (n / 3) % 2 == 0;
            let v = if white { 255 } else { 0 };
            write_png(&dir, n, 64, 36, move |_, _| [v, v, v]);
        }
        let out = run(&dir, 30.0);
        assert_eq!(out["ok"], json!(false), "{out}");
        assert_eq!(out["code"], json!("FLASH-SAFETY"));
        assert!(out["worst"]["flashes"].as_f64().unwrap() > 3.0, "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn slow_toggling_passes() {
        let dir = scratch("slow");
        for n in 0..90u32 {
            let white = (n / 15) % 2 == 0;
            let v = if white { 255 } else { 0 };
            write_png(&dir, n, 64, 36, move |_, _| [v, v, v]);
        }
        let out = run(&dir, 30.0);
        assert_eq!(out["ok"], json!(true), "{out}");
        assert!(out["worst"]["flashes"].as_f64().unwrap() <= 3.0, "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_small_patch_is_under_the_area_threshold() {
        let dir = scratch("patch");
        // 14 x 14 cells of a 64 x 36 grid is 8.5% of the frame, under the 11.1% flash area.
        for n in 0..60u32 {
            let white = (n / 3) % 2 == 0;
            let v = if white { 255 } else { 0 };
            write_png(&dir, n, 640, 360, move |x, y| {
                let inside = (180..320).contains(&x) && (110..250).contains(&y);
                if inside {
                    [v, v, v]
                } else {
                    [128, 128, 128]
                }
            });
        }
        let out = run(&dir, 30.0);
        assert_eq!(out["ok"], json!(true), "{out}");
        assert_eq!(out["worst"]["flashes"], json!(0.0), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dim_change_is_under_the_step_threshold() {
        let dir = scratch("dim");
        // sRGB values whose linear luminance is about 0.05 and 0.12: a 0.07 step.
        for n in 0..60u32 {
            let v = if (n / 3) % 2 == 0 { 62 } else { 97 };
            write_png(&dir, n, 64, 36, move |_, _| [v, v, v]);
        }
        let out = run(&dir, 30.0);
        assert_eq!(out["ok"], json!(true), "{out}");
        assert_eq!(out["worst"]["flashes"], json!(0.0), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    fn toggle(name: &str, period: u32) -> Value {
        let dir = scratch(name);
        for n in 0..90u32 {
            let v = if (n / period).is_multiple_of(2) { 255 } else { 0 };
            write_png(&dir, n, 64, 36, move |_, _| [v, v, v]);
        }
        let out = run(&dir, 30.0);
        let _ = fs::remove_dir_all(&dir);
        out
    }

    #[test]
    fn a_flash_is_a_pair_of_transitions_not_each_reversal() {
        // Toggling every 8 frames at 30 fps is 3.75 transitions a second: under two flashes.
        // Counting every reversal as a flash (the first version) failed this sequence.
        let out = toggle("pair8", 8);
        assert_eq!(out["ok"], json!(true), "{out}");
        assert!(out["worst"]["flashes"].as_f64().unwrap() <= 2.0, "{out}");
    }

    #[test]
    fn three_flashes_a_second_pass_and_four_fail() {
        // Every 5 frames: 6 transitions in any 30-frame window, exactly 3 flashes: allowed.
        let three = toggle("three", 5);
        assert_eq!(three["ok"], json!(true), "{three}");
        assert_eq!(three["worst"]["flashes"], json!(3.0), "{three}");
        // Every 4 frames: 7-8 transitions a second, more than 3 flashes: fails.
        let four = toggle("four", 4);
        assert_eq!(four["ok"], json!(false), "{four}");
        assert_eq!(four["windows"].as_array().unwrap().len(), 1, "one merged span: {four}");
    }
}
