//! The analysis core. Frames go in one at a time, in time order. Nothing here touches a
//! file or a decoder, so the core is tested on synthetic frames.
//!
//! Each frame is reduced to a 160x90 thumbnail. Consecutive thumbnails give one pair:
//! a luma histogram distance (cuts), the share of pixels that changed (a cut must change
//! most of the frame), a 16x9 map of changed tiles (localized or whole-frame change) and
//! the mean absolute luma difference (motion energy). Finish labels every transition and
//! turns the labels into a ladder of runs. A hard cut is a zero-length run of its own.

use crate::color::{self, Palette};
use crate::motion::{self, Motion};
use crate::RefError;
use kinema_media::Image;
use serde_json::{json, Value};

pub const TW: usize = 160;
pub const TH: usize = 90;
pub const GX: usize = 16;
pub const GY: usize = 9;
const TILE_W: usize = TW / GX;
const TILE_H: usize = TH / GY;
const TILES: usize = GX * GY;

/// |dY| that counts a pixel as changed (0..255).
const PIXEL_CHANGED: i32 = 40;
/// Mean |dY| over a 10x10 tile that counts the tile as changed (0..255).
const TILE_CHANGED: f64 = 6.0;
/// A hard cut must change at least this share of pixels.
const CUT_CHANGED: f64 = 0.30;
/// A cut must also hold over a window: the frames this many seconds before and after the
/// candidate must differ the way two shots do. A flash that returns to the same background
/// (a dip, an object-level transition) is not a cut.
const CUT_WINDOW_S: f64 = 0.5;
/// Across that window at least this many of the 144 tiles must change (half of them):
/// a real cut replaces the frame, an object entering a stable background does not.
const CUT_WINDOW_TILES: usize = 72;
/// At least 60% of tiles changed means the whole frame changed.
const GLOBAL_TILES: usize = 86;
/// Fewer changed tiles than this is not a localized change.
const LOCAL_MIN_TILES: usize = 2;
/// Content displacement per frame pair, in thumbnail pixels, that counts as camera motion.
const CAMERA_MIN_PX: f64 = 0.5;
const CAMERA_MIN_ZOOM: f64 = 0.002;
const CAMERA_MAX_RESIDUAL: f64 = 1.0;
/// Mean luma change per frame pair (0..1) that makes a whole-frame change a fade.
const FADE_MIN_DELTA: f64 = 0.01;
const PALETTE_FRAMES: usize = 8;
const PALETTE_STEP: usize = 2;

/// Analysis settings. Defaults are measured on the 3-minute tutorial reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Frames per second of the frames pushed in (the sample rate, not the video's rate).
    pub fps: f64,
    /// Stillness up to this long, between two localized changes, stays inside the insert.
    pub hold_tolerance_s: f64,
    /// Runs shorter than this merge into a neighbour.
    pub min_segment_s: f64,
    /// Lowest histogram distance that may count as a cut.
    pub cut_floor: f64,
    /// Robust sigmas (MAD based) above the median histogram distance that count as a cut.
    pub cut_sigmas: f64,
    /// Colours per segment.
    pub palette_k: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            fps: 4.0,
            hold_tolerance_s: 4.0,
            min_segment_s: 0.5,
            cut_floor: 0.15,
            cut_sigmas: 8.0,
            palette_k: 5,
        }
    }
}

/// What a transition or a stretch of transitions is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Still,
    Local,
    Camera,
    Fade,
    Motion,
    Cut,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Still => "static",
            Kind::Local => "graphic-insert",
            Kind::Camera => "camera-motion",
            Kind::Fade => "fade",
            Kind::Motion => "motion",
            Kind::Cut => "cut",
        }
    }
}

