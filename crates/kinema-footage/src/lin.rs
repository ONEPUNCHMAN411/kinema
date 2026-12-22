//! The little algebra that cameras need: 3 by 3 matrices, turns, least squares.

pub type V3 = [f64; 3];
pub type M3 = [[f64; 3]; 3];
pub const ONE: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn mul(a: &M3, b: &M3) -> M3 { std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())) }
pub fn apply(a: &M3, v: V3) -> V3 { std::array::from_fn(|i| a[i][0] * v[0] + a[i][1] * v[1] + a[i][2] * v[2]) }
pub fn turned(a: &M3) -> M3 { std::array::from_fn(|i| std::array::from_fn(|j| a[j][i])) }
pub fn det(a: &M3) -> f64 { a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]) }
pub fn inverse(a: &M3) -> Option<M3> { let d = det(a); if d.abs() < 1e-300 { return None; } let c = |i: usize, j: usize| { let (p, q) = ((i + 1) % 3, (i + 2) % 3); let (r, s) = ((j + 1) % 3, (j + 2) % 3); a[p][r] * a[q][s] - a[p][s] * a[q][r] }; Some(std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / d))) }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn scale(a: V3, k: f64) -> V3 { a.map(|v| v * k) }
pub fn len(a: V3) -> f64 { dot(a, a).sqrt() }
pub fn unit(a: V3) -> V3 { let l = len(a).max(1e-300); a.map(|v| v / l) }
/// Turn about an axis by its length (Rodrigues).
pub fn turn(w: V3) -> M3 { let t = len(w); if t < 1e-12 { return [[1.0, -w[2], w[1]], [w[2], 1.0, -w[0]], [-w[1], w[0], 1.0]]; } let k = scale(w, 1.0 / t); let (s, c) = t.sin_cos(); let v = 1.0 - c; [[c + k[0] * k[0] * v, k[0] * k[1] * v - k[2] * s, k[0] * k[2] * v + k[1] * s], [k[1] * k[0] * v + k[2] * s, c + k[1] * k[1] * v, k[1] * k[2] * v - k[0] * s], [k[2] * k[0] * v - k[1] * s, k[2] * k[1] * v + k[0] * s, c + k[2] * k[2] * v]] }
/// The turn between two directions of a camera, degrees.
pub fn angle(a: &M3, b: &M3) -> f64 { let m = mul(&turned(a), b); ((m[0][0] + m[1][1] + m[2][2] - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees() }
/// x, y, z, w.
pub fn quaternion(m: &M3) -> [f64; 4] {
    let t = m[0][0] + m[1][1] + m[2][2];
    let q = if t > 0.0 { let s = (t + 1.0).sqrt() * 2.0; [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, s / 4.0] }
    else if m[0][0] > m[1][1] && m[0][0] > m[2][2] { let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0; [s / 4.0, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s] }
    else if m[1][1] > m[2][2] { let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0; [(m[0][1] + m[1][0]) / s, s / 4.0, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s] }
    else { let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0; [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, s / 4.0, (m[1][0] - m[0][1]) / s] };
    let l = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / l)
}

/// Eigenvalues, small to large, and vectors (as rows) of a symmetric matrix (Jacobi).
pub fn eigen(a: &[f64], n: usize) -> (Vec<f64>, Vec<Vec<f64>>) {
    let mut a = a.to_vec();
    let mut v = vec![0.0; n * n];
    for i in 0..n { v[i * n + i] = 1.0; }
    for _ in 0..60 {
        let off: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i * n + j] * a[i * n + j]).sum();
        let all: f64 = a.iter().map(|x| x * x).sum();
        if off <= 1e-26 * all { break; }
        for p in 0..n { for q in p + 1..n {
            let x = a[p * n + q];
            if x.abs() < 1e-300 { continue; }
            let t = (a[q * n + q] - a[p * n + p]) / (2.0 * x);
            let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt());
            let t = if t == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..n { let (y, z) = (a[k * n + p], a[k * n + q]); a[k * n + p] = c * y - s * z; a[k * n + q] = s * y + c * z; }
            for k in 0..n { let (y, z) = (a[p * n + k], a[q * n + k]); a[p * n + k] = c * y - s * z; a[q * n + k] = s * y + c * z; }
            for k in 0..n { let (y, z) = (v[p * n + k], v[q * n + k]); v[p * n + k] = c * y - s * z; v[q * n + k] = s * y + c * z; }
        } }
    }
    let mut o: Vec<usize> = (0..n).collect();
    o.sort_by(|i, j| a[i * n + i].total_cmp(&a[j * n + j]));
    (o.iter().map(|i| a[i * n + i]).collect(), o.iter().map(|i| v[i * n..(i + 1) * n].to_vec()).collect())
}
/// U, sizes, V turned: a = U S Vt with U and V proper turns up to sign.
pub fn svd3(a: &M3) -> (M3, V3, M3) {
    let ata = mul(&turned(a), a);
    let (e, v) = eigen(&ata.concat(), 3);
    let vs: [V3; 3] = std::array::from_fn(|i| std::array::from_fn(|k| v[2 - i][k]));
    let s: V3 = std::array::from_fn(|i| e[2 - i].max(0.0).sqrt());
    let mut u: [V3; 3] = [[0.0; 3]; 3];
    u[0] = unit(apply(a, vs[0]));
    let b = apply(a, vs[1]);
    u[1] = unit(sub(b, scale(u[0], dot(b, u[0]))));
    u[2] = cross(u[0], u[1]);
    (turned(&u), s, vs)
}
/// Solve a symmetric, positive system; the matrix is destroyed. False when it cannot be.
pub fn cholesky(a: &mut [f64], b: &mut [f64], n: usize) -> bool {
    for j in 0..n {
        let (done, rest) = a.split_at_mut((j + 1) * n);
        let row = &mut done[j * n..];
        let d = row[j] - row[..j].iter().map(|v| v * v).sum::<f64>();
        if !(d > 0.0) { return false; }
        let d = d.sqrt();
        row[j] = d;
        let row = &row[..=j];
        let work = |r: &mut [f64]| { let s: f64 = r[..j].iter().zip(&row[..j]).map(|(x, y)| x * y).sum(); r[j] = (r[j] - s) / d; };
        if (n - j) * j > 40_000 { kinema_sim::par::chunks(rest, n * 16, |_, o| for r in o.chunks_exact_mut(n) { work(r); }); } else { for r in rest.chunks_exact_mut(n) { work(r); } }
    }
    for i in 0..n { let s: f64 = (0..i).map(|k| a[i * n + k] * b[k]).sum(); b[i] = (b[i] - s) / a[i * n + i]; }
    for i in (0..n).rev() { let s: f64 = (i + 1..n).map(|k| a[k * n + i] * b[k]).sum(); b[i] = (b[i] - s) / a[i * n + i]; }
    true
}

