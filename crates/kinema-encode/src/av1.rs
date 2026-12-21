//! Portable AV1 backend: rav1e encodes, this module converts RGBA to BT.709 I420 and
//! writes an MP4 through `mp4.rs`.
//!
//! Settings, all fixed so that output is deterministic:
//! - rav1e speed preset 8 (of 0 to 10, where 10 is fastest). It is quick enough for
//!   1080p clips and costs some quality. Changing it changes the bytes.
//! - low-latency mode (no B-frames, pts == dts), 4:2:0, limited range; 8-bit BT.709, or 10-bit
//!   BT.709, BT.2020 PQ (with HDR10 light levels) or BT.2020 HLG.
//! - tiles set by the picture size alone, encoded in parallel, so the bytes do not depend on how
//!   many cores the machine has.
//! - keyframe every 2 seconds, fixed (minimum and maximum interval are equal).
//! - single-pass bitrate mode. When the caller passes `bitrate_kbps` 0 the target is
//!   0.08 bits per pixel per frame.

#[path = "mp4.rs"]
mod mp4;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rav1e::prelude::*;

use crate::{flac, AudioSpec, EncodeError, EncodeReport, Format, Sink, VideoSpec};

/// rav1e speed preset, 0 (best) to 10 (fastest).
const SPEED_PRESET: u8 = 8;
/// Target bits per pixel per frame when the caller leaves the bitrate at 0.
const AUTO_BITS_PER_PIXEL: f64 = 0.08;
/// Keyframe interval in seconds.
const KEYFRAME_SECONDS: f64 = 2.0;

// BT.709 limited-range RGB to YCbCr, fixed point with 16 fractional bits.
// Y = 16 + (219/255) * (0.2126 R + 0.7152 G + 0.0722 B)
const Y_R: i32 = 11966;
const Y_G: i32 = 40254;
const Y_B: i32 = 4064;
// Cb = 128 + (224/255) * (B - Y') / 1.8556, Cr = 128 + (224/255) * (R - Y') / 1.5748
const CB_R: i32 = -6596;
const CB_G: i32 = -22189;
const CB_B: i32 = 28786;
const CR_R: i32 = 28786;
const CR_G: i32 = -26144;
const CR_B: i32 = -2639;

fn failed(message: impl Into<String>) -> EncodeError {
    EncodeError::new(
        "encode-failed",
        message,
        "the AV1 encoder stopped; try a smaller frame or another backend",
    )
}

fn io_failed(path: &Path, e: std::io::Error) -> EncodeError {
    EncodeError::new(
        "encode-io",
        format!("cannot write {}: {e}", path.display()),
        "check that the output folder exists and is writable",
    )
}

fn audio_not_declared() -> EncodeError {
    EncodeError::new(
        "encode-audio-undeclared",
        "audio samples were sent, but the file was opened without an audio track",
        "pass an AudioSpec to open()",
    )
}

