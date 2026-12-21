//! Windows Media Foundation backend: H.264 video and optional AAC audio in an MP4,
//! written through the Sink Writer (`MFCreateSinkWriterFromURL`).
//!
//! Hardware encoders (NVENC, Quick Sync, AMF) are requested with
//! `MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS`. If the writer will not start that way, the
//! open is retried with software encoders. `EncodeReport::hardware` is true only when the
//! video encoder the writer actually uses matches, by friendly name, a hardware encoder
//! the system enumerates. Anything that cannot be read reports false.
//!
//! RGBA8 frames are converted to NV12 here, deterministically: BT.709 coefficients,
//! limited (16-235) range, chroma averaged over each 2x2 block. Alpha is ignored. The
//! media types carry matching colour tags so players decode the colour correctly.
//!
//! Audio is interleaved f32 converted to PCM16 with rounding. Samples outside [-1, 1]
//! (and NaN) are clamped and counted; the count is printed as a warning by `finish`.
//!
//! A sink must be used on the thread that opened it, because COM is initialised per thread.

use crate::{AudioSpec, EncodeError, Sink, VideoSpec};
use std::path::Path;

/// Open an MP4 at `path` with H.264 video and, when `audio` is given, AAC audio.
#[cfg(windows)]
pub fn open(
    path: &Path,
    video: &VideoSpec,
    audio: Option<&AudioSpec>,
) -> Result<Box<dyn Sink>, EncodeError> {
    win::open(path, video, audio)
}

/// Open an MP4 at `path`. Media Foundation exists only on Windows.
#[cfg(not(windows))]
pub fn open(
    _path: &Path,
    _video: &VideoSpec,
    _audio: Option<&AudioSpec>,
) -> Result<Box<dyn Sink>, EncodeError> {
    Err(EncodeError::new(
        "encode-unavailable",
        "Media Foundation is only available on Windows",
        "use the av1 backend instead, which runs on every platform",
    ))
}

/// Whether this machine can actually write H.264 through Media Foundation.
///
/// A Windows machine can have Media Foundation and still have no H.264 encoder MFT: a bare CI
/// runner, a Server Core image, and an N edition without the Media Feature Pack are all cases
/// where every encode here fails for a reason that is not a bug in this crate. The probe does
/// the real thing — opens a writer, pushes one small frame and finalises — because enumerating
/// an encoder is not the same as being able to use it.
///
/// Tests call this first and print the reason they skipped, so a skip is visible in CI output
/// rather than looking like a pass.
pub fn usable() -> Result<(), String> {
    #[cfg(not(windows))]
    {
        Err("Media Foundation is only available on Windows".to_string())
    }
    #[cfg(windows)]
    {
        let path = std::env::temp_dir().join(format!("kinema-mf-probe-{}.mp4", std::process::id()));
        let spec = VideoSpec {
            width: 64,
            height: 48,
            fps: (30, 1),
            bitrate_kbps: 0, format: Default::default(),
        };
        let attempt = (|| -> Result<(), String> {
            let mut sink = open(&path, &spec, None).map_err(|e| e.message)?;
            sink.video_frame(&vec![0u8; 64 * 48 * 4])
                .map_err(|e| e.message)?;
            sink.finish().map_err(|e| e.message)?;
            Ok(())
        })();
        let _ = std::fs::remove_file(&path);
        attempt
    }
}

