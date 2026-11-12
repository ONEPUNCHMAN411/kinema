//! Frame-accurate video reads through Windows Media Foundation's Source Reader.
//!
//! [`VideoReader::open`] selects the first video stream. It asks the reader for
//! NV12 (the decoder's own output) and converts to RGBA itself, using the stream's
//! YUV matrix and range. If the reader refuses NV12, it falls back to RGB32 with
//! the video processor doing the conversion, and colour then follows MF's choice.
//! [`VideoReader::frame_at`] returns the latest frame whose presentation time is
//! at or before the requested time.
//!
//! Process lifetime: Media Foundation is started once per process (on first use)
//! and never shut down, because MFStartup is reference counted and shutting it
//! down under live readers would break them. COM is initialised on each thread
//! that opens a reader and is never uninitialised.
//!
//! Everything Windows-specific is `cfg(windows)`. Elsewhere `open` fails with
//! `media-unavailable`. The pixel helpers are plain Rust and are tested everywhere.

use crate::{Image, MediaError};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    /// Frame rate as a rational.
    pub fps: (u32, u32),
    pub duration_s: f64,
    pub has_audio: bool,
}

pub struct VideoReader {
    info: VideoInfo,
    #[cfg(windows)]
    reader: mf::Reader,
}

impl VideoReader {
    pub fn open(path: &Path) -> Result<VideoReader, MediaError> {
        #[cfg(windows)]
        {
            let (reader, info) = mf::Reader::open(path)?;
            Ok(VideoReader { info, reader })
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(unavailable(
                "video decode is not available on this platform".into(),
            ))
        }
    }

    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    /// The frame shown at `seconds`: the latest frame whose timestamp is at or before it.
    ///
    /// Times at or after the end give the last frame. Negative or NaN times are
    /// `media-bad-time`.
    pub fn frame_at(&mut self, seconds: f64) -> Result<Image, MediaError> {
        #[cfg(windows)]
        {
            self.reader.frame_at(seconds)
        }
        #[cfg(not(windows))]
        {
            let _ = seconds;
            Err(unavailable(
                "video decode is not available on this platform".into(),
            ))
        }
    }
}

fn unavailable(detail: String) -> MediaError {
    MediaError::new(
        "media-unavailable",
        detail,
        "video decode needs Windows Media Foundation in this build",
    )
}

/// YUV matrix of a stream.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq)]
enum Matrix {
    Bt601,
    Bt709,
}

/// Packs `h` rows of `w` BGRA pixels into a tight, top-row-first buffer.
///
/// A positive `stride` means top-down. A negative stride means bottom-up: the
/// first row in memory is the bottom row of the image.
#[cfg(any(windows, test))]
fn pack_bgra(src: &[u8], w: usize, h: usize, stride: isize) -> Result<Vec<u8>, String> {
    let row = w * 4;
    let step = stride.unsigned_abs();
    if step < row {
        return Err(format!(
            "stride {stride} is smaller than a row of {row} bytes"
        ));
    }
    if h == 0 {
        return Ok(Vec::new());
    }
    let needed = (h - 1) * step + row;
    if src.len() < needed {
        return Err(format!(
            "buffer holds {} bytes, a {w}x{h} frame needs {needed}",
            src.len()
        ));
    }
    let mut out = Vec::with_capacity(row * h);
    for r in 0..h {
        let line = if stride >= 0 { r } else { h - 1 - r };
        let off = line * step;
        out.extend_from_slice(&src[off..off + row]);
    }
    Ok(out)
}

/// Packs an NV12 frame into a tight buffer: `w*h` luma bytes, then interleaved
/// chroma rows of `2 * ceil(w/2)` bytes each. `uv_off` is where the chroma plane
/// starts in `src` (it can be after padding rows).
#[cfg(any(windows, test))]
fn pack_nv12(
    src: &[u8],
    w: usize,
    h: usize,
    stride: usize,
    uv_off: usize,
) -> Result<Vec<u8>, String> {
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    if stride < w.max(2 * cw) {
        return Err(format!(
            "NV12 stride {stride} is smaller than a {w}-pixel row"
        ));
    }
    if h == 0 {
        return Ok(Vec::new());
    }
    let luma_end = (h - 1) * stride + w;
    let chroma_end = uv_off + (ch - 1) * stride + 2 * cw;
    if src.len() < luma_end.max(chroma_end) {
        return Err(format!(
            "buffer holds {} bytes, a {w}x{h} NV12 frame needs {}",
            src.len(),
            luma_end.max(chroma_end)
        ));
    }
    let mut out = Vec::with_capacity(w * h + 2 * cw * ch);
    for r in 0..h {
        out.extend_from_slice(&src[r * stride..r * stride + w]);
    }
    for r in 0..ch {
        let o = uv_off + r * stride;
        out.extend_from_slice(&src[o..o + 2 * cw]);
    }
    Ok(out)
}

/// Keeps only the rotations that make a frame upright (degrees clockwise).
#[cfg(any(windows, test))]
fn normalize_rotation(degrees: u32) -> u32 {
    match degrees % 360 {
        90 => 90,
        180 => 180,
        270 => 270,
        _ => 0,
    }
}

#[cfg(any(windows, test))]
fn rotated_dims(w: usize, h: usize, rotation: u32) -> (usize, usize) {
    if rotation == 90 || rotation == 270 {
        (h, w)
    } else {
        (w, h)
    }
}

