//! Fit a music cue to a cut length on its own bar grid.
//!
//! The tempo and the first downbeat define 4/4 bars. A shorter target removes whole middle bars;
//! a longer one repeats whole middle bars. The first and last two bars are never removed, because
//! that is where the cue establishes and lands. Every join is a 50 ms equal-power crossfade with
//! the incoming bar placed early, so its downbeat keeps its exact time. The result ends on a bar
//! line; `--end tail` appends the original final bar's decay after it.

use crate::{AudioError, SampleFormat, Wav};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Stop on the final bar line.
    Cut,
    /// Stop on the final bar line, then let the original track's last decay ring out.
    Tail,
}

impl End {
    pub fn parse(s: &str) -> Option<End> {
        match s {
            "cut" => Some(End::Cut),
            "tail" => Some(End::Tail),
            _ => None,
        }
    }
}

fn bad(message: impl Into<String>) -> AudioError {
    AudioError {
        code: "audio-bad-fit",
        message: message.into(),
        hint: "give --bpm above zero, a downbeat inside the file, and a length of at least one bar",
    }
}

fn channel(wav: &Wav, c: usize) -> Vec<f64> {
    let ch = wav.channels.max(1) as usize;
    wav.samples
        .chunks_exact(ch)
        .map(|f| f[c.min(ch - 1)] as f64)
        .collect()
}

