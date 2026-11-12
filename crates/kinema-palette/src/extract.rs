//! Palette extraction: an image or a brand list becomes one accent, one neutral ramp and a
//! proof for every text pair.
//!
//! The whole pipeline is deterministic. Pixels are subsampled by a fixed stride, clustered in
//! OKLab with farthest-point seeding (no randomness), and each cluster centre is gamut-mapped
//! by reducing chroma at constant lightness and hue, never by clamping channels. One accent is
//! chosen. The neutrals come from the existing [`scheme`]. Every text pair is measured, and a
//! failing foreground moves in lightness only, never in hue.

use crate::{
    accent_count, at_lightness, from_oklch, max_chroma, neutral, scheme, Proof, TEXT_TARGET,
    UI_TARGET,
};
use kinema_doc::Rgba;
use serde_json::{json, Value};
use std::fmt;

/// A cluster above this chroma can be an accent. Below it the colour reads as neutral.
pub const ACHROMATIC: f64 = 0.04;
/// A dominant neutral is only worth tinting toward when it carries a visible hue.
const NEUTRAL_TINT: f64 = 0.02;
/// Limited-range luma bounds, BT.709 luma of the encoded 8-bit values.
const LUMA_MIN: f64 = 16.0;
const LUMA_MAX: f64 = 235.0;
const LIGHTNESS_STEP: f64 = 0.0025;
/// Slack that matches the probe tolerance inside `max_chroma`.
const GAMUT_SLACK: f64 = 0.004;
const DOC: &str = "docs/PLAN.md#type--colour";

/// How the extraction behaves. `Default` is the plan's setting: 20k samples, six clusters,
/// dark decided from the image, video-safe luma on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Upper bound on pixels considered, taken by a deterministic stride.
    pub max_samples: usize,
    /// Number of k-means clusters.
    pub clusters: usize,
    /// `None` decides from the mean OKLab lightness (dark below 0.5).
    pub dark: Option<bool>,
    /// Supply the accent explicitly instead of letting the image choose one.
    pub accent: Option<Rgba>,
    /// Keep encoded luma inside limited-range 16-235.
    pub video_safe: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_samples: 20_000,
            clusters: 6,
            dark: None,
            accent: None,
            video_safe: true,
        }
    }
}

/// A failure with a stable code, a human message and a fix hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractError {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

impl ExtractError {
    fn decode(message: impl Into<String>) -> Self {
        ExtractError {
            code: "palette-decode",
            message: message.into(),
            hint: "pass a PNG (gray, gray-alpha, RGB, RGBA or palette; 8 or 16 bit) or RGBA8 pixels of width*height*4 bytes",
        }
    }

    fn empty() -> Self {
        ExtractError {
            code: "palette-empty",
            message: "no opaque pixel survived sampling".into(),
            hint: "every pixel is transparent (alpha < 128) or the colour list is empty; supply visible pixels or brand colours",
        }
    }

    fn unsupported(message: impl Into<String>) -> Self {
        ExtractError {
            code: "palette-unsupported",
            message: message.into(),
            hint: "convert the image to an 8-bit RGB, RGBA, gray or palette PNG and retry",
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "hint": self.hint,
            "fix_op": null,
            "doc": DOC,
        })
    }
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ExtractError {}

/// One k-means cluster after gamut mapping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cluster {
    pub color: Rgba,
    /// Fraction of the sampled pixels in this cluster.
    pub share: f64,
    /// OKLCH chroma after gamut mapping.
    pub chroma: f64,
}

/// A cluster whose chroma was reduced to fit the display gamut.
#[derive(Debug, Clone, PartialEq)]
pub struct GamutMapping {
    pub role: String,
    pub chroma_before: f64,
    pub chroma_after: f64,
}

/// The role colours. Accent fields are `None` when the image is achromatic and no accent was
/// supplied; the neutral ramp is still built.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Roles {
    pub bg: Rgba,
    pub surface: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub accent: Option<Rgba>,
    pub accent_ink: Option<Rgba>,
}

