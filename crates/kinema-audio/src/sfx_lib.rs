//! Real-recording SFX library, manifest sync, ambience beds & graphics SFX (Step 10: I1, I2, I13, S38).
//!
//! - **I1 Library manifest:** indexes recorded SFX with licence, source, attribution, UCS category,
//!   tags and measured duration/RMS so agents search real recordings instead of synthesising.
//! - **I2 Frame-accurate sync:** maps visual contact events (cuts, collisions, motion peaks) from
//!   a motion manifest to sample-accurate cue times (lead clamped <= 20 ms).
//! - **I13 Ambience bed:** seamlessly loops a room-tone recording to target duration with equal-power
//!   overlap crossfades so silence between effects never sounds dead.
//! - **S38 Sound for graphics:** maps motion-graphics events (type reveal, counter tick, callout)
//!   to restrained, varied library cues.

use std::f64::consts::FRAC_PI_2;

/// One recorded SFX entry in the library manifest (I1).
#[derive(Debug, Clone, PartialEq)]
pub struct SfxEntry {
    pub id: String,
    pub path: String,
    /// UCS-style category (e.g. "WHOOSH", "IMPACT", "AMB", "UI", "FOLEY").
    pub category: String,
    pub tags: Vec<String>,
    pub licence: String,
    pub source: String,
    pub attribution: Option<String>,
    /// "public" (demo/v8 OK) or "personal" (private scenes only, rule 4).
    pub scope: String,
    pub duration_s: f64,
    pub rms_dbfs: f64,
}