/// Fit `wav` to `length_s` seconds on a 4/4 grid.
///
/// Returns the fitted stereo 32-bit float signal and a JSON edit list naming every bar taken from
/// the source and every join. `length_s` is rounded to the nearest whole bar, because a music edit
/// ends on a bar line rather than mid-beat.
pub fn fit(
    wav: &Wav,
    bpm: f64,
    downbeat_s: f64,
    length_s: f64,
    end: End,
) -> Result<(Wav, serde_json::Value), AudioError> {
    if bpm <= 0.0 || !bpm.is_finite() {
        return Err(bad("--bpm must be a positive number"));
    }
    if !downbeat_s.is_finite() || downbeat_s < 0.0 {
        return Err(bad("--downbeat must be zero or later"));
    }
    if length_s <= 0.0 || !length_s.is_finite() {
        return Err(bad("--length must be positive"));
    }
    let rate = wav.sample_rate as f64;
    let bar_s = 240.0 / bpm;
    let bar_frames = (bar_s * rate).round().max(1.0) as usize;
    let downbeat = (downbeat_s * rate).round() as usize;
    let source_len = wav.frames();
    let left = channel(wav, 0);
    let right = channel(wav, 1);
    if left.len() <= downbeat {
        return Err(bad("--downbeat is at or past the end of the file"));
    }
    let total_bars = ((source_len.saturating_sub(downbeat)) as f64 / bar_frames as f64).floor() as usize;
    if total_bars == 0 {
        return Err(bad("the file has no complete bar after --downbeat"));
    }
    let wanted = ((length_s / bar_s).round() as usize).max(1);
    // First two and last two bars stay; only the middle is removed or repeated. With fewer than
    // four bars there is no middle to edit, so the source length wins.
    let protected = 2.min(total_bars);
    let middle_start = protected;
    let middle_end = total_bars.saturating_sub(protected);
    let middle: Vec<usize> = (middle_start..middle_end).collect();
    let mut take: Vec<usize> = Vec::new();
    let mut edited = Vec::new();

    if wanted >= total_bars {
        take.extend(0..total_bars);
        let extra = wanted - total_bars;
        if extra > 0 {
            if middle.is_empty() {
                return Err(bad(format!(
                    "the cue is only {total_bars} bars and has no middle bar to repeat"
                )));
            }
            for i in 0..extra {
                take.push(middle[i % middle.len()]);
                edited.push(serde_json::json!({ "op": "repeat", "bar": middle[i % middle.len()] }));
            }
        }
    } else {
        let keep_middle = wanted.saturating_sub(protected * 2);
        if keep_middle > middle.len() {
            return Err(bad("not enough middle bars to reach the requested length"));
        }
        let mut kept: Vec<usize> = Vec::new();
        if keep_middle > 0 {
            // Spread the kept middle bars evenly, so the cut does not favour one side.
            for k in 0..keep_middle {
                let at = (k as f64 * middle.len() as f64 / keep_middle as f64).floor() as usize;
                kept.push(middle[at.min(middle.len() - 1)]);
            }
        }
        for b in 0..total_bars {
            if b < protected || b >= total_bars - protected || kept.contains(&b) {
                take.push(b);
            } else {
                edited.push(serde_json::json!({ "op": "remove", "bar": b }));
            }
        }
        // If rounding left us one bar short, pad from the middle; if one long, drop the last kept
        // middle bar. This keeps the protected head and tail intact.
        while take.len() < wanted && !middle.is_empty() {
            let b = middle[take.len() % middle.len()];
            take.insert(take.len().saturating_sub(protected), b);
        }
        while take.len() > wanted && take.len() > protected * 2 {
            let at = take.len() - protected - 1;
            edited.push(serde_json::json!({ "op": "remove_late", "bar": take[at] }));
            take.remove(at);
        }
    }
    // Keep the source order for the kept bars, while repeated bars (when lengthening) stay where
    // they were appended. A shortening edit preserves the original timeline.
    if wanted >= total_bars {
        // `take` is already head + tail + repeats at the end; move repeats into the middle so the
        // cue does not jump back after its ending.
        let head_and_tail: Vec<usize> = take[..total_bars].to_vec();
        let repeats = take[total_bars..].to_vec();
        take = head_and_tail;
        let insert_at = total_bars.saturating_sub(protected);
        for (i, b) in repeats.into_iter().enumerate() {
            take.insert((insert_at + i).min(take.len()), b);
        }
    }

    let fade = ((0.05 * rate).round() as usize).max(1);
    let n = take.len() * bar_frames;
    let mut out_l = vec![0.0f64; n];
    let mut out_r = vec![0.0f64; n];
    let mut joins = Vec::new();
    for (j, &bar) in take.iter().enumerate() {
        let start = downbeat + bar * bar_frames;
        let place = j * bar_frames;
        // Only a real edit gets a crossfade. Bars that were neighbours in the source are copied
        // straight on: crossfading a signal with itself sums two equal-power ramps of the same
        // samples, a +3 dB bump at every untouched bar line.
        let joined = j > 0 && take[j - 1] + 1 != bar;
        if joined {
            // Fade the previous tail out first; the incoming pre-roll will occupy the same span.
            for i in 0..fade {
                let dst = place.saturating_sub(fade) + i;
                if dst >= n {
                    break;
                }
                let u = (i as f64 + 1.0) / fade as f64;
                let g = (u * std::f64::consts::FRAC_PI_2).cos();
                out_l[dst] *= g;
                out_r[dst] *= g;
            }
        }
        let pre = if joined { fade } else { 0 };
        let from = start.saturating_sub(pre);
        let copy = bar_frames + pre;
        for i in 0..copy {
            let src = from + i;
            if src >= left.len() {
                break;
            }
            let dst = place.saturating_sub(pre) + i;
            if dst >= n {
                break;
            }
            let mut g = 1.0;
            if joined && i < fade {
                // Equal-power fade in, reaching unity exactly on the downbeat.
                let u = (i as f64 + 1.0) / fade as f64;
                g = (u * std::f64::consts::FRAC_PI_2).sin();
            }
            out_l[dst] += left[src] * g;
            out_r[dst] += right[src] * g;
        }
        if joined {
            joins.push(serde_json::json!({
                "at_s": (place as f64 / rate * 1000.0).round() / 1000.0,
                "from_bar": take[j - 1],
                "to_bar": bar,
                "fade_ms": 50.0,
            }));
        }
    }
    // End on the bar line; optionally append the original final bar's decay.
    let mut decay = 0usize;
    if end == End::Tail {
        let last_end = downbeat + total_bars * bar_frames;
        decay = source_len.saturating_sub(last_end).min(bar_frames);
        let base = out_l.len();
        out_l.resize(base + decay, 0.0);
        out_r.resize(base + decay, 0.0);
        for i in 0..decay {
            if last_end + i < left.len() {
                out_l[base + i] = left[last_end + i];
                out_r[base + i] = right[last_end + i];
            }
        }
    }
    let samples = (0..out_l.len())
        .flat_map(|i| [out_l[i] as f32, out_r[i] as f32])
        .collect();
    let fitted = Wav {
        sample_rate: wav.sample_rate,
        channels: 2,
        bits: 32,
        format: SampleFormat::Float,
        samples,
    };
    let report = serde_json::json!({
        "bpm": bpm,
        "bar_s": (bar_s * 1000.0).round() / 1000.0,
        "downbeat_s": downbeat_s,
        "requested_s": length_s,
        "bars_in_source": total_bars,
        "bars_out": take.len(),
        "length_s": (fitted.frames() as f64 / rate * 1000.0).round() / 1000.0,
        "end": if end == End::Tail { "tail" } else { "cut" },
        "decay_s": (decay as f64 / rate * 1000.0).round() / 1000.0,
        "bars": take,
        "joins": joins,
        "edits": edited,
        "join_method": "50 ms equal-power; the incoming bar is placed 50 ms early so its downbeat lands on the bar line unchanged",
    });
    Ok((fitted, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click_track(bpm: f64, bars: usize, rate: f64) -> Wav {
        let beat = 60.0 / bpm;
        let n = (bars as f64 * 4.0 * beat * rate) as usize;
        let mut samples = vec![0.0f64; n];
        for b in 0..(bars * 4) {
            let at = (b as f64 * beat * rate) as usize;
            for i in 0..(rate * 0.005) as usize {
                if at + i < n {
                    samples[at + i] += 0.9 * (-(i as f64) / (rate * 0.001)).exp();
                }
            }
        }
        Wav {
            sample_rate: rate as u32,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: samples.into_iter().map(|v| v as f32).collect(),
        }
    }

    #[test]
    fn eight_bars_fit_to_five_keep_every_click_on_the_half_second_grid() {
        let rate = 48_000.0;
        let source = click_track(120.0, 8, rate);
        let (out, report) = fit(&source, 120.0, 0.0, 10.0, End::Cut).unwrap();
        assert_eq!(out.frames(), (10.0 * rate) as usize, "{report}");
        assert_eq!(report["bars_out"], 5);
        let mono: Vec<f64> = out.samples.chunks_exact(2).map(|f| f[0] as f64).collect();
        for k in 0..20 {
            let expected = (k as f64 * 0.5 * rate) as usize;
            let lo = expected.saturating_sub((0.01 * rate) as usize);
            let hi = (expected + (0.01 * rate) as usize).min(mono.len());
            let (peak_at, peak) = (lo..hi)
                .map(|i| (i, mono[i].abs()))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            assert!(peak > 0.2, "click {k} missing near {expected}: {peak}");
            assert!(
                (peak_at as f64 / rate - k as f64 * 0.5).abs() < 0.001,
                "click {k} at {} s",
                peak_at as f64 / rate
            );
        }
    }

    #[test]
    fn tail_mode_appends_the_original_decay() {
        let rate = 48_000.0;
        let mut source = click_track(120.0, 8, rate);
        // Half a bar of tail after the eighth bar.
        let extra = (1.0 * rate) as usize;
        for i in 0..extra {
            source.samples.push((0.4 * (-(i as f64) / (rate * 0.2)).exp()) as f32);
        }
        let (out, report) = fit(&source, 120.0, 0.0, 8.0, End::Tail).unwrap();
        assert_eq!(report["bars_out"], 4);
        assert!((out.frames() as f64 / rate - 9.0).abs() < 1e-6, "{report}");
    }

    fn steady_tone(bars: usize, rate: f64) -> Wav {
        let n = (bars as f64 * 2.0 * rate) as usize;
        Wav {
            sample_rate: rate as u32,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: (0..n)
                .map(|i| (0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / rate).sin()) as f32)
                .collect(),
        }
    }

    /// Peak level in dB over a sliding 10 ms window, as (min, max) across the file.
    fn level_range(w: &Wav) -> (f64, f64) {
        let mono: Vec<f64> = w.samples.chunks_exact(2).map(|f| f[0] as f64).collect();
        let win = (w.sample_rate as f64 * 0.01) as usize;
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for chunk in mono.chunks_exact(win) {
            let p = chunk.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let db = 20.0 * p.log10();
            lo = lo.min(db);
            hi = hi.max(db);
        }
        (lo, hi)
    }

    #[test]
    fn untouched_bar_lines_have_no_level_bump() {
        // Same length in and out: no edits, so a steady tone must stay steady. The first version
        // crossfaded every bar line with itself and peaked about 3 dB high at each one.
        let rate = 48_000.0;
        let (out, report) = fit(&steady_tone(8, rate), 120.0, 0.0, 16.0, End::Cut).unwrap();
        assert_eq!(report["joins"].as_array().unwrap().len(), 0, "{report}");
        let (lo, hi) = level_range(&out);
        assert!(hi - lo < 0.1, "level varies {lo:.2}..{hi:.2} dB");
    }

    #[test]
    fn only_real_edits_are_crossfaded() {
        let rate = 48_000.0;
        let (_, report) = fit(&steady_tone(8, rate), 120.0, 0.0, 10.0, End::Cut).unwrap();
        let bars: Vec<u64> = report["bars"].as_array().unwrap().iter().map(|b| b.as_u64().unwrap()).collect();
        let edits = bars.windows(2).filter(|w| w[1] != w[0] + 1).count();
        assert!(edits > 0, "{report}");
        assert_eq!(report["joins"].as_array().unwrap().len(), edits, "{report}");
    }
}
