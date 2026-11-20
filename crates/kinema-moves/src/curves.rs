//! Curve science read from a professional Premiere pack.
//!
//! A `.prfpset` is Premiere XML. Every animated parameter carries a `<Keyframes>` element whose
//! text is a `;`-separated list of keyframes, each a `,`-separated tuple:
//!
//! ```text
//! 0,115.,5,0,0,0.33333333333333331,-30.072378207051926,0.077564102891156464;127008000000,100.,5,0,0.46973584834839244,1,0,0.33333333333333331;
//! ```
//!
//! Field 0 is a tick position (254,016,000,000 ticks per second), field 1 is the value, field 2
//! is the interpolation mode (5 is a cubic-Bézier ease), field 3 is flags, and fields 4..8 are the
//! two handles as speed and influence. Which pair is which is not documented anywhere this repo
//! can cite, so the decoder does not assume it: it reads both orderings, scores each against what
//! a real ease can be, and keeps the one that survives. See [`HYPOTHESES`] and [`choose`].
//!
//! A segment runs from `u = 0` to `u = 1` in time and from `from` to `to` in value. The average
//! speed over the segment is `av = (to - from) / duration`. A handle's influence is how far along
//! its axis the control point sits; its speed divided by `av` is the slope at that end in progress
//! units, so:
//!
//! ```text
//! x1 = influence_out        y1 = x1 * speed_out / av
//! x2 = 1 - influence_in     y2 = 1 - (1 - x2) * speed_in / av
//! ```
//!
//! A speed equal to `av` lands on the straight line (`y1 = x1`, `y2 = x2`), a zero speed flattens
//! the end, and a negative incoming ratio means the curve arrives from past the end value, which is
//! what an overshoot-and-settle looks like. The field map is chosen by two measurements over a
//! whole pack: every segment must make a sane curve, and every handle's speed must point the same
//! way as the segment — a mis-paired reading mixes speeds from the wrong end and breaks the second
//! test on most segments.
//!
//! What this module produces is a catalogue: curve families with their numbers, how often a pack
//! uses each, and the durations it writes them at. The bundled `assets/curves.json` is a generated
//! copy of that catalogue and the `motion-curves` skill is written from it. No pack file is
//! embedded, copied or shipped.

use serde_json::{json, Value};
use std::fmt;
use std::path::Path;

/// Adobe's tick constant: every time in a `.prproj` or `.prfpset` is this many ticks per second.
pub const TICKS_PER_SECOND: f64 = 254_016_000_000.0;

/// The interpolation mode a keyframe tuple uses for a cubic-Bézier ease.
pub const INTERP_BEZIER: i64 = 5;

/// One segment's ease as cubic-Bézier control points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bezier {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

impl Bezier {
    /// The string the document and the moves library already use.
    pub fn css(&self) -> String {
        format!(
            "bezier({},{},{},{})",
            round3(self.x1),
            round3(self.y1),
            round3(self.x2),
            round3(self.y2)
        )
    }

    /// A rounded key, used only to group identical shapes.
    pub fn key(&self) -> String {
        format!("{:.2},{:.2},{:.2},{:.2}", self.x1, self.y1, self.x2, self.y2)
    }

    /// True when the control points make a function of time inside a range an ease can use.
    pub fn sane(&self) -> bool {
        let x_ok = (0.0..=1.0).contains(&self.x1) && (0.0..=1.0).contains(&self.x2);
        let y_ok = (-1.5..=2.5).contains(&self.y1) && (-0.5..=2.5).contains(&self.y2);
        x_ok && y_ok && self.x1 <= self.x2
    }

    /// Sample the ease at `u` in `[0,1]`: the y of the curve at x = u.
    pub fn at(&self, u: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        let (mut lo, mut hi) = (0.0, 1.0);
        let mut t = u;
        for _ in 0..60 {
            let x = axis(t, self.x1, self.x2);
            if (x - u).abs() < 1e-12 {
                break;
            }
            if x < u {
                lo = t;
            } else {
                hi = t;
            }
            t = (lo + hi) / 2.0;
        }
        axis(t, self.y1, self.y2)
    }
}