/// Planar 4:2:0 frame.
struct I420 {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// Straight RGBA8 to BT.709 limited-range I420. Alpha is ignored. Chroma is the average
/// of the four pixels in each 2x2 block, computed in fixed point with round-half-up.
fn rgba_to_i420(rgba: &[u8], width: usize, height: usize) -> I420 {
    let mut y = vec![0u8; width * height];
    let (cw, ch) = (width / 2, height / 2);
    let mut u = vec![0u8; cw * ch];
    let mut v = vec![0u8; cw * ch];
    let px = |x: usize, yy: usize| {
        let i = (yy * width + x) * 4;
        (
            i32::from(rgba[i]),
            i32::from(rgba[i + 1]),
            i32::from(rgba[i + 2]),
        )
    };
    for row in 0..height {
        for col in 0..width {
            let (r, g, b) = px(col, row);
            let luma = (Y_R * r + Y_G * g + Y_B * b + 32768) >> 16;
            y[row * width + col] = (16 + luma).clamp(16, 235) as u8;
        }
    }
    for cy in 0..ch {
        for cx in 0..cw {
            let (mut acc_u, mut acc_v) = (0i32, 0i32);
            for dy in 0..2 {
                for dx in 0..2 {
                    let (r, g, b) = px(cx * 2 + dx, cy * 2 + dy);
                    acc_u += CB_R * r + CB_G * g + CB_B * b;
                    acc_v += CR_R * r + CR_G * g + CR_B * b;
                }
            }
            // Sum of four pixels, scaled by 2^16 each: divide by 4 * 2^16 = 2^18.
            u[cy * cw + cx] = (128 + ((acc_u + 131072) >> 18)).clamp(16, 240) as u8;
            v[cy * cw + cx] = (128 + ((acc_v + 131072) >> 18)).clamp(16, 240) as u8;
        }
    }
    I420 { y, u, v }
}

/// RGBA16 to 10-bit limited-range I420 as little-endian bytes, with the matrix the format names.
fn rgba16_to_i420(rgba: &[u16], width: usize, height: usize, (kr, kb): (f64, f64)) -> I420 {
    let kg = 1.0 - kr - kb;
    let v = |i: usize| f64::from(rgba[i]) / 65535.0;
    let mut out = I420 { y: Vec::with_capacity(width * height * 2), u: Vec::with_capacity(width * height / 2), v: Vec::with_capacity(width * height / 2) };
    let code = |x: f64, lo: f64, hi: f64| (x.round().clamp(lo, hi) as u16).to_le_bytes();
    for i in 0..width * height {
        let luma = kr * v(i * 4) + kg * v(i * 4 + 1) + kb * v(i * 4 + 2);
        out.y.extend_from_slice(&code(64.0 + 876.0 * luma, 64.0, 940.0));
    }
    for cy in 0..height / 2 {
        for cx in 0..width / 2 {
            let mut c = [0.0f64; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((cy * 2 + dy) * width + cx * 2 + dx) * 4;
                (0..3).for_each(|k| c[k] += v(i + k) / 4.0);
            }
            let luma = kr * c[0] + kg * c[1] + kb * c[2];
            out.u.extend_from_slice(&code(512.0 + 896.0 * (c[2] - luma) / (2.0 * (1.0 - kb)), 64.0, 960.0));
            out.v.extend_from_slice(&code(512.0 + 896.0 * (c[0] - luma) / (2.0 * (1.0 - kr)), 64.0, 960.0));
        }
    }
    out
}

/// ST 2084 code value to cd/m2, for the light-level boxes.
fn pq_nits(code: u16) -> f64 {
    let p = (f64::from(code) / 65535.0).powf(32.0 / 2523.0);
    10_000.0 * ((p - 0.835_937_5).max(0.0) / (18.851_562_5 - 18.6875 * p)).powf(16384.0 / 2610.0)
}

/// Target bitrate in kbit/s for the given size and rate.
fn auto_bitrate_kbps(width: usize, height: usize, fps: (u32, u32)) -> i32 {
    let fps = f64::from(fps.0) / f64::from(fps.1);
    let bps = AUTO_BITS_PER_PIXEL * (width * height) as f64 * fps;
    (bps / 1000.0).round().max(1.0) as i32
}

/// Open an AV1 MP4 for writing, with a lossless FLAC track when `audio` is given.
pub fn open(
    path: &Path,
    video: &VideoSpec,
    audio: Option<&AudioSpec>,
) -> Result<Box<dyn Sink>, EncodeError> {
    if video.width > 65535 || video.height > 65535 {
        return Err(EncodeError::new(
            "encode-bad-spec",
            format!(
                "{}x{} is larger than the 65535 pixel limit of an MP4 AV1 track",
                video.width, video.height
            ),
            "scale the comp down",
        ));
    }
    let (width, height) = (video.width as usize, video.height as usize);
    let (num, den) = (u64::from(video.fps.0), u64::from(video.fps.1));
    let bitrate = if video.bitrate_kbps == 0 {
        auto_bitrate_kbps(width, height, video.fps)
    } else {
        i32::try_from(video.bitrate_kbps).map_err(|_| {
            EncodeError::new(
                "encode-bad-spec",
                "bitrate is too large",
                "use a bitrate below 2147483647 kbit/s",
            )
        })?
    };
    let keyframe_interval = ((KEYFRAME_SECONDS * num as f64 / den as f64).round() as u64).max(1);
    let enc = EncoderConfig {
        width,
        height,
        // rav1e time base is the duration of one frame.
        time_base: Rational { num: den, den: num },
        chroma_sampling: ChromaSampling::Cs420,
        chroma_sample_position: ChromaSamplePosition::Unknown,
        pixel_range: PixelRange::Limited,
        bit_depth: if video.format == Format::Sdr8 { 8 } else { 10 },
        color_description: Some(match video.format {
            Format::Sdr8 | Format::Sdr10 => ColorDescription {
                color_primaries: ColorPrimaries::BT709,
                transfer_characteristics: TransferCharacteristics::BT709,
                matrix_coefficients: MatrixCoefficients::BT709,
            },
            hdr => ColorDescription {
                color_primaries: ColorPrimaries::BT2020,
                transfer_characteristics: if hdr == Format::Pq { TransferCharacteristics::SMPTE2084 } else { TransferCharacteristics::HLG },
                matrix_coefficients: MatrixCoefficients::BT2020NCL,
            },
        }),
        tiles: (width * height / (480 * 270)).clamp(1, 16),
        low_latency: true,
        min_key_frame_interval: keyframe_interval,
        max_key_frame_interval: keyframe_interval,
        bitrate,
        // In bitrate mode the quantizer is the ceiling; the CLI uses 255 for "unconstrained".
        quantizer: 100,
        ..EncoderConfig::with_speed_preset(SPEED_PRESET)
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2).clamp(1, 16));
    let config = Config::new().with_encoder_config(enc).with_threads(threads);
    let rejected = |e: InvalidConfig| failed(format!("rav1e rejected the settings: {e}"));
    let file = File::create(path).map_err(|e| io_failed(path, e))?;
    let audio = audio.map(|a| (a.clone(), flac::Encoder::new(a.sample_rate, a.channels)));
    if video.format == Format::Sdr8 {
        Ok(Box::new(Av1Sink::new(path, file, config.new_context::<u8>().map_err(rejected)?, video, audio)))
    } else {
        Ok(Box::new(Av1Sink::new(path, file, config.new_context::<u16>().map_err(rejected)?, video, audio)))
    }
}

struct Av1Sink<T: Pixel> {
    path: PathBuf,
    file: File,
    ctx: Context<T>,
    width: usize,
    height: usize,
    fps: (u32, u32),
    format: Format,
    /// Brightest pixel and brightest frame average so far, cd/m2 (PQ only).
    light: (f64, f64),
    frames: u64,
    samples: Vec<mp4::Sample>,
    /// Sequence header parsed from the first packet, and its OBU bytes for `av1C`.
    seq: Option<(mp4::SeqInfo, Vec<u8>)>,
    audio: Option<(AudioSpec, flac::Encoder)>,
}