/// Camera motion for a camera-motion segment: medians over its frames, in thumbnail units.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// Content displacement per second, thumbnail pixels (160 px wide).
    pub dx_px_s: f64,
    pub dy_px_s: f64,
    /// Direction the content moves: `left`, `right`, `up`, `down` or `none`.
    pub direction: &'static str,
    /// Displacement as a fraction of frame width per second.
    pub frac_per_s: f64,
    /// `expand` (camera pushes in), `contract` or `none`.
    pub zoom: &'static str,
    pub zoom_per_s: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub kind: Kind,
    pub start_frame: usize,
    pub end_frame: usize,
    pub start_s: f64,
    pub end_s: f64,
    pub energy_mean: f64,
    /// Motion energy per frame, 0..1: mean absolute luma change against the previous frame.
    pub energy_curve: Vec<f64>,
    /// Mean number of connected changed regions per frame (graphic inserts only).
    pub regions_mean: Option<f64>,
    pub camera: Option<Camera>,
    pub palette: Option<Palette>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub frame: usize,
    pub t: f64,
    pub hist: f64,
    pub changed: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub opts: Options,
    pub frames: usize,
    pub duration_s: f64,
    /// The adaptive histogram threshold that was used, after clamping.
    pub cut_threshold: f64,
    pub cuts: Vec<Cut>,
    /// The shot ladder: every run in time order, cut rows included.
    pub segments: Vec<Segment>,
    /// Connected changed-tile regions in each frame's transition (0 when still). Feeds the
    /// motion gate's moving-layer proxy.
    pub regions_per_frame: Vec<usize>,
}

/// One frame reduced to a thumbnail. Keeps colour for palettes and a luma histogram.
struct Thumb {
    rgb: Vec<u8>,
    hist: [f64; 64],
    /// Mean luma, 0..1.
    mean: f64,
}

/// Features of the transition into a frame.
#[derive(Clone, Copy)]
struct Pair {
    hist: f64,
    changed: f64,
    energy: f64,
    changed_tiles: usize,
    regions: usize,
}