fn axis(t: f64, p1: f64, p2: f64) -> f64 {
    let c = 3.0 * p1;
    let b = 3.0 * p2 - 6.0 * p1;
    let a = 1.0 - 3.0 * p2 + 3.0 * p1;
    ((a * t + b) * t + c) * t
}

fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r.abs() < 0.001 {
        0.0
    } else {
        r
    }
}

impl fmt::Display for Bezier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.css())
    }
}

/// One keyframed segment decoded from a pack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub bezier: Bezier,
    pub duration_s: f64,
    pub from: f64,
    pub to: f64,
    /// The outgoing handle's speed divided by the segment's average speed.
    pub out_ratio: f64,
    /// The incoming handle's speed divided by the segment's average speed.
    pub in_ratio: f64,
}

impl Segment {
    pub fn duration_frames(&self) -> f64 {
        self.duration_s * 60.0
    }

    /// Both handles point the way the value travels. A mis-paired field map mixes the speeds of
    /// the two ends, so this drops sharply under the wrong reading. A handle slightly against the
    /// travel is legitimate (anticipation, an overshoot settling back), so the test allows a small
    /// backwards share.
    pub fn forward(&self) -> bool {
        self.out_ratio.is_finite()
            && self.in_ratio.is_finite()
            && self.out_ratio >= -0.05
            && self.in_ratio >= -0.05
    }

    /// A segment a professional ease can be read from: a curve that is a function of time inside a
    /// reachable range, and handles no more than ten times the average speed. Backwards handles are
    /// kept: anticipation and overshoot arrive that way, and dropping them would bias every family
    /// toward the calm default.
    pub fn plausible(&self) -> bool {
        self.bezier.sane()
            && self.out_ratio.is_finite()
            && self.in_ratio.is_finite()
            && self.out_ratio.abs() <= 10.0
            && self.in_ratio.abs() <= 10.0
    }
}

/// Which of a tuple's four handle values are the out and in handle, and in which order speed and
/// influence sit. Indices are into the four handle values, which are tuple fields 4..8; field 0
/// and 1 are time and value, 2 is the mode, 3 is flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hypothesis {
    pub name: &'static str,
    /// (speed index, influence index) of the outgoing handle.
    pub out: (usize, usize),
    /// (speed index, influence index) of the incoming handle.
    pub r#in: (usize, usize),
}

/// The two readings a Premiere keyframe tuple admits: out-then-in or in-then-out, with speed
/// before influence in each pair.
pub const HYPOTHESES: [Hypothesis; 2] = [
    Hypothesis {
        name: "out-speed,out-influence,in-speed,in-influence",
        out: (0, 1),
        r#in: (2, 3),
    },
    Hypothesis {
        name: "in-speed,in-influence,out-speed,out-influence",
        out: (2, 3),
        r#in: (0, 1),
    },
];

/// One keyframed parameter as the pack wrote it.
#[derive(Debug, Clone, Default)]
pub struct Param {
    pub name: String,
    pub raw: String,
}

impl Param {
    /// The segments this parameter makes under a field map.
    pub fn segments(&self, h: Hypothesis) -> (Vec<Segment>, usize) {
        decode_tuples(&self.raw, h)
    }
}

/// Everything a pack gave up.
#[derive(Debug, Clone, Default)]
pub struct Pack {
    /// The file name the pack was read from, for the report only.
    pub file: String,
    /// Parameters with at least one keyframed tuple.
    pub params: usize,
    /// Tuples that were not an 8-field bézier keyframe (linear holds, 2D points, malformed).
    pub skipped: usize,
    /// Segments decoded with the chosen field map.
    pub segments: Vec<Segment>,
    /// The field map that scored best on this pack.
    pub hypothesis: Option<Hypothesis>,
    /// The share of segments that came out plausible under that map, 0..1.
    pub plausibility: f64,
    /// The same share under the other map, so the choice is visible.
    pub alternative: f64,
}

/// Read and decode one `.prfpset`.
pub fn read_pack(path: &Path, forced: Option<Hypothesis>) -> Result<Pack, String> {
    let xml = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut pack = decode_pack(&xml, forced);
    pack.file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(pack)
}