/// The result of an extraction. Every number here is measured, not asserted.
#[derive(Debug, Clone, PartialEq)]
pub struct Extraction {
    pub source: String,
    pub dark: bool,
    pub roles: Roles,
    /// Sorted by population, largest first.
    pub clusters: Vec<Cluster>,
    pub proofs: Vec<Proof>,
    pub gamut_mapped: Vec<GamutMapping>,
    /// What was moved, and why, in plain words.
    pub adjustments: Vec<String>,
    pub warnings: Vec<String>,
    pub accent_count: usize,
}

impl Extraction {
    /// True when every proof passes.
    pub fn clean(&self) -> bool {
        self.proofs.iter().all(|p| p.pass)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "ok": true,
            "source": self.source,
            "dark": self.dark,
            "accent": self.roles.accent.map(|c| c.to_hex()),
            "roles": {
                "bg": self.roles.bg.to_hex(),
                "surface": self.roles.surface.to_hex(),
                "text": self.roles.text.to_hex(),
                "muted": self.roles.muted.to_hex(),
                "accent": self.roles.accent.map(|c| c.to_hex()),
                "accent_ink": self.roles.accent_ink.map(|c| c.to_hex()),
            },
            "clusters": self.clusters.iter().map(|c| json!({
                "hex": c.color.to_hex(),
                "share": round(c.share, 4),
                "chroma": round(c.chroma, 4),
            })).collect::<Vec<_>>(),
            "proofs": self.proofs.iter().map(|p| json!({
                "fg": p.fg,
                "bg": p.bg,
                "ratio": p.ratio,
                "target": p.target,
                "pass": p.pass,
            })).collect::<Vec<_>>(),
            "clean": self.clean(),
            "gamut_mapped": self.gamut_mapped.iter().map(|g| json!({
                "role": g.role,
                "chroma_before": g.chroma_before,
                "chroma_after": g.chroma_after,
            })).collect::<Vec<_>>(),
            "adjustments": self.adjustments,
            "warnings": self.warnings,
            "accent_count": self.accent_count,
        })
    }
}

/// Extract a palette from tightly packed RGBA8 pixels, row by row. Pixels with alpha below 128
/// are ignored.
pub fn from_rgba8(
    pixels: &[u8],
    width: u32,
    height: u32,
    opts: &Options,
) -> Result<Extraction, ExtractError> {
    extract_rgba8(pixels, width, height, opts, "image")
}

/// Extract a palette from PNG bytes. Accepts gray, gray-alpha, RGB, RGBA and palette images at
/// 8 or 16 bits per channel; 16-bit data is reduced to 8 bits.
pub fn from_png(bytes: &[u8], opts: &Options) -> Result<Extraction, ExtractError> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|e| ExtractError::decode(format!("not a readable PNG: {e}")))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| ExtractError::decode(format!("PNG data failed to decode: {e}")))?;
    buf.truncate(info.buffer_size());
    if info.bit_depth != png::BitDepth::Eight {
        return Err(ExtractError::unsupported(format!(
            "PNG bit depth {:?} survived normalisation",
            info.bit_depth
        )));
    }
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => {
            return Err(ExtractError::unsupported(
                "indexed PNG was not expanded to colour",
            ))
        }
    };
    extract_rgba8(&rgba, info.width, info.height, opts, "png")
}

/// Extract a palette from a list of colours, such as a brand's hex values. Each colour counts
/// once. Colours with alpha below 128 are ignored.
pub fn from_colors(colors: &[Rgba], opts: &Options) -> Result<Extraction, ExtractError> {
    let visible: Vec<Rgba> = colors.iter().copied().filter(|c| c.a >= 128).collect();
    let stride = stride_for(visible.len(), opts.max_samples);
    let samples: Vec<Rgba> = visible.into_iter().step_by(stride).collect();
    build(format!("brand {} colours", colors.len()), &samples, opts)
}