impl Pair {
    fn zero() -> Self {
        Pair {
            hist: 0.0,
            changed: 0.0,
            energy: 0.0,
            changed_tiles: 0,
            regions: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Run {
    kind: Kind,
    start: usize,
    end: usize,
}

impl Run {
    fn len(&self) -> usize {
        self.end - self.start
    }
}

/// Streaming analyzer: `push` frames in order, then `finish`.
pub struct Analyzer {
    opts: Options,
    thumbs: Vec<Thumb>,
    /// `pairs[f]` describes the transition into frame `f`. `pairs[0]` is a placeholder.
    pairs: Vec<Pair>,
}

impl Analyzer {
    pub fn new(opts: Options) -> Self {
        Analyzer {
            opts,
            thumbs: Vec::new(),
            pairs: Vec::new(),
        }
    }

    pub fn push(&mut self, img: &Image) -> Result<(), RefError> {
        let t = thumbnail(img)?;
        let pair = match self.thumbs.last() {
            Some(prev) => pair(prev, &t),
            None => Pair::zero(),
        };
        self.pairs.push(pair);
        self.thumbs.push(t);
        Ok(())
    }

    pub fn finish(self) -> Analysis {
        let opts = self.opts;
        let fps = opts.fps;
        let n = self.thumbs.len();
        if n == 0 {
            return Analysis {
                opts,
                frames: 0,
                duration_s: 0.0,
                cut_threshold: 0.0,
                cuts: Vec::new(),
                segments: Vec::new(),
                regions_per_frame: Vec::new(),
            };
        }

        // Adaptive cut threshold: the median histogram distance plus a robust spread.
        let hists: Vec<f64> = self.pairs[1..].iter().map(|p| p.hist).collect();
        let (median, mad) = median_and_mad(&hists);
        let cut_threshold = (median + opts.cut_sigmas * 1.4826 * mad)
            .max(opts.cut_floor)
            .min(0.8);

        // Candidate cuts. Two adjacent candidates collapse to the stronger one.
        let window = frames_for(CUT_WINDOW_S, fps).max(1);
        let mut is_cut = vec![false; n];
        for j in 1..n {
            let p = self.pairs[j];
            if p.hist < cut_threshold || p.changed < CUT_CHANGED {
                continue;
            }
            if !self.holds_across(j, window, cut_threshold) {
                continue;
            }
            if is_cut[j - 1] {
                if p.hist > self.pairs[j - 1].hist {
                    is_cut[j - 1] = false;
                    is_cut[j] = true;
                }
            } else {
                is_cut[j] = true;
            }
        }

        // Label every transition.
        let mut kinds = vec![Kind::Still; n];
        let mut motions: Vec<Option<Motion>> = vec![None; n];
        for j in 1..n {
            if is_cut[j] {
                kinds[j] = Kind::Cut;
                continue;
            }
            let p = self.pairs[j];
            kinds[j] = if p.changed_tiles == 0 {
                Kind::Still
            } else if p.changed_tiles >= GLOBAL_TILES {
                let m = motion::estimate(
                    &luma(&self.thumbs[j - 1].rgb),
                    &luma(&self.thumbs[j].rgb),
                    TW,
                    TH,
                );
                let moving = m.residual <= CAMERA_MAX_RESIDUAL
                    && (m.dx.hypot(m.dy) >= CAMERA_MIN_PX || m.zoom.abs() >= CAMERA_MIN_ZOOM);
                let delta = (self.thumbs[j].mean - self.thumbs[j - 1].mean).abs();
                motions[j] = Some(m);
                if moving {
                    Kind::Camera
                } else if delta >= FADE_MIN_DELTA {
                    Kind::Fade
                } else {
                    Kind::Motion
                }
            } else if p.changed_tiles >= LOCAL_MIN_TILES {
                Kind::Local
            } else {
                Kind::Still
            };
        }
        kinds[0] = if n > 1 && kinds[1] != Kind::Cut {
            kinds[1]
        } else {
            Kind::Still
        };

        // Runs over frames. A cut frame opens a zero-length cut row, then the shot it starts.
        let mut runs: Vec<Run> = Vec::new();
        for f in 0..n {
            let k = match kinds[f] {
                Kind::Cut => {
                    runs.push(Run {
                        kind: Kind::Cut,
                        start: f,
                        end: f,
                    });
                    kinds.get(f + 1).copied().unwrap_or(Kind::Still)
                }
                other => other,
            };
            match runs.last_mut() {
                Some(r) if r.kind == k && r.end == f => r.end = f + 1,
                _ => runs.push(Run {
                    kind: k,
                    start: f,
                    end: f + 1,
                }),
            }
        }

        // Graphic inserts hold still between their own pieces.
        let hold = frames_for(opts.hold_tolerance_s, fps);
        for i in 1..runs.len().saturating_sub(1) {
            if runs[i].kind == Kind::Still
                && runs[i].len() <= hold
                && runs[i - 1].kind == Kind::Local
                && runs[i + 1].kind == Kind::Local
            {
                runs[i].kind = Kind::Local;
            }
        }
        merge_short(&mut runs, frames_for(opts.min_segment_s, fps).max(1));
        join_equal(&mut runs);

        let mut cuts = Vec::new();
        let mut segments = Vec::with_capacity(runs.len());
        for r in &runs {
            let start_s = r.start as f64 / fps;
            if r.kind == Kind::Cut {
                let p = self.pairs[r.start];
                cuts.push(Cut {
                    frame: r.start,
                    t: start_s,
                    hist: p.hist,
                    changed: p.changed,
                });
                segments.push(Segment {
                    kind: Kind::Cut,
                    start_frame: r.start,
                    end_frame: r.start,
                    start_s,
                    end_s: start_s,
                    energy_mean: 0.0,
                    energy_curve: Vec::new(),
                    regions_mean: None,
                    camera: None,
                    palette: None,
                });
                continue;
            }
            let curve: Vec<f64> = (r.start..r.end).map(|f| self.pair_at(f).energy).collect();
            // Only frames with a changed region count; holds have none by definition.
            let regions: Vec<f64> = (r.start..r.end)
                .map(|f| self.pair_at(f).regions as f64)
                .filter(|&n| n > 0.0)
                .collect();
            let camera_motions: Vec<Motion> = (r.start..r.end).filter_map(|f| motions[f]).collect();
            segments.push(Segment {
                kind: r.kind,
                start_frame: r.start,
                end_frame: r.end,
                start_s,
                end_s: r.end as f64 / fps,
                energy_mean: mean(&curve),
                energy_curve: curve,
                regions_mean: (r.kind == Kind::Local).then(|| mean(&regions)),
                camera: if r.kind == Kind::Camera {
                    camera_stats(&camera_motions, fps)
                } else {
                    None
                },
                palette: Some(self.palette_for(r.start, r.end, opts.palette_k)),
            });
        }

        let regions_per_frame: Vec<usize> = (0..n).map(|f| self.pair_at(f).regions).collect();
        Analysis {
            opts,
            frames: n,
            duration_s: n as f64 / fps,
            cut_threshold,
            cuts,
            segments,
            regions_per_frame,
        }
    }

    /// True when the frames `window` before and after `j` differ the way two shots do:
    /// histogram distance over the threshold, a share of changed pixels over the cut
    /// minimum and a changed area covering half the tiles.
    fn holds_across(&self, j: usize, window: usize, threshold: f64) -> bool {
        let n = self.thumbs.len();
        let a = j.saturating_sub(window);
        let b = (j + window).min(n - 1).max(j);
        let p = pair(&self.thumbs[a], &self.thumbs[b]);
        p.hist >= threshold && p.changed >= CUT_CHANGED && p.changed_tiles >= CUT_WINDOW_TILES
    }

    /// Frame 0 has no transition of its own, so it reports the first one.
    fn pair_at(&self, f: usize) -> Pair {
        if f == 0 && self.pairs.len() > 1 {
            self.pairs[1]
        } else {
            self.pairs[f]
        }
    }

    fn palette_for(&self, start: usize, end: usize, k: usize) -> Palette {
        let len = end - start;
        let picks = len.clamp(1, PALETTE_FRAMES);
        let mut pixels = Vec::new();
        let mut border = Vec::new();
        for i in 0..picks {
            let f = start + i * len / picks;
            let rgb = &self.thumbs[f].rgb;
            for y in 0..TH {
                for x in 0..TW {
                    let o = (y * TW + x) * 3;
                    let px = [rgb[o], rgb[o + 1], rgb[o + 2]];
                    if y == 0 || y == TH - 1 || x == 0 || x == TW - 1 {
                        border.push(px);
                    } else if y % PALETTE_STEP == 0 && x % PALETTE_STEP == 0 {
                        pixels.push(px);
                    }
                }
            }
        }
        color::palette(&pixels, &border, k)
    }
}

/// The 160x90 RGB thumbnail of one frame, for contact sheets.
pub fn thumb_rgb(img: &Image) -> Result<Vec<u8>, RefError> {
    Ok(thumbnail(img)?.rgb)
}

/// Analyze a slice of frames at `opts.fps`. Convenience over [`Analyzer`].
pub fn analyze(frames: &[Image], opts: Options) -> Result<Analysis, RefError> {
    let mut a = Analyzer::new(opts);
    for f in frames {
        a.push(f)?;
    }
    Ok(a.finish())
}

fn thumbnail(img: &Image) -> Result<Thumb, RefError> {
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 || img.rgba.len() != w * h * 4 {
        return Err(RefError::new(
            "ref-bad-frame",
            format!("frame is {w}x{h} but holds {} bytes", img.rgba.len()),
            "frames are straight RGBA8: width * height * 4 bytes",
        ));
    }
    let mut rgb = vec![0u8; TW * TH * 3];
    for ty in 0..TH {
        let (y0, y1) = span(ty, TH, h);
        for tx in 0..TW {
            let (x0, x1) = span(tx, TW, w);
            let mut acc = [0u64; 3];
            let mut n = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) * 4;
                    acc[0] += img.rgba[i] as u64;
                    acc[1] += img.rgba[i + 1] as u64;
                    acc[2] += img.rgba[i + 2] as u64;
                    n += 1;
                }
            }
            let o = (ty * TW + tx) * 3;
            for c in 0..3 {
                rgb[o + c] = (acc[c] / n) as u8;
            }
        }
    }
    let l = luma(&rgb);
    let mut hist = [0.0f64; 64];
    for &v in &l {
        hist[(v as usize) >> 2] += 1.0;
    }
    let count = l.len() as f64;
    for v in hist.iter_mut() {
        *v /= count;
    }
    let mean = l.iter().map(|&v| v as f64).sum::<f64>() / (count * 255.0);
    Ok(Thumb { rgb, hist, mean })
}