/// The map between two flat pictures from four or more pairs, by least squares.
pub fn homography(from: &[[f64; 2]], to: &[[f64; 2]]) -> Option<M3> {
    if from.len() < 4 || from.len() != to.len() { return None; }
    let norm = |p: &[[f64; 2]]| { let n = p.len() as f64; let c = [p.iter().map(|v| v[0]).sum::<f64>() / n, p.iter().map(|v| v[1]).sum::<f64>() / n]; let d = p.iter().map(|v| (v[0] - c[0]).hypot(v[1] - c[1])).sum::<f64>() / n; let s = std::f64::consts::SQRT_2 / d.max(1e-9); [[s, 0.0, -s * c[0]], [0.0, s, -s * c[1]], [0.0, 0.0, 1.0]] };
    let (a, b) = (norm(from), norm(to));
    let mut m = vec![0.0; 81];
    for (p, q) in from.iter().zip(to) {
        let (p, q) = (apply(&a, [p[0], p[1], 1.0]), apply(&b, [q[0], q[1], 1.0]));
        for r in [[-p[0], -p[1], -1.0, 0.0, 0.0, 0.0, q[0] * p[0], q[0] * p[1], q[0]], [0.0, 0.0, 0.0, -p[0], -p[1], -1.0, q[1] * p[0], q[1] * p[1], q[1]]] { for i in 0..9 { for j in 0..9 { m[i * 9 + j] += r[i] * r[j]; } } }
    }
    let (_, v) = eigen(&m, 9);
    let h: M3 = std::array::from_fn(|i| std::array::from_fn(|j| v[0][i * 3 + j]));
    let h = mul(&inverse(&b)?, &mul(&h, &a));
    let k = h[2][2];
    if k.abs() < 1e-12 { return None; }
    Some(h.map(|r| r.map(|v| v / k)))
}
pub fn through(h: &M3, p: [f64; 2]) -> [f64; 2] { let v = apply(h, [p[0], p[1], 1.0]); [v[0] / v[2], v[1] / v[2]] }

/// Even random numbers, the same every time.
pub struct Dice(pub u64);
impl Dice { pub fn next(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 } pub fn below(&mut self, n: usize) -> usize { ((self.next() * n as f64) as usize).min(n - 1) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn algebra_holds() {
        let a: M3 = [[2.0, -1.0, 0.5], [0.3, 1.7, -0.2], [0.1, 0.4, 3.0]];
        let i = mul(&a, &inverse(&a).unwrap());
        for r in 0..3 { for c in 0..3 { assert!((i[r][c] - f64::from(u8::from(r == c))).abs() < 1e-12); } }
        let (u, s, v) = svd3(&a);
        let b = mul(&mul(&u, &[[s[0], 0.0, 0.0], [0.0, s[1], 0.0], [0.0, 0.0, s[2]]]), &v);
        for r in 0..3 { for c in 0..3 { assert!((a[r][c] - b[r][c]).abs() < 1e-9, "{b:?}"); } }
        let r = turn([0.3, -0.5, 0.9]);
        assert!((angle(&ONE, &r) - len([0.3, -0.5, 0.9]).to_degrees()).abs() < 1e-9 && (det(&r) - 1.0).abs() < 1e-12);
        let h: M3 = [[1.1, 0.02, 5.0], [-0.03, 0.95, -8.0], [1e-4, -5e-5, 1.0]];
        let p: Vec<[f64; 2]> = vec![[0.0, 0.0], [900.0, 20.0], [880.0, 500.0], [30.0, 480.0], [400.0, 200.0]];
        let q: Vec<[f64; 2]> = p.iter().map(|v| through(&h, *v)).collect();
        let g = homography(&p, &q).unwrap();
        for r in 0..3 { for c in 0..3 { assert!((h[r][c] - g[r][c]).abs() < 1e-7, "{g:?}"); } }
    }
}
