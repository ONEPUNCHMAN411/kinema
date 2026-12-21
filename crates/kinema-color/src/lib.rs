//! Colour management: what a pixel value means, and how to move it between spaces.
//!
//! Every space is a set of primaries, a white point and a transfer function. Conversions go
//! encoded -> linear -> CIE XYZ (adapted to D65 with Bradford) -> linear -> encoded, in f64, with no
//! clamping, so scene values above 1 and out-of-gamut negatives survive a round trip.
//!
//! The working space is ACEScg. Linear 1.0 is diffuse white. In the HDR spaces diffuse white is
//! 203 cd/m2 (ITU-R BT.2408), and HLG is shown on its 1000 cd/m2 reference display.
//!
//! Constants come from the published specifications: SMPTE ST 2065-1 and ST 2084, ITU-R BT.709,
//! BT.2020 and BT.2100, IEC 61966-2-1, Academy S-2014-004 and S-2016-001, and the white papers of
//! ARRI (LogC3, LogC4), Sony (S-Log3), Panasonic (V-Log), RED (Log3G10), Blackmagic Design (DaVinci
//! Intermediate) and Apple (Apple Log).

pub mod aces2;
pub mod cdl;
pub mod hdr;
pub mod lut;

pub type Rgb = [f64; 3];
pub type Mat3 = [[f64; 3]; 3];

/// Diffuse white in the HDR spaces, cd/m2 (BT.2408).
pub const DIFFUSE_WHITE_NITS: f64 = 203.0;
/// Peak of the HLG reference display, cd/m2.
pub const HLG_PEAK_NITS: f64 = 1000.0;

const D65: [f64; 2] = [0.3127, 0.3290];
const ACES_WHITE: [f64; 2] = [0.32168, 0.33767];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    Linear,
    Srgb,
    /// BT.1886 display gamma 2.4.
    Gamma24,
    /// DCI projector gamma 2.6.
    Gamma26,
    Pq,
    Hlg,
    AcesCct,
    LogC3,
    LogC4,
    SLog3,
    VLog,
    Log3G10,
    DavinciIntermediate,
    AppleLog,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    pub id: &'static str,
    pub about: &'static str,
    primaries: [[f64; 2]; 3],
    white: [f64; 2],
    pub transfer: Transfer,
}

const REC709: [[f64; 2]; 3] = [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]];
const REC2020: [[f64; 2]; 3] = [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]];
const P3: [[f64; 2]; 3] = [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060]];
const AP1: [[f64; 2]; 3] = [[0.713, 0.293], [0.165, 0.830], [0.128, 0.044]];
const AP0: [[f64; 2]; 3] = [[0.7347, 0.2653], [0.0, 1.0], [0.0001, -0.0770]];

macro_rules! space {
    ($id:literal, $p:expr, $w:expr, $t:ident, $about:literal) => {
        Space { id: $id, about: $about, primaries: $p, white: $w, transfer: Transfer::$t }
    };
}