fn extract_rgba8(
    pixels: &[u8],
    width: u32,
    height: u32,
    opts: &Options,
    label: &str,
) -> Result<Extraction, ExtractError> {
    let total = (width as usize)
        .checked_mul(height as usize)
        .filter(|&n| n > 0)
        .ok_or_else(|| ExtractError::decode(format!("image size {width}x{height} is empty")))?;
    let expected = total
        .checked_mul(4)
        .ok_or_else(|| ExtractError::decode(format!("image {width}x{height} is too large")))?;
    if pixels.len() != expected {
        return Err(ExtractError::decode(format!(
            "got {} bytes for {width}x{height} RGBA8, expected {expected}",
            pixels.len()
        )));
    }
    let stride = stride_for(total, opts.max_samples);
    let samples: Vec<Rgba> = (0..total)
        .step_by(stride)
        .filter_map(|i| {
            let p = &pixels[i * 4..i * 4 + 4];
            (p[3] >= 128).then(|| Rgba::opaque(p[0], p[1], p[2]))
        })
        .collect();
    build(format!("{label} {width}x{height}"), &samples, opts)
}

fn stride_for(total: usize, max_samples: usize) -> usize {
    total.div_ceil(max_samples.max(1)).max(1)
}

/// The roles, one at a time, so proofs and adjustments can name what moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Bg,
    Surface,
    Text,
    Muted,
    Accent,
    AccentInk,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Bg => "bg",
            Role::Surface => "surface",
            Role::Text => "text",
            Role::Muted => "muted",
            Role::Accent => "accent",
            Role::AccentInk => "accent_ink",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Working {
    bg: Rgba,
    surface: Rgba,
    text: Rgba,
    muted: Rgba,
    accent: Rgba,
    accent_ink: Rgba,
}

impl Working {
    fn get(&self, r: Role) -> Rgba {
        match r {
            Role::Bg => self.bg,
            Role::Surface => self.surface,
            Role::Text => self.text,
            Role::Muted => self.muted,
            Role::Accent => self.accent,
            Role::AccentInk => self.accent_ink,
        }
    }

    fn set(&mut self, r: Role, v: Rgba) {
        match r {
            Role::Bg => self.bg = v,
            Role::Surface => self.surface = v,
            Role::Text => self.text = v,
            Role::Muted => self.muted = v,
            Role::Accent => self.accent = v,
            Role::AccentInk => self.accent_ink = v,
        }
    }
}