/// Converts tight top-down BGRA to unrotated RGBA8 with alpha forced to 255.
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
fn bgra_to_rgba(bgra: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(w * h * 4);
    for px in bgra.chunks(4).take(w * h) {
        rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    rgba
}

/// Converts a tight NV12 frame (see [`pack_nv12`]) to unrotated RGBA8.
///
/// Limited range (the usual case) expands luma from 16..235 and scales chroma by
/// the matrix's limited-range coefficients. Full range uses the full-range ones.
#[cfg(any(windows, test))]
fn nv12_to_rgba(nv12: &[u8], w: usize, h: usize, matrix: Matrix, full_range: bool) -> Vec<u8> {
    let cw = w.div_ceil(2);
    let uv_base = w * h;
    let (rv, gu, gv, bu) = match (matrix, full_range) {
        (Matrix::Bt601, false) => (1.596, 0.392, 0.813, 2.017),
        (Matrix::Bt601, true) => (1.402, 0.344, 0.714, 1.772),
        (Matrix::Bt709, false) => (1.793, 0.213, 0.533, 2.112),
        (Matrix::Bt709, true) => (1.575, 0.187, 0.468, 1.856),
    };
    let (yoff, yscale) = if full_range {
        (0.0f32, 1.0f32)
    } else {
        (16.0, 1.164)
    };
    let to_u8 = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    let mut rgba = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let luma = (nv12[y * w + x] as f32 - yoff) * yscale;
            let c = uv_base + (y / 2) * (2 * cw) + (x / 2) * 2;
            let d = nv12[c] as f32 - 128.0;
            let e = nv12[c + 1] as f32 - 128.0;
            let o = (y * w + x) * 4;
            rgba[o] = to_u8(luma + rv * e);
            rgba[o + 1] = to_u8(luma - gu * d - gv * e);
            rgba[o + 2] = to_u8(luma + bu * d);
        }
    }
    rgba
}