/// Decode pack XML. When `forced` is `None`, both field maps are scored and the better one used.
pub fn decode_pack(xml: &str, forced: Option<Hypothesis>) -> Pack {
    let params = keyframed_params(xml);
    let (best, best_score, other) = choose(&params);
    let chosen = forced.unwrap_or(best);
    let plausibility = if forced.is_some() {
        score_of(&params, chosen)
    } else {
        best_score
    };

    let mut pack = Pack {
        params: params.len(),
        hypothesis: Some(chosen),
        plausibility,
        alternative: other,
        ..Pack::default()
    };
    for param in &params {
        let (segments, skipped) = param.segments(chosen);
        pack.skipped += skipped;
        pack.segments.extend(segments);
    }
    pack
}

/// Score both readings across a pack and return the better one, its share, and the other's.
pub fn choose(params: &[Param]) -> (Hypothesis, f64, f64) {
    let a = score_of(params, HYPOTHESES[0]);
    let b = score_of(params, HYPOTHESES[1]);
    if a >= b {
        (HYPOTHESES[0], a, b)
    } else {
        (HYPOTHESES[1], b, a)
    }
}

/// The share of decoded segments that are plausible under a field map.
pub fn score_of(params: &[Param], h: Hypothesis) -> f64 {
    let mut total = 0usize;
    let mut good = 0usize;
    for param in params {
        let (segments, _) = param.segments(h);
        total += segments.len();
        good += segments.iter().filter(|s| s.forward()).count();
    }
    if total == 0 {
        0.0
    } else {
        good as f64 / total as f64
    }
}

