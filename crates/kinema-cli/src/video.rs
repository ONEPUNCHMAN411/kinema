//! `kin render -o out.mp4`: frames and the comp's audio, encoded.

use super::cache::FrameCache;
use super::*;
use kinema_audio::mix::{Target, Track, TrackRole};
use kinema_audio::timeline::{prepare_clip, sum_clips, ClipSpec};
use kinema_doc::{AudioRole, LayerKind};
use kinema_encode::{AudioSpec, Backend, VideoSpec};

/// True when this render should go to a video file rather than PNGs.
pub fn wants_video(argv: &[String]) -> bool {
    get(argv, "--mp4").is_some()
        || get(argv, "-o")
            .or_else(|| get(argv, "--out"))
            .is_some_and(|o| o.to_ascii_lowercase().ends_with(".mp4"))
}

fn enc_err(e: kinema_encode::EncodeError) -> Value {
    json!({ "ok": false, "error": e.to_json() })
}

fn parse_range(spec: &str, total: u32, comp: &str) -> Result<(u32, u32), Value> {
    let (start, end) = if spec == "all" {
        (0, total.saturating_sub(1))
    } else {
        let (a, b) = spec
            .split_once('-')
            .ok_or_else(|| usage("--frames is `all` or `first-last`, e.g. --frames 0-59"))?;
        (
            a.trim()
                .parse()
                .map_err(|_| usage("--frames start must be an integer"))?,
            b.trim()
                .parse()
                .map_err(|_| usage("--frames end must be an integer"))?,
        )
    };
    if start > end {
        return Err(usage("the frame range is backwards"));
    }
    if end >= total {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "out-of-range",
                "message": format!("frame {end} is past the last frame ({})", total.saturating_sub(1)),
                "hint": format!("`{comp}` has {total} frames; use --frames all or a smaller end"),
                "fix_op": null,
                "doc": "docs/PLAN.md#contract",
            }
        }));
    }
    Ok((start, end))
}

/// Where an asset's file is: inside the project, or as written.
fn asset_path(project: &Project, path: &str) -> PathBuf {
    let inside = project.dir.join(path);
    if inside.exists() {
        inside
    } else {
        PathBuf::from(path)
    }
}

/// The comp's audio layers as prepared clips. Only the comp being rendered is read; sound
/// inside a nested comp is not mixed in this build, and the report says so when it matters.
fn audio_tracks(
    project: &Project,
    doc: &Doc,
    comp: &str,
    first_s: f64,
    last_s: f64,
) -> Result<Vec<Track>, Value> {
    let c = doc.comp(comp).map_err(|e| doc_err(&e))?;
    let mut tracks = Vec::new();
    for layer in c.layers.iter().filter(|l| l.kind == LayerKind::Audio) {
        let (Some(src), Some(clip)) = (&layer.source, &layer.audio) else {
            return Err(json!({
                "ok": false,
                "error": {
                    "code": "audio-layer-incomplete",
                    "message": format!("audio layer `{}` needs a source asset and an audio block", layer.id),
                    "hint": "use set-media to give it both",
                    "fix_op": null,
                    "doc": "docs/PLAN.md#audio",
                }
            }));
        };
        let Some(asset) = doc.assets.get(src) else {
            return Err(json!({
                "ok": false,
                "error": {
                    "code": "audio-asset-missing",
                    "message": format!("audio layer `{}` points at `{src}`, which is not an asset", layer.id),
                    "hint": "record it with `kin asset add`",
                    "fix_op": null,
                    "doc": "docs/PLAN.md#assets",
                }
            }));
        };
        // A layer that does not overlap the rendered range contributes nothing.
        if layer.start + layer.duration <= first_s || layer.start >= last_s {
            continue;
        }
        let path = asset_path(project, &asset.path);
        let wav = kinema_media::audio::decode_audio(&path)
            .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
        let prepared = prepare_clip(
            &wav,
            &ClipSpec {
                offset: clip.offset,
                duration: layer.duration,
                gain_db: clip.gain_db,
                fade_in: clip.fade_in,
                fade_out: clip.fade_out,
            },
        )
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
        tracks.push(Track {
            name: layer.id.clone(),
            role: match clip.role {
                AudioRole::Dialogue => TrackRole::Dialogue,
                AudioRole::Bed => TrackRole::Bed,
                AudioRole::Sfx => TrackRole::Sfx,
            },
            wav: prepared,
            start: layer.start,
        });
    }
    Ok(tracks)
}