#[cfg(windows)]
mod win {
    use crate::{AudioSpec, EncodeError, EncodeReport, Sink, VideoSpec};
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows::core::{Error as WinError, Interface, GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{E_POINTER, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::Media::MediaFoundation::{
        IMFActivate, IMFAttributes, IMFByteStream, IMFMediaType, IMFSample, IMFSinkWriter,
        IMFSinkWriterEx, IMFTransform, MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateAttributes,
        MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL,
        MFMediaType_Audio, MFMediaType_Video, MFNominalRange_16_235, MFSampleExtension_CleanPoint,
        MFShutdown, MFStartup, MFTEnumEx, MFT_FRIENDLY_NAME_Attribute, MFVideoFormat_H264,
        MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709,
        MFVideoTransFunc_709, MFVideoTransferMatrix_BT709, MFSTARTUP_FULL,
        MFT_CATEGORY_AUDIO_ENCODER, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE,
        MFT_REGISTER_TYPE_INFO, MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, MF_MT_AAC_PAYLOAD_TYPE,
        MF_MT_ALL_SAMPLES_INDEPENDENT, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
        MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
        MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
        MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE,
        MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SAMPLE_SIZE, MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION,
        MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX,
        MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
    };

    const HINT_ENCODER: &str = "The H.264 or AAC encoder may be missing on this Windows edition \
        (N editions need the Media Feature Pack). Install it, or use the av1 backend. If a \
        hardware encoder is involved, update the GPU driver.";
    const HINT_IO: &str = "Check that the folder exists and is writable, and that the file is \
        not open in another program.";
    const HINT_AAC: &str = "The AAC encoder may be missing on this Windows edition (N editions \
        need the Media Feature Pack). Install it, or encode without audio.";
    /// H.264 High profile, as `eAVEncH264VProfile_High`.
    const H264_PROFILE_HIGH: u32 = 100;
    /// `MFSTARTUP` and sample times are in 100 ns units.
    const TICKS_PER_SECOND: u128 = 10_000_000;
    /// AAC average bytes per second the encoder accepts: 96, 128, 160 and 192 kbit/s.
    const AAC_BYTES_PER_SECOND: [u32; 4] = [12_000, 16_000, 20_000, 24_000];

    pub(super) fn open(
        path: &Path,
        video: &VideoSpec,
        audio: Option<&AudioSpec>,
    ) -> Result<Box<dyn Sink>, EncodeError> {
        if let Some(a) = audio {
            check_audio(a)?;
        }
        // Create the file first, so an unwritable path fails as a plain I/O error.
        File::create(path).map_err(|e| {
            EncodeError::new(
                "encode-io",
                format!("cannot create {}: {e}", path.display()),
                HINT_IO,
            )
        })?;
        // A hardware writer that will not start is retried with software encoders.
        let built = Mp4Sink::build(path, video, audio, true)
            .or_else(|_| Mp4Sink::build(path, video, audio, false));
        match built {
            Ok(sink) => Ok(Box::new(sink)),
            Err(e) => {
                let _ = std::fs::remove_file(path);
                Err(e)
            }
        }
    }

    fn check_audio(a: &AudioSpec) -> Result<(), EncodeError> {
        if !matches!(a.sample_rate, 44_100 | 48_000) {
            return Err(EncodeError::new(
                "encode-bad-spec",
                format!(
                    "audio sample rate {} Hz is not supported by the MP4 AAC path",
                    a.sample_rate
                ),
                "resample the audio to 44100 or 48000 Hz first",
            ));
        }
        if !(1..=2).contains(&a.channels) {
            return Err(EncodeError::new(
                "encode-bad-spec",
                format!("{} audio channels; AAC here takes 1 or 2", a.channels),
                "downmix to mono or stereo first",
            ));
        }
        Ok(())
    }

    /// Owns COM and Media Foundation for one sink. Declared last in `Mp4Sink` so that
    /// Media Foundation shuts down only after the writer has been released.
    pub(super) struct MfRuntime {
        mf_started: bool,
        com_initialized: bool,
    }

    impl MfRuntime {
        pub(super) fn start() -> Result<Self, EncodeError> {
            let mut rt = MfRuntime {
                mf_started: false,
                com_initialized: false,
            };
            // S_OK and S_FALSE both add a reference that must be balanced. RPC_E_CHANGED_MODE
            // means this thread already has an apartment of the other model; that is fine for
            // Media Foundation, and the reference is then not ours to release.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr == S_OK || hr == S_FALSE {
                rt.com_initialized = true;
            } else if hr != RPC_E_CHANGED_MODE {
                return Err(EncodeError::new(
                    "encode-unavailable",
                    format!("CoInitializeEx failed: HRESULT 0x{:08X}", hr.0 as u32),
                    "COM could not start on this thread; run the encode from a normal thread",
                ));
            }
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| {
                hr_error(
                    "encode-unavailable",
                    "MFStartup",
                    &e,
                    "Media Foundation is missing or disabled. On Windows N editions install the \
                     Media Feature Pack, or use the av1 backend.",
                )
            })?;
            rt.mf_started = true;
            Ok(rt)
        }
    }

