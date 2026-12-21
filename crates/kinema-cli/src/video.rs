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
pub(crate) fn asset_path(project: &Project, path: &str) -> PathBuf {
    let inside = project.dir.join(path);
    if inside.exists() {
        inside
    } else {
        PathBuf::from(path)
    }
}

/// Every sound that plays while the comp being rendered plays: its own audio layers and
/// the audio inside any comp it shows, however deeply nested.
fn audio_tracks(
    project: &Project,
    doc: &Doc,
    comp: &str,
    first_s: f64,
    last_s: f64,
) -> Result<Vec<Track>, Value> {
    let mut tracks = Vec::new();
    let mut stack = vec![comp.to_string()];
    collect_audio(
        project,
        doc,
        comp,
        0.0,
        None,
        0,
        first_s,
        last_s,
        &mut stack,
        &mut tracks,
    )?;
    Ok(tracks)
}

/// Walk one comp's layers, recursing into comp layers.
///
/// `offset` is where this comp's zero sits on the rendered timeline and `limit` is where
/// it is cut off, so a sound inside a precomp lands where the precomp sits and stops where
/// the comp layer ends. Roles travel with the clip, which is what lets the mixer treat
/// dialogue inside a precomp as dialogue.
#[allow(clippy::too_many_arguments)]
fn collect_audio(
    project: &Project,
    doc: &Doc,
    comp: &str,
    offset: f64,
    limit: Option<f64>,
    depth: usize,
    first_s: f64,
    last_s: f64,
    stack: &mut Vec<String>,
    tracks: &mut Vec<Track>,
) -> Result<(), Value> {
    let c = doc.comp(comp).map_err(|e| doc_err(&e))?;
    for layer in &c.layers {
        let start = offset + layer.start;
        let end = limit.map_or(start + layer.duration, |l| (start + layer.duration).min(l));
        // A layer that does not overlap the rendered range contributes nothing.
        if end <= first_s || start >= last_s {
            continue;
        }
        if layer.kind == LayerKind::Comp {
            let Some(src) = &layer.source else {
                continue;
            };
            if stack.iter().any(|s| s == src) {
                return Err(json!({
                    "ok": false,
                    "error": {
                        "code": "comp-cycle",
                        "message": format!("comp `{src}` contains itself, so its sound cannot be mixed"),
                        "hint": "delete the comp layer that points back at a comp already open",
                        "fix_op": null,
                        "doc": "docs/PLAN.md#audio",
                    }
                }));
            }
            stack.push(src.clone());
            collect_audio(
                project,
                doc,
                src,
                start,
                Some(end),
                depth + 1,
                first_s,
                last_s,
                stack,
                tracks,
            )?;
            stack.pop();
            continue;
        }
        if layer.kind != LayerKind::Audio {
            continue;
        }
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
        let path = asset_path(project, &asset.path);
        let wav = kinema_media::audio::decode_audio(&path)
            .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
        let prepared = prepare_clip(
            &wav,
            &ClipSpec {
                offset: clip.offset,
                duration: end - start,
                gain_db: clip.gain_db,
                fade_in: clip.fade_in,
                fade_out: clip.fade_out,
            },
        )
        .map_err(|e| json!({ "ok": false, "error": e.to_json() }))?;
        tracks.push(Track {
            // A nested clip names its comp, so two layers called `vo` do not look like one.
            name: if depth == 0 {
                layer.id.clone()
            } else {
                format!("{comp}/{}", layer.id)
            },
            role: match clip.role {
                AudioRole::Dialogue => TrackRole::Dialogue,
                AudioRole::Bed => TrackRole::Bed,
                AudioRole::Sfx => TrackRole::Sfx,
            },
            wav: prepared,
            start,
        });
    }
    Ok(())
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
        bitrate_kbps: bitrate, format: Default::default(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::{Asset, AudioClip, Comp, Layer, Prop};
    use std::path::{Path, PathBuf};

    /// A 440 Hz mono tone, written as a real 16-bit WAV so the decoder is exercised too.
    fn tone(path: &Path, seconds: f64) {
        let rate = 8000u32;
        let frames = (seconds * rate as f64).round() as usize;
        let wav = kinema_audio::Wav {
            sample_rate: rate,
            channels: 1,
            bits: 16,
            format: kinema_audio::SampleFormat::Pcm,
            samples: (0..frames)
                .map(|i| {
                    let t = i as f64 / rate as f64;
                    (t * 440.0 * std::f64::consts::TAU).sin() as f32 * 0.25
                })
                .collect(),
        };
        let bytes = kinema_audio::wavwrite::write_wav(&wav, 16).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn layer(id: &str, kind: LayerKind) -> Layer {
        let mut l = Doc::starter().comps["main"].layers[0].clone();
        l.id = id.into();
        l.kind = kind;
        l.solid = None;
        l.start = 0.0;
        l.duration = 1.0;
        l.source = None;
        l.opacity = Prop::number(1.0);
        l
    }

    fn sound(id: &str, start: f64, duration: f64, role: AudioRole) -> Layer {
        let mut l = layer(id, LayerKind::Audio);
        l.source = Some("v".into());
        l.start = start;
        l.duration = duration;
        l.audio = Some(AudioClip {
            role,
            ..AudioClip::default()
        });
        l
    }

    /// A project directory holding one tone, and a document whose `pre` comp has a voice
    /// one second into it, shown by `main` from two seconds in for three seconds.
    fn nested_project(tag: &str) -> (Project, Doc, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("kinema-nested-audio-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        tone(&wav, 2.0);

        let mut doc = Doc::starter();
        doc.assets.insert(
            "v".into(),
            Asset {
                tier: None,
                id: "v".into(),
                kind: "audio".into(),
                path: wav.display().to_string(),
                digest: String::new(),
                licence: None,
                compose: None,
                media: None,
            },
        );
        doc.comps.insert(
            "pre".into(),
            Comp {
                size: [320, 180],
                duration: 4.0,
                shutter: 0.0,
                samples: 8,
                layers: vec![sound("vo", 1.0, 1.0, AudioRole::Dialogue)],
                camera: None,
                look: None,
            },
        );
        let mut nested = layer("nested", LayerKind::Comp);
        nested.source = Some("pre".into());
        nested.start = 2.0;
        nested.duration = 3.0;
        let main = doc.comps.get_mut("main").unwrap();
        main.duration = 6.0;
        main.layers = vec![nested, sound("bed", 0.0, 2.0, AudioRole::Bed)];
        (Project::at(dir.clone()), doc, dir)
    }

    #[test]
    fn a_sound_inside_a_nested_comp_lands_where_the_comp_sits() {
        let (project, doc, dir) = nested_project("lands");
        let tracks = audio_tracks(&project, &doc, "main", 0.0, 6.0).unwrap();
        assert_eq!(tracks.len(), 2, "the bed and the precomp's voice");
        let voice = tracks
            .iter()
            .find(|t| t.name == "pre/vo")
            .expect("the precomp's voice is mixed, and names its comp");
        assert_eq!(
            voice.start, 3.0,
            "two seconds of comp layer plus one inside the precomp"
        );
        assert_eq!(
            voice.role,
            TrackRole::Dialogue,
            "a role travels with the clip"
        );
        assert!(
            (voice.wav.duration() - 1.0).abs() < 1e-3,
            "the voice lasts one second, got {}",
            voice.wav.duration()
        );

        // The comp layer cuts the sound: a precomp that ends half a second after the voice
        // begins keeps only half a second of it, even though the file runs longer.
        let mut short = doc.clone();
        let nested = short
            .comps
            .get_mut("main")
            .unwrap()
            .layers
            .iter_mut()
            .find(|l| l.id == "nested")
            .unwrap();
        nested.duration = 1.5;
        let cut = audio_tracks(&project, &short, "main", 0.0, 6.0).unwrap();
        let voice = cut.iter().find(|t| t.name == "pre/vo").unwrap();
        assert!(
            (voice.wav.duration() - 0.5).abs() < 1e-3,
            "got {}",
            voice.wav.duration()
        );

        // Outside the range nothing is collected at all.
        assert!(audio_tracks(&project, &doc, "main", 5.0, 6.0)
            .unwrap()
            .is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_comp_containing_itself_is_refused_rather_than_followed_forever() {
        let (project, mut doc, dir) = nested_project("cycle");
        let mut loopback = layer("again", LayerKind::Comp);
        loopback.source = Some("pre".into());
        doc.comps.get_mut("pre").unwrap().layers.push(loopback);
        let err = audio_tracks(&project, &doc, "main", 0.0, 6.0).unwrap_err();
        assert_eq!(err["error"]["code"], "comp-cycle");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