/// Every space Kinema knows, working space first.
pub const SPACES: &[Space] = &[
    space!("acescg", AP1, ACES_WHITE, Linear, "scene-linear working space (AP1)"),
    space!("aces2065-1", AP0, ACES_WHITE, Linear, "ACES interchange (AP0), scene-linear"),
    space!("acescct", AP1, ACES_WHITE, AcesCct, "ACES log space for grading"),
    space!("linear-srgb", REC709, D65, Linear, "scene-linear with sRGB primaries (three.js, most HDRIs)"),
    space!("linear-rec2020", REC2020, D65, Linear, "scene-linear with Rec.2020 primaries"),
    space!("linear-p3", P3, D65, Linear, "scene-linear with P3 primaries, D65"),
    space!("srgb", REC709, D65, Srgb, "computer screens, web images, textures"),
    space!("rec709", REC709, D65, Gamma24, "HD television, gamma 2.4 display"),
    space!("display-p3", P3, D65, Srgb, "Apple and other wide-gamut screens"),
    space!("p3-d65-gamma26", P3, D65, Gamma26, "digital cinema projector, D65 white"),
    space!("rec2020", REC2020, D65, Gamma24, "UHD television, gamma 2.4 display"),
    space!("rec2100-pq", REC2020, D65, Pq, "HDR10 and Dolby Vision masters"),
    space!("p3-pq", P3, D65, Pq, "HDR with P3 primaries"),
    space!("rec2100-hlg", REC2020, D65, Hlg, "broadcast HDR"),
    space!("arri-logc3", [[0.6840, 0.3130], [0.2210, 0.8480], [0.0861, -0.1020]], D65, LogC3, "ARRI Alexa, EI 800"),
    space!("arri-logc4", [[0.7347, 0.2653], [0.1424, 0.8576], [0.0991, -0.0308]], D65, LogC4, "ARRI Alexa 35"),
    space!("sony-slog3", [[0.730, 0.280], [0.140, 0.855], [0.100, -0.050]], D65, SLog3, "Sony S-Log3 / S-Gamut3"),
    space!("sony-slog3-cine", [[0.766, 0.275], [0.225, 0.800], [0.089, -0.087]], D65, SLog3, "Sony S-Log3 / S-Gamut3.Cine"),
    space!("panasonic-vlog", [[0.730, 0.280], [0.165, 0.840], [0.100, -0.030]], D65, VLog, "Panasonic V-Log / V-Gamut"),
    space!("red-log3g10", [[0.780308, 0.304253], [0.121595, 1.493994], [0.095612, -0.084589]], D65, Log3G10, "RED Log3G10 / REDWideGamutRGB"),
    space!("davinci-intermediate", [[0.8000, 0.3130], [0.1682, 0.9877], [0.0790, -0.1155]], D65, DavinciIntermediate, "DaVinci Wide Gamut Intermediate"),
    space!("apple-log", REC2020, D65, AppleLog, "iPhone Apple Log"),
];

pub fn space(id: &str) -> Option<&'static Space> {
    SPACES.iter().find(|s| s.id.eq_ignore_ascii_case(id))
}