    impl Drop for MfRuntime {
        fn drop(&mut self) {
            if self.mf_started {
                let _ = unsafe { MFShutdown() };
            }
            if self.com_initialized {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Removes the output file on drop unless `finish` disarmed it, so a failed encode
    /// does not leave a half-written MP4 behind.
    struct Cleanup {
        path: PathBuf,
        armed: bool,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            if self.armed {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    struct VideoState {
        stream: u32,
        width: u32,
        height: u32,
        fps: (u32, u32),
        frames: u64,
        nv12: Vec<u8>,
    }

    struct AudioState {
        stream: u32,
        sample_rate: u32,
        channels: u16,
        /// Frames per channel written so far.
        frames: u64,
        /// Samples that were outside [-1, 1] or NaN, and so were clamped or zeroed.
        clipped: u64,
    }

    /// Field order matters: fields drop in declaration order, so the writer is released
    /// first, then the partial file is removed, then Media Foundation shuts down.
    pub(super) struct Mp4Sink {
        writer: IMFSinkWriter,
        cleanup: Cleanup,
        hardware: bool,
        video: VideoState,
        audio: Option<AudioState>,
        _mf: MfRuntime,
    }

    impl Mp4Sink {
        fn build(
            path: &Path,
            video: &VideoSpec,
            audio: Option<&AudioSpec>,
            hardware: bool,
        ) -> Result<Self, EncodeError> {
            let mf = MfRuntime::start()?;
            let writer = create_writer(path, hardware)?;
            let mut sink = Mp4Sink {
                writer,
                cleanup: Cleanup {
                    path: path.to_path_buf(),
                    armed: true,
                },
                hardware: false,
                video: VideoState {
                    stream: 0,
                    width: video.width,
                    height: video.height,
                    fps: video.fps,
                    frames: 0,
                    nv12: Vec::new(),
                },
                audio: None,
                _mf: mf,
            };
            sink.add_video(video)?;
            if let Some(a) = audio {
                sink.audio = Some(sink.add_audio(a)?);
            }
            unsafe { sink.writer.BeginWriting() }
                .map_err(|e| hr_error("encode-failed", "BeginWriting", &e, HINT_ENCODER))?;
            sink.hardware = encoder_is_hardware(
                &sink.writer,
                sink.video.stream,
                MFT_CATEGORY_VIDEO_ENCODER,
                MFVideoFormat_H264,
            );
            Ok(sink)
        }

        fn add_video(&mut self, spec: &VideoSpec) -> Result<(), EncodeError> {
            let (w, h, fps) = (spec.width, spec.height, spec.fps);
            let bitrate = if spec.bitrate_kbps > 0 {
                spec.bitrate_kbps.saturating_mul(1000)
            } else {
                default_video_bitrate(w, h, fps)
            };

            let out = video_media_type(w, h, fps, &MFVideoFormat_H264, Some(bitrate))
                .map_err(|e| hr_error("encode-failed", "H.264 output type", &e, HINT_ENCODER))?;
            unsafe { out.SetUINT32(&MF_MT_MPEG2_PROFILE, H264_PROFILE_HIGH) }
                .map_err(|e| hr_error("encode-failed", "H.264 profile", &e, HINT_ENCODER))?;

            let input = video_media_type(w, h, fps, &MFVideoFormat_NV12, None)
                .map_err(|e| hr_error("encode-failed", "NV12 input type", &e, HINT_ENCODER))?;
            let nv12_len = (w as u64 * h as u64 * 3 / 2) as u32;
            set_raw_video_extras(&input, w, nv12_len)
                .map_err(|e| hr_error("encode-failed", "NV12 input type", &e, HINT_ENCODER))?;

            let stream = unsafe { self.writer.AddStream(&out) }
                .map_err(|e| hr_error("encode-failed", "AddStream (H.264)", &e, HINT_ENCODER))?;
            unsafe {
                self.writer
                    .SetInputMediaType(stream, &input, None::<&IMFAttributes>)
            }
            .map_err(|e| {
                hr_error(
                    "encode-failed",
                    "SetInputMediaType (NV12)",
                    &e,
                    HINT_ENCODER,
                )
            })?;
            self.video.stream = stream;
            Ok(())
        }

        fn add_audio(&mut self, spec: &AudioSpec) -> Result<AudioState, EncodeError> {
            let rate = spec.sample_rate;
            let channels = u32::from(spec.channels);
            let bytes_per_second = aac_bytes_per_second(spec.bitrate_kbps);

            let out = audio_media_type_base(&MFAudioFormat_AAC)
                .map_err(|e| hr_error("encode-failed", "AAC output type", &e, HINT_AAC))?;
            set_aac_output(&out, rate, channels, bytes_per_second)
                .map_err(|e| hr_error("encode-failed", "AAC output type", &e, HINT_AAC))?;

            let input = audio_media_type_base(&MFAudioFormat_PCM)
                .map_err(|e| hr_error("encode-failed", "PCM input type", &e, HINT_AAC))?;
            set_pcm_input(&input, rate, channels)
                .map_err(|e| hr_error("encode-failed", "PCM input type", &e, HINT_AAC))?;

            let stream = unsafe { self.writer.AddStream(&out) }
                .map_err(|e| hr_error("encode-failed", "AddStream (AAC)", &e, HINT_AAC))?;
            unsafe {
                self.writer
                    .SetInputMediaType(stream, &input, None::<&IMFAttributes>)
            }
            .map_err(|e| hr_error("encode-failed", "SetInputMediaType (PCM)", &e, HINT_AAC))?;

            Ok(AudioState {
                stream,
                sample_rate: rate,
                channels: spec.channels,
                frames: 0,
                clipped: 0,
            })
        }
    }

    impl Sink for Mp4Sink {
        fn video_frame(&mut self, rgba: &[u8]) -> Result<(), EncodeError> {
            let v = &mut self.video;
            let (w, h) = (v.width as usize, v.height as usize);
            if rgba.len() != w * h * 4 {
                return Err(EncodeError::new(
                    "encode-bad-frame",
                    format!(
                        "frame {} is {} bytes; {}x{} RGBA8 needs {}",
                        v.frames,
                        rgba.len(),
                        w,
                        h,
                        w * h * 4
                    ),
                    "pass exactly width * height * 4 bytes of straight RGBA8 per frame",
                ));
            }
            rgba_to_nv12(rgba, w, h, &mut v.nv12);
            let ts = ticks_at(v.frames, v.fps.0, v.fps.1);
            let dur = ticks_at(v.frames + 1, v.fps.0, v.fps.1) - ts;
            write_sample(&self.writer, v.stream, &v.nv12, ts, dur, v.frames == 0).map_err(|e| {
                hr_error(
                    "encode-failed",
                    &format!("WriteSample (video frame {})", v.frames),
                    &e,
                    HINT_ENCODER,
                )
            })?;
            v.frames += 1;
            Ok(())
        }

        fn audio(&mut self, interleaved: &[f32]) -> Result<(), EncodeError> {
            let Some(audio) = self.audio.as_mut() else {
                return Err(EncodeError::new(
                    "encode-bad-spec",
                    "this file was opened without an audio track",
                    "pass an AudioSpec to open, or drop the audio calls",
                ));
            };
            let ch = usize::from(audio.channels);
            let leftover = interleaved.len() % ch;
            if leftover != 0 {
                return Err(EncodeError::new(
                    "encode-bad-spec",
                    format!(
                        "{} samples is not a whole number of {ch}-channel frames",
                        interleaved.len()
                    ),
                    "pass interleaved samples in whole frames",
                ));
            }
            if interleaved.is_empty() {
                return Ok(());
            }
            let mut pcm = Vec::with_capacity(interleaved.len() * 2);
            for &x in interleaved {
                // NaN fails the range test too, so it is counted and written as silence.
                if !(-1.0..=1.0).contains(&x) {
                    audio.clipped += 1;
                }
                let v = if x.is_nan() {
                    0
                } else {
                    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
                };
                pcm.extend_from_slice(&v.to_le_bytes());
            }
            let frames = (interleaved.len() / ch) as u64;
            let ts = ticks_at(audio.frames, audio.sample_rate, 1);
            let end = ticks_at(audio.frames + frames, audio.sample_rate, 1);
            write_sample(&self.writer, audio.stream, &pcm, ts, end - ts, false)
                .map_err(|e| hr_error("encode-failed", "WriteSample (audio)", &e, HINT_AAC))?;
            audio.frames += frames;
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<EncodeReport, EncodeError> {
            let mut sink = *self;
            unsafe { sink.writer.Finalize() }
                .map_err(|e| hr_error("encode-failed", "Finalize", &e, HINT_ENCODER))?;
            sink.cleanup.armed = false;
            let bytes = std::fs::metadata(&sink.cleanup.path)
                .map(|m| m.len())
                .map_err(|e| {
                    EncodeError::new(
                        "encode-io",
                        format!("cannot read back {}: {e}", sink.cleanup.path.display()),
                        HINT_IO,
                    )
                })?;
            let (fps_num, fps_den) = sink.video.fps;
            let video_s = sink.video.frames as f64 * f64::from(fps_den) / f64::from(fps_num);
            let (audio_frames, audio_s, clipped) = match &sink.audio {
                Some(a) => (
                    a.frames,
                    a.frames as f64 / f64::from(a.sample_rate),
                    a.clipped,
                ),
                None => (0, 0.0, 0),
            };
            if clipped > 0 {
                eprintln!(
                    "warning: {clipped} audio samples were outside [-1, 1] or NaN and were clamped"
                );
            }
            Ok(EncodeReport {
                backend: "media-foundation",
                codec: "h264",
                hardware: sink.hardware,
                frames: sink.video.frames,
                audio_samples: audio_frames,
                bytes,
                duration_s: video_s.max(audio_s),
            })
        }
    }

    /// Creates the sink writer at `path`, with hardware transforms on or off.
    fn create_writer(path: &Path, hardware: bool) -> Result<IMFSinkWriter, EncodeError> {
        let attrs = sink_attributes(hardware)
            .map_err(|e| hr_error("encode-failed", "sink writer attributes", &e, HINT_ENCODER))?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let description = if hardware {
            "MFCreateSinkWriterFromURL (hardware)"
        } else {
            "MFCreateSinkWriterFromURL (software)"
        };
        unsafe {
            MFCreateSinkWriterFromURL(
                PCWSTR::from_raw(wide.as_ptr()),
                None::<&IMFByteStream>,
                &attrs,
            )
        }
        .map_err(|e| hr_error("encode-failed", description, &e, HINT_ENCODER))
    }

    fn sink_attributes(hardware: bool) -> windows::core::Result<IMFAttributes> {
        let mut attrs: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut attrs, 2)? };
        let attrs = attrs.ok_or_else(|| WinError::from(E_POINTER))?;
        unsafe {
            attrs.SetUINT32(
                &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                u32::from(hardware),
            )?;
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        }
        Ok(attrs)
    }

    /// A video media type with the size, rate, pixel aspect and colour tags filled in.
    /// The colour tags are the same on the input and output types, as players need.
    fn video_media_type(
        w: u32,
        h: u32,
        fps: (u32, u32),
        subtype: &GUID,
        bitrate: Option<u32>,
    ) -> windows::core::Result<IMFMediaType> {
        let t = unsafe { MFCreateMediaType()? };
        unsafe {
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            if let Some(b) = bitrate {
                t.SetUINT32(&MF_MT_AVG_BITRATE, b)?;
            }
            t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pack(fps.0, fps.1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        }
        Ok(t)
    }

    fn set_raw_video_extras(
        t: &IMFMediaType,
        w: u32,
        sample_size: u32,
    ) -> windows::core::Result<()> {
        unsafe {
            t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
            t.SetUINT32(&MF_MT_SAMPLE_SIZE, sample_size)?;
            t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)
        }
    }

    fn set_aac_output(
        t: &IMFMediaType,
        rate: u32,
        channels: u32,
        bytes_per_second: u32,
    ) -> windows::core::Result<()> {
        unsafe {
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_per_second)?;
            t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            t.SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)
        }
    }

    fn set_pcm_input(t: &IMFMediaType, rate: u32, channels: u32) -> windows::core::Result<()> {
        unsafe {
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * 2)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * channels * 2)?;
            t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)
        }
    }

    fn audio_media_type_base(subtype: &GUID) -> windows::core::Result<IMFMediaType> {
        let t = unsafe { MFCreateMediaType()? };
        unsafe {
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        }
        Ok(t)
    }

    /// AAC average bytes per second: `kbps` snapped to the nearest value the encoder
    /// accepts. 0 means the default of 192 kbit/s.
    fn aac_bytes_per_second(kbps: u32) -> u32 {
        let kbps = if kbps == 0 { 192 } else { kbps };
        let wanted = kbps.saturating_mul(125); // kbit/s to bytes/s: x1000 / 8
        AAC_BYTES_PER_SECOND
            .iter()
            .copied()
            .min_by_key(|b| b.abs_diff(wanted))
            .unwrap_or(24_000)
    }

    /// Default video bitrate: about 0.1 bits per pixel per frame, clamped to 1-80 Mbit/s.
    fn default_video_bitrate(w: u32, h: u32, fps: (u32, u32)) -> u32 {
        let pixels_per_second = f64::from(w) * f64::from(h) * f64::from(fps.0) / f64::from(fps.1);
        (pixels_per_second * 0.1).clamp(1e6, 80e6) as u32
    }

    /// Packs two 32-bit halves into one attribute value (MF's ratio and size encoding).
    fn pack(hi: u32, lo: u32) -> u64 {
        (u64::from(hi) << 32) | u64::from(lo)
    }

    /// Timestamp of sample `n` in 100 ns units, for a rate of `rate_num / rate_den` per
    /// second, computed as exact integer math from the index so nothing accumulates.
    fn ticks_at(n: u64, rate_num: u32, rate_den: u32) -> i64 {
        (u128::from(n) * u128::from(rate_den) * TICKS_PER_SECOND / u128::from(rate_num)) as i64
    }

    /// Writes one sample with the given time, duration and payload.
    fn write_sample(
        writer: &IMFSinkWriter,
        stream: u32,
        data: &[u8],
        ts: i64,
        dur: i64,
        clean_point: bool,
    ) -> windows::core::Result<()> {
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut dst: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut dst, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let sample: IMFSample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(ts)?;
            sample.SetSampleDuration(dur)?;
            if clean_point {
                sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            }
            writer.WriteSample(stream, &sample)
        }
    }

    /// Straight RGBA8 to NV12, BT.709, limited range. Alpha is ignored. `w` and `h` are even.
    /// Each 2x2 block gives four luma values and one chroma pair, from its averaged RGB.
    /// Integer math throughout, so the output is identical on every run and machine.
    pub(super) fn rgba_to_nv12(rgba: &[u8], w: usize, h: usize, out: &mut Vec<u8>) {
        out.clear();
        out.resize(w * h * 3 / 2, 0);
        let (luma, chroma) = out.split_at_mut(w * h);
        for by in (0..h).step_by(2) {
            for bx in (0..w).step_by(2) {
                let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
                for dy in 0..2 {
                    for dx in 0..2 {
                        let p = (by + dy) * w + bx + dx;
                        let (r, g, b) = (
                            i32::from(rgba[p * 4]),
                            i32::from(rgba[p * 4 + 1]),
                            i32::from(rgba[p * 4 + 2]),
                        );
                        luma[p] = luma_of(r, g, b);
                        sr += r as u32;
                        sg += g as u32;
                        sb += b as u32;
                    }
                }
                let r = ((sr + 2) / 4) as i32;
                let g = ((sg + 2) / 4) as i32;
                let b = ((sb + 2) / 4) as i32;
                let at = (by / 2) * w + bx;
                chroma[at] = chroma_of(-103 * r - 347 * g + 450 * b);
                chroma[at + 1] = chroma_of(450 * r - 409 * g - 41 * b);
            }
        }
    }

    /// Y = 16 + 219 * (0.2126 R + 0.7152 G + 0.0722 B) / 255, scaled by 1024.
    fn luma_of(r: i32, g: i32, b: i32) -> u8 {
        (16 + ((187 * r + 629 * g + 63 * b + 512) >> 10)) as u8
    }

    /// 128 + 224 * (difference) / 255, scaled by 1024, clamped to the limited chroma range.
    fn chroma_of(scaled: i32) -> u8 {
        (128 + ((scaled + 512) >> 10)).clamp(16, 240) as u8
    }

    /// Whether the video encoder the writer uses is a hardware MFT. The writer's encoder
    /// is matched by friendly name against the hardware encoders the system enumerates.
    /// Any failure to read a name reports false: nothing is assumed.
    fn encoder_is_hardware(
        writer: &IMFSinkWriter,
        stream: u32,
        category: GUID,
        subtype: GUID,
    ) -> bool {
        let Ok(ex) = writer.cast::<IMFSinkWriterEx>() else {
            return false;
        };
        let Some(name) = encoder_name(&ex, stream, category) else {
            return false;
        };
        hardware_encoder_names(category, subtype).contains(&name)
    }

    /// Friendly name of the encoder transform the writer built for `stream`.
    fn encoder_name(ex: &IMFSinkWriterEx, stream: u32, category: GUID) -> Option<String> {
        for index in 0..8 {
            let mut found = GUID::zeroed();
            let mut transform: Option<IMFTransform> = None;
            let got = unsafe {
                ex.GetTransformForStream(
                    stream,
                    index,
                    Some(&mut found as *mut GUID),
                    &mut transform,
                )
            };
            if got.is_err() {
                break;
            }
            let Some(t) = transform else { continue };
            if found != category {
                continue;
            }
            let attrs = unsafe { t.GetAttributes() }.ok()?;
            return attribute_string(&attrs, &MFT_FRIENDLY_NAME_Attribute);
        }
        None
    }

    /// Friendly names of the hardware MFTs of `category` that accept H.264 or AAC output.
    fn hardware_encoder_names(category: GUID, subtype: GUID) -> Vec<String> {
        let major = if category == MFT_CATEGORY_AUDIO_ENCODER {
            MFMediaType_Audio
        } else {
            MFMediaType_Video
        };
        let info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: major,
            guidSubtype: subtype,
        };
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        let enumerated = unsafe {
            MFTEnumEx(
                category,
                MFT_ENUM_FLAG_HARDWARE,
                None,
                Some(&info as *const MFT_REGISTER_TYPE_INFO),
                &mut list,
                &mut count,
            )
        };
        let mut names = Vec::new();
        if enumerated.is_ok() && !list.is_null() {
            let slots = unsafe { std::slice::from_raw_parts_mut(list, count as usize) };
            for slot in slots.iter_mut() {
                // Taking the activate releases it when `activate` goes out of scope.
                if let Some(activate) = slot.take() {
                    if let Some(name) = attribute_string(&activate, &MFT_FRIENDLY_NAME_Attribute) {
                        names.push(name);
                    }
                }
            }
            unsafe { CoTaskMemFree(Some(list as *const c_void)) };
        }
        names
    }

    /// Reads a string attribute and frees the buffer Media Foundation allocated for it.
    fn attribute_string(attrs: &IMFAttributes, key: &GUID) -> Option<String> {
        let mut value = PWSTR(std::ptr::null_mut());
        let mut len = 0u32;
        unsafe { attrs.GetAllocatedString(key, &mut value, &mut len) }.ok()?;
        let text = unsafe { PCWSTR(value.0 as *const u16).to_string() }.ok();
        unsafe { CoTaskMemFree(Some(value.0 as *const c_void)) };
        text
    }

    fn hr_error(code: &'static str, what: &str, e: &WinError, hint: &'static str) -> EncodeError {
        EncodeError::new(
            code,
            format!("{what} failed: HRESULT 0x{:08X} ({e})", e.code().0 as u32),
            hint,
        )
    }
}

