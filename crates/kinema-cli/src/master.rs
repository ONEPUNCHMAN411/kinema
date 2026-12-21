//! `kin master`: finished frames and a finished mix in, one deliverable file out.
//!
//! `kin master <frames/frame-%06d.exr|png> --frames a-b --fps 24 -o film.mp4 [--audio mix.wav]
//!  [--format sdr8|sdr10|pq|hlg] [--view agx|aces2|plain, HDR: natural|aces2] [--space srgb] [--peak 1000] [--bitrate-kbps N]`
//!
//! EXR frames are scene light: SDR formats put them through the AgX view, HDR formats keep real
//! highlights and roll them off at `--peak`. PNG frames are finished pictures in `--space` (sRGB);
//! in an HDR file their white sits at 203 cd/m2, where BT.2408 puts it.

use super::{get, io_err, positionals, usage, R};
use kinema_color::{hdr, space, Convert, SPACES};
use kinema_comp::{exr, graph, image::working, Image};
use kinema_encode::{AudioSpec, Backend, Format, VideoSpec};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const USAGE: &str = "kin master <frame-%06d.exr|png> --frames a-b --fps 24 -o <film.mp4> [--audio <mix.wav>] [--format sdr8|sdr10|pq|hlg] [--view agx|aces2|plain, HDR: natural|aces2] [--space srgb] [--peak 1000] [--bitrate-kbps N]";

fn encode_err(e: kinema_encode::EncodeError) -> Value {
    json!({"ok": false, "error": e.to_json()})
}

/// PNG at its own depth (16-bit stays 16-bit), other pictures through the media decoder; straight alpha.
fn picture(path: &Path, bytes: &[u8]) -> Result<Image, Value> {
    let fail = |m: String| usage(&format!("{}: {m}", path.display()));
    if bytes.starts_with(b"\x89PNG") {
        let mut dec = png::Decoder::new(bytes);
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut r = dec.read_info().map_err(|e| fail(e.to_string()))?;
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).map_err(|e| fail(e.to_string()))?;
        let n = info.color_type.samples();
        let deep = info.bit_depth == png::BitDepth::Sixteen;
        let at = |i: usize| if deep { f32::from(u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]])) / 65535.0 } else { f32::from(buf[i]) / 255.0 };
        let (w, h) = (info.width as usize, info.height as usize);
        return Ok(Image { w, h, px: (0..w * h).map(|p| if n >= 3 { std::array::from_fn(|c| if c < n { at(p * n + c) } else { 1.0 }) } else { let v = at(p * n); [v, v, v, if n == 2 { at(p * n + 1) } else { 1.0 }] }).collect() });
    }
    let i = kinema_media::image::decode_image(bytes).map_err(|e| fail(e.message.to_string()))?;
    Ok(Image { w: i.width as usize, h: i.height as usize, px: i.rgba.as_chunks::<4>().0.iter().map(|c| std::array::from_fn(|k| f32::from(c[k]) / 255.0)).collect() })
}