/// Rotates unrotated RGBA8 clockwise by `rotation` degrees into an [`Image`].
#[cfg(any(windows, test))]
fn upright(rgba: &[u8], w: usize, h: usize, rotation: u32) -> Image {
    debug_assert!(rgba.len() >= w * h * 4);
    let (ow, oh) = rotated_dims(w, h, rotation);
    let mut out = Vec::with_capacity(ow * oh * 4);
    for y in 0..oh {
        for x in 0..ow {
            // Source pixel for output pixel (x, y).
            let (sx, sy) = match rotation {
                90 => (y, h - 1 - x),
                180 => (w - 1 - x, h - 1 - y),
                270 => (w - 1 - y, x),
                _ => (x, y),
            };
            let i = (sy * w + sx) * 4;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    Image {
        width: ow as u32,
        height: oh as u32,
        rgba: out,
    }
}

#[cfg(windows)]
mod mf {
    use super::{
        bgra_to_rgba, normalize_rotation, nv12_to_rgba, pack_bgra, pack_nv12, rotated_dims,
        unavailable, upright, Matrix, VideoInfo,
    };
    use crate::{Image, MediaError};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::OnceLock;
    use windows::core::{GUID, HRESULT, PCWSTR};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    /// Presentation times are in 100 ns units.
    const HNS_PER_S: f64 = 10_000_000.0;
    const ONE_SECOND: i64 = 10_000_000;
    /// Reads without a sample before giving up on a stream.
    const MAX_GAPS: u32 = 10_000;
    const E_ACCESSDENIED: HRESULT = HRESULT(0x8007_0005_u32 as i32);
    const ERROR_SHARING_VIOLATION: HRESULT = HRESULT(0x8007_0020_u32 as i32);

    static MF_STARTED: OnceLock<Result<(), HRESULT>> = OnceLock::new();

    /// Starts Media Foundation once per process. Never shut down (see module docs).
    pub(super) fn ensure_mf() -> Result<(), MediaError> {
        let started = MF_STARTED
            .get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| e.code()) });
        match started {
            Ok(()) => Ok(()),
            Err(hr) => Err(unavailable(format!(
                "MFStartup failed, HRESULT {}",
                hex(*hr)
            ))),
        }
    }

    /// Initialises COM for this thread. The result is ignored on purpose: an
    /// apartment already initialised in another mode is fine for MF.
    fn init_com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn hex(hr: HRESULT) -> String {
        format!("0x{:08X}", hr.0 as u32)
    }

    fn with_hr(what: &str, e: &windows::core::Error) -> String {
        format!("{what}, HRESULT {}", hex(e.code()))
    }

    fn io_error(detail: String) -> MediaError {
        MediaError::new(
            "media-io",
            detail,
            "check the file exists, is readable and is not locked by another program",
        )
    }

    fn corrupt(detail: String) -> MediaError {
        MediaError::new(
            "media-corrupt",
            detail,
            "the file is damaged or truncated; re-export it as H.264 MP4",
        )
    }

    fn unsupported(detail: String) -> MediaError {
        MediaError::new(
            "media-unsupported",
            detail,
            "install the matching Windows video codec extension, or re-encode to H.264 MP4",
        )
    }

    /// Names the codec from a Media Foundation video subtype (a FourCC in `data1`).
    fn codec_name(subtype: &GUID) -> String {
        let fourcc = String::from_utf8_lossy(&subtype.data1.to_le_bytes()).into_owned();
        match fourcc.as_str() {
            "H264" | "avc1" => "H.264".into(),
            "HEVC" | "hvc1" | "hev1" => "HEVC (H.265)".into(),
            "VP90" => "VP9".into(),
            "VP80" => "VP8".into(),
            "AV01" => "AV1".into(),
            "MJPG" => "Motion JPEG".into(),
            "MP4V" => "MPEG-4 Part 2".into(),
            _ => format!("video format '{fourcc}'"),
        }
    }

    fn frame_size(t: &IMFMediaType) -> Result<(usize, usize), MediaError> {
        let v = unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE) }
            .map_err(|e| unsupported(with_hr("video type has no frame size", &e)))?;
        let (w, h) = ((v >> 32) as usize, (v & 0xFFFF_FFFF) as usize);
        if w == 0 || h == 0 {
            return Err(unsupported(format!("video frame size is {w}x{h}")));
        }
        Ok((w, h))
    }

    fn frame_rate(t: &IMFMediaType) -> (u32, u32) {
        let v = unsafe { t.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap_or(0);
        let (num, den) = ((v >> 32) as u32, (v & 0xFFFF_FFFF) as u32);
        if num == 0 || den == 0 {
            (0, 1)
        } else {
            (num, den)
        }
    }

    /// Matrix and range tags on a media type, where present.
    fn colour_tags(t: &IMFMediaType) -> (Option<Matrix>, Option<bool>) {
        let matrix = match unsafe { t.GetUINT32(&MF_MT_YUV_MATRIX) }.ok() {
            Some(v) if v == MFVideoTransferMatrix_BT601.0 as u32 => Some(Matrix::Bt601),
            Some(v) if v == MFVideoTransferMatrix_BT709.0 as u32 => Some(Matrix::Bt709),
            _ => None,
        };
        let full = unsafe { t.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE) }
            .ok()
            .map(|v| v == MFNominalRange_0_255.0 as u32);
        (matrix, full)
    }

    /// Frame layout of an output type.
    #[derive(Clone, Copy)]
    struct Layout {
        w: usize,
        h: usize,
        /// Bytes between rows; negative for bottom-up RGB.
        stride: isize,
    }

    fn layout_of(t: &IMFMediaType) -> Result<Layout, MediaError> {
        let (w, h) = frame_size(t)?;
        let stride = match unsafe { t.GetUINT32(&MF_MT_DEFAULT_STRIDE) } {
            Ok(s) => s as i32 as isize,
            Err(_) => w as isize,
        };
        Ok(Layout { w, h, stride })
    }

    fn to_ticks(seconds: f64) -> i64 {
        let ticks = (seconds * HNS_PER_S).round();
        if ticks >= i64::MAX as f64 {
            i64::MAX
        } else {
            ticks as i64
        }
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// The pixel format the reader delivers.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Format {
        /// Decoder output, converted by us.
        Nv12,
        /// RGB32 from the video processor, which does the conversion.
        Bgra,
    }

    fn attributes(hardware: bool, video_processing: bool) -> Result<IMFAttributes, MediaError> {
        let mut attrs: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut attrs, 2) }
            .map_err(|e| unavailable(with_hr("MFCreateAttributes failed", &e)))?;
        let attrs =
            attrs.ok_or_else(|| unavailable("MFCreateAttributes returned nothing".into()))?;
        unsafe {
            attrs
                .SetUINT32(
                    &MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
                    u32::from(video_processing),
                )
                .map_err(|e| unavailable(with_hr("SetUINT32 failed", &e)))?;
            attrs
                .SetUINT32(
                    &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                    u32::from(hardware),
                )
                .map_err(|e| unavailable(with_hr("SetUINT32 failed", &e)))?;
        }
        Ok(attrs)
    }

    fn create_source(
        path: &Path,
        url: &[u16],
        video_processing: bool,
    ) -> Result<IMFSourceReader, MediaError> {
        let hw = attributes(true, video_processing)?;
        if let Ok(src) = unsafe { MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), &hw) } {
            return Ok(src);
        }
        // Hardware transforms can fail to initialise; retry with software only.
        let sw = attributes(false, video_processing)?;
        match unsafe { MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), &sw) } {
            Ok(src) => Ok(src),
            Err(e) if e.code() == E_ACCESSDENIED || e.code() == ERROR_SHARING_VIOLATION => Err(
                io_error(with_hr(&format!("cannot open {}", path.display()), &e)),
            ),
            Err(e) => Err(corrupt(with_hr(
                &format!("cannot read {} as a video container", path.display()),
                &e,
            ))),
        }
    }

    /// Native facts about the first video stream, read before any output is chosen.
    struct Native {
        w: usize,
        h: usize,
        rotation: u32,
        fps: (u32, u32),
        subtype: GUID,
    }

    /// Opens a source reader that delivers `format` on the first video stream.
    /// Returns the reader, whether the file has audio, and the native stream facts.
    fn open_stream(
        path: &Path,
        url: &[u16],
        format: Format,
    ) -> Result<(IMFSourceReader, bool, Native), MediaError> {
        let src = create_source(path, url, format == Format::Bgra)?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

        // Must be read before stream selection changes what the reader exposes.
        let has_audio =
            unsafe { src.GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0) }
                .is_ok();
        let native_type = unsafe { src.GetNativeMediaType(stream, 0) }.map_err(|e| {
            if e.code() == MF_E_INVALIDSTREAMNUMBER {
                unsupported("file has no video stream".into())
            } else {
                unsupported(with_hr("cannot read the video stream description", &e))
            }
        })?;
        let (w, h) = frame_size(&native_type)?;
        let native = Native {
            w,
            h,
            rotation: normalize_rotation(
                unsafe { native_type.GetUINT32(&MF_MT_VIDEO_ROTATION) }.unwrap_or(0),
            ),
            fps: frame_rate(&native_type),
            subtype: unsafe { native_type.GetGUID(&MF_MT_SUBTYPE) }.unwrap_or_default(),
        };

        unsafe {
            src.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(|e| unsupported(with_hr("cannot deselect streams", &e)))?;
            src.SetStreamSelection(stream, true)
                .map_err(|e| unsupported(with_hr("cannot select the video stream", &e)))?;
        }

        let out = unsafe { MFCreateMediaType() }
            .map_err(|e| unavailable(with_hr("MFCreateMediaType failed", &e)))?;
        let subtype = match format {
            Format::Nv12 => &MFVideoFormat_NV12,
            Format::Bgra => &MFVideoFormat_RGB32,
        };
        unsafe {
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| unavailable(with_hr("SetGUID failed", &e)))?;
            out.SetGUID(&MF_MT_SUBTYPE, subtype)
                .map_err(|e| unavailable(with_hr("SetGUID failed", &e)))?;
        }
        // Setting the output type is where a missing decoder shows up.
        if let Err(e) = unsafe { src.SetCurrentMediaType(stream, None, &out) } {
            return Err(unsupported(format!(
                "cannot decode {} video: no decoder accepts this output ({})",
                codec_name(&native.subtype),
                with_hr("SetCurrentMediaType failed", &e)
            )));
        }
        Ok((src, has_audio, native))
    }

    /// An open video file read through the Source Reader.
    ///
    /// Invariant: `current` is the latest decoded frame at or before the last
    /// requested time. `pending` is the first decoded frame after it, already read
    /// from the reader but not yet due, so the next call does not lose it.
    pub(super) struct Reader {
        src: IMFSourceReader,
        stream: u32,
        format: Format,
        layout: Layout,
        matrix: Matrix,
        full_range: bool,
        /// Clockwise degrees still to apply to make frames upright (0 if MF did it).
        rotation: u32,
        duration_ticks: i64,
        eos: bool,
        current: Option<Decoded>,
        current_image: Option<Image>,
        pending: Option<Decoded>,
    }

    /// A decoded frame, copied out of the sample into a tight buffer.
    struct Decoded {
        pts: i64,
        w: usize,
        h: usize,
        data: Vec<u8>,
    }

    enum Read {
        Frame(Decoded),
        Gap,
    }

    impl Reader {
        pub(super) fn open(path: &Path) -> Result<(Reader, VideoInfo), MediaError> {
            ensure_mf()?;
            init_com();
            std::fs::File::open(path)
                .map_err(|e| io_error(format!("cannot open {}: {e}", path.display())))?;
            let url = wide(path);

            // NV12 first: we do the colour conversion, so it follows the stream's tags.
            // RGB32 (MF's conversion) only when the reader refuses NV12.
            let (src, format, has_audio, native) = match open_stream(path, &url, Format::Nv12) {
                Ok((src, has_audio, native)) => (src, Format::Nv12, has_audio, native),
                Err(_) => {
                    let (src, has_audio, native) = open_stream(path, &url, Format::Bgra)?;
                    (src, Format::Bgra, has_audio, native)
                }
            };
            let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

            let current_type = unsafe { src.GetCurrentMediaType(stream) }
                .map_err(|e| unsupported(with_hr("cannot read the decoded video type", &e)))?;
            let layout = layout_of(&current_type)?;

            // Matrix and range: the decoded type's tags, else the native type's, else
            // BT.709. MF does not expose the H.264 VUI matrix on these types in
            // practice, so untagged streams take BT.709 (what modern MP4s use).
            let (cur_matrix, cur_full) = colour_tags(&current_type);
            let native_type = unsafe { src.GetNativeMediaType(stream, 0) }.ok();
            let (nat_matrix, nat_full) = native_type
                .as_ref()
                .map(colour_tags)
                .unwrap_or((None, None));
            let matrix = cur_matrix.or(nat_matrix).unwrap_or(Matrix::Bt709);
            let full_range = cur_full.or(nat_full).unwrap_or(false);

            // If MF already rotated the frames, the decoded size is the native size
            // with its sides swapped. Only then do we skip our own rotation.
            let quarter_turn = native.rotation == 90 || native.rotation == 270;
            let mf_rotated = quarter_turn
                && native.w != native.h
                && (layout.w, layout.h) == (native.h, native.w);
            let rotation = if mf_rotated { 0 } else { native.rotation };
            let (width, height) = rotated_dims(layout.w, layout.h, rotation);

            let duration_ticks = unsafe {
                src.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            }
            .ok()
            .and_then(|v| u64::try_from(&v).ok())
            .unwrap_or(0) as i64;

            let info = VideoInfo {
                width: width as u32,
                height: height as u32,
                fps: native.fps,
                duration_s: duration_ticks as f64 / HNS_PER_S,
                has_audio,
            };
            let reader = Reader {
                src,
                stream,
                format,
                layout,
                matrix,
                full_range,
                rotation,
                duration_ticks,
                eos: false,
                current: None,
                current_image: None,
                pending: None,
            };
            Ok((reader, info))
        }

        pub(super) fn frame_at(&mut self, seconds: f64) -> Result<Image, MediaError> {
            if seconds.is_nan() || seconds < 0.0 {
                return Err(MediaError::new(
                    "media-bad-time",
                    format!("time {seconds} is not a finite number of seconds >= 0"),
                    "pass a time in seconds: 0 or later",
                ));
            }
            let target = to_ticks(seconds);

            // Once the stream has ended, any time at or after the current frame
            // maps to that frame, so no seek is needed.
            let beyond_end = self.eos && self.current.as_ref().is_some_and(|c| target >= c.pts);
            let forward = match &self.current {
                Some(c) => target >= c.pts && (beyond_end || target - c.pts <= ONE_SECOND),
                None => false,
            };
            if !forward {
                self.seek(target)?;
            }
            self.advance(target)?;
            self.image()
        }

        /// Seeks to `target`. Times at or past the end seek to just before the end,
        /// so the walk to the last frame is short.
        fn seek(&mut self, target: i64) -> Result<(), MediaError> {
            let at = if self.duration_ticks > 0 && target >= self.duration_ticks {
                (self.duration_ticks - ONE_SECOND).max(0)
            } else {
                target
            };
            let pos = PROPVARIANT::from(at);
            unsafe { self.src.SetCurrentPosition(&GUID::zeroed(), &pos) }.map_err(|e| {
                corrupt(with_hr(
                    &format!("seek to {:.3} s failed", at as f64 / HNS_PER_S),
                    &e,
                ))
            })?;
            self.current = None;
            self.current_image = None;
            self.pending = None;
            self.eos = false;
            Ok(())
        }

        /// Reads until `pending` is after `target`, keeping the latest frame at or
        /// before it as `current`.
        fn advance(&mut self, target: i64) -> Result<(), MediaError> {
            let mut gaps = 0u32;
            loop {
                if let Some(p) = self.pending.take() {
                    if p.pts > target {
                        self.pending = Some(p);
                        break;
                    }
                    self.current = Some(p);
                    self.current_image = None;
                    continue;
                }
                if self.eos {
                    break;
                }
                match self.read_one()? {
                    Read::Frame(d) => self.pending = Some(d),
                    Read::Gap => {
                        gaps += 1;
                        if gaps > MAX_GAPS {
                            return Err(corrupt(format!(
                                "the decoder returned no frames for {MAX_GAPS} reads"
                            )));
                        }
                    }
                }
            }
            if self.current.is_none() {
                // Target is before the first frame: show the first frame.
                match self.pending.take() {
                    Some(first) => {
                        self.current = Some(first);
                        self.current_image = None;
                    }
                    None => return Err(corrupt("the video has no decodable frames".into())),
                }
            }
            Ok(())
        }

        /// One `ReadSample`. `Gap` means no frame this time (a stream tick or the end).
        fn read_one(&mut self) -> Result<Read, MediaError> {
            let mut index = 0u32;
            let mut flags = 0u32;
            let mut ts = 0i64;
            let mut sample: Option<IMFSample> = None;
            unsafe {
                self.src.ReadSample(
                    self.stream,
                    0,
                    Some(&mut index),
                    Some(&mut flags),
                    Some(&mut ts),
                    Some(&mut sample),
                )
            }
            .map_err(|e| corrupt(with_hr("ReadSample failed", &e)))?;

            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                // The decoder's type can grow to the padded (16-row) height after the
                // first frame. The visible size stays as opened; only the stride is
                // taken from the new type.
                let t = unsafe { self.src.GetCurrentMediaType(self.stream) }
                    .map_err(|e| corrupt(with_hr("type change without a new type", &e)))?;
                self.layout.stride = layout_of(&t)?.stride;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.eos = true;
            }
            let Some(sample) = sample else {
                return Ok(Read::Gap);
            };

            let buffer = unsafe { sample.ConvertToContiguousBuffer() }
                .map_err(|e| corrupt(with_hr("cannot access the decoded frame", &e)))?;
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut len = 0u32;
            unsafe { buffer.Lock(&mut data, None, Some(&mut len)) }
                .map_err(|e| corrupt(with_hr("cannot lock the decoded frame", &e)))?;
            let packed = if data.is_null() {
                Err("the decoded frame has no memory".to_string())
            } else {
                // SAFETY: the buffer is locked until Unlock below, and `len` is the
                // number of valid bytes MF reported for it.
                let bytes = unsafe { std::slice::from_raw_parts(data, len as usize) };
                let (w, h) = (self.layout.w, self.layout.h);
                match self.format {
                    Format::Bgra => pack_bgra(bytes, w, h, self.layout.stride),
                    Format::Nv12 => {
                        // Padded NV12: the chroma plane starts after the padded luma
                        // rows, i.e. at 2/3 of the buffer (luma + half-size chroma).
                        let stride = self.layout.stride.unsigned_abs();
                        let rows = (len as usize * 2).checked_div(3 * stride).unwrap_or(h);
                        pack_nv12(bytes, w, h, stride, stride * rows.max(h))
                    }
                }
            };
            let _ = unsafe { buffer.Unlock() };
            let data =
                packed.map_err(|m| corrupt(format!("cannot read the decoded frame: {m}")))?;

            Ok(Read::Frame(Decoded {
                pts: ts,
                w: self.layout.w,
                h: self.layout.h,
                data,
            }))
        }

        fn image(&mut self) -> Result<Image, MediaError> {
            if self.current_image.is_none() {
                let d = self
                    .current
                    .as_ref()
                    .ok_or_else(|| corrupt("no frame to return".into()))?;
                let rgba = match self.format {
                    Format::Bgra => bgra_to_rgba(&d.data, d.w, d.h),
                    Format::Nv12 => nv12_to_rgba(&d.data, d.w, d.h, self.matrix, self.full_range),
                };
                self.current_image = Some(upright(&rgba, d.w, d.h, self.rotation));
            }
            self.current_image
                .clone()
                .ok_or_else(|| corrupt("no frame to return".into()))
        }
    }
}