pub fn mul(a: &Mat3, b: &Mat3) -> Mat3 {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

pub fn apply(m: &Mat3, v: Rgb) -> Rgb {
    std::array::from_fn(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

pub fn invert(m: &Mat3) -> Mat3 {
    let cof = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let det: f64 = (0..3).map(|c| m[0][c] * cof(0, c)).sum();
    std::array::from_fn(|r| std::array::from_fn(|c| cof(c, r) / det))
}

fn xyz(xy: [f64; 2]) -> Rgb {
    [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]]
}

/// ARRI, Sony and Blackmagic define their camera-to-ACES matrices with CAT02 instead of Bradford.
const CAT02: Mat3 = [[0.7328, 0.4296, -0.1624], [-0.7036, 1.6975, 0.0061], [0.0030, 0.0136, 0.9834]];
const BRADFORD: Mat3 = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];

fn adapt(cone: &Mat3, from: [f64; 2], to: [f64; 2]) -> Mat3 {
    let (a, b) = (apply(cone, xyz(from)), apply(cone, xyz(to)));
    let scale: Mat3 = std::array::from_fn(|r| std::array::from_fn(|c| if r == c { b[r] / a[r] } else { 0.0 }));
    mul(&invert(cone), &mul(&scale, cone))
}


impl Transfer {
    /// Encoded signal to linear light, per channel. HLG also needs its OOTF: see `Space::decode`.
    pub fn to_linear(self, v: f64) -> f64 {
        let odd_pow = |v: f64, g: f64| v.abs().powf(g).copysign(v);
        match self {
            Transfer::Linear => v,
            Transfer::Srgb => {
                let a = v.abs();
                (if a <= 0.04045 { a / 12.92 } else { ((a + 0.055) / 1.055).powf(2.4) }).copysign(v)
            }
            Transfer::Gamma24 => odd_pow(v, 2.4),
            Transfer::Gamma26 => odd_pow(v, 2.6),
            Transfer::Pq => pq_to_nits(v) / DIFFUSE_WHITE_NITS,
            Transfer::Hlg => {
                if v <= 0.5 { v * v.abs() / 3.0 } else { (((v - HLG_C) / HLG_A).exp() + HLG_B) / 12.0 }
            }
            Transfer::AcesCct => {
                if v <= 0.155_251_141_552_511 {
                    (v - 0.072_905_534_195_835_55) / 10.540_237_741_654_5
                } else {
                    (v * 17.52 - 9.72).exp2()
                }
            }
            Transfer::LogC3 => {
                if v > 5.367655 * 0.010591 + 0.092809 {
                    (10f64.powf((v - 0.385537) / 0.247190) - 0.052272) / 5.555556
                } else {
                    (v - 0.092809) / 5.367655
                }
            }
            Transfer::LogC4 => {
                let (a, b, c, s, t) = logc4();
                if v >= 0.0 { ((14.0 * (v - c) / b + 6.0).exp2() - 64.0) / a } else { v * s + t }
            }
            Transfer::SLog3 => {
                if v >= 171.210_294_692_9 / 1023.0 {
                    10f64.powf((v * 1023.0 - 420.0) / 261.5) * 0.19 - 0.01
                } else {
                    (v * 1023.0 - 95.0) * 0.01125 / (171.210_294_692_9 - 95.0)
                }
            }
            Transfer::VLog => {
                if v < 0.181 { (v - 0.125) / 5.6 } else { 10f64.powf((v - 0.598206) / 0.241514) - 0.00873 }
            }
            Transfer::Log3G10 => {
                if v < 0.0 { v / 15.1927 - 0.01 } else { (10f64.powf(v / 0.224282) - 1.0) / 155.975327 - 0.01 }
            }
            Transfer::DavinciIntermediate => {
                if v <= 0.002_624_09 * 10.444_268_55 { v / 10.444_268_55 } else { (v / 0.073_292_48 - 7.0).exp2() - 0.0075 }
            }
            Transfer::AppleLog => {
                let toe = 47.287_112_36 * (0.01f64 + 0.056_410_88).powi(2);
                if v >= toe {
                    ((v - 0.693_369_45) / 0.085_504_79).exp2() - 0.009_640_52
                } else {
                    (v.max(0.0) / 47.287_112_36).sqrt() - 0.056_410_88
                }
            }
        }
    }

    /// Linear light to encoded signal, per channel.
    pub fn from_linear(self, x: f64) -> f64 {
        let odd_pow = |v: f64, g: f64| v.abs().powf(g).copysign(v);
        match self {
            Transfer::Linear => x,
            Transfer::Srgb => {
                let a = x.abs();
                (if a <= 0.0031308 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 }).copysign(x)
            }
            Transfer::Gamma24 => odd_pow(x, 1.0 / 2.4),
            Transfer::Gamma26 => odd_pow(x, 1.0 / 2.6),
            Transfer::Pq => nits_to_pq(x * DIFFUSE_WHITE_NITS),
            Transfer::Hlg => {
                if x <= 1.0 / 12.0 { (3.0 * x.abs()).sqrt().copysign(x) } else { HLG_A * (12.0 * x - HLG_B).ln() + HLG_C }
            }
            Transfer::AcesCct => {
                if x <= 0.0078125 { 10.540_237_741_654_5 * x + 0.072_905_534_195_835_55 } else { (x.log2() + 9.72) / 17.52 }
            }
            Transfer::LogC3 => {
                if x > 0.010591 { 0.247190 * (5.555556 * x + 0.052272).log10() + 0.385537 } else { 5.367655 * x + 0.092809 }
            }
            Transfer::LogC4 => {
                let (a, b, c, s, t) = logc4();
                if x >= t { ((a * x + 64.0).log2() - 6.0) / 14.0 * b + c } else { (x - t) / s }
            }
            Transfer::SLog3 => {
                if x >= 0.01125 {
                    (420.0 + ((x + 0.01) / 0.19).log10() * 261.5) / 1023.0
                } else {
                    (x * (171.210_294_692_9 - 95.0) / 0.01125 + 95.0) / 1023.0
                }
            }
            Transfer::VLog => {
                if x < 0.01 { 5.6 * x + 0.125 } else { 0.241514 * (x + 0.00873).log10() + 0.598206 }
            }
            Transfer::Log3G10 => {
                let y = x + 0.01;
                if y < 0.0 { y * 15.1927 } else { 0.224282 * (y * 155.975327 + 1.0).log10() }
            }
            Transfer::DavinciIntermediate => {
                if x <= 0.002_624_09 { x * 10.444_268_55 } else { ((x + 0.0075).log2() + 7.0) * 0.073_292_48 }
            }
            Transfer::AppleLog => {
                if x >= 0.01 {
                    0.085_504_79 * (x + 0.009_640_52).log2() + 0.693_369_45
                } else {
                    47.287_112_36 * (x + 0.056_410_88).max(0.0).powi(2)
                }
            }
        }
    }
}