#[cfg(all(test, windows))]
mod tests {
    // `as_chunks` needs Rust 1.88; this crate's MSRV is 1.80, so chunks_exact stays.
    #![allow(clippy::chunks_exact_to_as_chunks)]

    use super::win::{rgba_to_nv12, MfRuntime};

    /// `MF_SOURCE_READERF_ENDOFSTREAM`.
    const MF_END_OF_STREAM: u32 = 0x2;
    /// `MF_SOURCE_READER_FIRST_VIDEO_STREAM`.
    const FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;
    use crate::{AudioSpec, Backend, EncodeReport, Sink, VideoSpec};
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use windows::core::PCWSTR;
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFMediaType, IMFSample, MFCreateAttributes, MFCreateMediaType,
        MFCreateSourceReaderFromURL, MFMediaType_Video, MFVideoFormat_RGB32, MF_MT_FRAME_SIZE,
        MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    };

    /// Removes a test file on drop; the name carries the process id so runs never collide.
    struct TempFile(PathBuf);

    impl TempFile {
        fn new(tag: &str) -> Self {
            TempFile(
                std::env::temp_dir().join(format!("kinema-mf-{}-{tag}.mp4", std::process::id())),
            )
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn spec(w: u32, h: u32) -> VideoSpec {
        VideoSpec {
            width: w,
            height: h,
            fps: (30, 1),
            bitrate_kbps: 0, format: Default::default(),
        }
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    /// A moving gradient with a coloured square, RGBA8 straight alpha.
    fn scene_into(buf: &mut [u8], w: usize, h: usize, t: usize) {
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                buf[i] = ((x + t * 3) % 256) as u8;
                buf[i + 1] = (y * 255 / h) as u8;
                buf[i + 2] = ((t * 5) % 256) as u8;
                buf[i + 3] = 255;
            }
        }
        let s = 40;
        let sx = (t * 4) % (w - s);
        let sy = h / 3;
        for y in sy..sy + s {
            for x in sx..sx + s {
                let i = (y * w + x) * 4;
                buf[i] = 255;
                buf[i + 1] = 200;
                buf[i + 2] = 0;
            }
        }
    }

    fn scene(w: usize, h: usize, t: usize) -> Vec<u8> {
        let mut buf = vec![0u8; w * h * 4];
        scene_into(&mut buf, w, h, t);
        buf
    }

    fn flat(w: usize, h: usize, rgb: [u8; 3]) -> Vec<u8> {
        let mut buf = vec![255u8; w * h * 4];
        for px in buf.chunks_exact_mut(4) {
            px[..3].copy_from_slice(&rgb);
        }
        buf
    }

    /// 1 second of a 440 Hz sine, interleaved f32 in [-1, 1].
    fn sine(rate: u32, channels: u16) -> Vec<f32> {
        let mut out = Vec::with_capacity(rate as usize * usize::from(channels));
        for n in 0..rate as usize {
            let v = (2.0 * std::f32::consts::PI * 440.0 * n as f32 / rate as f32).sin() * 0.5;
            for _ in 0..channels {
                out.push(v);
            }
        }
        out
    }

    /// Opens, pushes `frames` frames from `frame(i)`, optionally writes audio, and finishes.
    fn encode(
        path: &Path,
        video: &VideoSpec,
        audio: Option<&AudioSpec>,
        frames: usize,
        frame: impl Fn(usize) -> Vec<u8>,
        audio_samples: Option<Vec<f32>>,
    ) -> EncodeReport {
        let mut sink: Box<dyn Sink> =
            crate::open(path, video, audio, Backend::MediaFoundation).expect("open");
        for i in 0..frames {
            sink.video_frame(&frame(i)).expect("video_frame");
        }
        if let Some(samples) = audio_samples {
            sink.audio(&samples).expect("audio");
        }
        sink.finish().expect("finish")
    }

    /// One decoded frame: presentation time, size, and the mean R, G, B.
    struct Decoded {
        ts: i64,
        w: u32,
        h: u32,
        mean: [f64; 3],
    }

    /// Decodes the first video stream of `path` through Media Foundation's own SourceReader,
    /// asking for RGB32 with video processing (colour conversion) enabled.
    fn decode(path: &Path) -> Vec<Decoded> {
        let _rt = MfRuntime::start().expect("start Media Foundation");
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
        unsafe {
            let mut attrs_slot: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs_slot, 1).expect("attributes");
            let attrs = attrs_slot.expect("attributes");
            attrs
                .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                .expect("enable video processing");
            let reader = MFCreateSourceReaderFromURL(PCWSTR::from_raw(wide.as_ptr()), &attrs)
                .expect("MFCreateSourceReaderFromURL");

            let wanted: IMFMediaType = MFCreateMediaType().expect("media type");
            wanted
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .expect("major");
            wanted
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .expect("subtype");
            reader
                .SetCurrentMediaType(FIRST_VIDEO_STREAM, None, &wanted)
                .expect("request RGB32");

            let current = reader
                .GetCurrentMediaType(FIRST_VIDEO_STREAM)
                .expect("current type");
            let size = current.GetUINT64(&MF_MT_FRAME_SIZE).expect("frame size");
            let (w, h) = ((size >> 32) as u32, (size & 0xFFFF_FFFF) as u32);
            let px = (w * h) as usize;

            let mut out = Vec::new();
            loop {
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut sample: Option<IMFSample> = None;
                reader
                    .ReadSample(
                        FIRST_VIDEO_STREAM,
                        0,
                        None,
                        Some(&mut flags as *mut u32),
                        Some(&mut ts as *mut i64),
                        Some(&mut sample as *mut Option<IMFSample>),
                    )
                    .expect("ReadSample");
                if flags & MF_END_OF_STREAM != 0 {
                    break;
                }
                let Some(sample) = sample else { continue };
                let buffer = sample
                    .ConvertToContiguousBuffer()
                    .expect("contiguous buffer");
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut len = 0u32;
                buffer
                    .Lock(&mut data, None, Some(&mut len as *mut u32))
                    .expect("lock");
                let bytes = std::slice::from_raw_parts(data, len as usize);
                let mut sum = [0u64; 3];
                // RGB32 in memory is B, G, R, X per pixel.
                for p in bytes[..px * 4].chunks_exact(4) {
                    sum[0] += u64::from(p[2]);
                    sum[1] += u64::from(p[1]);
                    sum[2] += u64::from(p[0]);
                }
                buffer.Unlock().expect("unlock");
                out.push(Decoded {
                    ts,
                    w,
                    h,
                    mean: sum.map(|s| s as f64 / px as f64),
                });
            }
            out
        }
    }

    /// Skip with a printed reason when this machine cannot encode H.264 through Media
    /// Foundation. A runner without the encoder must fail nothing, but the skip must be
    /// visible in the log rather than looking like a test that passed.
    macro_rules! require_mf {
        () => {
            match crate::mf::usable() {
                Ok(()) => {}
                Err(why) => {
                    eprintln!(
                        "skipped {}: Media Foundation cannot encode H.264 here ({why})",
                        module_path!()
                    );
                    return;
                }
            }
        };
    }

    #[test]
    fn writes_h264_mp4_without_audio() {
        require_mf!();
        let tmp = TempFile::new("video");
        let report = encode(
            &tmp.0,
            &spec(320, 180),
            None,
            60,
            |i| scene(320, 180, i),
            None,
        );
        let bytes = std::fs::read(&tmp.0).expect("read output");
        assert!(bytes.len() > 1000, "file too small: {} bytes", bytes.len());
        assert_eq!(&bytes[4..8], b"ftyp", "does not start with an ftyp box");
        assert!(contains(&bytes, b"moov"), "no moov box");
        assert!(contains(&bytes, b"avc1"), "no avc1 sample entry");
        assert_eq!(report.frames, 60);
        assert_eq!(report.audio_samples, 0);
        assert_eq!(report.codec, "h264");
        assert_eq!(report.backend, "media-foundation");
        eprintln!(
            "no-audio: {} bytes, hardware={}",
            report.bytes, report.hardware
        );
    }

    #[test]
    fn writes_aac_track_with_one_second_of_audio() {
        require_mf!();
        let tmp = TempFile::new("audio");
        let audio = AudioSpec {
            sample_rate: 48_000,
            channels: 2,
            bitrate_kbps: 0,
        };
        let report = encode(
            &tmp.0,
            &spec(320, 180),
            Some(&audio),
            60,
            |i| scene(320, 180, i),
            Some(sine(48_000, 2)),
        );
        let bytes = std::fs::read(&tmp.0).expect("read output");
        assert!(contains(&bytes, b"mp4a"), "no mp4a sample entry");
        assert!(contains(&bytes, b"avc1"), "no avc1 sample entry");
        assert_eq!(report.audio_samples, 48_000);
        assert_eq!(report.frames, 60);
    }

    #[test]
    fn round_trip_decodes_frames_and_duration() {
        require_mf!();
        let tmp = TempFile::new("roundtrip");
        encode(
            &tmp.0,
            &spec(320, 180),
            None,
            60,
            |i| scene(320, 180, i),
            None,
        );
        let frames = decode(&tmp.0);
        assert!(!frames.is_empty(), "decoded no frames");
        assert!(
            (frames.len() as i64 - 60).abs() <= 1,
            "decoded {} frames, expected 60 +/- 1",
            frames.len()
        );
        for idx in [0, frames.len() / 2, frames.len() - 1] {
            assert_eq!(
                (frames[idx].w, frames[idx].h),
                (320, 180),
                "frame {idx} has the wrong size"
            );
        }
        let span = (frames[frames.len() - 1].ts - frames[0].ts) as f64 / 1e7;
        let duration = span + 1.0 / 30.0;
        assert!(
            (duration - 2.0).abs() <= 0.05,
            "duration {duration:.3} s, expected 2.0 s"
        );
    }

    #[test]
    fn colour_survives_the_round_trip() {
        require_mf!();
        let tmp = TempFile::new("colour");
        let rgb = [200u8, 60, 40];
        encode(
            &tmp.0,
            &spec(320, 180),
            None,
            10,
            |_| flat(320, 180, rgb),
            None,
        );
        let frames = decode(&tmp.0);
        assert!(frames.len() >= 9, "decoded only {} frames", frames.len());
        for (idx, f) in frames.iter().enumerate() {
            for (c, name) in ["R", "G", "B"].iter().enumerate() {
                let got = f.mean[c];
                let want = f64::from(rgb[c]);
                assert!(
                    (got - want).abs() <= 6.0,
                    "frame {idx} channel {name}: decoded mean {got:.1}, input {want}"
                );
            }
        }
    }

    #[test]
    fn odd_dimensions_are_rejected_before_any_file_is_written() {
        require_mf!();
        let tmp = TempFile::new("odd");
        let err = crate::open(&tmp.0, &spec(321, 180), None, Backend::MediaFoundation)
            .err()
            .expect("odd width must fail");
        assert_eq!(err.code, "encode-odd-size");
        assert!(!tmp.0.exists(), "a file was written for an invalid spec");
    }

    #[test]
    fn unwritable_path_is_an_io_error_not_a_panic() {
        let path = std::env::temp_dir()
            .join(format!("kinema-no-such-dir-{}", std::process::id()))
            .join("out.mp4");
        let err = crate::open(&path, &spec(320, 180), None, Backend::MediaFoundation)
            .err()
            .expect("missing folder must fail");
        assert!(
            err.code == "encode-io" || err.code == "encode-failed",
            "unexpected code {}",
            err.code
        );
    }

    #[test]
    fn wrong_frame_size_is_rejected() {
        require_mf!();
        let tmp = TempFile::new("badframe");
        let mut sink =
            crate::open(&tmp.0, &spec(320, 180), None, Backend::MediaFoundation).expect("open");
        match sink.video_frame(&[0u8; 100]) {
            Err(err) => assert_eq!(err.code, "encode-bad-frame"),
            Ok(()) => panic!("a 100-byte frame must be rejected"),
        }
    }

    #[test]
    fn unsupported_audio_rate_is_a_bad_spec_and_writes_nothing() {
        require_mf!();
        let tmp = TempFile::new("badrate");
        let audio = AudioSpec {
            sample_rate: 32_000,
            channels: 2,
            bitrate_kbps: 0,
        };
        let err = crate::open(
            &tmp.0,
            &spec(320, 180),
            Some(&audio),
            Backend::MediaFoundation,
        )
        .err()
        .expect("32 kHz must fail");
        assert_eq!(err.code, "encode-bad-spec");
        assert!(err.hint.contains("resample"));
        assert!(!tmp.0.exists());
    }

    /// Speed check on this machine. Run with `--nocapture` to see the numbers.
    /// Only 120 frames, so the GPU is not held under load for long.
    #[test]
    fn speed_1080p_120_frames() {
        require_mf!();
        let tmp = TempFile::new("speed");
        let (w, h) = (1920usize, 1080usize);
        let started = Instant::now();
        let mut encode_time = Duration::ZERO;
        let mut sink =
            crate::open(&tmp.0, &spec(1920, 1080), None, Backend::MediaFoundation).expect("open");
        let mut frame = vec![0u8; w * h * 4];
        for t in 0..120 {
            scene_into(&mut frame, w, h, t);
            let t0 = Instant::now();
            sink.video_frame(&frame).expect("video_frame");
            encode_time += t0.elapsed();
        }
        let report = sink.finish().expect("finish");
        let total = started.elapsed().as_secs_f64();
        let encode = encode_time.as_secs_f64();
        eprintln!(
            "speed 1920x1080: 120 frames, submit {encode:.2} s ({:.1} fps), total incl. finish and frame generation {total:.2} s ({:.1} fps), hardware={}, bytes={}",
            120.0 / encode,
            120.0 / total,
            report.hardware,
            report.bytes
        );
        assert_eq!(report.frames, 120);
        assert!(report.bytes > 0);
    }

    #[test]
    fn nv12_of_black_and_white_uses_limited_range() {
        let mut out = Vec::new();
        let black = vec![0u8; 4 * 4 * 4];
        let white = vec![255u8; 4 * 4 * 4];
        rgba_to_nv12(&black, 4, 4, &mut out);
        assert!(out[..16].iter().all(|&y| y == 16), "black luma");
        assert!(out[16..].iter().all(|&c| c == 128), "neutral chroma");
        rgba_to_nv12(&white, 4, 4, &mut out);
        assert!(out[..16].iter().all(|&y| y == 235), "white luma");
        assert!(out[16..].iter().all(|&c| c == 128), "neutral chroma");
    }
}