#[cfg(test)]
mod pure_tests {
    use super::*;

    /// Forward BT.709 limited-range conversion (the same one the Windows test
    /// clip is encoded with), in floats for the round-trip check.
    fn rgb_to_yuv709_limited(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        (
            16.0 + 0.2126 * 219.0 / 255.0 * r
                + 0.7152 * 219.0 / 255.0 * g
                + 0.0722 * 219.0 / 255.0 * b,
            128.0
                + (-0.1146 * 224.0 / 255.0 * r - 0.3854 * 224.0 / 255.0 * g
                    + 0.5 * 224.0 / 255.0 * b),
            128.0
                + (0.5 * 224.0 / 255.0 * r
                    - 0.4542 * 224.0 / 255.0 * g
                    - 0.0458 * 224.0 / 255.0 * b),
        )
    }

    /// Builds a flat NV12 frame (even dimensions) of one colour.
    fn flat_nv12(w: usize, h: usize, y: u8, u: u8, v: u8) -> Vec<u8> {
        let mut out = vec![y; w * h];
        for _ in 0..(w * h / 4) {
            out.push(u);
            out.push(v);
        }
        out
    }

    #[test]
    fn bt709_limited_round_trip_recovers_colour() {
        for &(r, g, b) in &[
            (200u8, 60u8, 40u8),
            (0, 0, 0),
            (255, 255, 255),
            (16, 128, 240),
            (90, 200, 30),
        ] {
            let (y, u, v) = rgb_to_yuv709_limited(r as f32, g as f32, b as f32);
            let nv12 = flat_nv12(4, 4, y.round() as u8, u.round() as u8, v.round() as u8);
            let rgba = nv12_to_rgba(&nv12, 4, 4, Matrix::Bt709, false);
            for (c, want) in [r, g, b].into_iter().enumerate() {
                let got = rgba[c] as i32;
                assert!(
                    (got - want as i32).abs() <= 3,
                    "({r},{g},{b}) channel {c}: got {got}"
                );
            }
            assert_eq!(rgba[3], 255);
        }
    }

