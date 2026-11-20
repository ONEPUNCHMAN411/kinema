//! `kin ref probe`: decode a reference through kinema-media, run the analysis core and write
//! the measurement. A reference is measured, never edited, so nothing here chooses a look.

use crate::analyze::{self, Analysis, Analyzer, Kind, Options};
use crate::{audio, sheet, RefError, SCHEMA};
use kinema_media::video::VideoReader;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MEASUREMENT: &str =
    "A measurement of this video: cuts, the shot ladder, motion energy, palettes and audio. \
It records what the reference does. It makes no creative decision; the agent decides the motion.";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProbeOptions {
    /// Analyse only the first seconds of the video; `None` for all of it.
    pub max_seconds: Option<f64>,
    /// Frames per second the analysis samples at.
    pub fps_sample: f64,
    /// A contact-sheet cell every this many seconds.
    pub sheet_every_s: f64,
    /// Analysis settings. Its `fps` is set from `fps_sample`.
    pub analysis: Options,
}

impl Default for ProbeOptions {
    fn default() -> Self {
        ProbeOptions {
            max_seconds: None,
            fps_sample: 4.0,
            sheet_every_s: 4.0,
            analysis: Options::default(),
        }
    }
}

/// A measured document and, when asked for, its contact sheets as PNG bytes.
pub struct Measured {
    pub doc: Value,
    pub analysis: Analysis,
    pub sheets: Vec<Vec<u8>>,
}

fn undecodable(video: &Path, code: &str, message: &str) -> RefError {
    RefError::new(
        "ref-undecodable",
        format!(
            "{} could not be decoded ({code}): {message}",
            video.display()
        ),
        "the file exists but its video frames cannot be read through Media Foundation; re-encode it as H.264 MP4 and retry",
    )
}

/// Decode and measure `video`. Sheets are built only when `with_sheets` is set.
pub fn measure(video: &Path, opts: &ProbeOptions, with_sheets: bool) -> Result<Measured, RefError> {
    if !video.is_file() {
        return Err(RefError::new(
            "ref-missing-file",
            format!("no video file at {}", video.display()),
            "pass the path to a video file, for example `kin ref probe reference.mp4 --out target/ref`",
        ));
    }
    if !(opts.fps_sample.is_finite() && opts.fps_sample > 0.0) {
        return Err(RefError::new(
            "ref-bad-option",
            "--fps-sample must be a positive number",
            "try --fps-sample 4",
        ));
    }
    let mut reader =
        VideoReader::open(video).map_err(|e| undecodable(video, e.code, &e.message))?;
    let info = reader.info().clone();
    if info.duration_s.is_nan() || info.duration_s <= 0.0 {
        return Err(RefError::new(
            "ref-no-duration",
            format!("{} reports no duration", video.display()),
            "re-mux the file so its container records a duration, then retry",
        ));
    }

    let fps = opts.fps_sample;
    let limit = opts
        .max_seconds
        .map_or(info.duration_s, |m| m.min(info.duration_s));
    let count = (limit * fps).floor() as usize;
    if count == 0 {
        return Err(RefError::new(
            "ref-empty-window",
            "no frames fall inside the requested window",
            "raise --max-seconds or --fps-sample",
        ));
    }

    let mut analysis_opts = opts.analysis;
    analysis_opts.fps = fps;
    let mut analyzer = Analyzer::new(analysis_opts);
    let step = ((opts.sheet_every_s * fps).round() as usize).max(1);
    let mut cells: Vec<(usize, Vec<u8>)> = Vec::new();
    for i in 0..count {
        let img = reader
            .frame_at(i as f64 / fps)
            .map_err(|e| undecodable(video, e.code, &e.message))?;
        analyzer.push(&img)?;
        if with_sheets && i % step == 0 {
            cells.push((i, analyze::thumb_rgb(&img)?));
        }
    }
    let analysis = analyzer.finish();

    let (audio_value, audio_reason) = if info.has_audio {
        match kinema_media::audio::decode_audio(video) {
            Ok(wav) => (audio::measure(&wav, Some(limit)), None),
            Err(e) => (Value::Null, Some(format!("{}: {}", e.code, e.message))),
        }
    } else {
        (
            Value::Null,
            Some("the container has no audio stream".to_string()),
        )
    };

    let sheets = if with_sheets {
        build_sheets(&cells, &analysis, fps)?
    } else {
        Vec::new()
    };

    let doc = json!({
        "schema": SCHEMA,
        "measurement": MEASUREMENT,
        "source": {
            "path": video.display().to_string(),
            "width": info.width,
            "height": info.height,
            "fps": info.fps.0 as f64 / info.fps.1.max(1) as f64,
            "duration_s": info.duration_s,
            "has_audio": info.has_audio,
        },
        "sampling": {
            "fps_sample": fps,
            "max_seconds": opts.max_seconds,
            "frames": count,
            "analysed_s": count as f64 / fps,
            "sheet_every_s": opts.sheet_every_s,
        },
        "params": {
            "hold_tolerance_s": analysis_opts.hold_tolerance_s,
            "min_segment_s": analysis_opts.min_segment_s,
            "cut_floor": analysis_opts.cut_floor,
            "cut_sigmas": analysis_opts.cut_sigmas,
            "palette_k": analysis_opts.palette_k,
        },
        "analysis": analysis.to_json(),
        "audio": audio_value,
        "audio_reason": audio_reason,
    });
    Ok(Measured {
        doc,
        analysis,
        sheets,
    })
}