fn build(source: String, samples: &[Rgba], opts: &Options) -> Result<Extraction, ExtractError> {
    if samples.is_empty() {
        return Err(ExtractError::empty());
    }
    let mut warnings: Vec<String> = Vec::new();
    let mut adjustments: Vec<String> = Vec::new();

    let points: Vec<[f64; 3]> = samples
        .iter()
        .map(|c| {
            let (l, a, b) = c.oklab();
            [l, a, b]
        })
        .collect();
    let total = points.len() as f64;
    let mean_l = points.iter().map(|p| p[0]).sum::<f64>() / total;
    let dark = opts.dark.unwrap_or(mean_l < 0.5);

    let mut raw = kmeans(&points, opts.clusters.max(1));
    raw.sort_by_key(|e| std::cmp::Reverse(e.1));
    // Each cluster centre is gamut-mapped in OKLCH. The second field is the chroma before
    // mapping, present only when the centre was actually reduced.
    let found: Vec<(Cluster, Option<f64>)> = raw
        .into_iter()
        .map(|(centre, count)| {
            let before = lab_chroma(centre);
            let (color, after, mapped) = gamut_map(centre[0], before, lab_hue(centre));
            let cluster = Cluster {
                color,
                share: count as f64 / total,
                chroma: after,
            };
            (cluster, mapped.then_some(before))
        })
        .collect();

    let chromatic: Vec<usize> = (0..found.len())
        .filter(|&i| found[i].0.chroma > ACHROMATIC)
        .collect();
    let hues = accent_count(
        &chromatic
            .iter()
            .map(|&i| found[i].0.color)
            .collect::<Vec<_>>(),
    );
    let mut accent_idx: Option<usize> = None;
    if opts.accent.is_none() {
        let mut best = f64::NEG_INFINITY;
        for &i in &chromatic {
            let c = found[i].0;
            let score = c.chroma * c.share.sqrt();
            if score > best {
                best = score;
                accent_idx = Some(i);
            }
        }
    }
    let accent_colour = opts.accent.or_else(|| accent_idx.map(|i| found[i].0.color));
    match accent_colour {
        None => warnings.push(
            "image is achromatic: no colour cluster carries chroma above 0.04, so no accent was found. Supply one explicitly; the neutral ramp is still built and proven."
                .into(),
        ),
        Some(_) if opts.accent.is_none() && hues > 1 => warnings.push(format!(
            "image carries {hues} distinct accent hues; one accent was kept and the others were left out of the roles"
        )),
        Some(_) => {}
    }
    let has_accent = accent_colour.is_some();

    // Neutrals come from the repo's own scheme. With an accent, they tint toward the accent
    // hue; a visibly tinted dominant neutral in the image takes over the tint instead.
    let dominant_neutral = found
        .iter()
        .map(|(c, _)| *c)
        .find(|c| c.chroma <= ACHROMATIC);
    let base = match accent_colour {
        Some(a) => scheme(a, dark),
        None => scheme(found[0].0.color, dark),
    };
    let mut w = Working {
        bg: base.bg,
        surface: base.surface,
        text: base.text,
        muted: base.muted,
        accent: base.accent,
        accent_ink: base.accent_ink,
    };
    if let (Some(_), Some(seed)) = (accent_colour, dominant_neutral) {
        if seed.chroma >= NEUTRAL_TINT {
            for role in [Role::Bg, Role::Surface, Role::Text, Role::Muted] {
                let c = w.get(role);
                w.set(role, neutral(seed.color, c.oklab().0, c.oklab_chroma()));
            }
        }
    }
    if let Some(a) = accent_colour {
        if base.accent != a {
            adjustments.push(format!(
                "accent {} lifted to {} for {UI_TARGET:.1}:1 UI contrast on the ground",
                a.to_hex(),
                base.accent.to_hex()
            ));
        }
    }

    let mut checked = vec![Role::Bg, Role::Surface, Role::Text, Role::Muted];
    if has_accent {
        checked.extend([Role::Accent, Role::AccentInk]);
    }
    if opts.video_safe {
        for &role in &checked {
            let old = w.get(role);
            if let Some(new) = broadcast_safe(old) {
                w.set(role, new);
                adjustments.push(format!(
                    "{} {} -> {} to keep luma inside 16-235 (limited range)",
                    role.name(),
                    old.to_hex(),
                    new.to_hex()
                ));
            }
        }
    }

    let mut pairs = vec![
        (Role::Text, Role::Bg, TEXT_TARGET),
        (Role::Text, Role::Surface, TEXT_TARGET),
        (Role::Muted, Role::Bg, TEXT_TARGET),
        (Role::Muted, Role::Surface, TEXT_TARGET),
    ];
    if has_accent {
        pairs.push((Role::Accent, Role::Bg, UI_TARGET));
        pairs.push((Role::AccentInk, Role::Accent, TEXT_TARGET));
    }
    let mut proofs = Vec::with_capacity(pairs.len());
    for (fg, ground, target) in pairs {
        let g = w.get(ground);
        let f = w.get(fg);
        if f.contrast_ratio(g) < target {
            match nudge(f, g, target, opts.video_safe) {
                Some(fixed) => {
                    adjustments.push(format!(
                        "{} {} -> {} to reach {target:.1}:1 on {}",
                        fg.name(),
                        f.to_hex(),
                        fixed.to_hex(),
                        ground.name()
                    ));
                    w.set(fg, fixed);
                }
                None => {
                    // The ink is already at the broadcast ceiling and still short, so the
                    // accent under it has to move. Hue stays; only lightness changes.
                    let moved = if fg == Role::AccentInk {
                        fit_accent_for_ink(w.get(Role::Accent), f, w.get(Role::Bg), opts.video_safe)
                    } else {
                        None
                    };
                    match moved {
                        Some(accent) => {
                            adjustments.push(format!(
                                "accent {} -> {} so accent_ink can reach {target:.1}:1 (lightness only)",
                                w.get(Role::Accent).to_hex(),
                                accent.to_hex()
                            ));
                            w.set(Role::Accent, accent);
                        }
                        None => warnings.push(format!(
                            "{} cannot reach {target:.1}:1 on {} without changing hue",
                            fg.name(),
                            ground.name()
                        )),
                    }
                }
            }
        }
        let ratio = w.get(fg).contrast_ratio(w.get(ground));
        proofs.push(Proof {
            fg: fg.name(),
            bg: ground.name(),
            ratio: round(ratio, 2),
            target,
            pass: ratio >= target,
        });
    }

    let gamut_mapped = found
        .iter()
        .enumerate()
        .filter_map(|(i, (c, before))| {
            before.map(|b| GamutMapping {
                role: if accent_idx == Some(i) {
                    "accent".to_string()
                } else {
                    format!("cluster-{}", i + 1)
                },
                chroma_before: round(b, 4),
                chroma_after: round(c.chroma, 4),
            })
        })
        .collect();

    Ok(Extraction {
        source,
        dark,
        roles: Roles {
            bg: w.bg,
            surface: w.surface,
            text: w.text,
            muted: w.muted,
            accent: has_accent.then_some(w.accent),
            accent_ink: has_accent.then_some(w.accent_ink),
        },
        clusters: found.iter().map(|(c, _)| *c).collect(),
        proofs,
        gamut_mapped,
        adjustments,
        warnings,
        accent_count: usize::from(has_accent),
    })
}