    #[test]
    fn matrices_give_different_colour() {
        let nv12 = flat_nv12(2, 2, 92, 105, 190);
        let bt709 = nv12_to_rgba(&nv12, 2, 2, Matrix::Bt709, false);
        let bt601 = nv12_to_rgba(&nv12, 2, 2, Matrix::Bt601, false);
        assert_ne!(bt709[..3], bt601[..3]);
    }

    #[test]
    fn pack_nv12_strips_padding() {
        // 4x4 frame, stride 6, 2 padding rows after luma (so uv starts at 6*6 = 36).
        let mut src = vec![0u8; 6 * 6 + 6 * 2];
        for r in 0..4 {
            for x in 0..4 {
                src[r * 6 + x] = (r * 10 + x) as u8;
            }
        }
        let uv = 36;
        for r in 0..2 {
            for x in 0..4 {
                src[uv + r * 6 + x] = 100 + (r * 4 + x) as u8;
            }
        }
        let tight = pack_nv12(&src, 4, 4, 6, uv).expect("pack");
        assert_eq!(tight.len(), 16 + 8);
        assert_eq!(tight[0], 0);
        assert_eq!(tight[4], 10); // second luma row
        assert_eq!(tight[16], 100); // first chroma byte
        assert_eq!(tight[16 + 7], 107); // last chroma byte of the second chroma row
        assert!(pack_nv12(&src[..20], 4, 4, 6, uv).is_err());
    }

