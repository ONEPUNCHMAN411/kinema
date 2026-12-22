//! Small vector sums.
pub type V3 = [f32; 3];
pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, s: f32) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
pub fn mad(a: V3, b: V3, s: f32) -> V3 { [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s] }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn len(a: V3) -> f32 { dot(a, a).sqrt() }
pub fn unit(a: V3) -> V3 { let l = len(a); if l > 1e-12 { mul(a, 1.0 / l) } else { [0.0, 1.0, 0.0] } }
pub fn mix(a: V3, b: V3, t: f32) -> V3 { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
pub fn flat(a: V3, n: V3) -> V3 { mad(a, n, -dot(a, n)) }
pub fn step(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Turns `a` about the unit axis `k` by `w` radians.
pub fn spin(a: V3, k: V3, w: f32) -> V3 { let (s, c) = w.sin_cos(); add(mad(mul(a, c), cross(k, a), s), mul(k, dot(k, a) * (1.0 - c))) }

/// Repeatable chance.
#[derive(Clone)]
pub struct Dice(pub u64);
impl Dice {
    pub fn new(seed: u64) -> Dice { Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66_D1CE_4E5B) }
    pub fn bits(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); z ^ (z >> 31) }
    pub fn one(&mut self) -> f32 { (self.bits() >> 40) as f32 / (1u64 << 24) as f32 }
    pub fn both(&mut self) -> f32 { self.one() * 2.0 - 1.0 }
    pub fn bell(&mut self) -> f32 { (0..6).map(|_| self.one()).sum::<f32>() / 1.5 * 1.0 - 2.0 }
}
fn hash(i: [i32; 3]) -> u32 { let mut h = (i[0] as u32).wrapping_mul(0x8DA6_B343) ^ (i[1] as u32).wrapping_mul(0xD816_3841) ^ (i[2] as u32).wrapping_mul(0xCB1A_B31F); h ^= h >> 15; h = h.wrapping_mul(0x2C1B_3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A_2D39); h ^ (h >> 15) }
/// Smooth noise, -1 to 1.
pub fn noise(p: V3) -> f32 {
    let i = p.map(|x| x.floor() as i32); let f = [p[0] - i[0] as f32, p[1] - i[1] as f32, p[2] - i[2] as f32]; let w = f.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let mut s = 0.0; for c in 0..8 { let o = [c & 1, (c >> 1) & 1, (c >> 2) & 1]; let h = hash([i[0] + o[0], i[1] + o[1], i[2] + o[2]]); let g = [((h & 1023) as f32) / 511.5 - 1.0, (((h >> 10) & 1023) as f32) / 511.5 - 1.0, (((h >> 20) & 1023) as f32) / 511.5 - 1.0]; let d = g[0] * (f[0] - o[0] as f32) + g[1] * (f[1] - o[1] as f32) + g[2] * (f[2] - o[2] as f32); s += d * (0..3).map(|k| if o[k] == 1 { w[k] } else { 1.0 - w[k] }).product::<f32>(); } s * 1.2
}
/// The two nearest points of a scatter with one point in every cell: distances, and a number of the nearest.
pub fn cells(p: V3) -> (f32, f32, u32) {
    let i = p.map(|x| x.floor() as i32); let (mut a, mut b, mut id) = (9.0f32, 9.0f32, 0);
    for z in -1..=1 { for y in -1..=1 { for x in -1..=1 { let c = [i[0] + x, i[1] + y, i[2] + z]; let h = hash(c); let q = [c[0] as f32 + ((h & 1023) as f32) / 1023.0, c[1] as f32 + (((h >> 10) & 1023) as f32) / 1023.0, c[2] as f32 + (((h >> 20) & 1023) as f32) / 1023.0]; let d = len(sub(p, q)); if d < a { b = a; a = d; id = h; } else if d < b { b = d; } } } }
    (a, b, id)
}