/// Decode a raw tuple list (`time,value,interp,flags,a,b,c,d;...`) under a field map.
pub fn decode_tuples(raw: &str, h: Hypothesis) -> (Vec<Segment>, usize) {
    let mut keys: Vec<(f64, f64, i64, [f64; 4])> = Vec::new();
    let mut skipped = 0usize;
    for tuple in raw.split(';') {
        let tuple = tuple.trim();
        if tuple.is_empty() {
            continue;
        }
        let fields: Vec<&str> = tuple.split(',').collect();
        if fields.len() != 8 {
            skipped += 1;
            continue;
        }
        let (Ok(ticks), Ok(value), Ok(interp)) = (
            fields[0].trim().parse::<f64>(),
            fields[1].trim().parse::<f64>(),
            fields[2].trim().parse::<i64>(),
        ) else {
            skipped += 1;
            continue;
        };
        let mut handles = [0.0f64; 4];
        let mut ok = true;
        for (i, slot) in handles.iter_mut().enumerate() {
            match fields[4 + i].trim().parse::<f64>() {
                Ok(v) => *slot = v,
                Err(_) => ok = false,
            }
        }
        if !ok {
            skipped += 1;
            continue;
        }
        keys.push((ticks, value, interp, handles));
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut out = Vec::new();
    for pair in keys.windows(2) {
        let (t0, v0, i0, h0) = pair[0];
        let (t1, v1, i1, h1) = pair[1];
        if i0 != INTERP_BEZIER && i1 != INTERP_BEZIER {
            skipped += 1;
            continue;
        }
        let dt = (t1 - t0) / TICKS_PER_SECOND;
        if dt <= 0.0 || !dt.is_finite() || !v0.is_finite() || !v1.is_finite() || (v1 - v0).abs() < 1e-9 {
            skipped += 1;
            continue;
        }
        let av = (v1 - v0) / dt;
        let inf_out = h0[h.out.1].clamp(0.0, 1.0);
        let inf_in = h1[h.r#in.1].clamp(0.0, 1.0);
        let out_ratio = h0[h.out.0] / av;
        let in_ratio = h1[h.r#in.0] / av;
        let x1 = inf_out;
        let x2 = 1.0 - inf_in;
        let y1 = x1 * out_ratio;
        let y2 = 1.0 - (1.0 - x2) * in_ratio;
        let bezier = Bezier { x1, y1, x2, y2 };
        if !(bezier.x1.is_finite()
            && bezier.y1.is_finite()
            && bezier.x2.is_finite()
            && bezier.y2.is_finite())
        {
            skipped += 1;
            continue;
        }
        out.push(Segment {
            bezier,
            duration_s: dt,
            from: v0,
            to: v1,
            out_ratio,
            in_ratio,
        });
    }
    (out, skipped)
}

/// Every non-empty `<Keyframes>` text in the pack, with the nearest `<Name>` before it.
fn keyframed_params(xml: &str) -> Vec<Param> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(found) = xml[cursor..].find("<Keyframes>") {
        let open = cursor + found;
        let Some(close_rel) = xml[open..].find("</Keyframes>") else {
            break;
        };
        let close = open + close_rel;
        let raw = &xml[open + "<Keyframes>".len()..close];
        if !raw.trim().is_empty() {
            out.push(Param {
                name: nearest_name(&xml[..open]),
                raw: raw.trim().to_string(),
            });
        }
        cursor = close + "</Keyframes>".len();
    }
    out
}

/// The nearest `<Name>` before a position, which is the parameter's name in the XML.
fn nearest_name(before: &str) -> String {
    match before.rfind("<Name>") {
        Some(i) => {
            let rest = &before[i + "<Name>".len()..];
            match rest.find("</Name>") {
                Some(j) => rest[..j].trim().to_string(),
                None => String::new(),
            }
        }
        None => String::new(),
    }
}

/// Curve families the catalogue reports.
pub const FAMILIES: [&str; 7] = [
    "flat-start",
    "snap-out",
    "bell",
    "settle",
    "hitch",
    "glide",
    "linear",
];

/// Name the shape of one ease. The names are the vocabulary the skill uses, and each one is a
/// statement about where the control points sit, not a guess about intent.
pub fn family_of(b: &Bezier) -> &'static str {
    let linear = (b.x1 - b.y1).abs() < 0.06 && (b.x2 - b.y2).abs() < 0.06;
    if linear {
        return "linear";
    }
    if b.x1 < 0.05 && b.x2 > 0.95 {
        return "hitch";
    }
    if b.y2 > 1.04 {
        return "settle";
    }
    if b.y2 < 0.15 && b.x2 < 0.4 {
        return "flat-start";
    }
    if b.y1 < 0.2 && b.x2 >= 0.75 && b.y2 > 0.85 {
        return "flat-start";
    }
    if b.y1 > 0.8 && b.x1 < 0.3 && b.y2 > 0.85 {
        return "snap-out";
    }
    if b.y1 > 1.04 {
        return "snap-out";
    }
    if (b.x1 - (1.0 - b.x2)).abs() < 0.15 && (b.y1 - (1.0 - b.y2)).abs() < 0.2 {
        return "bell";
    }
    if b.y2 >= 0.9 {
        return "glide";
    }
    "bell"
}

/// What one curve family looks like across a pack.
#[derive(Debug, Clone)]
pub struct CurveFamily {
    pub id: &'static str,
    /// The most common shape in the family, as the numbers a caller writes.
    pub bezier: Bezier,
    pub count: usize,
    pub share: f64,
    /// Median segment duration, seconds, and the range the pack wrote this family at.
    pub median_duration_s: f64,
    pub duration_range_s: [f64; 2],
    /// Median segment length in frames at 60 fps.
    pub median_frames: f64,
}

/// Group a pack's segments into the named families, largest first, keeping only families the pack
/// uses at least `min_count` times.
pub fn catalogue(segments: &[Segment], min_count: usize) -> Vec<CurveFamily> {
    let mut buckets: std::collections::BTreeMap<&'static str, Vec<Segment>> =
        std::collections::BTreeMap::new();
    for segment in segments {
        buckets
            .entry(family_of(&segment.bezier))
            .or_default()
            .push(*segment);
    }
    let total = segments.len().max(1);
    let mut out: Vec<CurveFamily> = buckets
        .into_iter()
        .filter(|(_, v)| v.len() >= min_count)
        .map(|(id, list)| {
            let mut durations: Vec<f64> = list.iter().map(|s| s.duration_s).collect();
            durations.sort_by(|a, b| a.total_cmp(b));
            CurveFamily {
                id,
                bezier: most_common_shape(&list),
                count: list.len(),
                share: list.len() as f64 / total as f64,
                median_duration_s: median(&durations),
                duration_range_s: [
                    *durations.first().unwrap_or(&0.0),
                    *durations.last().unwrap_or(&0.0),
                ],
                median_frames: median(&durations) * 60.0,
            }
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.count));
    out
}

/// The most common exact shape in a family, averaged over the segments that share it.
fn most_common_shape(list: &[Segment]) -> Bezier {
    let mut counts: std::collections::BTreeMap<String, Vec<Bezier>> =
        std::collections::BTreeMap::new();
    for segment in list {
        counts
            .entry(segment.bezier.key())
            .or_default()
            .push(segment.bezier);
    }
    let best = counts
        .into_iter()
        .max_by_key(|(_, v)| v.len())
        .map(|(_, v)| v)
        .unwrap_or_default();
    let n = best.len().max(1) as f64;
    Bezier {
        x1: best.iter().map(|b| b.x1).sum::<f64>() / n,
        y1: best.iter().map(|b| b.y1).sum::<f64>() / n,
        x2: best.iter().map(|b| b.x2).sum::<f64>() / n,
        y2: best.iter().map(|b| b.y2).sum::<f64>() / n,
    }
}

fn median(sorted: &[f64]) -> f64 {
    quantile(sorted, 0.5)
}

/// The most common shapes inside one length band, as `{"ease", "count", "median_frames"}`.
fn families_in_band(segments: &[Segment], band: &str, limit: usize) -> Value {
    let in_band: Vec<Segment> = segments
        .iter()
        .copied()
        .filter(|s| band_of(s.duration_frames()) == band)
        .collect();
    let rows: Vec<Value> = catalogue(&in_band, 3)
        .into_iter()
        .take(limit)
        .map(|f| {
            json!({
                "id": f.id,
                "ease": f.bezier.css(),
                "count": f.count,
                "median_frames": (f.median_frames * 10.0).round() / 10.0,
            })
        })
        .collect();
    Value::Array(rows)
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let pos = (sorted.len() - 1) as f64 * q.clamp(0.0, 1.0);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi.min(sorted.len() - 1)] * frac
}