/// The source pixel range that thumbnail cell `i` of `out` covers in a `src` axis.
fn span(i: usize, out: usize, src: usize) -> (usize, usize) {
    let a = (i * src / out).min(src - 1);
    let b = (((i + 1) * src) / out).max(a + 1).min(src);
    (a, b)
}

/// Rec.709-like integer luma from RGB bytes.
fn luma(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|p| ((54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32) >> 8) as u8)
        .collect()
}

fn pair(a: &Thumb, b: &Thumb) -> Pair {
    let la = luma(&a.rgb);
    let lb = luma(&b.rgb);
    let hist = 0.5
        * a.hist
            .iter()
            .zip(b.hist.iter())
            .map(|(p, q)| (p - q).abs())
            .sum::<f64>();
    let mut changed_px = 0usize;
    let mut total = 0u64;
    let mut tile_sum = [0u32; TILES];
    for y in 0..TH {
        for x in 0..TW {
            let i = y * TW + x;
            let d = (la[i] as i32 - lb[i] as i32).abs();
            if d > PIXEL_CHANGED {
                changed_px += 1;
            }
            total += d as u64;
            tile_sum[(y / TILE_H) * GX + x / TILE_W] += d as u32;
        }
    }
    let per_tile = (TILE_W * TILE_H) as f64;
    let mut tiles = [false; TILES];
    for t in 0..TILES {
        tiles[t] = tile_sum[t] as f64 / per_tile >= TILE_CHANGED;
    }
    Pair {
        hist,
        changed: changed_px as f64 / (TW * TH) as f64,
        energy: total as f64 / ((TW * TH) as f64 * 255.0),
        changed_tiles: tiles.iter().filter(|t| **t).count(),
        regions: regions(&tiles),
    }
}