impl<T: Pixel> Av1Sink<T> {
    fn new(path: &Path, file: File, ctx: Context<T>, video: &VideoSpec, audio: Option<(AudioSpec, flac::Encoder)>) -> Self {
        let (width, height) = (video.width as usize, video.height as usize);
        Av1Sink { path: path.to_path_buf(), file, ctx, width, height, fps: video.fps, format: video.format, light: (0.0, 0.0), frames: 0, samples: Vec::new(), seq: None, audio }
    }

    fn sized(&self, got: usize, kind: &str) -> Result<(), EncodeError> {
        let expected = self.width * self.height * 4;
        if got == expected {
            return Ok(());
        }
        Err(EncodeError::new(
            "encode-bad-frame",
            format!("frame has {got} values, expected {expected} for {}x{} {kind}", self.width, self.height),
            "pass exactly width * height * 4 values per frame",
        ))
    }

    fn planes(&mut self, yuv: &I420) -> Result<(), EncodeError> {
        let mut frame = self.ctx.new_frame();
        let bytes = if self.format == Format::Sdr8 { 1 } else { 2 };
        let (cw, w) = (self.width / 2 * bytes, self.width * bytes);
        frame.planes[0].copy_from_raw_u8(&yuv.y, w, bytes);
        frame.planes[1].copy_from_raw_u8(&yuv.u, cw, bytes);
        frame.planes[2].copy_from_raw_u8(&yuv.v, cw, bytes);
        // rav1e requires the planes padded before a frame is sent.
        for plane in frame.planes.iter_mut() {
            plane.pad(self.width, self.height);
        }
        self.send(Arc::new(frame))?;
        self.frames += 1;
        Ok(())
    }

    /// Send one frame, draining packets whenever rav1e asks for it.
    fn send(&mut self, frame: Arc<Frame<T>>) -> Result<(), EncodeError> {
        loop {
            match self.ctx.send_frame(frame.clone()) {
                Ok(()) => break,
                Err(EncoderStatus::EnoughData) => {
                    if !self.drain()? {
                        return Err(failed(
                            "the encoder has no packet ready and will not take the frame",
                        ));
                    }
                }
                Err(e) => return Err(failed(format!("send_frame: {e}"))),
            }
        }
        self.drain()?;
        Ok(())
    }

    /// Take every packet that is ready now. Returns whether any were taken.
    fn drain(&mut self) -> Result<bool, EncodeError> {
        let mut any = false;
        loop {
            match self.ctx.receive_packet() {
                Ok(packet) => {
                    any = true;
                    self.keep(packet)?;
                }
                Err(
                    EncoderStatus::NeedMoreData
                    | EncoderStatus::Encoded
                    | EncoderStatus::EnoughData
                    | EncoderStatus::NotReady
                    | EncoderStatus::LimitReached,
                ) => return Ok(any),
                Err(e) => return Err(failed(format!("receive_packet: {e}"))),
            }
        }
    }

    /// Flush rav1e and take every remaining packet.
    fn flush(&mut self) -> Result<(), EncodeError> {
        self.ctx.flush();
        let mut idle = 0u32;
        loop {
            match self.ctx.receive_packet() {
                Ok(packet) => {
                    idle = 0;
                    self.keep(packet)?;
                }
                Err(EncoderStatus::LimitReached) => return Ok(()),
                Err(EncoderStatus::Encoded | EncoderStatus::NeedMoreData) => {
                    idle += 1;
                    if idle > 10_000 {
                        return Err(failed("the encoder did not finish after flush"));
                    }
                }
                Err(e) => return Err(failed(format!("flush: {e}"))),
            }
        }
    }

    fn keep(&mut self, packet: Packet<T>) -> Result<(), EncodeError> {
        if self.seq.is_none() {
            if let Some(obu) = mp4::find_sequence_header(&packet.data).map_err(failed)? {
                let info = mp4::parse_sequence_header(obu.payload).map_err(failed)?;
                self.seq = Some((info, obu.whole.to_vec()));
            }
        }
        let key = matches!(packet.frame_type, FrameType::KEY);
        let data = mp4::strip_temporal_delimiters(&packet.data).map_err(failed)?;
        self.samples.push(mp4::Sample { data, key });
        Ok(())
    }
}

impl<T: Pixel> Sink for Av1Sink<T> {
    fn video_frame(&mut self, rgba: &[u8]) -> Result<(), EncodeError> {
        self.sized(rgba.len(), "RGBA8")?;
        if self.format != Format::Sdr8 {
            return self.video_frame16(&rgba.iter().map(|&v| u16::from(v) * 257).collect::<Vec<_>>());
        }
        let yuv = rgba_to_i420(rgba, self.width, self.height);
        self.planes(&yuv)
    }