    #[test]
    fn pack_bgra_honours_negative_stride() {
        // 2x2 image, bottom-up: memory row 0 is the bottom image row.
        let stride = 8isize;
        let mem = vec![
            // memory row 0 = image bottom row (pixels C, D)
            3, 0, 0, 0, 4, 0, 0, 0, // padding-free row
            // memory row 1 = image top row (pixels A, B)
            1, 0, 0, 0, 2, 0, 0, 0,
        ];
        // With stride -8, image row 0 (top) is at (h-1-0)*8 = 8 -> memory row 1.
        let out = pack_bgra(&mem, 2, 2, -stride).expect("pack");
        assert_eq!(out[0], 1);
        assert_eq!(out[4], 2);
        assert_eq!(out[8], 3);
        assert_eq!(out[12], 4);
    }

    #[test]
    fn rotation_moves_pixels_clockwise() {
        // 2x1 image [A B] (RGBA with R = 1, 2).
        let rgba = vec![1, 0, 0, 255, 2, 0, 0, 255];
        let r90 = upright(&rgba, 2, 1, 90);
        assert_eq!((r90.width, r90.height), (1, 2));
        assert_eq!((r90.rgba[0], r90.rgba[4]), (1, 2)); // top A, bottom B
        let r270 = upright(&rgba, 2, 1, 270);
        assert_eq!((r270.rgba[0], r270.rgba[4]), (2, 1)); // top B, bottom A
        let r180 = upright(&rgba, 2, 1, 180);
        assert_eq!((r180.width, r180.height), (2, 1));
        assert_eq!((r180.rgba[0], r180.rgba[4]), (2, 1));
    }

    #[test]
    fn rotation_values_are_normalised() {
        assert_eq!(normalize_rotation(90), 90);
        assert_eq!(normalize_rotation(450), 90);
        assert_eq!(normalize_rotation(45), 0);
    }
}

#[cfg(all(test, windows))]
mod win_tests {
    use super::mf::ensure_mf;
    use super::VideoReader;
    use crate::Image;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr::null_mut;
    use windows::core::PCWSTR;
    use windows::Win32::Media::MediaFoundation::*;

    const W: u32 = 320;
    const H: u32 = 180;
    const FPS: u32 = 30;
    const FRAMES: u32 = 90;

