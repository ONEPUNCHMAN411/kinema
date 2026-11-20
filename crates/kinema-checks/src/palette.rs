//! PALETTE at the pixel level: how many saturated hue families a frame actually shows.
//!
//! The document-level `PALETTE` rule reads layer colours and catches a rainbow gradient or a second
//! accent in the document. It cannot see the film v3 was: every beat is TSX that bakes to pixels, so
//! its cobalt `#2B50FF`, coral `#FF5C39` and mint `#19C37D` never existed as document colours and
//! the check reported nothing at all. That is why the "AI look" the user named had no number
//! against it: the palette lived one layer below everything that was being measured.
//!
//! This module measures the baked frames instead. It converts each sampled pixel to Oklab, keeps
//! the ones above [`CHROMA_CEILING`] (a colour a viewer would call saturated, not merely tinted),
//! bins them by hue in 30 degree slices, and calls each slice holding at least [`MIN_FAMILY_SHARE`]
//! of the saturated mass a *family*. One family is a palette with an accent. Three are three
//! primaries fighting, which is the v3 look and the reason `colour-system` exists.
//!
//! Numbers, measured from sRGB through Oklab:
//!
//! | colour | chroma |
//! |---|---|
//! | cobalt `#2B50FF` | 0.259 |
//! | coral `#FF5C39` | 0.205 |
//! | mint `#19C37D` | 0.164 |
//! | a tinted neutral `#7A8794` | 0.025 |
//! | a warm neutral `#8C8580` | 0.011 |
//!
//! So the ceiling at 0.14 keeps all three of v3's primaries above it and every neutral far below,
//! and a single accent at any of those chromas is still one family, which is allowed.
//!
//! A pixel measurement is only as good as its frames: a beat whose bake is missing is skipped, and
//! the report says how many frames were read. Alpha is ignored — a transparent pixel is not paint.

use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use serde_json::json;
use std::path::Path;

/// Above this Oklab chroma a colour reads as saturated rather than tinted.
pub const CHROMA_CEILING: f64 = 0.14;
/// A hue slice has to hold this share of the saturated mass to be a family, not a detail.
pub const MIN_FAMILY_SHARE: f64 = 0.10;
/// Below this share of the frame the saturated pixels are a detail, not a palette: a few coloured
/// stars or a lens fringe. The v5 launch film's star field put 50 saturated pixels (0.002 % of the
/// frame) into two hues and failed PALETTE for it; a palette starts at 0.2 % of the frame.
pub const MIN_SATURATED_SHARE: f64 = 0.002;
/// How many saturated hue families a palette may have: one accent.
pub const MAX_SATURATED_HUES: usize = 1;
/// Above this share of the frame the whole picture is a saturated field.
pub const SATURATED_FIELD_SHARE: f64 = 0.55;
/// Frames read per bake: the first, the middle and the last.
pub const FRAMES_PER_BEAT: usize = 3;
/// Every nth pixel is sampled. 13 is coprime with common widths, so the grid does not line up.
pub const PIXEL_STEP: usize = 13;
/// Hue bins: 30 degrees each.
const BINS: usize = 12;

/// One saturated hue family in a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Family {
    pub hue_deg: f64,
    pub chroma: f64,
    /// Share of the saturated mass, 0 to 1.
    pub share: f64,
}

/// What a set of pixels shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Findings {
    pub pixels: usize,
    pub saturated: usize,
    pub families: Vec<Family>,
}

impl Findings {
    pub fn saturated_share(&self) -> f64 {
        if self.pixels == 0 {
            0.0
        } else {
            self.saturated as f64 / self.pixels as f64
        }
    }
}

