//! Smooth noise on the plane; the same everywhere for one seed.
pub fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D); h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39); h ^ (h >> 15)
}
pub fn unit(x: i32, y: i32, seed: u32) -> f32 { hash(x, y, seed) as f32 / 4_294_967_296.0 }
/// Gradient noise, about -1 to 1.
pub fn grad(x: f32, y: f32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor()); let (fx, fy) = (x - i, y - j); let (i, j) = (i as i32, j as i32);
    let s = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let g = |a: i32, b: i32| { let r = unit(i + a, j + b, seed) * std::f32::consts::TAU; r.cos() * (fx - a as f32) + r.sin() * (fy - b as f32) };
    let (u, v) = (s(fx), s(fy)); let (a, b) = (g(0, 0) * (1.0 - u) + g(1, 0) * u, g(0, 1) * (1.0 - u) + g(1, 1) * u); (a * (1.0 - v) + b * v) * 1.5
}
/// Sum of ever finer noise.
pub fn fbm(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let (mut a, mut f, mut s, mut n) = (0.5, 1.0, 0.0, 0.0); for o in 0..octaves { s += a * grad(x * f + o as f32 * 17.3, y * f - o as f32 * 9.1, seed.wrapping_add(o)); n += a; a *= 0.5; f *= 2.03; } s / n
}
pub fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