/// Connected components of changed tiles, 4-neighbourhood.
fn regions(tiles: &[bool; TILES]) -> usize {
    let mut seen = [false; TILES];
    let mut count = 0;
    for start in 0..TILES {
        if !tiles[start] || seen[start] {
            continue;
        }
        count += 1;
        seen[start] = true;
        let mut stack = vec![start];
        while let Some(t) = stack.pop() {
            let (x, y) = (t % GX, t / GX);
            let mut nbrs = Vec::with_capacity(4);
            if x > 0 {
                nbrs.push(t - 1);
            }
            if x + 1 < GX {
                nbrs.push(t + 1);
            }
            if y > 0 {
                nbrs.push(t - GX);
            }
            if y + 1 < GY {
                nbrs.push(t + GX);
            }
            for nb in nbrs {
                if tiles[nb] && !seen[nb] {
                    seen[nb] = true;
                    stack.push(nb);
                }
            }
        }
    }
    count
}

/// Short runs fold into the previous run in the same span, else the next one. Cut rows
/// are never merged, so a short shot between two cuts survives.
fn merge_short(runs: &mut Vec<Run>, min: usize) {
    loop {
        let mut changed = false;
        let mut i = 0;
        while i < runs.len() {
            if runs[i].kind != Kind::Cut && runs[i].len() < min {
                let prev_ok = i > 0 && runs[i - 1].kind != Kind::Cut;
                let next_ok = i + 1 < runs.len() && runs[i + 1].kind != Kind::Cut;
                if prev_ok {
                    runs[i - 1].end = runs[i].end;
                    runs.remove(i);
                    changed = true;
                    continue;
                }
                if next_ok {
                    runs[i + 1].start = runs[i].start;
                    runs.remove(i);
                    changed = true;
                    continue;
                }
            }
            i += 1;
        }
        if !changed {
            break;
        }
    }
}