/// sRGB to Oklab, the same transform `kinema_doc::Rgba` uses, so the numbers agree with the
/// document-level rules.
fn oklab_chroma_hue(r: u8, g: u8, b: u8) -> (f64, f64) {
    fn lin(c: u8) -> f64 {
        let c = c as f64 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
    let cbrt = |x: f64| {
        if x > 0.0 {
            x.cbrt()
        } else {
            -((-x).cbrt())
        }
    };
    let (l, m, s) = (cbrt(l), cbrt(m), cbrt(s));
    let a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
    let bb = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;
    let chroma = (a * a + bb * bb).sqrt();
    let hue = bb.atan2(a).to_degrees().rem_euclid(360.0);
    (chroma, hue)
}

/// Measure a stream of sampled pixels.
pub fn measure<I: IntoIterator<Item = [u8; 3]>>(pixels: I) -> Findings {
    let mut pixels_n = 0usize;
    let mut saturated = 0usize;
    let mut weight = [0.0f64; BINS];
    let mut count = [0.0f64; BINS];
    let mut sin_sum = [0.0f64; BINS];
    let mut cos_sum = [0.0f64; BINS];
    for [r, g, b] in pixels {
        pixels_n += 1;
        let (chroma, hue) = oklab_chroma_hue(r, g, b);
        if chroma <= CHROMA_CEILING {
            continue;
        }
        saturated += 1;
        let bin = ((hue / (360.0 / BINS as f64)) as usize).min(BINS - 1);
        weight[bin] += chroma;
        count[bin] += 1.0;
        let rad = hue.to_radians();
        sin_sum[bin] += chroma * rad.sin();
        cos_sum[bin] += chroma * rad.cos();
    }
    let total: f64 = weight.iter().sum();
    let mut families = Vec::new();
    if total > 0.0 && saturated as f64 >= MIN_SATURATED_SHARE * pixels_n as f64 {
        for bin in 0..BINS {
            let share = weight[bin] / total;
            if share < MIN_FAMILY_SHARE || count[bin] <= 0.0 {
                continue;
            }
            let hue = sin_sum[bin]
                .atan2(cos_sum[bin])
                .to_degrees()
                .rem_euclid(360.0);
            families.push(Family {
                hue_deg: (hue * 10.0).round() / 10.0,
                chroma: (weight[bin] / count[bin] * 1000.0).round() / 1000.0,
                share: (share * 1000.0).round() / 1000.0,
            });
        }
    }
    families.sort_by(|a, b| b.share.total_cmp(&a.share));
    Findings {
        pixels: pixels_n,
        saturated,
        families,
    }
}

/// The defects one measurement makes, if any.
pub fn defects(
    comp: &str,
    who: &str,
    layer: Option<&str>,
    frame: Option<u32>,
    found: &Findings,
) -> Vec<Defect> {
    let mut out = Vec::new();
    let at = |severity: &'static str, evidence: serde_json::Value, hint: String| Defect {
        code: "PALETTE",
        severity,
        comp: comp.into(),
        layer: layer.map(str::to_string),
        frame,
        evidence,
        hint,
        fix_op: None,
    };
    if found.families.len() > MAX_SATURATED_HUES {
        let named: Vec<String> = found
            .families
            .iter()
            .map(|f| format!("hue {:.0} at chroma {:.2} ({:.0} %)", f.hue_deg, f.chroma, f.share * 100.0))
            .collect();
        out.push(at(
            "error",
            json!({
                "check": "saturated_families",
                "where": who,
                "families": found.families.len(),
                "limit": MAX_SATURATED_HUES,
                "chroma_ceiling": CHROMA_CEILING,
                "hues": found.families.iter().map(|f| json!({
                    "hue_deg": f.hue_deg,
                    "chroma": f.chroma,
                    "share": f.share,
                })).collect::<Vec<_>>(),
                "pixels_sampled": found.pixels,
            }),
            format!(
                "{} shows {} saturated hue families above chroma {:.2} ({}); one accent, and let a tinted neutral ramp carry the rest",
                who,
                found.families.len(),
                CHROMA_CEILING,
                named.join(", ")
            ),
        ));
    }
    if found.saturated_share() > SATURATED_FIELD_SHARE {
        out.push(at(
            "warn",
            json!({
                "check": "saturated_field",
                "where": who,
                "share": (found.saturated_share() * 1000.0).round() / 1000.0,
                "limit": SATURATED_FIELD_SHARE,
                "chroma_ceiling": CHROMA_CEILING,
            }),
            format!(
                "{:.0} % of {} is above chroma {:.2}; a full-bleed saturated field is the look this rule exists to stop",
                found.saturated_share() * 100.0,
                who,
                CHROMA_CEILING
            ),
        ));
    }
    out
}