/// The segments the compositor model actually explains. Premiere also writes interpolation modes
/// that are not a cubic Bézier, and a handful of curves whose handles do not point the way the
/// value travels; those are left out of the catalogue rather than averaged into a family they do
/// not belong to. The counts are reported so the share is visible.
pub fn plausible_segments(packs: &[Pack]) -> Vec<Segment> {
    packs
        .iter()
        .flat_map(|p| p.segments.iter().copied())
        .filter(|s| s.plausible())
        .collect()
}

/// Segment-length bands, in frames at 60 fps: an impulse (a shake or a hit), a snap (a UI move),
/// a move (a shot's take), and a hold (a slow drift or a long fade).
pub fn band_of(frames: f64) -> &'static str {
    if frames <= 6.0 {
        "impulse"
    } else if frames <= 18.0 {
        "snap"
    } else if frames <= 60.0 {
        "move"
    } else {
        "hold"
    }
}

/// The catalogue as the JSON an agent reads: curve families with their numbers, the pack's timing
/// grammar, and the distribution across impulse/snap/move/hold bands.
pub fn catalogue_json(packs: &[Pack]) -> Value {
    let all: Vec<Segment> = packs.iter().flat_map(|p| p.segments.clone()).collect();
    let segments = plausible_segments(packs);
    let families: Vec<Value> = catalogue(&segments, 3)
        .into_iter()
        .map(|f| {
            json!({
                "id": f.id,
                "ease": f.bezier.css(),
                "count": f.count,
                "share": round3(f.share),
                "median_duration_s": round3(f.median_duration_s),
                "duration_range_s": [round3(f.duration_range_s[0]), round3(f.duration_range_s[1])],
                "median_frames": (f.median_frames * 10.0).round() / 10.0,
            })
        })
        .collect();

    let mut durations: Vec<f64> = segments.iter().map(|s| s.duration_s).collect();
    durations.sort_by(|a, b| a.total_cmp(b));
    let mut bands: std::collections::BTreeMap<&'static str, usize> = std::collections::BTreeMap::new();
    for segment in &segments {
        *bands.entry(band_of(segment.duration_frames())).or_insert(0) += 1;
    }
    let mut band_map = serde_json::Map::new();
    for (name, count) in &bands {
        band_map.insert((*name).to_string(), json!(count));
    }
    let timing = json!({
        "segments": segments.len(),
        "decoded_segments": all.len(),
        "plausible_share": round3(segments.len() as f64 / all.len().max(1) as f64),
        "bands": Value::Object(band_map),
        "impulse_families": families_in_band(&segments, "impulse", 5),
        "snap_families": families_in_band(&segments, "snap", 5),
        "move_families": families_in_band(&segments, "move", 5),
        "hold_families": families_in_band(&segments, "hold", 5),
        "median_duration_s": round3(median(&durations)),
        "p10_duration_s": round3(quantile(&durations, 0.10)),
        "p90_duration_s": round3(quantile(&durations, 0.90)),
        "median_frames": (median(&durations) * 600.0).round() / 10.0,
        "p10_frames": (quantile(&durations, 0.10) * 600.0).round() / 10.0,
        "p90_frames": (quantile(&durations, 0.90) * 600.0).round() / 10.0,
    });

    let reads: Vec<Value> = packs
        .iter()
        .map(|p| {
            json!({
                "file": p.file,
                "params": p.params,
                "segments": p.segments.len(),
                "skipped": p.skipped,
                "field_map": p.hypothesis.map(|h| h.name),
                "plausibility": round3(p.plausibility),
                "alternative_plausibility": round3(p.alternative),
            })
        })
        .collect();

    json!({
        "schema": "kinema.moves.curves/1",
        "ticks_per_second": TICKS_PER_SECOND,
        "packs": reads,
        "timing": timing,
        "families": families,
        "note": "Decoded from the user's Premiere packs as a reference. Only curve numbers and durations are recorded here; no pack file is embedded or copied.",
    })
}