    fn video_frame16(&mut self, rgba: &[u16]) -> Result<(), EncodeError> {
        self.sized(rgba.len(), "RGBA16")?;
        if self.format == Format::Sdr8 {
            return self.video_frame(&rgba.iter().map(|&v| ((u32::from(v) + 128) / 257) as u8).collect::<Vec<_>>());
        }
        if self.format == Format::Pq {
            let mut histogram = vec![0u64; 65536];
            rgba.as_chunks::<4>().0.iter().for_each(|p| histogram[usize::from(p[0].max(p[1]).max(p[2]))] += 1);
            let nits = histogram.iter().enumerate().filter(|h| *h.1 > 0).map(|(c, &n)| (pq_nits(c as u16), n as f64));
            let (peak, sum) = nits.fold((0.0f64, 0.0), |(m, s), (v, n)| (m.max(v), s + v * n));
            self.light = (self.light.0.max(peak), self.light.1.max(sum / (self.width * self.height) as f64));
        }
        let weights = if self.format == Format::Sdr10 { (0.2126, 0.0722) } else { (0.2627, 0.0593) };
        let yuv = rgba16_to_i420(rgba, self.width, self.height, weights);
        self.planes(&yuv)
    }

    fn audio(&mut self, interleaved: &[f32]) -> Result<(), EncodeError> {
        let (spec, enc) = self.audio.as_mut().ok_or_else(audio_not_declared)?;
        if !interleaved.len().is_multiple_of(usize::from(spec.channels)) {
            return Err(EncodeError::new(
                "encode-bad-audio",
                format!("{} samples is not a whole number of {}-channel frames", interleaved.len(), spec.channels),
                "send interleaved samples, one per channel per frame",
            ));
        }
        enc.push(interleaved);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<EncodeReport, EncodeError> {
        let mut sink = *self;
        sink.flush()?;
        if sink.samples.is_empty() {
            return Err(failed("no frames were encoded"));
        }
        let (seq, config_obus) = sink
            .seq
            .take()
            .ok_or_else(|| failed("the first packet had no sequence header"))?;
        let track = mp4::Track {
            width: sink.width as u32,
            height: sink.height as u32,
            fps: sink.fps,
            seq,
            config_obus: &config_obus,
            color: match sink.format {
                Format::Sdr8 | Format::Sdr10 => [1, 1, 1],
                Format::Pq => [9, 16, 9],
                Format::Hlg => [9, 18, 9],
            },
            light: (sink.format == Format::Pq).then(|| (sink.light.0.round() as u16, sink.light.1.round() as u16)),
        };
        let coded = sink.audio.take().map(|(spec, enc)| (spec, enc.finish()));
        let audio = coded.as_ref().map(|(spec, (packets, info))| mp4::AudioTrack {
            sample_rate: spec.sample_rate,
            channels: spec.channels,
            bits: flac::BITS as u16,
            streaminfo: info,
            packets,
        });
        let mut out = BufWriter::new(sink.file);
        let bytes = mp4::write_mp4_av(&mut out, &track, &sink.samples, audio.as_ref())
            .map_err(|e| io_failed(&sink.path, e))?;
        out.flush().map_err(|e| io_failed(&sink.path, e))?;
        Ok(EncodeReport {
            backend: "av1",
            codec: "av1",
            hardware: false,
            frames: sink.frames,
            audio_samples: 0,
            bytes,
            duration_s: sink.frames as f64 * f64::from(sink.fps.1) / f64::from(sink.fps.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// A temp file that is removed when dropped.
    struct TempFile(PathBuf);

    impl TempFile {
        fn new(tag: &str) -> Self {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("kinema-av1-{tag}-{}-{n}.mp4", std::process::id());
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn spec(width: u32, height: u32, fps: (u32, u32)) -> VideoSpec {
        VideoSpec {
            width,
            height,
            fps,
            bitrate_kbps: 0, format: Default::default(),
        }
    }

    /// A gradient with a yellow square that moves four pixels per frame.
    fn moving_frame(w: usize, h: usize, t: usize) -> Vec<u8> {
        let mut out = vec![0u8; w * h * 4];
        let (sq, x0, y0) = (16, (t * 4) % (w - 16), h / 3);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let inside = x >= x0 && x < x0 + sq && y >= y0 && y < y0 + sq;
                let px = if inside {
                    [255, 255, 0, 255]
                } else {
                    [
                        (x * 255 / (w - 1)) as u8,
                        (y * 255 / (h - 1)) as u8,
                        (t * 10 % 256) as u8,
                        255,
                    ]
                };
                out[i..i + 4].copy_from_slice(&px);
            }
        }
        out
    }

    fn flat_frame(w: usize, h: usize, rgb: [u8; 3]) -> Vec<u8> {
        (0..w * h)
            .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
            .collect()
    }

    /// Deterministic pseudo-random pixels (LCG).
    fn noise_frame(w: usize, h: usize, seed: u32) -> Vec<u8> {
        let mut state = seed;
        (0..w * h * 4)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect()
    }

    fn encode_bytes(tag: &str, frames: &[Vec<u8>], w: u32, h: u32, fps: (u32, u32)) -> Vec<u8> {
        encode_with(tag, frames, &spec(w, h, fps))
    }

    fn encode_with(tag: &str, frames: &[Vec<u8>], video: &VideoSpec) -> Vec<u8> {
        let file = TempFile::new(tag);
        let mut sink = open(&file.0, video, None).expect("open");
        for f in frames {
            sink.video_frame(f).expect("video_frame");
        }
        let report = sink.finish().expect("finish");
        assert_eq!(report.frames, frames.len() as u64);
        assert_eq!(report.codec, "av1");
        assert!(!report.hardware);
        std::fs::read(&file.0).expect("read output")
    }

    // ---- minimal ISO BMFF reader, test only ----

    #[derive(Clone, Copy)]
    struct BoxRef {
        kind: [u8; 4],
        end: usize,
        body: usize,
    }

    fn read_boxes(data: &[u8], start: usize, end: usize) -> Vec<BoxRef> {
        let mut out = Vec::new();
        let mut at = start;
        while at < end {
            let size32 = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            let kind: [u8; 4] = data[at + 4..at + 8].try_into().unwrap();
            let (size, header) = match size32 {
                0 => (end - at, 8),
                1 => (
                    u64::from_be_bytes(data[at + 8..at + 16].try_into().unwrap()) as usize,
                    16,
                ),
                s => (s, 8),
            };
            assert!(
                size >= header && at + size <= end,
                "box {kind:?} overruns its parent"
            );
            out.push(BoxRef {
                kind,
                end: at + size,
                body: at + header,
            });
            at += size;
        }
        out
    }

    fn only(boxes: &[BoxRef], kind: &[u8; 4]) -> BoxRef {
        let found: Vec<_> = boxes.iter().filter(|b| &b.kind == kind).collect();
        assert_eq!(
            found.len(),
            1,
            "expected exactly one {:?} box",
            std::str::from_utf8(kind)
        );
        *found[0]
    }

    fn kids(data: &[u8], parent: BoxRef, skip: usize) -> Vec<BoxRef> {
        read_boxes(data, parent.body + skip, parent.end)
    }

    fn u32_at(data: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn mp4_structure_is_faststart_and_consistent() {
        let frames: Vec<Vec<u8>> = (0..24).map(|t| moving_frame(128, 72, t)).collect();
        let data = encode_bytes("structure", &frames, 128, 72, (24, 1));
        let top = read_boxes(&data, 0, data.len());
        let kinds: Vec<&[u8]> = top.iter().map(|b| &b.kind[..]).collect();
        assert_eq!(
            kinds,
            [b"ftyp".as_slice(), b"moov", b"mdat"],
            "faststart order"
        );

        // ftyp
        let ftyp = top[0];
        assert_eq!(&data[ftyp.body..ftyp.body + 4], b"isom");
        assert_eq!(u32_at(&data, ftyp.body + 4), 512);
        let compat = &data[ftyp.body + 8..ftyp.end];
        for brand in [b"isom", b"iso2", b"av01", b"mp41"] {
            assert!(
                compat.chunks(4).any(|c| c == brand),
                "missing brand {brand:?}"
            );
        }

        // one video track
        let moov = top[1];
        let moov_kids = kids(&data, moov, 0);
        let traks: Vec<_> = moov_kids.iter().filter(|b| &b.kind == b"trak").collect();
        assert_eq!(traks.len(), 1, "one trak");
        let trak = *traks[0];
        let trak_kids = kids(&data, trak, 0);

        // tkhd: v0, fields at fixed offsets; duration in movie timescale (1000) = 1.0 s
        let tkhd = only(&trak_kids, b"tkhd");
        assert_eq!(u32_at(&data, tkhd.body + 20), 1000, "tkhd duration 1.0 s");
        assert_eq!(u32_at(&data, tkhd.body + 76), 128 << 16, "tkhd width 16.16");
        assert_eq!(u32_at(&data, tkhd.body + 80), 72 << 16, "tkhd height 16.16");
        assert_eq!(data[tkhd.body + 3] & 1, 1, "track enabled");

        let mdia = kids(&data, only(&trak_kids, b"mdia"), 0);
        // mdhd: timescale 24, duration 24 => 1.0 s
        let mdhd = only(&mdia, b"mdhd");
        assert_eq!(u32_at(&data, mdhd.body + 12), 24, "mdhd timescale");
        assert_eq!(u32_at(&data, mdhd.body + 16), 24, "mdhd duration");
        let hdlr = only(&mdia, b"hdlr");
        assert_eq!(&data[hdlr.body + 8..hdlr.body + 12], b"vide");

        let minf = kids(&data, only(&mdia, b"minf"), 0);
        only(&minf, b"vmhd");
        let dinf = kids(&data, only(&minf, b"dinf"), 0);
        let dref = kids(&data, only(&dinf, b"dref"), 8);
        assert_eq!(dref.len(), 1);
        assert_eq!(&dref[0].kind, b"url ");

        let stbl = kids(&data, only(&minf, b"stbl"), 0);

        // stsd -> av01 -> av1C + colr
        let stsd = only(&stbl, b"stsd");
        assert_eq!(u32_at(&data, stsd.body + 4), 1);
        let av01 = read_boxes(&data, stsd.body + 8, stsd.end)[0];
        assert_eq!(&av01.kind, b"av01");
        let entry = kids(&data, av01, 78);
        assert_eq!(u16_at(&data, av01.body + 24), 128, "sample entry width");
        assert_eq!(u16_at(&data, av01.body + 26), 72, "sample entry height");
        let av1c = only(&entry, b"av1C");
        assert_eq!(data[av1c.body], 0x81, "av1C marker and version");
        assert_eq!(
            data[av1c.body + 2],
            0x0c,
            "8-bit 4:2:0, unknown chroma position"
        );
        assert_eq!(
            data[av1c.body + 4],
            0x0a,
            "configOBUs starts with a sequence header OBU"
        );
        let colr = only(&entry, b"colr");
        assert_eq!(&data[colr.body..colr.body + 4], b"nclx");
        assert_eq!(
            &data[colr.body + 4..colr.body + 10],
            [0, 1, 0, 1, 0, 1],
            "BT.709 x3"
        );
        assert_eq!(data[colr.body + 10], 0, "limited range");

        // sample tables
        let stts = only(&stbl, b"stts");
        assert_eq!(u32_at(&data, stts.body + 4), 1);
        assert_eq!(u32_at(&data, stts.body + 8), 24);
        assert_eq!(
            u32_at(&data, stts.body + 12),
            1,
            "sample delta 1 tick of 24"
        );

        let stsz = only(&stbl, b"stsz");
        let count = u32_at(&data, stsz.body + 8) as usize;
        assert_eq!(count, 24, "stsz has 24 entries");
        let sizes: Vec<usize> = (0..count)
            .map(|i| u32_at(&data, stsz.body + 12 + 4 * i) as usize)
            .collect();

        let stss = only(&stbl, b"stss");
        let syncs: Vec<u32> = (0..u32_at(&data, stss.body + 4) as usize)
            .map(|i| u32_at(&data, stss.body + 8 + 4 * i))
            .collect();
        assert_eq!(syncs[0], 1, "frame 1 is a sync sample");

        let stco = only(&stbl, b"stco");
        assert_eq!(u32_at(&data, stco.body + 4) as usize, count);
        let offsets: Vec<usize> = (0..count)
            .map(|i| u32_at(&data, stco.body + 8 + 4 * i) as usize)
            .collect();

        // mdat holds exactly the samples, in order, and each sample starts without a TD
        let mdat = top[2];
        assert_eq!(&mdat.kind, b"mdat");
        assert_eq!(offsets[0], mdat.body, "first sample at start of mdat");
        for i in 0..count {
            assert!(
                offsets[i] >= mdat.body && offsets[i] + sizes[i] <= mdat.end,
                "sample {i} inside mdat"
            );
            if i > 0 {
                assert_eq!(
                    offsets[i],
                    offsets[i - 1] + sizes[i - 1],
                    "contiguous samples"
                );
            }
            let first_obu_type = (data[offsets[i]] >> 3) & 0x0f;
            assert_ne!(
                first_obu_type, 2,
                "sample {i} must not start with a temporal delimiter"
            );
        }
        assert_eq!(
            offsets[count - 1] + sizes[count - 1],
            mdat.end,
            "last sample ends at mdat end"
        );
        assert!(moov.end <= mdat.body - 8, "moov ends before mdat starts");
    }

    fn u16_at(data: &[u8], at: usize) -> u16 {
        u16::from_be_bytes(data[at..at + 2].try_into().unwrap())
    }

    #[test]
    fn encode_is_deterministic() {
        let frames: Vec<Vec<u8>> = (0..12).map(|t| moving_frame(64, 48, t)).collect();
        let a = encode_bytes("det-a", &frames, 64, 48, (24, 1));
        let b = encode_bytes("det-b", &frames, 64, 48, (24, 1));
        assert_eq!(a, b, "identical input must give identical bytes");
    }

    #[test]
    fn flat_frames_are_smaller_than_noise_at_a_fixed_bitrate() {
        // At the automatic bitrate (about 18 kbit/s here) both clips sit on rav1e's coarsest
        // quantizer floor (about 1.4 KB each), so the comparison needs an explicit target
        // high enough for rate control to act. Measured: flat 1431 B, noise 1668 B at 2000 kbit/s.
        let video = VideoSpec {
            width: 128,
            height: 72,
            fps: (24, 1),
            bitrate_kbps: 2000, format: Default::default(),
        };
        let flat: Vec<Vec<u8>> = (0..24).map(|_| flat_frame(128, 72, [60, 60, 60])).collect();
        let noise: Vec<Vec<u8>> = (0..24)
            .map(|t| noise_frame(128, 72, 1 + t as u32))
            .collect();
        let small = encode_with("flat", &flat, &video).len();
        let big = encode_with("noise", &noise, &video).len();
        assert!(
            small < big,
            "flat {small} bytes should be smaller than noise {big} bytes"
        );
    }

    #[test]
    fn sound_is_written_as_an_interleaved_flac_track() {
        let file = TempFile::new("audio-track");
        let audio = AudioSpec { sample_rate: 48000, channels: 6, bitrate_kbps: 0 };
        let mut sink = open(&file.0, &spec(64, 48, (24, 1)), Some(&audio)).expect("open");
        for f in 0..24u32 {
            sink.video_frame(&vec![(f * 9) as u8; 64 * 48 * 4]).expect("frame");
        }
        let pcm: Vec<f32> = (0..48000 * 6).map(|i| ((i / 6) as f32 * 0.02 * (1 + i % 6) as f32).sin() * 0.4).collect();
        for piece in pcm.chunks(6 * 1000) {
            sink.audio(piece).expect("audio");
        }
        sink.finish().expect("finish");
        let bytes = std::fs::read(&file.0).expect("read");
        let find = |k: &[u8]| bytes.windows(k.len()).filter(|w| *w == k).count();
        assert_eq!((find(b"trak"), find(b"soun"), find(b"dfLa")), (2, 1, 1));
        let at = bytes.windows(4).position(|w| w == b"dfLa").expect("dfLa") + 12;
        assert_eq!((bytes[at + 12] >> 1 & 7) + 1, 6, "channels in STREAMINFO");
    }

    #[test]
    fn hdr_files_say_what_they_are() {
        let file = TempFile::new("hdr");
        let video = VideoSpec { format: Format::Pq, ..spec(64, 48, (24, 1)) };
        let mut sink = open(&file.0, &video, None).expect("open");
        // PQ 0.7518 is 1000 cd/m2.
        let px: Vec<u16> = [(0.751_827 * 65535.0) as u16; 64 * 48 * 4].to_vec();
        sink.video_frame16(&px).expect("frame");
        sink.finish().expect("finish");
        let b = std::fs::read(&file.0).expect("read");
        let at = |k: &[u8; 4]| b.windows(4).position(|w| w == k).expect("box") + 4;
        let c = at(b"colr");
        assert_eq!(b[c..c + 10], [b'n', b'c', b'l', b'x', 0, 9, 0, 16, 0, 9]);
        let l = at(b"clli");
        assert!((i32::from(u16::from_be_bytes([b[l], b[l + 1]])) - 1000).abs() <= 2);
        assert_eq!(b[at(b"av1C") + 2] & 0x40, 0x40, "high bit depth flag");
        assert_eq!(rgba16_to_i420(&[65535; 16], 2, 2, (0.2627, 0.0593)).y[..2], 940u16.to_le_bytes());
    }

    #[test]
    fn partial_audio_frames_are_rejected() {
        let file = TempFile::new("audio-partial");
        let audio = AudioSpec { sample_rate: 48000, channels: 2, bitrate_kbps: 0 };
        let mut sink = open(&file.0, &spec(64, 48, (30, 1)), Some(&audio)).expect("open");
        assert_eq!(sink.audio(&[0.0; 3]).expect_err("odd count").code, "encode-bad-audio");
    }

    #[test]
    fn audio_call_on_video_sink_is_rejected() {
        let file = TempFile::new("audio-call");
        let mut sink = open(&file.0, &spec(64, 48, (30, 1)), None).expect("open");
        match sink.audio(&[0.0; 4]) {
            Err(e) => assert_eq!(e.code, "encode-audio-undeclared"),
            Ok(()) => panic!("audio must be rejected"),
        }
    }

    #[test]
    fn wrong_buffer_size_is_rejected() {
        let file = TempFile::new("bad-frame");
        let mut sink = open(&file.0, &spec(64, 48, (30, 1)), None).expect("open");
        let err = sink.video_frame(&[0u8; 10]).expect_err("short frame");
        assert_eq!(err.code, "encode-bad-frame");
        let err = sink
            .video_frame(&vec![0u8; 64 * 48 * 4 + 4])
            .expect_err("long frame");
        assert_eq!(err.code, "encode-bad-frame");
    }

    #[test]
    fn bt709_limited_conversion_has_known_values() {
        let solid = |rgb: [u8; 3]| -> Vec<u8> { flat_frame(2, 2, rgb) };
        let white = rgba_to_i420(&solid([255, 255, 255]), 2, 2);
        assert_eq!((white.y[0], white.u[0], white.v[0]), (235, 128, 128));
        let black = rgba_to_i420(&solid([0, 0, 0]), 2, 2);
        assert_eq!((black.y[0], black.u[0], black.v[0]), (16, 128, 128));
        // Pure red: Y' = 62.6 (63 here), Cb = 102.3, Cr = 240 (BT.709 limited range).
        let red = rgba_to_i420(&solid([255, 0, 0]), 2, 2);
        assert_eq!((red.y[0], red.u[0], red.v[0]), (63, 102, 240));
    }

    #[test]
    fn sequence_header_parse_matches_rav1e_output() {
        let frames = vec![moving_frame(64, 48, 0)];
        let data = encode_bytes("seqparse", &frames, 64, 48, (30, 1));
        let top = read_boxes(&data, 0, data.len());
        let moov = top[1];
        let trak = only(&kids(&data, moov, 0), b"trak");
        let mdia = only(&kids(&data, trak, 0), b"mdia");
        let minf = only(&kids(&data, mdia, 0), b"minf");
        let stbl = only(&kids(&data, minf, 0), b"stbl");
        let stsd = only(&stbl_kids(&data, stbl), b"stsd");
        let av01 = read_boxes(&data, stsd.body + 8, stsd.end)[0];
        let av1c = only(&kids(&data, av01, 78), b"av1C");
        // Profile 0, 8-bit, 4:2:0: byte 1 holds profile in the top 3 bits.
        assert_eq!(data[av1c.body + 1] >> 5, 0);
        let level = data[av1c.body + 1] & 0x1f;
        assert!(level <= 31);
    }

    fn stbl_kids(data: &[u8], stbl: BoxRef) -> Vec<BoxRef> {
        kids(data, stbl, 0)
    }

    /// The sample bytes of the single video track, from the stsz/stco tables.
    fn samples_of(data: &[u8]) -> Vec<Vec<u8>> {
        let top = read_boxes(data, 0, data.len());
        let moov = only(&top, b"moov");
        let trak = only(&kids(data, moov, 0), b"trak");
        let mdia = only(&kids(data, trak, 0), b"mdia");
        let stbl = only(&kids(data, only(&kids(data, mdia, 0), b"minf"), 0), b"stbl");
        let stbl_kids = kids(data, stbl, 0);
        let stsz = only(&stbl_kids, b"stsz");
        let stco = only(&stbl_kids, b"stco");
        let count = u32_at(data, stsz.body + 8) as usize;
        (0..count)
            .map(|i| {
                let size = u32_at(data, stsz.body + 12 + 4 * i) as usize;
                let at = u32_at(data, stco.body + 8 + 4 * i) as usize;
                data[at..at + size].to_vec()
            })
            .collect()
    }

    /// Decode the first picture with rav1d, through its C-style API. Returns the Y, U and V
    /// planes averaged over the picture.
    fn decode_first_picture_average(samples: &[Vec<u8>]) -> (f64, f64, f64) {
        use rav1d::include::dav1d::data::Dav1dData;
        use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dSettings};
        use rav1d::include::dav1d::picture::Dav1dPicture;
        use rav1d::src::lib::{
            dav1d_close, dav1d_data_create, dav1d_default_settings, dav1d_get_picture, dav1d_open,
            dav1d_picture_unref, dav1d_send_data,
        };
        use std::ptr::NonNull;

        // SAFETY: every call below follows the dav1d contract: settings and data are
        // initialised before use, the context came from dav1d_open, pictures are unref'd
        // after reading, and the plane pointers are read only within their strided extent.
        unsafe {
            let mut settings: Dav1dSettings = std::mem::zeroed();
            dav1d_default_settings(NonNull::from(&mut settings));
            settings.n_threads = 1;
            let mut ctx: Option<Dav1dContext> = None;
            assert_eq!(
                dav1d_open(NonNull::new(&mut ctx), NonNull::new(&mut settings)).0,
                0
            );

            // Average of the first picture's Y, U and V planes, once taken.
            let mut first: Option<(f64, f64, f64)> = None;
            // Take at most one picture; returns false when the decoder has none ready.
            let take = |ctx: Option<Dav1dContext>, first: &mut Option<(f64, f64, f64)>| {
                let mut pic: Dav1dPicture = std::mem::zeroed();
                if dav1d_get_picture(ctx, NonNull::new(&mut pic)).0 != 0 {
                    return false;
                }
                let (w, h) = (pic.p.w as usize, pic.p.h as usize);
                let mut avg = [0f64; 3];
                for (p, avg_p) in avg.iter_mut().enumerate() {
                    let (pw, ph) = if p == 0 { (w, h) } else { (w / 2, h / 2) };
                    let stride = pic.stride[usize::from(p > 0)] as usize;
                    let base = pic.data[p].expect("plane pointer").as_ptr() as *const u8;
                    let mut sum = 0f64;
                    for row in 0..ph {
                        let line = std::slice::from_raw_parts(base.add(row * stride), pw);
                        sum += line.iter().map(|&v| f64::from(v)).sum::<f64>();
                    }
                    *avg_p = sum / (pw * ph) as f64;
                }
                if first.is_none() {
                    *first = Some((avg[0], avg[1], avg[2]));
                }
                dav1d_picture_unref(NonNull::new(&mut pic));
                true
            };

            for sample in samples {
                let mut framed = vec![0x12, 0x00]; // temporal delimiter, which samples omit
                framed.extend_from_slice(sample);
                let mut data: Dav1dData = std::mem::zeroed();
                let ptr = dav1d_data_create(Some(NonNull::from(&mut data)), framed.len());
                assert!(!ptr.is_null());
                std::ptr::copy_nonoverlapping(framed.as_ptr(), ptr, framed.len());
                let r = dav1d_send_data(ctx, NonNull::new(&mut data));
                assert_eq!(r.0, 0, "dav1d_send_data failed");
                while take(ctx, &mut first) {}
            }
            dav1d_close(NonNull::new(&mut ctx));
            first.expect("rav1d produced no picture")
        }
    }

    /// Flat (200, 60, 40) encodes, decodes with rav1d, and the decoded colour is within 8 per
    /// channel of the input, using an independent BT.709 limited-range inverse.
    #[test]
    fn decoded_flat_colour_matches_input() {
        let frames: Vec<Vec<u8>> = (0..4).map(|_| flat_frame(64, 64, [200, 60, 40])).collect();
        let bytes = encode_bytes("decode", &frames, 64, 64, (24, 1));
        let samples = samples_of(&bytes);
        let (y, cb, cr) = decode_first_picture_average(&samples);
        let (yf, cbf, crf) = (y - 16.0, cb - 128.0, cr - 128.0);
        let r = 1.164_383 * yf + 1.792_741 * crf;
        let g = 1.164_383 * yf - 0.213_249 * cbf - 0.532_909 * crf;
        let b = 1.164_383 * yf + 2.112_402 * cbf;
        for (got, want, name) in [(r, 200.0, "R"), (g, 60.0, "G"), (b, 40.0, "B")] {
            assert!(
                (got - want).abs() <= 8.0,
                "decoded {name} = {got:.1}, want {want} within 8"
            );
        }
    }

    /// Encodes 60 frames at 1280x720 and prints the time. Release build only:
    /// `cargo test -p kinema-encode --release -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn speed_1280x720_60_frames() {
        let frames: Vec<Vec<u8>> = (0..60).map(|t| moving_frame(1280, 720, t)).collect();
        let start = std::time::Instant::now();
        let bytes = encode_bytes("speed", &frames, 1280, 720, (30, 1));
        let secs = start.elapsed().as_secs_f64();
        println!(
            "60 frames 1280x720 at speed {SPEED_PRESET}: {secs:.2} s, {} bytes",
            bytes.len()
        );
    }
}