fn build_sheets(
    cells: &[(usize, Vec<u8>)],
    analysis: &Analysis,
    fps: f64,
) -> Result<Vec<Vec<u8>>, RefError> {
    let labelled: Vec<sheet::Cell> = cells
        .iter()
        .map(|(f, rgb)| {
            let kind = analysis
                .segments
                .iter()
                .find(|s| s.kind != Kind::Cut && s.start_frame <= *f && *f < s.end_frame)
                .map_or("", |s| s.kind.name());
            sheet::Cell {
                rgb: rgb.clone(),
                label: format!("{:.1}s  {kind}", *f as f64 / fps),
            }
        })
        .collect();
    labelled
        .chunks(sheet::PER_SHEET)
        .map(sheet::sheet_png)
        .collect()
}

/// Write `reference.json` and the contact sheets into `out`, and return a short summary.
pub fn write(video: &Path, out: &Path, opts: &ProbeOptions) -> Result<Value, RefError> {
    let measured = measure(video, opts, true)?;
    std::fs::create_dir_all(out).map_err(|e| io_error(out, &e))?;
    let mut names = Vec::new();
    for (i, png) in measured.sheets.iter().enumerate() {
        let name = format!("sheet-{:02}.png", i + 1);
        std::fs::write(out.join(&name), png).map_err(|e| io_error(&out.join(&name), &e))?;
        names.push(name);
    }
    let audio_summary = if measured.doc["audio"].is_null() {
        Value::Null
    } else {
        json!({
            "lufs": measured.doc["audio"]["lufs"],
            "onset_count": measured.doc["audio"]["onset_count"],
        })
    };
    let audio_reason = measured.doc["audio_reason"].clone();
    let mut doc = measured.doc;
    doc["sheets"] = json!(names);
    let reference: PathBuf = out.join("reference.json");
    let text = serde_json::to_string_pretty(&doc).map_err(|e| {
        RefError::new(
            "ref-write",
            e.to_string(),
            "the document could not be serialised",
        )
    })?;
    std::fs::write(&reference, text + "\n").map_err(|e| io_error(&reference, &e))?;

    let mut by_type = serde_json::Map::new();
    for s in &measured.analysis.segments {
        let key = s.kind.name();
        let n = by_type.get(key).and_then(Value::as_u64).unwrap_or(0) + 1;
        by_type.insert(key.to_string(), json!(n));
    }
    Ok(json!({
        "ok": true,
        "reference": reference.display().to_string(),
        "sheets": names,
        "frames": measured.analysis.frames,
        "analysed_s": measured.analysis.frames as f64 / opts.fps_sample,
        "cuts": measured.analysis.cuts.len(),
        "segments": measured.analysis.segments.len(),
        "by_type": by_type,
        "audio": audio_summary,
        "audio_reason": audio_reason,
    }))
}

fn io_error(path: &Path, e: &std::io::Error) -> RefError {
    RefError::new(
        "ref-write",
        format!("cannot write {}: {e}", path.display()),
        "check that the output directory is writable",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_a_typed_error_with_a_hint() {
        let err = measure(
            Path::new("no-such-reference.mp4"),
            &ProbeOptions::default(),
            false,
        )
        .err()
        .expect("missing file is refused");
        assert_eq!(err.code, "ref-missing-file");
        assert!(err.hint.contains("kin ref probe"));
    }

    #[test]
    fn a_file_that_is_not_video_is_undecodable_not_a_crash() {
        let dir = std::env::temp_dir().join("kinema-ref-probe-test");
        std::fs::create_dir_all(&dir).expect("temp dir");
        let bogus = dir.join("not-a-video.mp4");
        std::fs::write(&bogus, b"this is plainly not a video stream").expect("write fixture");
        let err = measure(&bogus, &ProbeOptions::default(), false)
            .err()
            .expect("garbage is refused");
        assert_eq!(err.code, "ref-undecodable");
    }

    #[test]
    fn a_zero_sample_rate_is_refused() {
        let opts = ProbeOptions {
            fps_sample: 0.0,
            ..ProbeOptions::default()
        };
        let err = measure(Path::new("Cargo.toml"), &opts, false)
            .err()
            .expect("refused");
        assert_eq!(err.code, "ref-bad-option");
    }
}