/// Straight RGBA over black, to the RGBA the encoder takes (alpha forced opaque).
#[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
fn over_black(rgba: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(rgba.len());
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u32;
        for &c in &px[..3] {
            out.push(((c as u32 * a + 127) / 255) as u8);
        }
        out.push(255);
    }
}

pub fn render_mp4(argv: &[String]) -> R {
    let out_path = get(argv, "--mp4")
        .or_else(|| get(argv, "-o"))
        .or_else(|| get(argv, "--out"))
        .unwrap_or("out.mp4")
        .to_string();
    let project = Project::open(argv)?;
    let doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let scale: f64 = get(argv, "--scale")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--scale expects a number, e.g. --scale 0.5"))?
        .unwrap_or(1.0);
    let total = doc.frame_count(&comp).map_err(|e| doc_err(&e))?;
    let (start, end) = parse_range(get(argv, "--frames").unwrap_or("all"), total, &comp)?;
    let count = end - start + 1;

    let c = doc.comp(&comp).map_err(|e| doc_err(&e))?;
    let width = ((c.size[0] as f64) * scale).round().max(1.0) as u32;
    let height = ((c.size[1] as f64) * scale).round().max(1.0) as u32;
    let fps = (doc.fps.0.num.max(1) as u32, doc.fps.0.den.max(1) as u32);
    let backend = match get(argv, "--backend").unwrap_or("auto") {
        "auto" => Backend::Auto,
        "mf" | "media-foundation" => Backend::MediaFoundation,
        "av1" => Backend::Av1,
        other => {
            return Err(usage(&format!(
                "--backend is auto, mf or av1, not `{other}`"
            )))
        }
    };
    let bitrate: u32 = get(argv, "--bitrate-kbps")
        .map(|s| s.parse())
        .transpose()
        .map_err(|_| usage("--bitrate-kbps expects an integer"))?
        .unwrap_or(0);

    // The audio span is the same stretch of the timeline as the video.
    let first_s = start as f64 * fps.1 as f64 / fps.0 as f64;
    let seconds = count as f64 * fps.1 as f64 / fps.0 as f64;
    let audio_mode = get(argv, "--audio").unwrap_or("mix");
    if !matches!(audio_mode, "mix" | "raw" | "none") {
        return Err(usage("--audio is mix, raw or none"));
    }
    let tracks = if audio_mode == "none" {
        Vec::new()
    } else {
        audio_tracks(&project, &doc, &comp, first_s, first_s + seconds)?
    };

    // Build the audio first so a bad sound fails before any frame is rendered.
    let mut audio_report = json!({ "mode": "none", "layers": 0 });
    let mut audio_wav = None;
    if !tracks.is_empty() {
        let has_dialogue = tracks.iter().any(|t| t.role == TrackRole::Dialogue);
        let layers: Vec<String> = tracks.iter().map(|t| t.name.clone()).collect();
        let shifted: Vec<Track> = tracks
            .into_iter()
            .map(|mut t| {
                t.start = (t.start - first_s).max(0.0);
                t
            })
            .collect();
        if audio_mode == "mix" && has_dialogue {
            let target = Target::parse(get(argv, "--target").unwrap_or("youtube"))
                .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
            let (wav, report) = kinema_audio::mix::mix(&shifted, target)
                .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
            audio_report = json!({ "mode": "mix", "layers": layers, "report": report });
            audio_wav = Some(wav);
        } else {
            let clips: Vec<(kinema_audio::Wav, f64)> =
                shifted.into_iter().map(|t| (t.wav, t.start)).collect();
            let (wav, over) = sum_clips(&clips, seconds)
                .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
            audio_report = json!({
                "mode": "raw",
                "layers": layers,
                "samples_over_full_scale": over,
                "note": if audio_mode == "raw" {
                    "levels are as authored: nothing was normalised, ducked or limited"
                } else {
                    "no dialogue layer, so there is nothing to set levels against; summed as authored, nothing normalised, ducked or limited"
                },
            });
            audio_wav = Some(wav);
        }
    }

    let video_spec = VideoSpec {
        width,
        height,
        fps,
        bitrate_kbps: bitrate,
    };
    let audio_spec = audio_wav.as_ref().map(|w| AudioSpec {
        sample_rate: w.sample_rate,
        channels: w.channels,
        bitrate_kbps: 0,
    });
    let path = PathBuf::from(&out_path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
    }
    let started = Instant::now();
    let mut sink =
        kinema_encode::open(&path, &video_spec, audio_spec.as_ref(), backend).map_err(enc_err)?;

    let mut buf = Vec::new();
    let mut layers_seen: std::collections::BTreeSet<String> = Default::default();
    let mut skipped: std::collections::BTreeSet<String> = Default::default();
    let render_started = Instant::now();
    let use_cache = !has(argv, "--no-cache");
    let tier = Tier::from_args(argv)?;
    let max_cache_bytes = get(argv, "--cache-max-mb")
        .map(|s| s.parse::<u64>())
        .transpose()
        .map_err(|_| usage("--cache-max-mb expects a whole number of megabytes"))?
        .map(|mb| mb.saturating_mul(1024 * 1024));
    let mut cache = FrameCache::open(&project, max_cache_bytes);
    for frame in start..=end {
        let key = deps::hash_frame(&doc, &comp, frame, &tier.variant(scale));
        let cached = if use_cache {
            cache.get(&key, width, height)
        } else {
            None
        };
        if let Some(rgba) = cached {
            over_black(&rgba, &mut buf);
        } else {
            // A miss renders with its PNG so it can be stored; with the cache off the PNG
            // is not made at all.
            let f = if use_cache {
                tier.frame(&doc, &comp, frame, scale)?
            } else {
                tier.pixels(&doc, &comp, frame, scale)?
            };
            for l in &f.layers {
                layers_seen.insert(l.id.clone());
            }
            skipped.extend(f.skipped.iter().cloned());
            if use_cache {
                cache.put(&key, &f.png);
            }
            over_black(&f.pixels, &mut buf);
        }
        sink.video_frame(&buf).map_err(enc_err)?;
    }
    let render_ms = render_started.elapsed().as_millis();

    // The audio is written to exactly the length of the video, padded or cut.
    if let Some(wav) = &audio_wav {
        let want = (seconds * wav.sample_rate as f64).round() as usize * wav.channels as usize;
        let mut samples = wav.samples.clone();
        samples.resize(want, 0.0);
        sink.audio(&samples).map_err(enc_err)?;
    }
    let report = sink.finish().map_err(enc_err)?;
    let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

    Ok(json!({
        "ok": true,
        "comp": comp,
        "out": out_path,
        "frames": [start, end],
        "size": [width, height],
        "fps": [fps.0, fps.1],
        "duration": seconds,
        "bytes": bytes,
        "encode": report.to_json(),
        "audio": audio_report,
        "cache": if use_cache { cache.to_json() } else { json!("off") },
        "layers": layers_seen,
        "skipped": skipped,
        "render_ms": render_ms,
        "total_ms": started.elapsed().as_millis(),
        "tier": tier.name(),
        "note": "alpha is composited over black; video is BT.709 limited range",
    }))
}