pub fn cmd(argv: &[String]) -> R {
    let pos = positionals(argv);
    let pattern = pos.get(1).ok_or_else(|| usage(USAGE))?;
    let out = get(argv, "-o").or_else(|| get(argv, "--out")).ok_or_else(|| usage(USAGE))?;
    let raw = get(argv, "--frames").ok_or_else(|| usage("--frames is a range such as 0-47"))?;
    let (a, b) = raw.split_once('-').unwrap_or((raw, raw));
    let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>()) else { return Err(usage("--frames is a range such as 0-47")) };
    if a < 0 || b < a {
        return Err(usage("--frames is a range such as 0-47"));
    }
    let fps_raw = get(argv, "--fps").ok_or_else(|| usage("--fps is needed: 24, 30, 23.976 or 24000/1001"))?;
    let fps: (u32, u32) = match (fps_raw, fps_raw.split_once('/')) {
        ("23.976", _) => (24000, 1001),
        ("29.97", _) => (30000, 1001),
        ("59.94", _) => (60000, 1001),
        (_, Some((n, d))) => n.parse().ok().zip(d.parse().ok()).ok_or_else(|| usage("--fps is a number or n/d"))?,
        (n, None) => (n.parse().map_err(|_| usage("--fps is a whole number, 23.976, 29.97, 59.94 or n/d"))?, 1),
    };
    let (format, target) = match get(argv, "--format").unwrap_or("sdr8") {
        "sdr8" => (Format::Sdr8, "srgb"),
        "sdr10" => (Format::Sdr10, "srgb"),
        "pq" | "hdr10" => (Format::Pq, "rec2100-pq"),
        "hlg" => (Format::Hlg, "rec2100-hlg"),
        f => return Err(usage(&format!("--format is sdr8, sdr10, pq or hlg, not `{f}`"))),
    };
    let is_hdr = matches!(format, Format::Pq | Format::Hlg);
    let from_id = get(argv, "--space").unwrap_or("srgb");
    let from = space(from_id).ok_or_else(|| usage(&format!("no colour space `{from_id}`; use one of: {}", SPACES.iter().map(|s| s.id).collect::<Vec<_>>().join(", "))))?;
    let peak: f64 = get(argv, "--peak").unwrap_or("1000").parse().ok().filter(|p| (300.0..=10_000.0).contains(p)).ok_or_else(|| usage("--peak is 300 to 10000 cd/m2"))?;
    // HLG is defined on a 1000 cd/m2 reference display.
    let peak = if format == Format::Hlg { 1000.0 } else { peak };

    let seconds = (b - a + 1) as f64 * f64::from(fps.1) / f64::from(fps.0);
    let sound = get(argv, "--audio").map(|p| kinema_media::audio::decode_audio(Path::new(p)).map_err(|e| usage(&format!("{p}: {}", e.message)))).transpose()?;

    let to = space(target).expect("exists");
    let linear = space("linear-rec2020").expect("exists");
    let hdr_peak = is_hdr.then_some(peak);
    let show: Box<dyn Fn([f64; 3]) -> [f64; 3] + Sync> = match (get(argv, "--view").unwrap_or(if is_hdr { "natural" } else { "agx" }), is_hdr) {
        // Real highlights, only rolled off at the display's peak.
        ("natural", true) => {
            let (wide, out) = (Convert::new(working(), linear), Convert::new(linear, to));
            Box::new(move |v| out.rgb(hdr::roll_off(wide.rgb(v), peak)))
        }
        ("agx", true) => return Err(usage("the agx view is for SDR; use aces2 or natural for HDR")),
        ("natural", false) => return Err(usage("the natural view is for HDR; use agx, aces2 or plain for SDR")),
        (v, _) => graph::View::named(v, to, hdr_peak).and_then(|v| v.into_display(to, hdr_peak)).map_err(|e| usage(&e))?,
    };
    let picture_out = Convert::new(from, to);
    let mut sink = None;
    let mut size = (0, 0);
    for f in a..=b {
        let file = graph::frame_path(pattern, f).map_err(|e| usage(&e))?;
        let path = Path::new(&file);
        let bytes = fs::read(path).map_err(|e| io_err(path, &e))?;
        let shown = if file.to_ascii_lowercase().ends_with(".exr") {
            let e = exr::read(&bytes).map_err(|e| usage(&format!("{file}: {e}")))?;
            graph::picture_of(&e, None).map_err(|e| usage(&format!("{file}: {e}")))?.map(|p| {
                // Over black: premultiplied light is already that.
                let v = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
                let o = show(v);
                [o[0] as f32, o[1] as f32, o[2] as f32, 1.0]
            })
        } else {
            picture(path, &bytes)?.map(|p| {
                let o = picture_out.rgb([f64::from(p[0] * p[3]), f64::from(p[1] * p[3]), f64::from(p[2] * p[3])]);
                [o[0] as f32, o[1] as f32, o[2] as f32, 1.0]
            })
        };
        if sink.is_none() {
            size = (shown.w, shown.h);
            let v = VideoSpec { width: shown.w as u32, height: shown.h as u32, fps, bitrate_kbps: get(argv, "--bitrate-kbps").unwrap_or("0").parse().map_err(|_| usage("--bitrate-kbps expects an integer"))?, format };
            let s = sound.as_ref().map(|s| AudioSpec { sample_rate: s.sample_rate, channels: s.channels, bitrate_kbps: 0 });
            if let Some(dir) = Path::new(out).parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(dir).map_err(|e| io_err(dir, &e))?;
            }
            sink = Some(kinema_encode::open(Path::new(out), &v, s.as_ref(), Backend::Auto).map_err(encode_err)?);
        }
        if (shown.w, shown.h) != size {
            return Err(usage(&format!("{file} is {}x{}, but the first frame is {}x{}", shown.w, shown.h, size.0, size.1)));
        }
        let sink = sink.as_mut().expect("opened");
        let code: Vec<u16> = shown.px.iter().flat_map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)).collect();
        sink.video_frame16(&code).map_err(encode_err)?;
    }
    let mut sink = sink.expect("at least one frame");
    let mut trimmed = None;
    if let Some(s) = &sound {
        // Exactly as long as the picture: padded with silence, or cut and reported.
        let want = (seconds * f64::from(s.sample_rate)).round() as usize * usize::from(s.channels);
        let mut samples = s.samples.clone();
        if samples.len() > want {
            trimmed = Some((samples.len() - want) as f64 / f64::from(s.sample_rate) / f64::from(s.channels));
        }
        samples.resize(want, 0.0);
        sink.audio(&samples).map_err(encode_err)?;
    }
    let report = sink.finish().map_err(encode_err)?;
    Ok(json!({"ok": true, "out": out, "frames": b - a + 1, "size": [size.0, size.1], "fps": [fps.0, fps.1], "seconds": seconds, "format": get(argv, "--format").unwrap_or("sdr8"),
        "audio_channels": sound.as_ref().map(|s| s.channels), "audio_cut_seconds": trimmed, "encode": report.to_json()}))
}