const HLG_A: f64 = 0.178_832_77;
const HLG_B: f64 = 0.284_668_92;
const HLG_C: f64 = 0.559_910_73;

fn logc4() -> (f64, f64, f64, f64, f64) {
    let a = ((1u32 << 18) as f64 - 16.0) / 117.45;
    let (b, c) = ((1023.0 - 95.0) / 1023.0, 95.0 / 1023.0);
    let s = 7.0 * std::f64::consts::LN_2 * (7.0_f64 - 14.0 * c / b).exp2() / (a * b);
    let t = ((14.0_f64 * (-c / b) + 6.0).exp2() - 64.0) / a;
    (a, b, c, s, t)
}

const PQ: (f64, f64, f64, f64, f64) =
    (2610.0 / 16384.0, 2523.0 / 4096.0 * 128.0, 3424.0 / 4096.0, 2413.0 / 4096.0 * 32.0, 2392.0 / 4096.0 * 32.0);

/// SMPTE ST 2084 signal to cd/m2.
pub fn pq_to_nits(v: f64) -> f64 {
    let (m1, m2, c1, c2, c3) = PQ;
    let p = v.clamp(0.0, 1.0).powf(1.0 / m2);
    10_000.0 * ((p - c1).max(0.0) / (c2 - c3 * p)).powf(1.0 / m1)
}

/// cd/m2 to SMPTE ST 2084 signal.
pub fn nits_to_pq(nits: f64) -> f64 {
    let (m1, m2, c1, c2, c3) = PQ;
    let y = (nits / 10_000.0).clamp(0.0, 1.0).powf(m1);
    ((c1 + c2 * y) / (1.0 + c3 * y)).powf(m2)
}

impl Space {
    fn uses_cat02(&self) -> bool {
        matches!(self.transfer, Transfer::LogC3 | Transfer::LogC4 | Transfer::SLog3 | Transfer::DavinciIntermediate)
    }

    /// Linear RGB in this space to CIE XYZ, white at Y = 1, adapted to D65.
    pub fn to_xyz(&self) -> Mat3 {
        let m = self.native_xyz();
        if self.white == D65 { m } else { mul(&adapt(&BRADFORD, self.white, D65), &m) }
    }

    fn native_xyz(&self) -> Mat3 {
        let p: [Rgb; 3] = self.primaries.map(|[x, y]| [x, y, 1.0 - x - y]);
        let cols: Mat3 = std::array::from_fn(|r| std::array::from_fn(|c| p[c][r]));
        let s = apply(&invert(&cols), xyz(self.white));
        std::array::from_fn(|r| std::array::from_fn(|c| cols[r][c] * s[c]))
    }

    /// Luminance weights of linear RGB in this space.
    pub fn luma(&self) -> Rgb {
        self.to_xyz()[1]
    }

    /// Encoded values to linear.
    pub fn decode(&self, v: Rgb) -> Rgb {
        let e = v.map(|c| self.transfer.to_linear(c));
        if self.transfer != Transfer::Hlg {
            return e;
        }
        // BT.2100 OOTF at 1000 cd/m2: system gamma 1.2 on luminance.
        let y = dot(self.luma(), e).max(0.0);
        let g = if y > 0.0 { y.powf(0.2) } else { 0.0 };
        e.map(|c| c * g * HLG_PEAK_NITS / DIFFUSE_WHITE_NITS)
    }

    /// Linear values to encoded.
    pub fn encode(&self, x: Rgb) -> Rgb {
        if self.transfer != Transfer::Hlg {
            return x.map(|c| self.transfer.from_linear(c));
        }
        let d = x.map(|c| c * DIFFUSE_WHITE_NITS / HLG_PEAK_NITS);
        let y = dot(self.luma(), d).max(0.0);
        let g = if y > 0.0 { y.powf(-0.2 / 1.2) } else { 0.0 };
        d.map(|c| self.transfer.from_linear(c * g))
    }
}