/// Filter SFX library entries by category/tag query and project scope (I1).
pub fn search_library<'a>(
    entries: &'a [SfxEntry],
    query: &str,
    category: Option<&str>,
    allow_personal: bool,
) -> Vec<&'a SfxEntry> {
    let q = query.trim().to_ascii_lowercase();
    let cat = category.map(|c| c.trim().to_ascii_uppercase());
    entries
        .iter()
        .filter(|e| allow_personal || e.scope.eq_ignore_ascii_case("public"))
        .filter(|e| cat.as_ref().is_none_or(|c| e.category.eq_ignore_ascii_case(c)))
        .filter(|e| {
            q.is_empty()
                || e.id.to_ascii_lowercase().contains(&q)
                || e.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                || e.category.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// A visual event from the motion manifest for frame-accurate SFX placement (I2, S38).
#[derive(Debug, Clone, PartialEq)]
pub struct VisualCue {
    pub frame: u32,
    pub kind: String,
    /// Visual speed or intensity 0..1 (scales whoosh duration/gain).
    pub intensity: f64,
    /// Optional lead in seconds (clamped to <= 0.020 s per UPGRADE-PLAN sync rule).
    pub lead_s: f64,
}

/// A placed audio cue resolved to exact seconds and recommended gain (I2).
#[derive(Debug, Clone, PartialEq)]
pub struct SyncedCue {
    pub time_s: f64,
    pub category: &'static str,
    pub gain_db: f64,
}

/// Map visual manifest events to frame-accurate audio cues (I2 + S38).
/// Clamps audio lead to <= 20 ms so hits land on the contact frame without drifting early.
pub fn sync_cues(events: &[VisualCue], fps: f64) -> Vec<SyncedCue> {
    if fps <= 0.0 {
        return Vec::new();
    }
    events
        .iter()
        .map(|ev| {
            let lead = ev.lead_s.clamp(0.0, 0.020);
            let time_s = (ev.frame as f64 / fps - lead).max(0.0);
            let k = ev.kind.to_ascii_lowercase();
            let (category, base_db) = match k.as_str() {
                "impact" | "hit" | "collision" | "cut" => ("IMPACT", -3.0),
                "whoosh" | "pass" | "whip" => ("WHOOSH", -6.0),
                "type" | "reveal" | "counter" | "callout" | "ui" => ("UI", -14.0),
                "footstep" | "cloth" | "foley" => ("FOLEY", -10.0),
                _ => ("SFX", -9.0),
            };
            let intensity = ev.intensity.clamp(0.0, 1.0);
            let gain_db = base_db + (intensity - 0.5) * 6.0;
            SyncedCue {
                time_s,
                category,
                gain_db,
            }
        })
        .collect()
}

/// Build a seamless ambience / room-tone bed of `target_len` samples by tiling `source`
/// with equal-power crossfades of `xfade_s` seconds (I13).
pub fn tile_ambience(source: &[f64], rate: f64, target_len: usize, xfade_s: f64) -> Vec<f64> {
    if source.is_empty() || target_len == 0 || rate <= 0.0 {
        return vec![0.0; target_len];
    }
    if source.len() >= target_len {
        return source[..target_len].to_vec();
    }
    let xf = ((xfade_s.max(0.02) * rate).round() as usize).min(source.len() / 3).max(1);
    let step = source.len() - xf;
    let mut out = vec![0.0f64; target_len];
    let mut write_pos = 0usize;
    let mut first = true;
    while write_pos < target_len {
        for (i, &s) in source.iter().enumerate() {
            let dst = write_pos + i;
            if dst >= target_len {
                break;
            }
            let mut w = 1.0;
            if !first && i < xf {
                w = ((i as f64 + 0.5) / xf as f64 * FRAC_PI_2).sin();
            }
            if i >= source.len() - xf && write_pos + source.len() < target_len + xf {
                let rem = source.len() - 1 - i;
                w *= ((rem as f64 + 0.5) / xf as f64 * FRAC_PI_2).sin();
            }
            out[dst] += s * w;
        }
        write_pos += step;
        first = false;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_search_enforces_scope_and_matches_tags() {
        let lib = vec![
            SfxEntry {
                id: "whoosh_01".into(),
                path: "sfx/whoosh_01.wav".into(),
                category: "WHOOSH".into(),
                tags: vec!["fast".into(), "air".into()],
                licence: "CC0".into(),
                source: "Freesound".into(),
                attribution: None,
                scope: "public".into(),
                duration_s: 0.8,
                rms_dbfs: -18.0,
            },
            SfxEntry {
                id: "bell_priv".into(),
                path: "sfx/bell.wav".into(),
                category: "BELL".into(),
                tags: vec!["fast".into(), "temple".into()],
                licence: "CC-BY-NC".into(),
                source: "Freesound".into(),
                attribution: Some("author".into()),
                scope: "personal".into(),
                duration_s: 2.0,
                rms_dbfs: -16.0,
            },
        ];
        assert_eq!(search_library(&lib, "fast", None, false).len(), 1);
        assert_eq!(search_library(&lib, "fast", None, true).len(), 2);
        assert_eq!(search_library(&lib, "", Some("WHOOSH"), false).len(), 1);
    }

    #[test]
    fn sync_cues_clamps_lead_and_maps_graphics_quietly() {
        let cues = sync_cues(
            &[
                VisualCue { frame: 60, kind: "impact".into(), intensity: 1.0, lead_s: 0.1 },
                VisualCue { frame: 90, kind: "type".into(), intensity: 0.5, lead_s: 0.0 },
            ],
            30.0,
        );
        // Frame 60 @ 30fps = 2.0s; lead clamped to 0.020s -> 1.980s.
        assert!((cues[0].time_s - 1.98).abs() < 1e-9);
        assert_eq!(cues[0].category, "IMPACT");
        assert_eq!(cues[1].category, "UI");
        assert!(cues[1].gain_db < cues[0].gain_db - 10.0);
    }

    #[test]
    fn tile_ambience_fills_target_without_energy_dip_at_seam() {
        let rate = 48_000.0;
        let src = vec![0.25f64; 24_000];
        let tiled = tile_ambience(&src, rate, 60_000, 0.1);
        assert_eq!(tiled.len(), 60_000);
        // Seam around sample 19_200..24_000 should stay near constant energy (no drop to 0).
        let min_mid = tiled[10_000..50_000].iter().cloned().fold(f64::INFINITY, f64::min);
        assert!(min_mid > 0.24, "min_mid={min_mid}");
    }
}