/// PALETTE over the baked frames of every compose layer in `comp`.
pub fn pixels(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for layer in &c.layers {
        if layer.kind != LayerKind::Video {
            continue;
        }
        let Some(src) = layer.source.as_deref() else {
            continue;
        };
        let Some(asset) = doc.assets.get(src) else {
            continue;
        };
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        if !seen.insert(compose.bake_dir.clone()) {
            continue;
        }
        let dir = project.join(&compose.bake_dir);
        let frames: Vec<u32> = match compose.frames {
            0 => vec![0],
            n => vec![0, n / 2, n.saturating_sub(1)],
        };
        let mut all = Findings {
            pixels: 0,
            saturated: 0,
            families: Vec::new(),
        };
        let mut read = 0usize;
        for frame in frames.iter().take(FRAMES_PER_BEAT) {
            let path = dir.join(format!("frame-{frame:06}.png"));
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Ok(image) = kinema_media::image::decode_image(&bytes) else {
                continue;
            };
            read += 1;
            let pixels = image.rgba.as_chunks::<4>().0;
            let sampled = pixels
                .iter()
                .step_by(PIXEL_STEP)
                .filter(|px| px[3] >= 8)
                .map(|px| [px[0], px[1], px[2]]);
            let one = measure(sampled);
            all.pixels += one.pixels;
            all.saturated += one.saturated;
            all.families.extend(one.families);
        }
        if read == 0 {
            continue;
        }
        // Families gathered across frames are re-clustered by hue: the same accent in three frames
        // is one family, not three.
        all.families = cluster(all.families);
        out.extend(defects(
            comp,
            &format!("`{}` ({} frames)", layer.id, read),
            Some(&layer.id),
            None,
            &all,
        ));
    }
    out
}