/// Join contiguous runs of the same kind.
fn join_equal(runs: &mut Vec<Run>) {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for r in runs.drain(..) {
        match out.last_mut() {
            Some(p) if p.kind == r.kind && r.kind != Kind::Cut && p.end == r.start => p.end = r.end,
            _ => out.push(r),
        }
    }
    *runs = out;
}

fn camera_stats(ms: &[Motion], fps: f64) -> Option<Camera> {
    if ms.is_empty() {
        return None;
    }
    let dx = median_of(ms.iter().map(|m| m.dx).collect());
    let dy = median_of(ms.iter().map(|m| m.dy).collect());
    let zoom = median_of(ms.iter().map(|m| m.zoom).collect());
    let direction = if dx.hypot(dy) < CAMERA_MIN_PX {
        "none"
    } else if dx.abs() >= dy.abs() {
        if dx > 0.0 {
            "right"
        } else {
            "left"
        }
    } else if dy > 0.0 {
        "down"
    } else {
        "up"
    };
    let zoom_label = if zoom > CAMERA_MIN_ZOOM {
        "expand"
    } else if zoom < -CAMERA_MIN_ZOOM {
        "contract"
    } else {
        "none"
    };
    Some(Camera {
        dx_px_s: dx * fps,
        dy_px_s: dy * fps,
        direction,
        frac_per_s: dx.hypot(dy) * fps / TW as f64,
        zoom: zoom_label,
        zoom_per_s: zoom * fps,
    })
}

fn frames_for(seconds: f64, fps: f64) -> usize {
    (seconds * fps).round().max(0.0) as usize
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().sum::<f64>() / xs.len() as f64
    }
}

fn median_of(mut xs: Vec<f64>) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.sort_by(f64::total_cmp);
    let m = xs.len() / 2;
    if xs.len() % 2 == 1 {
        xs[m]
    } else {
        (xs[m - 1] + xs[m]) / 2.0
    }
}

fn median_and_mad(xs: &[f64]) -> (f64, f64) {
    if xs.is_empty() {
        return (0.0, 0.0);
    }
    let med = median_of(xs.to_vec());
    let mad = median_of(xs.iter().map(|x| (x - med).abs()).collect());
    (med, mad)
}