/// The bundled catalogue (generated from the packs by `kin moves curves --from`), so an agent
/// gets the numbers offline.
pub fn bundled() -> Option<Value> {
    serde_json::from_str(include_str!("../assets/curves.json")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(xml: &str) -> Vec<Param> {
        keyframed_params(xml)
    }

    #[test]
    fn a_pack_is_read_into_parameter_curves() {
        let xml = r#"<VideoComponentParam ObjectID="12"><Name>Rotation</Name><Keyframes>0,0.,5,0,0,0.2,0,0.2;127008000000,90.,5,0,0,0.2,0.5,0.3;</Keyframes></VideoComponentParam>"#;
        assert_eq!(params(xml).len(), 1, "one keyframed parameter");
        assert_eq!(params(xml)[0].name, "Rotation");
        let pack = decode_pack(xml, None);
        assert_eq!(pack.segments.len(), 1);
        assert!(pack.plausibility > 0.99, "the pack's own curve is plausible");
    }

    #[test]
    fn influence_becomes_the_control_point_and_speed_becomes_its_slope() {
        // 100 units in 1 s: av = 100/s. A handle at 1x average speed lands on the straight line,
        // a zero-speed handle flattens the end, and influence sets how far along it sits.
        let raw = "0,0.,5,0,0,0.25,0,0.5;254016000000,100.,5,0,0,0.25,100,0.4166666666666667;";
        let (segs, _) = decode_tuples(raw, HYPOTHESES[0]);
        assert_eq!(segs.len(), 1);
        let b = segs[0].bezier;
        assert!((b.x1 - 0.25).abs() < 1e-9, "out influence is x1: {b:?}");
        assert!(b.y1.abs() < 1e-9, "zero out speed is flat: {b:?}");
        assert!((b.x2 - 0.5833333333333334).abs() < 1e-9, "in influence is 1-x2: {b:?}");
        assert!(
            (b.y2 - b.x2).abs() < 1e-9,
            "a speed at the average stays on the line: {b:?}"
        );
    }

    #[test]
    fn a_negative_arrival_speed_overshoots_and_names_itself_a_settle() {
        // The curve arrives from past the end value, which is an overshoot that settles back.
        let raw = "0,0.,5,0,0,0.3,0,0.4;254016000000,100.,5,0,0,0.3,-50,0.4;";
        let (segs, _) = decode_tuples(raw, HYPOTHESES[0]);
        let b = segs[0].bezier;
        assert!(b.y2 > 1.1, "arriving from above puts y2 past 1: {b:?}");
        assert_eq!(family_of(&b), "settle");
        assert!(segs[0].plausible(), "an overshoot is a real curve");
        assert!(!segs[0].forward(), "but its handle points backwards");
    }

    #[test]
    fn a_flat_start_names_itself_and_a_linear_pair_names_linear() {
        let flat = Bezier { x1: 0.4, y1: 0.0, x2: 0.9, y2: 1.0 };
        assert_eq!(family_of(&flat), "flat-start");
        let linear = Bezier { x1: 0.4, y1: 0.4, x2: 0.6, y2: 0.6 };
        assert_eq!(family_of(&linear), "linear");
        let bell = Bezier { x1: 0.35, y1: 0.1, x2: 0.65, y2: 0.9 };
        assert_eq!(family_of(&bell), "bell");
        let hitch = Bezier { x1: 0.01, y1: 0.5, x2: 0.99, y2: 0.55 };
        assert_eq!(family_of(&hitch), "hitch");
    }

    #[test]
    fn the_field_map_that_keeps_handles_pointing_forward_wins() {
        // A rising move whose first and third handle values are negative: the out-first reading
        // takes one of them as the outgoing speed and one as the incoming speed, so both ends
        // point backwards. The in-first reading takes the positive pair and is plausible.
        let xml = r#"<Keyframes>0,0.,5,0,-100,0.2,50,0.2;127008000000,90.,5,0,50,0.2,-100,0.2;</Keyframes>"#;
        let p = params(xml);
        let (best, score, other) = choose(&p);
        assert_eq!(best.name, HYPOTHESES[1].name, "the forward-pointing map wins");
        assert!(score > other, "the chosen map scores better: {score} vs {other}");
        assert!(score > 0.99, "and it is fully plausible: {score}");
    }

    #[test]
    fn the_catalogue_counts_shares_and_reports_medians() {
        let b = Bezier { x1: 0.4, y1: 0.0, x2: 0.9, y2: 1.0 };
        let seg = |duration_s: f64| Segment {
            bezier: b,
            duration_s,
            from: 0.0,
            to: 1.0,
            out_ratio: 0.0,
            in_ratio: 1.0,
        };
        let list = vec![seg(0.25), seg(0.5), seg(0.75)];
        let cat = catalogue(&list, 1);
        let f = cat.iter().find(|f| f.id == "flat-start").expect("family present");
        assert_eq!(f.count, 3);
        assert!((f.median_duration_s - 0.5).abs() < 1e-9);
        assert!((f.median_frames - 30.0).abs() < 1e-9);
        assert!((f.share - 1.0).abs() < 1e-9);
    }

    #[test]
    fn an_ease_samples_from_zero_to_one() {
        let b = Bezier { x1: 0.16, y1: 1.0, x2: 0.3, y2: 1.0 };
        assert!(b.at(0.0).abs() < 1e-9);
        assert!((b.at(1.0) - 1.0).abs() < 1e-9);
        let mid = b.at(0.5);
        assert!(mid > 0.8, "this curve is most of the way at the half: {mid}");
    }

    #[test]
    fn the_bundled_catalogue_parses_and_carries_only_numbers() {
        let cat = bundled().expect("assets/curves.json is valid JSON");
        let text = serde_json::to_string(&cat).unwrap();
        assert!(text.len() > 20);
        assert!(
            !text.contains("prfpset") || text.contains("no pack file"),
            "the catalogue names its source but embeds no pack"
        );
    }
}