/// Merge families that fall in the same hue family across frames.
fn cluster(mut families: Vec<Family>) -> Vec<Family> {
    families.sort_by(|a, b| a.hue_deg.total_cmp(&b.hue_deg));
    let mut out: Vec<Family> = Vec::new();
    for family in families {
        match out.last_mut() {
            Some(last) => {
                let gap = (family.hue_deg - last.hue_deg).abs();
                if gap <= 30.0 {
                    let total = last.share + family.share;
                    if total > 0.0 {
                        last.hue_deg =
                            ((last.hue_deg * last.share + family.hue_deg * family.share) / total
                                * 10.0)
                                .round()
                                / 10.0;
                        last.chroma = ((last.chroma * last.share + family.chroma * family.share)
                            / total
                            * 1000.0)
                            .round()
                            / 1000.0;
                        last.share = (total * 1000.0).round() / 1000.0;
                    }
                } else {
                    out.push(family);
                }
            }
            None => out.push(family),
        }
    }
    // Shares across frames are relative to their own saturated mass; normalise so they read as a
    // palette rather than summing past one.
    let total: f64 = out.iter().map(|f| f.share).sum();
    if total > 0.0 {
        for family in out.iter_mut() {
            family.share = ((family.share / total) * 1000.0).round() / 1000.0;
        }
    }
    out.retain(|f| f.share >= MIN_FAMILY_SHARE);
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame painted in equal parts of the named colours.
    fn frame(colours: &[(&str, usize)]) -> Vec<[u8; 3]> {
        let mut out = Vec::new();
        for (hex, n) in colours {
            let hex = hex.trim_start_matches('#');
            let px = [
                u8::from_str_radix(&hex[0..2], 16).unwrap(),
                u8::from_str_radix(&hex[2..4], 16).unwrap(),
                u8::from_str_radix(&hex[4..6], 16).unwrap(),
            ];
            for _ in 0..*n {
                out.push(px);
            }
        }
        out
    }

    #[test]
    fn the_chroma_of_the_v3_primaries_is_where_the_table_says() {
        for (hex, want) in [("2B50FF", 0.259), ("FF5C39", 0.205), ("19C37D", 0.164)] {
            let px = frame(&[(hex, 4)]);
            let (chroma, _) = oklab_chroma_hue(px[0][0], px[0][1], px[0][2]);
            assert!(
                (chroma - want).abs() < 0.01,
                "{hex}: chroma {chroma:.3}, table says {want}"
            );
        }
        let neutral = frame(&[("7A8794", 1)]);
        let (chroma, _) = oklab_chroma_hue(neutral[0][0], neutral[0][1], neutral[0][2]);
        assert!(chroma < CHROMA_CEILING / 4.0, "a tinted neutral is not an accent");
    }

    #[test]
    fn a_few_coloured_stars_are_a_detail_not_a_palette() {
        // A dark sky with a handful of saturated blue and red star pixels: under 0.2 % of the frame.
        let found = measure(frame(&[("05070C", 40_000), ("2B50FF", 20), ("FF2A20", 20)]));
        assert!(found.families.is_empty(), "{found:#?}");
        // The same two hues as real masses are still two families.
        let found = measure(frame(&[("05070C", 40_000), ("2B50FF", 2_000), ("FF2A20", 2_000)]));
        assert_eq!(found.families.len(), 2, "{found:#?}");
    }

    #[test]
    fn the_cobalt_coral_and_mint_triple_is_rejected() {
        let found = measure(frame(&[("2B50FF", 100), ("FF5C39", 100), ("19C37D", 100)]));
        assert_eq!(found.families.len(), 3, "{found:#?}");
        let defects = defects("main", "`beat`", Some("beat"), None, &found);
        let d = defects
            .iter()
            .find(|d| d.evidence["check"] == "saturated_families")
            .expect("a saturated-family defect");
        assert_eq!(d.severity, "error");
        assert!(d.hint.contains("3 saturated hue families"), "{}", d.hint);
    }

    #[test]
    fn a_tinted_neutral_ramp_with_one_accent_is_accepted() {
        let found = measure(frame(&[
            ("F5F2EC", 200),
            ("E2DDD4", 200),
            ("A8A199", 200),
            ("7A8794", 200),
            ("4A443F", 200),
            ("2B50FF", 60),
        ]));
        assert_eq!(found.families.len(), 1, "one accent, one family: {found:#?}");
        assert!(defects("main", "`beat`", Some("beat"), None, &found)
            .iter()
            .all(|d| d.severity != "error"));
    }

    #[test]
    fn two_saturated_primaries_are_still_one_too_many() {
        let found = measure(frame(&[("2B50FF", 150), ("FF5C39", 60)]));
        assert_eq!(found.families.len(), 2, "{found:#?}");
        assert!(defects("main", "`beat`", Some("beat"), None, &found)
            .iter()
            .any(|d| d.severity == "error"));
    }

    #[test]
    fn a_picture_that_is_mostly_saturated_is_a_warning_even_with_one_hue() {
        let found = measure(frame(&[("2B50FF", 900), ("F5F2EC", 100)]));
        assert_eq!(found.families.len(), 1);
        let defects = defects("main", "`beat`", Some("beat"), None, &found);
        let warn = defects
            .iter()
            .find(|d| d.evidence["check"] == "saturated_field")
            .expect("a saturated field");
        assert_eq!(warn.severity, "warn");
    }

    #[test]
    fn all_neutral_is_silent() {
        let found = measure(frame(&[("111111", 100), ("888888", 100), ("F5F2EC", 100)]));
        assert!(found.families.is_empty());
        assert!(defects("main", "`beat`", Some("beat"), None, &found).is_empty());
    }
}