pub fn dot(a: Rgb, b: Rgb) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A prepared conversion between two spaces.
#[derive(Debug, Clone, Copy)]
pub struct Convert {
    from: &'static Space,
    to: &'static Space,
    m: Mat3,
}

impl Convert {
    pub fn new(from: &'static Space, to: &'static Space) -> Self {
        let m = if (from.primaries, from.white) == (to.primaries, to.white) {
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        } else {
            let cone = if from.uses_cat02() || to.uses_cat02() { &CAT02 } else { &BRADFORD };
            let xyz = mul(&adapt(cone, from.white, to.white), &from.native_xyz());
            mul(&invert(&to.native_xyz()), &xyz)
        };
        Convert { from, to, m }
    }
    pub fn matrix(&self) -> &Mat3 {
        &self.m
    }
    pub fn rgb(&self, v: Rgb) -> Rgb {
        self.to.encode(apply(&self.m, self.from.decode(v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, eps: f64) {
        assert!((a - b).abs() < eps, "{a} is not {b}");
    }

    #[test]
    fn every_space_round_trips_through_the_working_space() {
        let work = space("acescg").unwrap();
        for s in SPACES {
            let (there, back) = (Convert::new(work, s), Convert::new(s, work));
            for v in [[0.18; 3], [0.002, 0.5, 0.03], [0.9, 0.7, 0.8], [0.0; 3], [2.5, 1.2, 1.9]] {
                // PQ has no code for negative light, so out-of-gamut colours cannot survive it.
                if s.transfer == Transfer::Pq && apply(there.matrix(), v).iter().any(|&c| c < 0.0) {
                    continue;
                }
                let r = back.rgb(there.rgb(v));
                (0..3).for_each(|i| assert!((r[i] - v[i]).abs() < 2e-5, "{}: {v:?} -> {r:?}", s.id));
            }
        }
    }

    #[test]
    fn mid_grey_lands_on_the_published_code_values() {
        for (t, want) in [
            (Transfer::AcesCct, 0.4135884),
            (Transfer::LogC3, 0.391007),
            (Transfer::LogC4, 0.278396),
            (Transfer::SLog3, 420.0 / 1023.0),
            (Transfer::VLog, 0.423311),
            (Transfer::Log3G10, 1.0 / 3.0),
            (Transfer::DavinciIntermediate, 0.336043),
            (Transfer::AppleLog, 0.488272),
        ] {
            near(t.from_linear(0.18), want, 2e-5);
        }
    }

    #[test]
    fn hdr_reference_levels() {
        near(nits_to_pq(100.0), 0.508078, 1e-6);
        near(nits_to_pq(203.0), 0.580689, 1e-6);
        near(nits_to_pq(1000.0), 0.751827, 1e-6);
        near(pq_to_nits(1.0), 10_000.0, 1e-6);
        // BT.2408: diffuse white is 75% HLG and 58% PQ.
        near(space("rec2100-hlg").unwrap().encode([1.0; 3])[0], 0.75, 2e-3);
        near(space("rec2100-pq").unwrap().encode([1.0; 3])[0], 0.58, 1e-3);
    }

    #[test]
    fn matrices_match_the_academy_and_srgb_values() {
        let m = Convert::new(space("aces2065-1").unwrap(), space("acescg").unwrap());
        let want = [[1.451439, -0.236511, -0.214929], [-0.076554, 1.176230, -0.099676], [0.008316, -0.006032, 0.997716]];
        (0..9).for_each(|i| near(m.matrix()[i / 3][i % 3], want[i / 3][i % 3], 2e-6));
        let l = space("srgb").unwrap().luma();
        (0..3).for_each(|i| near(l[i], [0.212639, 0.715169, 0.072192][i], 1e-6));
    }

    #[test]
    fn white_stays_white() {
        for a in SPACES.iter().filter(|s| s.transfer == Transfer::Linear) {
            for b in SPACES.iter().filter(|s| s.transfer == Transfer::Linear) {
                Convert::new(a, b).rgb([1.0; 3]).iter().for_each(|&c| near(c, 1.0, 1e-9));
            }
        }
    }
}