    fn test_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kinema-video-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create test dir");
        dir
    }

    /// A generated test file, removed when dropped.
    struct Fixture {
        path: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn pack2(a: u32, b: u32) -> u64 {
        ((a as u64) << 32) | b as u64
    }

    /// BT.709 limited-range RGB to YUV for one colour (integer approximation).
    fn rgb_to_yuv709(r: i32, g: i32, b: i32) -> (u8, u8, u8) {
        let y = ((47 * r + 157 * g + 16 * b + 128) >> 8) + 16;
        let u = ((-26 * r - 87 * g + 112 * b + 128) >> 8) + 128;
        let v = ((112 * r - 102 * g - 10 * b + 128) >> 8) + 128;
        (
            y.clamp(0, 255) as u8,
            u.clamp(0, 255) as u8,
            v.clamp(0, 255) as u8,
        )
    }

    /// One flat NV12 frame of `rgb` (BT.709 limited).
    fn nv12_frame(rgb: [u8; 3]) -> Vec<u8> {
        let (w, h) = (W as usize, H as usize);
        let mut out = vec![0u8; w * h * 3 / 2];
        let (r, g, b) = (rgb[0] as i32, rgb[1] as i32, rgb[2] as i32);
        let (y, u, v) = rgb_to_yuv709(r, g, b);
        for px in out.iter_mut().take(w * h) {
            *px = y;
        }
        for i in 0..(w * h / 4) {
            out[w * h + 2 * i] = u;
            out[w * h + 2 * i + 1] = v;
        }
        out
    }

    /// Makes an H.264 MP4 with the Sink Writer. Frame `n` has colour `colour(n)`.
    fn write_clip(path: &Path, frames: u32, colour: impl Fn(u32) -> [u8; 3]) {
        ensure_mf().expect("MFStartup");
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let writer = MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, None)
                .expect("MFCreateSinkWriterFromURL");

            let out = MFCreateMediaType().expect("media type");
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).unwrap();
            out.SetUINT32(&MF_MT_AVG_BITRATE, 2_000_000).unwrap();
            out.SetUINT64(&MF_MT_FRAME_SIZE, pack2(W, H)).unwrap();
            out.SetUINT64(&MF_MT_FRAME_RATE, pack2(FPS, 1)).unwrap();
            out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack2(1, 1))
                .unwrap();
            out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .unwrap();
            // The colour tags must be on the H.264 output too, or the SPS VUI says
            // "unspecified" and decoders fall back to BT.601.
            out.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)
                .unwrap();
            out.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
                .unwrap();
            out.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)
                .unwrap();
            let stream = writer.AddStream(&out).expect("AddStream");

            let input = MFCreateMediaType().expect("media type");
            input
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .unwrap();
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).unwrap();
            input.SetUINT64(&MF_MT_FRAME_SIZE, pack2(W, H)).unwrap();
            input.SetUINT64(&MF_MT_FRAME_RATE, pack2(FPS, 1)).unwrap();
            input
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack2(1, 1))
                .unwrap();
            input
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .unwrap();
            input
                .SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)
                .unwrap();
            input
                .SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
                .unwrap();
            input
                .SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)
                .unwrap();
            writer
                .SetInputMediaType(stream, &input, None)
                .expect("SetInputMediaType");
            writer.BeginWriting().expect("BeginWriting");

            let frame_dur = 10_000_000i64 / FPS as i64;
            for n in 0..frames {
                let nv12 = nv12_frame(colour(n));
                let buf = MFCreateMemoryBuffer(nv12.len() as u32).expect("buffer");
                let mut ptr: *mut u8 = null_mut();
                buf.Lock(&mut ptr, None, None).expect("Lock");
                std::ptr::copy_nonoverlapping(nv12.as_ptr(), ptr, nv12.len());
                buf.Unlock().expect("Unlock");
                buf.SetCurrentLength(nv12.len() as u32)
                    .expect("SetCurrentLength");
                let sample = MFCreateSample().expect("sample");
                sample.AddBuffer(&buf).expect("AddBuffer");
                sample.SetSampleTime(n as i64 * frame_dur).expect("time");
                sample.SetSampleDuration(frame_dur).expect("duration");
                writer.WriteSample(stream, &sample).expect("WriteSample");
            }
            writer.Finalize().expect("Finalize");
        }
    }

    /// Grey level for frame `n`. The index is carried in the red channel (and in
    /// luma). A red step of 2 per frame is below the resolution of 8-bit 4:2:0
    /// YUV, so consecutive frames decode identically. Grey with a step of 255/89
    /// keeps every frame distinct, so the index reads back exactly.
    fn ramp_level(n: u32) -> u8 {
        (n as f64 * 255.0 / (FRAMES - 1) as f64).round() as u8
    }

    fn ramp_clip(name: &str) -> (Fixture, PathBuf) {
        let path = test_dir().join(format!("{name}.mp4"));
        write_clip(&path, FRAMES, |n| {
            let v = ramp_level(n);
            [v, v, v]
        });
        (Fixture { path: path.clone() }, path)
    }

    fn mean_rgb(img: &Image) -> [f64; 3] {
        let n = (img.width * img.height) as f64;
        let mut sum = [0f64; 3];
        for px in img.rgba.chunks(4) {
            sum[0] += px[0] as f64;
            sum[1] += px[1] as f64;
            sum[2] += px[2] as f64;
        }
        [sum[0] / n, sum[1] / n, sum[2] / n]
    }

    /// The frame index a decoded ramp frame encodes (inverse of `ramp_level`).
    fn index_of(img: &Image) -> i64 {
        (mean_rgb(img)[0] * (FRAMES - 1) as f64 / 255.0).round() as i64
    }

    fn assert_index_near(img: &Image, expected: i64, what: &str) {
        let got = index_of(img);
        assert!(
            (got - expected).abs() <= 1,
            "{what}: expected frame {expected}, decoded frame {got} (mean rgb {:?})",
            mean_rgb(img)
        );
    }

    /// Skip with a printed reason when this machine cannot write H.264, which the fixtures
    /// need. A runner without the encoder must fail nothing, but the skip must be visible.
    fn mf_ok() -> bool {
        match kinema_encode::mf::usable() {
            Ok(()) => true,
            Err(why) => {
                eprintln!(
                    "skipped {}: Media Foundation cannot encode H.264 here ({why})",
                    module_path!()
                );
                false
            }
        }
    }

    #[test]
    fn info_reports_clip_properties() {
        if !mf_ok() {
            return;
        }
        let (_fx, path) = ramp_clip("info");
        let reader = VideoReader::open(&path).expect("open");
        let info = reader.info();
        assert_eq!((info.width, info.height), (W, H));
        assert_eq!(info.fps, (FPS, 1));
        assert!(
            (info.duration_s - 3.0).abs() <= 0.1,
            "duration {} s",
            info.duration_s
        );
        assert!(!info.has_audio);
    }

    #[test]
    fn frame_at_targets_are_the_right_frames() {
        if !mf_ok() {
            return;
        }
        let (_fx, path) = ramp_clip("targets");
        let mut reader = VideoReader::open(&path).expect("open");
        let first = reader.frame_at(0.0).expect("frame 0");
        assert_index_near(&first, 0, "t=0");
        assert_eq!((first.width, first.height), (W, H));
        assert_index_near(&reader.frame_at(1.0).expect("t=1"), 30, "t=1.0");
        assert_index_near(&reader.frame_at(2.5).expect("t=2.5"), 75, "t=2.5");
    }

    #[test]
    fn sequential_reads_are_monotonic_and_match_index() {
        if !mf_ok() {
            return;
        }
        let (_fx, path) = ramp_clip("sequential");
        let mut reader = VideoReader::open(&path).expect("open");
        let mut prev = -1i64;
        for n in 0..FRAMES {
            let img = reader
                .frame_at(n as f64 / FPS as f64)
                .unwrap_or_else(|e| panic!("frame {n}: {e:?}"));
            assert_index_near(&img, n as i64, &format!("sequential frame {n}"));
            let got = index_of(&img);
            assert!(got >= prev, "frame {n} went backwards: {got} after {prev}");
            prev = got;
        }
    }

    #[test]
    fn seeking_backwards_works() {
        if !mf_ok() {
            return;
        }
        let (_fx, path) = ramp_clip("backwards");
        let mut reader = VideoReader::open(&path).expect("open");
        assert_index_near(&reader.frame_at(2.0).expect("t=2"), 60, "t=2.0");
        assert_index_near(
            &reader.frame_at(0.5).expect("t=0.5"),
            15,
            "t=0.5 after seek back",
        );
    }

    #[test]
    fn time_beyond_the_end_gives_the_last_frame() {
        if !mf_ok() {
            return;
        }
        let (_fx, path) = ramp_clip("beyond");
        let mut reader = VideoReader::open(&path).expect("open");
        let last = reader.frame_at(100.0).expect("t=100 must not error");
        assert_index_near(&last, (FRAMES - 1) as i64, "t=100");
        // Asking again further past the end must return the same frame.
        let again = reader.frame_at(1000.0).expect("t=1000 must not error");
        assert_index_near(&again, (FRAMES - 1) as i64, "t=1000");
    }

    #[test]
    fn nan_and_negative_times_are_bad_time() {
        if !mf_ok() {
            return;
        }
        let (_fx, path) = ramp_clip("badtime");
        let mut reader = VideoReader::open(&path).expect("open");
        for t in [f64::NAN, -1.0, -0.001] {
            let err = reader.frame_at(t).expect_err("bad time must fail");
            assert_eq!(err.code, "media-bad-time", "for t={t}");
        }
    }

    #[test]
    fn flat_colour_decodes_with_correct_colour() {
        if !mf_ok() {
            return;
        }
        let path = test_dir().join("flat.mp4");
        let _fx = Fixture { path: path.clone() };
        write_clip(&path, 10, |_| [200, 60, 40]);
        let mut reader = VideoReader::open(&path).expect("open");
        let img = reader.frame_at(0.1).expect("frame");
        let mean = mean_rgb(&img);
        for (c, want) in [200.0, 60.0, 40.0].into_iter().enumerate() {
            assert!(
                (mean[c] - want).abs() <= 6.0,
                "channel {c}: mean {:.1}, want {want} (+/-6); full mean {:?}",
                mean[c],
                mean
            );
        }
        assert!(img.rgba.chunks(4).all(|p| p[3] == 255), "alpha must be 255");
    }

    #[test]
    fn garbage_file_is_corrupt() {
        if !mf_ok() {
            return;
        }
        let path = test_dir().join("garbage.mp4");
        let _fx = Fixture { path: path.clone() };
        std::fs::write(&path, b"this is not a video file ".repeat(64)).expect("write");
        let err = VideoReader::open(&path).err().expect("garbage must fail");
        assert_eq!(err.code, "media-corrupt", "{err:?}");
    }

    #[test]
    fn missing_file_is_io() {
        let path = test_dir().join("does-not-exist.mp4");
        let err = VideoReader::open(&path).err().expect("missing must fail");
        assert_eq!(err.code, "media-io", "{err:?}");
    }

    /// Finds a small real clip under Downloads (or KINEMA_TEST_VIDEO). None if absent.
    fn real_clip() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("KINEMA_TEST_VIDEO") {
            let p = PathBuf::from(p);
            return p.is_file().then_some(p);
        }
        let root = PathBuf::from(std::env::var("USERPROFILE").ok()?).join("Downloads");
        let mut best: Option<(u64, PathBuf)> = None;
        let mut stack = vec![(root, 0u32)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let name = e.file_name();
                    let skip = name == "node_modules" || name == ".git" || name == "target";
                    if depth < 3 && !skip {
                        stack.push((p, depth + 1));
                    }
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext != "mp4" && ext != "mov" {
                    continue;
                }
                let Ok(meta) = e.metadata() else { continue };
                let len = meta.len();
                let smaller = match &best {
                    None => true,
                    Some((l, _)) => len < *l,
                };
                if (1..=30_000_000).contains(&len) && smaller {
                    best = Some((len, p));
                }
            }
        }
        best.map(|(_, p)| p)
    }

    #[test]
    fn real_clip_seek_matches_sequential_read() {
        let Some(path) = real_clip() else {
            eprintln!("skipped: no small .mp4/.mov found under Downloads (set KINEMA_TEST_VIDEO)");
            return;
        };
        let mut reader = VideoReader::open(&path).expect("open real clip");
        let info = reader.info().clone();
        eprintln!(
            "real clip {}: {}x{}, {}/{} fps, {:.2} s, audio={}",
            path.display(),
            info.width,
            info.height,
            info.fps.0,
            info.fps.1,
            info.duration_s,
            info.has_audio
        );
        // Sequential read of up to 240 frames, timed.
        let fps = info.fps.0 as f64 / info.fps.1.max(1) as f64;
        let fps = if fps > 0.0 { fps } else { 30.0 };
        let n = ((info.duration_s.min(8.0)) * fps).floor() as u32;
        let n = n.clamp(1, 240);
        let start = std::time::Instant::now();
        let mut seq = Vec::with_capacity(n as usize);
        for i in 0..n {
            seq.push(reader.frame_at(i as f64 / fps).expect("sequential frame"));
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
        eprintln!("sequential: {n} frames, {ms:.2} ms/frame");
        // Seek directly to the last sequential frame on a new reader.
        let target_idx = (n - 1) as usize;
        let t = target_idx as f64 / fps;
        let mut fresh = VideoReader::open(&path).expect("reopen");
        let jumped = fresh.frame_at(t).expect("seek");
        assert_eq!(
            jumped, seq[target_idx],
            "seek to {t:.3} s differs from sequential decode"
        );
        // And back again on the same reader.
        let back = reader.frame_at(0.0).expect("back to 0");
        assert_eq!(back, seq[0], "frame at 0 differs after a seek back");
    }
}
