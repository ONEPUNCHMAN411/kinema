//! The audio graph's timeline step: an audio layer becomes a clip placed on the comp's
//! timeline, and the clips are summed into one track the encoder can write.
//!
//! This is deliberately the *mechanical* half. A layer's window, its offset into the file,
//! its trim and its fades are applied here exactly as authored. Loudness decisions (dialogue
//! to a target, beds under it, a true-peak ceiling) belong to [`crate::mix`], which takes the
//! prepared clips as tracks.

use crate::{AudioError, SampleFormat, Wav};

/// What a layer says about its sound, in seconds and dB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipSpec {
    /// Seconds into the file at which the layer starts playing it.
    pub offset: f64,
    /// How long the layer shows, in seconds. The clip is shorter if the file runs out first.
    pub duration: f64,
    pub gain_db: f64,
    pub fade_in: f64,
    pub fade_out: f64,
}

fn bad(message: impl Into<String>, hint: &'static str) -> AudioError {
    AudioError {
        code: "audio-bad-clip",
        message: message.into(),
        hint,
    }
}

/// Cut a layer's stretch of a file: skip `offset`, keep `duration`, apply the trim and the
/// linear fades. The fades are measured on the clip, so a fade-out ends at the layer's end,
/// not the file's.
///
/// A file shorter than the layer ends early and the clip is just shorter; nothing is padded,
/// and the caller learns it from the returned length. An offset beyond the end of the file
/// gives an empty clip.
pub fn prepare_clip(wav: &Wav, spec: &ClipSpec) -> Result<Wav, AudioError> {
    for (name, v) in [
        ("offset", spec.offset),
        ("duration", spec.duration),
        ("gain_db", spec.gain_db),
        ("fade_in", spec.fade_in),
        ("fade_out", spec.fade_out),
    ] {
        if !v.is_finite() {
            return Err(bad(
                format!("{name} is not a finite number"),
                "use plain numbers",
            ));
        }
    }
    if spec.offset < 0.0 || spec.duration <= 0.0 || spec.fade_in < 0.0 || spec.fade_out < 0.0 {
        return Err(bad(
            "offset and fades cannot be negative and duration must be positive",
            "offset, duration and fades are seconds",
        ));
    }
    let rate = wav.sample_rate as f64;
    let ch = wav.channels as usize;
    let total = wav.frames();
    let first = ((spec.offset * rate).round() as usize).min(total);
    let want = (spec.duration * rate).round() as usize;
    let len = want.min(total - first);

    let gain = 10f64.powf(spec.gain_db / 20.0);
    let fade_in = (spec.fade_in * rate).round() as usize;
    let fade_out = (spec.fade_out * rate).round() as usize;
    // The fade-out is anchored to the layer's end, so a short file fades at the layer's end
    // (after the sound has stopped) rather than being silenced early.
    let fade_out_start = want.saturating_sub(fade_out);

    let mut samples = Vec::with_capacity(len * ch);
    for i in 0..len {
        let mut g = gain;
        if fade_in > 0 && i < fade_in {
            g *= i as f64 / fade_in as f64;
        }
        if fade_out > 0 && i >= fade_out_start {
            g *= (want - i) as f64 / fade_out as f64;
        }
        for c in 0..ch {
            samples.push((wav.samples[(first + i) * ch + c] as f64 * g) as f32);
        }
    }
    Ok(Wav {
        sample_rate: wav.sample_rate,
        channels: wav.channels,
        bits: 32,
        format: SampleFormat::Float,
        samples,
    })
}