/// Deterministic k-means in OKLab. Seeds are the point nearest the mean, then repeatedly the
/// point farthest from every seed so far. Returns centre and population, largest first is the
/// caller's job; empty clusters are dropped.
fn kmeans(points: &[[f64; 3]], k: usize) -> Vec<([f64; 3], usize)> {
    let n = points.len();
    let k = k.clamp(1, n);
    let mut mean = [0.0f64; 3];
    for p in points {
        for (m, v) in mean.iter_mut().zip(p) {
            *m += v;
        }
    }
    for m in &mut mean {
        *m /= n as f64;
    }

    let mut first = 0;
    let mut first_d = f64::INFINITY;
    for (i, p) in points.iter().enumerate() {
        let d = dist2(p, &mean);
        if d < first_d {
            first_d = d;
            first = i;
        }
    }
    let mut centres = vec![points[first]];
    while centres.len() < k {
        let mut far = 0;
        let mut far_d = -1.0;
        for (i, p) in points.iter().enumerate() {
            let d = centres
                .iter()
                .map(|c| dist2(p, c))
                .fold(f64::INFINITY, f64::min);
            if d > far_d {
                far_d = d;
                far = i;
            }
        }
        centres.push(points[far]);
    }

    let mut assign = vec![usize::MAX; n];
    for _ in 0..20 {
        let mut changed = false;
        for (i, p) in points.iter().enumerate() {
            let best = nearest(p, &centres);
            if assign[i] != best {
                assign[i] = best;
                changed = true;
            }
        }
        let mut sums = vec![[0.0f64; 3]; k];
        let mut counts = vec![0usize; k];
        for (p, &j) in points.iter().zip(&assign) {
            counts[j] += 1;
            for (s, v) in sums[j].iter_mut().zip(p) {
                *s += v;
            }
        }
        for (j, c) in centres.iter_mut().enumerate() {
            if counts[j] > 0 {
                for (x, s) in c.iter_mut().zip(&sums[j]) {
                    *x = s / counts[j] as f64;
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut counts = vec![0usize; k];
    for &j in &assign {
        counts[j] += 1;
    }
    centres
        .into_iter()
        .zip(counts)
        .filter(|(_, c)| *c > 0)
        .collect()
}

fn nearest(p: &[f64; 3], centres: &[[f64; 3]]) -> usize {
    let mut best = 0;
    let mut best_d = f64::INFINITY;
    for (j, c) in centres.iter().enumerate() {
        let d = dist2(p, c);
        if d < best_d {
            best_d = d;
            best = j;
        }
    }
    best
}

fn dist2(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum()
}

fn lab_chroma(c: [f64; 3]) -> f64 {
    (c[1] * c[1] + c[2] * c[2]).sqrt()
}

fn lab_hue(c: [f64; 3]) -> f64 {
    let deg = c[2].atan2(c[1]).to_degrees();
    if deg < 0.0 {
        deg + 360.0
    } else {
        deg
    }
}

/// Bring an out-of-gamut OKLCH colour into sRGB by reducing chroma at constant lightness and
/// hue. Returns the colour, its chroma after mapping, and whether it changed. Channels are not
/// clamped: the chroma is cut to the largest value the gamut holds at that lightness and hue.
fn gamut_map(l: f64, chroma: f64, hue: f64) -> (Rgba, f64, bool) {
    let max = max_chroma(l, hue);
    if chroma <= max + GAMUT_SLACK {
        (from_oklch(l, chroma, hue), chroma, false)
    } else {
        (from_oklch(l, max, hue), max, true)
    }
}

fn luma(c: Rgba) -> f64 {
    0.2126 * f64::from(c.r) + 0.7152 * f64::from(c.g) + 0.0722 * f64::from(c.b)
}

fn in_luma_range(c: Rgba) -> bool {
    (LUMA_MIN..=LUMA_MAX).contains(&luma(c))
}

/// The same hue and chroma at the nearest lightness whose encoded luma is inside 16-235.
fn broadcast_safe(c: Rgba) -> Option<Rgba> {
    if in_luma_range(c) {
        return None;
    }
    let dir = if luma(c) < LUMA_MIN { 1.0 } else { -1.0 };
    let l0 = c.oklab().0;
    (1..=800)
        .map(|i| at_lightness(c, (l0 + dir * LIGHTNESS_STEP * i as f64).clamp(0.0, 1.0)))
        .find(|&cand| in_luma_range(cand))
}

/// Move a foreground in lightness, away from the ground, until it meets the target. Hue and
/// chroma are kept. Returns `None` when no lightness reaches the target.
fn nudge(fg: Rgba, ground: Rgba, target: f64, video_safe: bool) -> Option<Rgba> {
    let dir = if ground.relative_luminance() > 0.18 {
        -1.0
    } else {
        1.0
    };
    let l0 = fg.oklab().0;
    (1..=400)
        .map(|i| at_lightness(fg, (l0 + dir * LIGHTNESS_STEP * i as f64).clamp(0.0, 1.0)))
        .find(|&c| c.contrast_ratio(ground) >= target && (!video_safe || in_luma_range(c)))
}

/// Find the accent lightness at which a fixed ink reaches its target, keeping the accent at the
/// UI target on its ground. The search runs toward whichever side gains contrast for the ink.
fn fit_accent_for_ink(accent: Rgba, ink: Rgba, ground: Rgba, video_safe: bool) -> Option<Rgba> {
    let dir = if ink.relative_luminance() > accent.relative_luminance() {
        -1.0
    } else {
        1.0
    };
    let l0 = accent.oklab().0;
    (1..=400)
        .map(|i| {
            at_lightness(
                accent,
                (l0 + dir * LIGHTNESS_STEP * i as f64).clamp(0.0, 1.0),
            )
        })
        .find(|&a| {
            ink.contrast_ratio(a) >= TEXT_TARGET
                && a.contrast_ratio(ground) >= UI_TARGET
                && (!video_safe || in_luma_range(a))
        })
}

fn round(x: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (x * f).round() / f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_with_patch(w: u32, h: u32, base: [u8; 3], patch: [u8; 3], side: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let c = if x < side && y < side { patch } else { base };
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        out
    }

    fn rainbow(w: u32, h: u32) -> Vec<u8> {
        let hues: [[u8; 3]; 6] = [
            [255, 0, 0],
            [255, 255, 0],
            [0, 255, 0],
            [0, 255, 255],
            [0, 0, 255],
            [255, 0, 255],
        ];
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..h {
            for x in 0..w {
                let c = hues[(x * 6 / w) as usize];
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        out
    }

    fn noise(w: u32, h: u32, seed: u64) -> Vec<u8> {
        let mut s = seed;
        (0..w * h)
            .flat_map(|_| {
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let v = s.to_be_bytes();
                [v[0], v[1], v[2], 255]
            })
            .collect()
    }

    fn encode_png(pixels: &[u8], w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        writer.write_image_data(pixels).expect("png data");
        writer.finish().expect("png finish");
        out
    }

    fn angle_gap(a: f64, b: f64) -> f64 {
        let d = (a - b).abs();
        d.min(360.0 - d)
    }

    fn red_hue() -> f64 {
        Rgba::opaque(255, 0, 0).oklab_hue()
    }

    #[test]
    fn a_small_red_patch_on_grey_is_the_accent() {
        let px = solid_with_patch(64, 64, [128, 128, 128], [255, 0, 0], 8);
        let ex = from_rgba8(&px, 64, 64, &Options::default()).expect("extract");
        let accent = ex.roles.accent.expect("an accent");
        assert!(
            angle_gap(accent.oklab_hue(), red_hue()) < 8.0,
            "accent {} hue {}",
            accent.to_hex(),
            accent.oklab_hue()
        );
        assert_eq!(ex.accent_count, 1);
    }

    #[test]
    fn a_rainbow_keeps_one_accent_and_says_so() {
        let px = rainbow(60, 12);
        let ex = from_rgba8(&px, 60, 12, &Options::default()).expect("extract");
        assert!(ex.roles.accent.is_some());
        assert_eq!(ex.accent_count, 1);
        assert!(
            ex.warnings.iter().any(|w| w.contains("hues")),
            "{:?}",
            ex.warnings
        );
    }

    #[test]
    fn a_flat_grey_has_no_accent_but_its_ramp_proves() {
        let px = solid_with_patch(16, 16, [128, 128, 128], [128, 128, 128], 0);
        for dark in [false, true] {
            let opts = Options {
                dark: Some(dark),
                ..Options::default()
            };
            let ex = from_rgba8(&px, 16, 16, &opts).expect("extract");
            assert!(ex.roles.accent.is_none());
            assert!(ex.roles.accent_ink.is_none());
            assert_eq!(ex.accent_count, 0);
            assert!(
                ex.warnings.iter().any(|w| w.contains("achromatic")),
                "{:?}",
                ex.warnings
            );
            assert_eq!(ex.proofs.len(), 4, "text and muted pairs only");
            assert!(ex.clean(), "{:?}", ex.proofs);
        }
    }

    #[test]
    fn the_same_input_gives_byte_identical_json() {
        let px = noise(40, 40, 7);
        let a = from_rgba8(&px, 40, 40, &Options::default()).expect("extract");
        let b = from_rgba8(&px, 40, 40, &Options::default()).expect("extract");
        assert_eq!(
            serde_json::to_string(&a.to_json()).unwrap(),
            serde_json::to_string(&b.to_json()).unwrap()
        );
    }

    #[test]
    fn dark_and_light_images_both_prove_clean() {
        let dark = solid_with_patch(64, 64, [16, 24, 40], [60, 140, 255], 8);
        let ex = from_rgba8(&dark, 64, 64, &Options::default()).expect("extract");
        assert!(ex.dark, "a dark image should pick a dark scheme");
        assert!(
            ex.clean(),
            "{:?} {:?} {:?}",
            ex.proofs,
            ex.warnings,
            ex.adjustments
        );
        assert!(luma(ex.roles.bg) >= LUMA_MIN, "limited-range floor");

        let light = solid_with_patch(64, 64, [245, 245, 240], [37, 99, 235], 8);
        let ex = from_rgba8(&light, 64, 64, &Options::default()).expect("extract");
        assert!(!ex.dark);
        assert!(ex.clean(), "{:?}", ex.proofs);
        assert!(luma(ex.roles.bg) <= LUMA_MAX, "limited-range ceiling");

        let forced = Options {
            dark: Some(true),
            ..Options::default()
        };
        let ex = from_rgba8(&light, 64, 64, &forced).expect("extract");
        assert!(ex.dark);
        assert!(ex.clean(), "{:?}", ex.proofs);
    }

    #[test]
    fn an_out_of_gamut_colour_loses_chroma_not_hue() {
        let (color, after, mapped) = gamut_map(0.6, 0.4, 150.0);
        assert!(mapped, "0.4 chroma at L 0.6 is outside sRGB");
        assert!(after > 0.05 && after < 0.4, "after {after}");
        assert!((after - max_chroma(0.6, 150.0)).abs() < 1e-9);
        let gap = angle_gap(color.oklab_hue(), 150.0);
        assert!(gap < 3.0, "hue moved {gap} degrees");
    }

    #[test]
    fn garbage_png_is_a_decode_error() {
        let err = from_png(b"definitely not a png", &Options::default()).unwrap_err();
        assert_eq!(err.code, "palette-decode");
        assert_eq!(err.to_json()["code"], "palette-decode");
        assert_eq!(err.to_json()["fix_op"], Value::Null);
    }

    #[test]
    fn a_png_round_trip_matches_the_raw_pixels() {
        let px = solid_with_patch(32, 32, [128, 128, 128], [255, 0, 0], 8);
        let bytes = encode_png(&px, 32, 32);
        let ex = from_png(&bytes, &Options::default()).expect("decode");
        assert!(ex.source.starts_with("png"));
        let accent = ex.roles.accent.expect("an accent");
        assert!(angle_gap(accent.oklab_hue(), red_hue()) < 8.0);
    }

    #[test]
    fn the_most_chromatic_brand_colour_is_the_accent() {
        let colors = [
            Rgba::parse("#808080").unwrap(),
            Rgba::parse("#1e3a8a").unwrap(),
            Rgba::parse("#ff3366").unwrap(),
        ];
        let ex = from_colors(&colors, &Options::default()).expect("extract");
        let accent = ex.roles.accent.expect("an accent");
        let pink = Rgba::parse("#ff3366").unwrap().oklab_hue();
        assert!(
            angle_gap(accent.oklab_hue(), pink) < 5.0,
            "accent {}",
            accent.to_hex()
        );
        assert_eq!(ex.accent_count, 1);
    }

    #[test]
    fn fully_transparent_pixels_are_empty() {
        let px = vec![0u8; 4 * 4 * 4];
        let err = from_rgba8(&px, 4, 4, &Options::default()).unwrap_err();
        assert_eq!(err.code, "palette-empty");
    }

    #[test]
    fn a_wrong_pixel_count_is_a_decode_error() {
        let err = from_rgba8(&[0u8; 10], 4, 4, &Options::default()).unwrap_err();
        assert_eq!(err.code, "palette-decode");
    }

    #[test]
    fn the_json_carries_the_contract_keys() {
        let px = solid_with_patch(8, 8, [128, 128, 128], [255, 0, 0], 2);
        let v = from_rgba8(&px, 8, 8, &Options::default())
            .expect("extract")
            .to_json();
        for key in [
            "ok",
            "source",
            "accent",
            "roles",
            "clusters",
            "proofs",
            "gamut_mapped",
            "adjustments",
            "warnings",
            "accent_count",
        ] {
            assert!(v.get(key).is_some(), "missing {key}");
        }
        assert_eq!(v["ok"], Value::Bool(true));
    }
}
