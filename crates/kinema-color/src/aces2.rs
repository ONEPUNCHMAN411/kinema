//! The ACES 2.0 output transform: scene light to any display, SDR or HDR, with one look.
//!
//! It works in a perceptual space (lightness J, colourfulness M, hue h), so it dims and desaturates
//! highlights without shifting their hue: fire stays orange instead of turning yellow, blue lights do
//! not go purple.
//!
//! Ported to Rust from OpenColorIO 2.5's implementation of the Academy's transform
//! (src/OpenColorIO/ops/fixedfunction/ACES2), Copyright Contributors to the OpenColorIO Project,
//! BSD-3-Clause: see LICENSE-OCIO in this crate.

use crate::{apply, invert, mul, space, Convert, Mat3, Rgb, Space, Transfer};

const HUE: f64 = 360.0;
const N: usize = 360;
const REF: f64 = 100.0;
const SURROUND: [f64; 3] = [0.9, 0.59, 0.9];
const NL_OFFSET: f64 = 27.13;
const SMOOTH_CUSPS: f64 = 0.12;
const SMOOTH_M: f64 = 0.27;

fn wrap(h: f64) -> f64 {
    let y = h % HUE;
    if y < 0.0 { y + HUE } else { y }
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn cone_fwd(v: f64) -> f64 {
    let f = v.abs().powf(0.42);
    (f / (NL_OFFSET + f)).copysign(v)
}
fn cone_inv(v: f64) -> f64 {
    let r = v.abs().min(0.99);
    ((NL_OFFSET * r) / (1.0 - r)).powf(1.0 / 0.42).copysign(v)
}
fn model_gamma() -> f64 {
    SURROUND[1] * (1.48 + (20.0f64 / REF).sqrt())
}

/// The colour appearance model for one set of primaries.
#[derive(Debug, Clone)]
struct Cam {
    to_cone: Mat3,
    from_cone: Mat3,
    to_aab: Mat3,
    from_aab: Mat3,
    f_l: f64,
    cz: f64,
    a_w: f64,
}

impl Cam {
    fn new(rgb_to_xyz: Mat3) -> Self {
        let cam16 = Space { id: "cam16", about: "", primaries: [[0.8336, 0.1735], [2.3854, -1.4659], [0.087, -0.125]], white: [0.333, 0.333], transfer: Transfer::Linear };
        let m16 = invert(&cam16.native_xyz());
        let white = apply(&rgb_to_xyz, [REF; 3]);
        let cone_w = apply(&m16, white);
        let k = 1.0f64 / 501.0;
        let k4 = k.powi(4);
        let fl = 0.2 * k4 * 500.0 + 0.1 * (1.0 - k4).powi(2) * 500.0f64.powf(1.0 / 3.0);
        let f_l = fl / REF;
        let d: Rgb = cone_w.map(|c| f_l * white[1] / c);
        let adapted: Rgb = std::array::from_fn(|i| cone_fwd(d[i] * cone_w[i]));
        let base = [[2.0, 1.0, 1.0 / 20.0], [1.0, -12.0 / 11.0, 1.0 / 11.0], [1.0 / 9.0, 1.0 / 9.0, -2.0 / 9.0]].map(|r| r.map(|v: f64| v * 400.0));
        let a_w = base[0][0] * adapted[0] + base[0][1] * adapted[1] + base[0][2] * adapted[2];
        let rgb_to_cone = mul(&m16, &rgb_to_xyz);
        let to_cone: Mat3 = std::array::from_fn(|r| rgb_to_cone[r].map(|v| v * REF * d[r]));
        let to_aab: Mat3 = std::array::from_fn(|r| base[r].map(|v| if r == 0 { v / a_w } else { v * 43.0 * SURROUND[2] }));
        Cam { from_cone: invert(&to_cone), to_cone, from_aab: invert(&to_aab), to_aab, f_l, cz: model_gamma(), a_w: cone_fwd(fl) }
    }
    fn aab(&self, rgb: Rgb) -> Rgb {
        apply(&self.to_aab, apply(&self.to_cone, rgb).map(cone_fwd))
    }
    fn jmh_of(&self, aab: Rgb) -> Rgb {
        if aab[0] <= 0.0 {
            return [0.0; 3];
        }
        [100.0 * aab[0].powf(self.cz), aab[1].hypot(aab[2]), wrap(aab[2].atan2(aab[1]).to_degrees())]
    }
    fn jmh(&self, rgb: Rgb) -> Rgb {
        self.jmh_of(self.aab(rgb))
    }
    fn rgb(&self, jmh: Rgb) -> Rgb {
        let (sin, cos) = jmh[2].to_radians().sin_cos();
        let a = (jmh[0] / 100.0).powf(1.0 / self.cz);
        apply(&self.from_cone, apply(&self.from_aab, [a, jmh[1] * cos, jmh[1] * sin]).map(cone_inv))
    }
    fn a_to_y(&self, a: f64) -> f64 {
        cone_inv(self.a_w * a) / self.f_l
    }
    fn y_to_j(&self, y: f64) -> f64 {
        (100.0 * (cone_fwd(y.abs() * self.f_l) / self.a_w).powf(self.cz)).copysign(y)
    }
}

#[derive(Debug, Clone, Copy)]
struct Tone {
    n: f64,
    c_t: f64,
    s_2: f64,
    m_2: f64,
    forward_limit: f64,
    log_peak: f64,
}

impl Tone {
    fn new(n: f64) -> Self {
        let (g, t1) = (1.15f64, 0.04);
        let r_hit = 128.0 + 768.0 * ((n / 100.0).ln() / 100f64.ln());
        let m0 = n / 100.0;
        let m1 = 0.5 * (m0 + (m0 * (m0 + 4.0 * t1)).sqrt());
        let u = ((r_hit / m1) / (r_hit / m1 + 1.0)).powf(g);
        let m = m1 / u;
        let c_t = 10.013 / 100.0 * (1.0 + (n / 100.0).log2() * 0.14);
        let g_ip = 0.5 * (c_t + (c_t * (c_t + 4.0 * t1)).sqrt());
        let p = (g_ip / m).powf(1.0 / g);
        let w2 = 0.18 / (-(m1 * p) / (p - 1.0));
        let u2 = ((r_hit / m1) / (r_hit / m1 + w2)).powf(g);
        Tone { n, c_t, s_2: w2 * m1 * REF, m_2: m1 / u2, forward_limit: 8.0 * r_hit, log_peak: (n / 100.0).log10() }
    }
    fn y(&self, y: f64) -> f64 {
        let f = self.m_2 * (y / (y + self.s_2)).powf(1.15);
        (f * f / (f + 0.04)).max(0.0) * 100.0
    }
}

fn toe(x: f64, limit: f64, k1: f64, k2: f64) -> f64 {
    if x > limit {
        return x;
    }
    let k2 = k2.max(0.001);
    let k1 = k1.hypot(k2);
    let k3 = (limit + k1) / (limit + k2);
    let b = k3 * x - k1;
    0.5 * (b + (b * b + 4.0 * k2 * k3 * x).sqrt())
}

fn focus_gain(j: f64, threshold: f64, max: f64, dist: f64) -> f64 {
    let gain = max * dist;
    if j > threshold {
        let a = ((max - threshold) / (max - j).max(0.0001)).log10();
        gain * (a * a + 1.0)
    } else {
        gain
    }
}
fn solve_j(j: f64, m: f64, focus: f64, max: f64, gain: f64) -> f64 {
    let ms = m / gain;
    let a = ms / focus;
    if j < focus {
        let b = 1.0 - ms;
        2.0 * j / (b + (b * b + 4.0 * a * j).sqrt())
    } else {
        let b = -(1.0 + ms + max * a);
        let c = max * ms + j;
        -2.0 * c / (b - (b * b - 4.0 * a * c).sqrt())
    }
}
fn slope(j: f64, focus: f64, max: f64, gain: f64) -> f64 {
    (if j < focus { j } else { max - j }) * (j - focus) / (focus * gain)
}
fn edge_m(axis: f64, slope: f64, inv_gamma: f64, j_max: f64, m_max: f64, reference: f64) -> f64 {
    reference * (axis / reference).powf(inv_gamma) * m_max / (j_max - slope * m_max)
}
fn boundary(cusp: [f64; 2], max: f64, top: f64, bottom: f64, source: f64, slope: f64, at_cusp: f64) -> f64 {
    let lower = edge_m(source, slope, bottom, cusp[0], cusp[1], at_cusp);
    let upper = edge_m(max - source, -slope, top, max - cusp[0], cusp[1], max - at_cusp);
    let s = SMOOTH_CUSPS * cusp[1];
    let h = (s - (lower - upper).abs()).max(0.0) / s;
    lower.min(upper) - h * h * h * s / 6.0
}
fn focus_j(cusp_j: f64, mid: f64, max: f64) -> f64 {
    lerp(cusp_j, mid, (1.3 - cusp_j / max).min(1.0))
}

/// Unit cube corners in hue order: red, yellow, green, cyan, blue, magenta.
fn corner(i: usize) -> Rgb {
    [1, 5, 3].map(|o| if (i + o) % 6 < 3 { 1.0 } else { 0.0 })
}
/// Six corners rotated so the lowest hue is at [1], with wrapped copies at both ends.
fn cycle(c: &[(Rgb, Rgb)]) -> Vec<(Rgb, Rgb)> {
    let low = (0..6).min_by(|&a, &b| c[a].1[2].total_cmp(&c[b].1[2])).expect("six corners");
    let mut out: Vec<(Rgb, Rgb)> = (0..8).map(|i| c[(i + 5 + low) % 6]).collect();
    out[0].1[2] -= HUE;
    out[7].1[2] += HUE;
    out
}

/// One prepared output: a display's primaries and its peak brightness.
#[derive(Debug, Clone)]
pub struct Aces2 {
    input: Cam,
    output: Cam,
    tone: Tone,
    limit_j: f64,
    reach: Vec<f64>,
    hues: Vec<f64>,
    /// J, M and inverse top gamma of the display's most colourful point at each hue.
    cusps: Vec<[f64; 3]>,
    mid_j: f64,
    focus: f64,
    bottom: f64,
    to_ap0: Mat3,
    peak: f64,
}

impl Aces2 {
    /// `limit` is the display's linear space (`linear-srgb`, `linear-p3`, `linear-rec2020`).
    pub fn new(limit: &Space, peak_nits: f64) -> Self {
        let named = |id: &str| space(id).expect("a known space");
        let (input, reach_cam, output) = (Cam::new(named("aces2065-1").native_xyz()), Cam::new(named("acescg").native_xyz()), Cam::new(limit.native_xyz()));
        let tone = Tone::new(peak_nits);
        let limit_j = input.y_to_j(peak_nits);
        let reach = Self::reach_table(&reach_cam, limit_j);
        let mid_j = input.y_to_j(tone.c_t * REF);
        let focus = 1.35 + 1.35 * 1.75 * tone.log_peak;
        let bottom = 1.0 / (1.14 + 0.07 * tone.log_peak);
        let (hues, mut cusps) = Self::cusp_table(&reach_cam, &output, limit_j, &tone);
        // Each hue is independent and searched numerically: share the work out.
        let fits: Vec<f64> = {
            let one = |i: &usize| Self::top_gamma(&output, cusps[*i], hues[*i], peak_nits, limit_j, mid_j, focus, bottom);
            let index: Vec<usize> = (1..=N).collect();
            std::thread::scope(|s| index.chunks(N.div_ceil(8)).map(|c| s.spawn(move || c.iter().map(one).collect::<Vec<_>>())).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().expect("worker")).collect())
        };
        fits.into_iter().enumerate().for_each(|(i, g)| cusps[i + 1][2] = g);
        cusps[0][2] = cusps[N][2];
        cusps[N + 1][2] = cusps[1][2];
        let to_ap0 = *Convert::new(named("acescg"), named("aces2065-1")).matrix();
        Aces2 { input, output, tone, limit_j, reach, hues, cusps, mid_j, focus, bottom, to_ap0, peak: peak_nits / REF }
    }

    fn reach_table(cam: &Cam, limit_j: f64) -> Vec<f64> {
        let outside = |m: f64, h: f64| cam.rgb([limit_j, m, h]).iter().any(|&c| c < 0.0);
        let mut t = vec![0.0; N + 2];
        for i in 0..N {
            let h = i as f64;
            let (mut low, mut high) = (0.0, 50.0);
            while !outside(high, h) && high < 1300.0 {
                low = high;
                high += 50.0;
            }
            while high - low > 1e-2 {
                let m = (high + low) / 2.0;
                if outside(m, h) { high = m } else { low = m }
            }
            t[i + 1] = high;
        }
        t[0] = t[N];
        t[N + 1] = t[1];
        t
    }

    fn cusp_table(reach: &Cam, out: &Cam, limit_j: f64, tone: &Tone) -> (Vec<f64>, Vec<[f64; 3]>) {
        let limit_a = (limit_j / 100.0).powf(1.0 / reach.cz);
        let reach_corners = cycle(&(0..6).map(|i| {
            let v = corner(i);
            let (mut low, mut high) = (0.0, tone.forward_limit);
            while high - low > 1e-3 {
                let t = (low + high) / 2.0;
                if reach.aab(v.map(|c| c * t))[0] < limit_a { low = t } else { high = t }
            }
            (v, reach.jmh(v.map(|c| c * high)))
        }).collect::<Vec<_>>());
        let corners = cycle(&(0..6).map(|i| { let v = corner(i).map(|c| c * tone.n / REF); (v, out.jmh(v)) }).collect::<Vec<_>>());
        let mut sorted: Vec<f64> = reach_corners[1..7].iter().chain(&corners[1..7]).map(|c| c.1[2]).collect();
        sorted.sort_by(f64::total_cmp);
        sorted.dedup();
        // Spread 360 samples over the hues so that every corner is hit exactly.
        let mut count = vec![0usize; sorted.len()];
        let (mut last, mut least) = (usize::MAX, usize::from(sorted[0] != 0.0));
        for i in 0..sorted.len() {
            let mut at = (sorted[i].round() as usize).max(least).min(N - 1);
            if last == at {
                if i > 1 && count[i - 2] + 1 != count[i - 1] { count[i - 1] -= 1 } else { at += 1 }
            }
            count[i] = at.min(N - 1);
            last = at;
            least = at;
        }
        let mut hues = vec![0.0; N + 2];
        let mut total = 0;
        let mut fill = |from: f64, to: f64, n: usize| {
            (0..n).for_each(|i| hues[total + i + 1] = from + i as f64 * (to - from) / n as f64);
            total += n;
        };
        fill(0.0, sorted[0], count[0]);
        (1..sorted.len()).for_each(|i| fill(sorted[i - 1], sorted[i], count[i] - count[i - 1]));
        fill(sorted[sorted.len() - 1], HUE, N - count[sorted.len() - 1]);
        hues[0] = hues[N] - HUE;
        hues[N + 1] = hues[1] + HUE;
        let mut cusps = vec![[0.0; 3]; N + 2];
        for i in 1..=N {
            let hue = hues[i];
            let up = (1..8).find(|&k| corners[k].1[2] > hue).unwrap_or(1);
            let (lo, hi) = (corners[up - 1], corners[up]);
            let jm = if lo.1[2] == hue {
                lo.1
            } else {
                let at = |t: f64| out.jmh(std::array::from_fn(|c| lerp(lo.0[c], hi.0[c], t)));
                let (mut a, mut b) = (0.0, 1.0);
                while b - a > 1e-7 {
                    let t = (a + b) / 2.0;
                    let h = at(t)[2];
                    // Near hue 0 a sample can land on the other side of the wrap: steer it back.
                    if h < lo.1[2] { b = t } else if h >= hi.1[2] { a = t } else if h > hue { b = t } else { a = t }
                }
                at((a + b) / 2.0)
            };
            cusps[i] = [jm[0], jm[1] * (1.0 + SMOOTH_M * SMOOTH_CUSPS), 0.0];
        }
        cusps[0] = cusps[N];
        cusps[N + 1] = cusps[1];
        (hues, cusps)
    }

    /// The curve that best follows the top of the display's gamut at one hue.
    #[allow(clippy::too_many_arguments)]
    fn top_gamma(out: &Cam, cusp: [f64; 3], hue: f64, peak: f64, max: f64, mid: f64, dist: f64, bottom: f64) -> f64 {
        let c = [cusp[0], cusp[1]];
        let threshold = lerp(c[0], max, 0.3);
        let fj = focus_j(c[0], mid, max);
        let tests = [0.01, 0.1, 0.5, 0.8, 0.99].map(|p| {
            let j = lerp(c[0], max, p);
            let gain = focus_gain(j, threshold, max, dist);
            let source = solve_j(j, c[1], fj, max, gain);
            (source, slope(source, fj, max, gain), solve_j(c[0], c[1], fj, max, gain))
        });
        let fits = |gamma: f64| tests.iter().all(|&(source, k, at_cusp)| {
            let m = boundary(c, max, 1.0 / gamma, bottom, source, k, at_cusp);
            out.rgb([source + k * m, m, hue]).iter().any(|&v| v > peak / REF)
        });
        let (mut low, mut high) = (0.0, 0.4);
        while high < 5.0 && !fits(high) {
            low = high;
            high += 0.4;
        }
        while high - low > 1e-5 {
            let t = (low + high) / 2.0;
            if fits(t) { high = t } else { low = t }
        }
        1.0 / high
    }

    fn compress_gamut(&self, j: f64, m: f64, h: f64, reach_m: f64, inv_gamma: f64) -> (f64, f64) {
        if j <= 0.0 {
            return (0.0, 0.0);
        }
        if m <= 0.0 || j > self.limit_j {
            return (j, 0.0);
        }
        let i = self.hues.partition_point(|&x| x < h).clamp(1, N + 1);
        let t = (h - self.hues[i - 1]) / (self.hues[i] - self.hues[i - 1]);
        let cusp: [f64; 3] = std::array::from_fn(|c| lerp(self.cusps[i - 1][c], self.cusps[i][c], t));
        let (max, c) = (self.limit_j, [cusp[0], cusp[1]]);
        let fj = focus_j(c[0], self.mid_j, max);
        let gain = focus_gain(j, lerp(c[0], max, 0.3), max, self.focus);
        let source = solve_j(j, m, fj, max, gain);
        let k = slope(source, fj, max, gain);
        let edge = boundary(c, max, cusp[2], self.bottom, source, k, solve_j(c[0], c[1], fj, max, gain));
        if edge <= 0.0 {
            return (j, 0.0);
        }
        let reach = edge_m(source, k, inv_gamma, max, reach_m, max);
        let share = (edge / reach).max(0.75);
        let start = share * edge;
        let out = if m <= start || share >= 1.0 {
            m
        } else {
            let (g, r) = (edge - start, reach - start);
            let scale = r / (r / g - 1.0);
            let d = (m - start) / scale;
            start + scale * d / (1.0 + d)
        };
        (source + out * k, out)
    }

    /// The display's cusp (J, M, inverse top gamma) and the reach M at `n` even hues, for a shader.
    pub fn hue_table(&self, n: usize) -> Vec<[f64; 4]> {
        (0..n).map(|k| {
            let h = k as f64 * HUE / n as f64;
            let i = self.hues.partition_point(|&x| x <= h).clamp(1, N + 1);
            let t = (h - self.hues[i - 1]) / (self.hues[i] - self.hues[i - 1]);
            let c = |j: usize| lerp(self.cusps[i - 1][j], self.cusps[i][j], t);
            let b = h as usize;
            [c(0), c(1), c(2), lerp(self.reach[b + 1], self.reach[b + 2], h - b as f64)]
        }).collect()
    }

    /// This output as GLSL: `vec3 aces2View(vec3 acescg)`, display-linear and clipped, reading `table`
    /// (a `width` x 1 float texture holding `hue_table`). The same steps as `apply`, in 32-bit float.
    pub fn glsl(&self, table: &str, width: usize) -> String {
        let f = |v: f64| { let s = format!("{v:.9e}"); if s.contains('.') { s } else { s.replace('e', ".0e") } };
        let mat = |m: &Mat3| format!("mat3({})", (0..9).map(|i| f(m[i % 3][i / 3])).collect::<Vec<_>>().join(", "));
        let (t, lp) = (&self.tone, self.tone.log_peak);
        let scale = (0.03379 * t.n).powf(0.30596) - 0.45135;
        format!(r#"
vec3 a2cone(vec3 v) {{ vec3 f = pow(abs(v), vec3(0.42)); return sign(v) * f / ({nl} + f); }}
vec3 a2uncone(vec3 v) {{ vec3 r = min(abs(v), vec3(0.99)); return sign(v) * pow({nl} * r / (1.0 - r), vec3({inv42})); }}
float a2toJ(float y) {{ float f = pow(max(y, 0.0) * {fl}, 0.42); return 100.0 * pow(f / ({nl} + f) / {aw}, {cz}); }}
float a2toe(float x, float limit, float k1, float k2) {{
  if (x > limit) return x;
  k2 = max(k2, 0.001); k1 = sqrt(k1 * k1 + k2 * k2);
  float k3 = (limit + k1) / (limit + k2), b = k3 * x - k1;
  return 0.5 * (b + sqrt(b * b + 4.0 * k2 * k3 * x));
}}
float a2gain(float j, float th) {{
  float g = {gain};
  if (j > th) {{ float a = log(({max} - th) / max(0.0001, {max} - j)) * 0.4342944819; g *= a * a + 1.0; }}
  return g;
}}
float a2solve(float j, float m, float focus, float gain) {{
  float ms = m / gain, a = ms / focus;
  if (j < focus) {{ float b = 1.0 - ms; return 2.0 * j / (b + sqrt(b * b + 4.0 * a * j)); }}
  float b = -(1.0 + ms + {max} * a), c = {max} * ms + j;
  return -2.0 * c / (b - sqrt(b * b - 4.0 * a * c));
}}
float a2edge(float axis, float k, float ig, float jm, float mm, float ref) {{ return ref * pow(max(axis / ref, 0.0), ig) * mm / (jm - k * mm); }}
vec3 aces2View(vec3 acescg) {{
  vec3 aab = {to_aab} * a2cone({to_cone} * clamp(acescg, 0.0, {limit}));
  if (aab.x <= 0.0) return vec3(0.0);
  float j = 100.0 * pow(aab.x, {cz}), m = length(aab.yz);
  float hr = m > 0.0 ? atan(aab.z, aab.y) : 0.0;
  // Texture lookup by hue, wrapping.
  float x = fract(hr / 6.283185307 + 1.0) * {w};
  float x0 = floor(x);
  vec4 cusp = mix(texture2D({table}, vec2((x0 + 0.5) / {w}, 0.5)), texture2D({table}, vec2((mod(x0 + 1.0, {w}) + 0.5) / {w}, 0.5)), x - x0);
  // Tone scale, on luminance.
  float ra = min({aw} * aab.x, 0.99);
  float y = pow({nl} * ra / (1.0 - ra), {inv42}) / {fl};
  float tf = {m2} * pow(y / (y + {s2}), 1.15);
  float jt = a2toJ(tf * tf / (tf + 0.04) * 100.0);
  if (jt <= 0.0) return vec3(0.0);
  float mt = 0.0;
  if (m > 0.0) {{
    float c1 = cos(hr), s1 = sin(hr), c2 = 2.0 * c1 * c1 - 1.0, s2 = 2.0 * c1 * s1;
    float c3 = 4.0 * c1 * c1 * c1 - 3.0 * c1, s3 = 3.0 * s1 - 4.0 * s1 * s1 * s1;
    float norm = {scale} * (11.34072 * c1 + 16.46899 * c2 + 7.88380 * c3 + 14.66441 * s1 - 6.37224 * s2 + 9.19364 * s3 + 77.12896);
    float nj = jt / {max}, snj = max(0.0, 1.0 - nj), lim = pow(nj, {ig}) * cusp.w / norm;
    mt = m * pow(jt / j, {ig}) / norm;
    mt = lim - a2toe(lim - mt, lim - 0.001, snj * {sat}, sqrt(nj * nj + {thr}));
    mt = a2toe(mt, lim, nj * {compr}, snj) * norm;
  }}
  // Gamut compression towards a focus on the grey axis.
  float jo = jt, mo = 0.0;
  if (mt > 0.0 && jt <= {max}) {{
    float focus = mix(cusp.x, {mid}, min(1.0, 1.3 - cusp.x / {max}));
    float gain = a2gain(jt, mix(cusp.x, {max}, 0.3));
    float src = a2solve(jt, mt, focus, gain);
    float k = (src < focus ? src : {max} - src) * (src - focus) / (focus * gain);
    float at = a2solve(cusp.x, cusp.y, focus, gain);
    float lo = a2edge(src, k, {bottom}, cusp.x, cusp.y, at);
    float hi = a2edge({max} - src, -k, cusp.z, {max} - cusp.x, cusp.y, {max} - at);
    float s = 0.12 * cusp.y, h = max(s - abs(lo - hi), 0.0) / s;
    float edge = min(lo, hi) - h * h * h * s / 6.0;
    if (edge > 0.0) {{
      float reach = a2edge(src, k, {ig}, {max}, cusp.w, {max});
      float share = max(edge / reach, 0.75), start = share * edge;
      mo = mt;
      if (mt > start && share < 1.0) {{
        float g = edge - start, r = reach - start, sc = r / (r / g - 1.0), d = (mt - start) / sc;
        mo = start + sc * d / (1.0 + d);
      }}
      jo = src + mo * k;
    }}
  }}
  vec3 o = vec3(pow(max(jo, 0.0) / 100.0, {icz}), mo * cos(hr), mo * sin(hr));
  return clamp({from_cone} * a2uncone({from_aab} * o), 0.0, {peak});
}}
"#,
            nl = f(NL_OFFSET), inv42 = f(1.0 / 0.42), fl = f(self.input.f_l), aw = f(self.input.a_w), cz = f(self.input.cz), icz = f(1.0 / self.input.cz),
            gain = f(self.limit_j * self.focus), max = f(self.limit_j), limit = f(t.forward_limit), to_aab = mat(&self.input.to_aab), to_cone = mat(&mul(&self.input.to_cone, &self.to_ap0)),
            w = f(width as f64), m2 = f(t.m_2), s2 = f(t.s_2), scale = f(scale), ig = f(1.0 / model_gamma()), sat = f((1.3 - 1.3 * 0.69 * lp).max(0.2)), thr = f(0.5 / t.n),
            compr = f(2.4 + 2.4 * 3.3 * lp), mid = f(self.mid_j), bottom = f(self.bottom), from_cone = mat(&self.output.from_cone), from_aab = mat(&self.output.from_aab), peak = f(self.peak))
    }

    /// Scene-linear ACEScg to the display's linear light, where 1.0 is 100 cd/m2.
    pub fn apply(&self, acescg: Rgb) -> Rgb {
        let v = acescg.map(|c| if c.is_finite() { c.clamp(0.0, self.tone.forward_limit) } else { 0.0 });
        let aab = self.input.aab(apply(&self.to_ap0, v));
        if aab[0] <= 0.0 {
            return [0.0; 3];
        }
        let [j, m, h] = self.input.jmh_of(aab);
        let j_ts = self.input.y_to_j(self.tone.y(self.input.a_to_y(aab[0])));
        let base = h as usize;
        let reach_m = lerp(self.reach[base + 1], self.reach[base + 2], h - base as f64);
        let inv_gamma = 1.0 / model_gamma();
        let m_ts = if m == 0.0 {
            0.0
        } else {
            let (s1, c1) = h.to_radians().sin_cos();
            let (c2, s2) = (2.0 * c1 * c1 - 1.0, 2.0 * c1 * s1);
            let (c3, s3) = (4.0 * c1 * c1 * c1 - 3.0 * c1, 3.0 * s1 - 4.0 * s1 * s1 * s1);
            let scale = (0.03379 * self.tone.n).powf(0.30596) - 0.45135;
            let norm = scale * (11.34072 * c1 + 16.46899 * c2 + 7.88380 * c3 + 14.66441 * s1 - 6.37224 * s2 + 9.19364 * s3 + 77.12896);
            let lp = self.tone.log_peak;
            let (compr, sat, thr) = (2.4 + 2.4 * 3.3 * lp, (1.3 - 1.3 * 0.69 * lp).max(0.2), 0.5 / self.tone.n);
            let nj = j_ts / self.limit_j;
            let snj = (1.0 - nj).max(0.0);
            let limit = nj.powf(inv_gamma) * reach_m / norm;
            let mut x = m * (j_ts / j).powf(inv_gamma) / norm;
            x = limit - toe(limit - x, limit - 0.001, snj * sat, (nj * nj + thr).sqrt());
            toe(x, limit, nj * compr, snj) * norm
        };
        let (jo, mo) = self.compress_gamut(j_ts, m_ts, h, reach_m, inv_gamma);
        self.output.rgb([jo, mo, h]).map(|c| c.clamp(0.0, self.peak))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values from OpenColorIO 2.6's built-in ACES 2.0 transforms (32-bit float).
    #[test]
    fn matches_the_reference_implementation() {
        for (limit, peak, cases) in include!("aces2_reference.in") {
            let t = Aces2::new(space(limit).unwrap(), peak);
            for (v, want) in cases {
                let got = t.apply(v);
                (0..3).for_each(|c| assert!((got[c] - want[c]).abs() < 4e-4 * (peak / 100.0), "{limit} {peak} {v:?}: {got:?} is not {want:?}"));
            }
        }
    }

    #[test]
    fn grey_stays_grey_and_rises() {
        let t = Aces2::new(space("linear-srgb").unwrap(), 100.0);
        let mut last = -1.0;
        for i in 0..200 {
            let o = t.apply([0.0005 * 1.09f64.powi(i); 3]);
            assert!((o[0] - o[1]).abs() < 2e-3 && (o[1] - o[2]).abs() < 2e-3 && o[1] >= last, "{o:?}");
            last = o[1];
        }
        assert!((t.apply([0.18; 3])[1] - 0.1).abs() < 0.002);
    }
}