/// Sum clips, each placed at a start time in seconds, into one track `duration` seconds long.
///
/// No loudness processing happens: this is addition. Samples that land past `duration` are
/// dropped; mono clips are duplicated into every channel of a stereo output. Sample rates
/// must match, because resampling is a quality decision this function will not make quietly.
/// Returns the track and the number of output samples whose summed value exceeded full scale
/// (they are left unclipped in the float track, so the caller decides what to do).
pub fn sum_clips(clips: &[(Wav, f64)], duration: f64) -> Result<(Wav, usize), AudioError> {
    let Some((first, _)) = clips.first() else {
        return Err(bad("there are no clips to sum", "add an audio layer first"));
    };
    let rate = first.sample_rate;
    if let Some((w, _)) = clips.iter().find(|(w, _)| w.sample_rate != rate) {
        return Err(AudioError {
            code: "audio-rate-mismatch",
            message: format!("clips run at {rate} Hz and {} Hz", w.sample_rate),
            hint: "resample every file to one rate before mixing; nothing is resampled silently",
        });
    }
    if !duration.is_finite() || duration <= 0.0 {
        return Err(bad(
            "the track duration must be positive",
            "pass the comp duration",
        ));
    }
    let out_ch = clips
        .iter()
        .map(|(w, _)| w.channels)
        .max()
        .unwrap_or(1)
        .min(2) as usize;
    let frames = (duration * rate as f64).round() as usize;
    let mut out = vec![0.0f32; frames * out_ch];

    for (wav, start) in clips {
        if !start.is_finite() || *start < 0.0 {
            return Err(bad(
                format!("a clip starts at {start} s"),
                "a layer cannot start before the comp does",
            ));
        }
        let ch = wav.channels as usize;
        let at = (*start * rate as f64).round() as usize;
        for i in 0..wav.frames() {
            let Some(dst) = at.checked_add(i).filter(|d| *d < frames) else {
                break;
            };
            for c in 0..out_ch {
                // Mono is duplicated; a surplus channel beyond stereo is dropped.
                let src = if ch == 1 { 0 } else { c.min(ch - 1) };
                out[dst * out_ch + c] += wav.samples[i * ch + src];
            }
        }
    }
    let over = out.iter().filter(|s| s.abs() > 1.0).count();
    Ok((
        Wav {
            sample_rate: rate,
            channels: out_ch as u16,
            bits: 32,
            format: SampleFormat::Float,
            samples: out,
        },
        over,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, secs: f64, amp: f32) -> Wav {
        Wav {
            sample_rate: rate,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: vec![amp; (rate as f64 * secs) as usize],
        }
    }

    fn spec(offset: f64, duration: f64) -> ClipSpec {
        ClipSpec {
            offset,
            duration,
            gain_db: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
        }
    }

    #[test]
    fn offset_and_duration_select_the_stretch() {
        let mut w = tone(1000, 4.0, 0.0);
        for (i, s) in w.samples.iter_mut().enumerate() {
            *s = i as f32 / 4000.0; // a ramp, so position is readable
        }
        let c = prepare_clip(&w, &spec(1.0, 2.0)).unwrap();
        assert_eq!(c.frames(), 2000);
        assert!(
            (c.samples[0] - 0.25).abs() < 1e-6,
            "starts at 1 s into the file"
        );
        assert!((c.samples[1999] - 0.7495).abs() < 1e-3, "ends 3 s in");
    }

    #[test]
    fn a_short_file_gives_a_short_clip_and_a_late_offset_gives_an_empty_one() {
        let w = tone(1000, 1.0, 0.5);
        assert_eq!(prepare_clip(&w, &spec(0.0, 5.0)).unwrap().frames(), 1000);
        assert_eq!(prepare_clip(&w, &spec(0.75, 5.0)).unwrap().frames(), 250);
        assert_eq!(prepare_clip(&w, &spec(9.0, 5.0)).unwrap().frames(), 0);
    }

    #[test]
    fn gain_is_in_db() {
        let w = tone(1000, 1.0, 0.5);
        let mut s = spec(0.0, 1.0);
        s.gain_db = -6.0206;
        let c = prepare_clip(&w, &s).unwrap();
        assert!((c.samples[10] - 0.25).abs() < 1e-4);
    }

    #[test]
    fn fades_are_linear_and_anchored_to_the_layer() {
        let w = tone(1000, 2.0, 1.0);
        let mut s = spec(0.0, 2.0);
        s.fade_in = 0.5;
        s.fade_out = 0.5;
        let c = prepare_clip(&w, &s).unwrap();
        assert_eq!(c.samples[0], 0.0);
        assert!(
            (c.samples[250] - 0.5).abs() < 1e-6,
            "halfway up the fade in"
        );
        assert_eq!(c.samples[700], 1.0, "untouched in the middle");
        assert!(
            (c.samples[1750] - 0.5).abs() < 1e-3,
            "halfway down the fade out"
        );
        assert!(c.samples[1999] < 0.01, "silent at the layer's end");
    }

    #[test]
    fn a_fade_out_belongs_to_the_layer_not_the_file() {
        // The file is 1 s but the layer is 3 s: the fade-out is at 2.5-3 s, where there is
        // no sound left, so the sound itself is not touched.
        let w = tone(1000, 1.0, 1.0);
        let mut s = spec(0.0, 3.0);
        s.fade_out = 0.5;
        let c = prepare_clip(&w, &s).unwrap();
        assert_eq!(c.frames(), 1000);
        assert!(c.samples.iter().all(|&v| v == 1.0));
    }

    #[test]
    fn nonsense_is_refused() {
        let w = tone(1000, 1.0, 1.0);
        assert!(prepare_clip(&w, &spec(-1.0, 1.0)).is_err());
        assert!(prepare_clip(&w, &spec(0.0, 0.0)).is_err());
        assert!(prepare_clip(&w, &spec(f64::NAN, 1.0)).is_err());
    }

    #[test]
    fn clips_are_placed_summed_and_truncated_at_the_end() {
        let a = tone(1000, 1.0, 0.25);
        let b = tone(1000, 1.0, 0.5);
        let (t, over) = sum_clips(&[(a, 0.0), (b, 0.5)], 1.25).unwrap();
        assert_eq!(t.frames(), 1250);
        assert_eq!(t.samples[100], 0.25, "only a");
        assert_eq!(t.samples[700], 0.75, "overlap");
        assert_eq!(t.samples[1100], 0.5, "only b, and cut off at 1.25 s");
        assert_eq!(over, 0);
    }

    #[test]
    fn mono_is_duplicated_into_stereo_and_overs_are_counted_not_clipped() {
        let mono = tone(1000, 1.0, 0.8);
        let stereo = Wav {
            sample_rate: 1000,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: vec![0.5; 2000],
        };
        let (t, over) = sum_clips(&[(mono, 0.0), (stereo, 0.0)], 1.0).unwrap();
        assert_eq!(t.channels, 2);
        assert!((t.samples[0] - 1.3).abs() < 1e-6, "left is 0.8 + 0.5");
        assert!(
            (t.samples[1] - 1.3).abs() < 1e-6,
            "right too, from the mono clip"
        );
        assert_eq!(
            over, 2000,
            "every sample is over full scale and none was clipped"
        );
    }

    #[test]
    fn a_rate_mismatch_and_an_empty_list_are_refused() {
        let a = tone(1000, 1.0, 0.1);
        let b = tone(2000, 1.0, 0.1);
        assert_eq!(
            sum_clips(&[(a, 0.0), (b, 0.0)], 1.0).unwrap_err().code,
            "audio-rate-mismatch"
        );
        assert!(sum_clips(&[], 1.0).is_err());
        assert!(sum_clips(&[(tone(1000, 1.0, 0.1), -1.0)], 1.0).is_err());
    }
}