/// Round to six places, so JSON stays stable across platforms.
fn r(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

impl Analysis {
    /// The measured part of `reference.json`: cuts and the shot ladder.
    pub fn to_json(&self) -> Value {
        json!({
            "frames": self.frames,
            "duration_s": r(self.duration_s),
            "cut_threshold": r(self.cut_threshold),
            "cuts": self.cuts.iter().map(|c| json!({
                "frame": c.frame,
                "t": r(c.t),
                "hist": r(c.hist),
                "changed": r(c.changed),
            })).collect::<Vec<_>>(),
            "segments": self.segments.iter().map(segment_json).collect::<Vec<_>>(),
        })
    }
}

fn segment_json(s: &Segment) -> Value {
    json!({
        "type": s.kind.name(),
        "start_frame": s.start_frame,
        "end_frame": s.end_frame,
        "start_s": r(s.start_s),
        "end_s": r(s.end_s),
        "duration_s": r(s.end_s - s.start_s),
        "energy": r(s.energy_mean),
        "energy_curve": s.energy_curve.iter().map(|v| r(*v)).collect::<Vec<_>>(),
        "regions": s.regions_mean.map(r),
        "camera": s.camera.as_ref().map(|c| json!({
            "dx_px_s": r(c.dx_px_s),
            "dy_px_s": r(c.dy_px_s),
            "direction": c.direction,
            "frac_per_s": r(c.frac_per_s),
            "zoom": c.zoom,
            "zoom_per_s": r(c.zoom_per_s),
        })),
        "palette": s.palette.as_ref().map(|p| json!({
            "colors": p.colors.iter().map(|(c, share)| json!({
                "hex": c.to_hex(),
                "share": r(*share),
            })).collect::<Vec<_>>(),
            "background": p.background,
            "accent": p.accent.map(|c| c.to_hex()),
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{fade_frame, paint, solid, texture};

    const WHITE: [u8; 3] = [255, 255, 255];

    fn opts() -> Options {
        Options {
            fps: 10.0,
            ..Options::default()
        }
    }

    fn run(frames: &[Image]) -> Analysis {
        analyze(frames, opts()).expect("synthetic frames are valid")
    }

    fn kinds(a: &Analysis) -> Vec<&'static str> {
        a.segments.iter().map(|s| s.kind.name()).collect()
    }

    /// Non-cut segments tile the timeline exactly, with no gap and no overlap.
    fn assert_partition(a: &Analysis) {
        let mut at = 0;
        for s in a.segments.iter().filter(|s| s.kind != Kind::Cut) {
            assert_eq!(s.start_frame, at, "gap or overlap before frame {at}");
            at = s.end_frame;
        }
        assert_eq!(at, a.frames, "segments stop short of the last frame");
    }

    #[test]
    fn a_hard_cut_is_one_cut_between_two_static_shots() {
        let mut frames = vec![solid(160, 90, [40, 40, 40]); 30];
        frames.extend(vec![solid(160, 90, [230, 230, 230]); 30]);
        let a = run(&frames);
        assert_eq!(a.cuts.len(), 1, "{:?}", a.cuts);
        assert_eq!(a.cuts[0].frame, 30);
        assert!((a.cuts[0].t - 3.0).abs() < 1e-9);
        assert_eq!(kinds(&a), vec!["static", "cut", "static"]);
        assert_partition(&a);
        assert!(
            (a.cut_threshold - 0.15).abs() < 1e-9,
            "quiet footage keeps the floor"
        );
        let first = a.segments[0].palette.as_ref().expect("palette");
        assert_eq!(first.background, "black");
    }

    #[test]
    fn a_white_field_graphic_insert_is_not_a_cut() {
        // The object enters from the left, holds, then leaves. No frame changes as a whole,
        // which is the case that fooled scene detection on the reference.
        let mut xs: Vec<i32> = (0..=10).map(|i| -40 + 8 * i).collect();
        xs.extend(std::iter::repeat_n(40, 20));
        xs.extend((1..=10).map(|i| 40 + 12 * i));
        let mut frames: Vec<Image> = xs
            .into_iter()
            .map(|x| {
                let mut f = solid(160, 90, WHITE);
                paint(&mut f, x, 30, 40, 30, [0, 0, 0]);
                f
            })
            .collect();
        frames.extend(vec![solid(160, 90, WHITE); 20]);

        let a = run(&frames);
        assert!(a.cuts.is_empty(), "an insert is not a cut: {:?}", a.cuts);
        assert_partition(&a);
        let insert = a
            .segments
            .iter()
            .find(|s| s.kind == Kind::Local)
            .expect("a graphic-insert segment");
        assert_eq!(insert.start_frame, 0);
        assert!(
            insert.end_frame >= 40,
            "the hold is inside the insert: {insert:?}"
        );
        assert!(insert.regions_mean.unwrap_or(0.0) >= 1.0);
        let palette = insert.palette.as_ref().expect("palette");
        assert_eq!(palette.background, "white");
        assert_eq!(a.segments.last().unwrap().kind, Kind::Still);
    }

    #[test]
    fn a_pan_is_a_camera_move_to_the_right() {
        let frames: Vec<Image> = (0..30).map(|i| texture(160, 90, 2 * i)).collect();
        let a = run(&frames);
        assert!(a.cuts.is_empty(), "{:?}", a.cuts);
        let cam = a
            .segments
            .iter()
            .find(|s| s.kind == Kind::Camera)
            .expect("a camera-motion segment");
        let c = cam.camera.as_ref().expect("camera stats");
        assert_eq!(c.direction, "right");
        assert!(
            (c.dx_px_s - 20.0).abs() < 1e-6,
            "2 px a frame at 10 fps: {c:?}"
        );
        assert_eq!(c.zoom, "none");
        assert_partition(&a);
    }

    #[test]
    fn a_static_hold_is_one_static_shot_with_no_cut() {
        let frames = vec![texture(160, 90, 0); 30];
        let a = run(&frames);
        assert!(a.cuts.is_empty());
        assert_eq!(kinds(&a), vec!["static"]);
        assert!((a.duration_s - 3.0).abs() < 1e-9);
        assert_partition(&a);
    }

    #[test]
    fn a_fade_to_black_is_a_fade_and_not_a_cut() {
        let frames: Vec<Image> = (0..30)
            .map(|i| fade_frame(160, 90, 255 - 8 * i as u8))
            .collect();
        let a = run(&frames);
        assert!(
            a.cuts.is_empty(),
            "a fade must not read as a cut: {:?}",
            a.cuts
        );
        assert!(kinds(&a).contains(&"fade"), "{:?}", kinds(&a));
        assert_partition(&a);
    }

    #[test]
    fn an_object_entering_a_dark_background_is_not_a_cut() {
        // A dark frame, then a light object covering a third of the frame enters and stays.
        // The pixels change enough to be a candidate, but the background holds and the
        // change covers fewer than half the tiles.
        let mut frames: Vec<Image> = vec![solid(160, 90, [16, 16, 16]); 20];
        for _ in 0..30 {
            let mut f = solid(160, 90, [16, 16, 16]);
            paint(&mut f, 20, 25, 120, 40, [255, 255, 255]);
            frames.push(f);
        }
        let a = run(&frames);
        assert!(
            a.cuts.is_empty(),
            "an object on a dark background is not a cut: {:?}",
            a.cuts
        );
        assert_partition(&a);
    }

    #[test]
    fn a_flash_that_returns_to_the_same_background_is_not_a_cut() {
        // Black, a three-frame grey flash over the whole frame, then black again.
        let mut frames = vec![solid(160, 90, [16, 16, 16]); 15];
        frames.extend(vec![solid(160, 90, [128, 128, 128]); 3]);
        frames.extend(vec![solid(160, 90, [16, 16, 16]); 15]);
        let a = run(&frames);
        assert!(
            a.cuts.is_empty(),
            "a dip to the same background is not a cut: {:?}",
            a.cuts
        );
        assert_partition(&a);
    }

    #[test]
    fn a_cut_from_a_textured_frame_to_white_is_still_a_cut() {
        let mut frames = vec![texture(160, 90, 0); 20];
        frames.extend(vec![solid(160, 90, [255, 255, 255]); 20]);
        let a = run(&frames);
        assert_eq!(a.cuts.len(), 1, "{:?}", a.cuts);
        assert_eq!(a.cuts[0].frame, 20);
        assert_partition(&a);
    }

    #[test]
    fn flicker_does_not_cut_and_the_threshold_rises_to_meet_it() {
        // Histogram distance flips every frame, but no pixel moves far: not a cut.
        let frames: Vec<Image> = (0..30)
            .map(|i| fade_frame(160, 90, if i % 2 == 0 { 100 } else { 104 }))
            .collect();
        let a = run(&frames);
        assert!(a.cuts.is_empty());
        assert!(
            a.cut_threshold > 0.15,
            "the threshold adapts to noisy footage: {}",
            a.cut_threshold
        );
        assert_eq!(kinds(&a), vec!["static"]);
    }

    #[test]
    fn empty_input_is_an_empty_ladder() {
        let a = run(&[]);
        assert_eq!(a.frames, 0);
        assert!(a.segments.is_empty());
    }

    #[test]
    fn a_frame_with_the_wrong_byte_count_is_refused() {
        let bad = Image {
            width: 4,
            height: 4,
            rgba: vec![0; 10],
        };
        let err = analyze(&[bad], opts()).unwrap_err();
        assert_eq!(err.code, "ref-bad-frame");
    }
}
