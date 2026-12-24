//! Things in the way of a simulation, and regions to fill: boxes, spheres, cylinders and closed meshes, at
//! rest or moving on keys. Every shape answers one question: how far is this point from its surface, below 0
//! inside.

use serde::Deserialize;

pub type V3 = [f32; 3];
pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, k: f32) -> V3 { [a[0] * k, a[1] * k, a[2] * k] }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn len(a: V3) -> f32 { dot(a, a).sqrt() }
pub fn unit(a: V3) -> V3 { mul(a, 1.0 / len(a).max(1e-12)) }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn turn(q: [f32; 4], v: V3) -> V3 { let u = [q[0], q[1], q[2]]; let t = mul(cross(u, v), 2.0); add(add(v, mul(t, q[3])), cross(u, t)) }
fn back(q: [f32; 4]) -> [f32; 4] { [-q[0], -q[1], -q[2], q[3]] }

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Form {
    Box { half: V3, #[serde(default)] round: f32 },
    Sphere { r: f32 },
    /// Upright, `half` its half height. `open`: a bowl or glass with walls this thick and no lid.
    Cylinder { r: f32, half: f32, #[serde(default)] open: f32 },
    /// Everything outside a box: a tank with walls.
    Tank { half: V3 },
    Mesh { points: Vec<f32>, faces: Vec<u32> },
    Plane { normal: V3 },
}

/// Time, place, and turn as a quaternion.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Key { pub t: f32, pub at: V3, #[serde(default = "upright")] pub turn: [f32; 4] }
fn upright() -> [f32; 4] { [0.0, 0.0, 0.0, 1.0] }

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    pub form: Form,
    #[serde(default)] pub at: V3,
    #[serde(default = "upright")] pub turn: [f32; 4],
    /// Motion; replaces `at` and `turn`.
    #[serde(default)] pub keys: Vec<Key>,
    #[serde(default)] pub friction: f32,
    #[serde(skip)] table: Option<std::sync::Arc<Table>>,
}

/// Distances around a mesh on a grid of its own.
#[derive(Debug)]
struct Table { low: V3, step: f32, n: [usize; 3], d: Vec<f32> }

fn to_triangle(p: V3, a: V3, b: V3, c: V3) -> f32 {
    // Closest point on a triangle (Ericson, Real-Time Collision Detection).
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let q = if d1 <= 0.0 && d2 <= 0.0 { a } else {
        let bp = sub(p, b); let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        let cp = sub(p, c); let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        let (vc, vb, va) = (d1 * d4 - d3 * d2, d5 * d2 - d1 * d6, d3 * d6 - d5 * d4);
        if d3 >= 0.0 && d4 <= d3 { b } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { add(a, mul(ab, d1 / (d1 - d3))) } else if d6 >= 0.0 && d5 <= d6 { c } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { add(a, mul(ac, d2 / (d2 - d6))) } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))) } else { let k = 1.0 / (va + vb + vc); add(a, add(mul(ab, vb * k), mul(ac, vc * k))) }
    };
    len(sub(p, q))
}

impl Table {
    fn new(points: &[f32], faces: &[u32], step: f32) -> Result<Self, String> {
        let p = |i: u32| -> Result<V3, String> { let i = i as usize * 3; points.get(i..i + 3).map(|s| [s[0], s[1], s[2]]).ok_or_else(|| "a face of the mesh names a point that is not there".into()) };
        let tris: Vec<[V3; 3]> = faces.as_chunks::<3>().0.iter().map(|f| Ok([p(f[0])?, p(f[1])?, p(f[2])?])).collect::<Result<_, String>>()?;
        if tris.is_empty() { return Err("the mesh has no faces".into()); }
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for t in &tris { for v in t { for k in 0..3 { low[k] = low[k].min(v[k]); high[k] = high[k].max(v[k]); } } }
        let step = step.max((0..3).map(|k| high[k] - low[k]).fold(0.0, f32::max) / 160.0);
        for k in 0..3 { low[k] -= step * 4.0; high[k] += step * 4.0; }
        let n: [usize; 3] = std::array::from_fn(|k| ((high[k] - low[k]) / step).ceil() as usize + 1);
        let mut d = vec![f32::MAX; n[0] * n[1] * n[2]];
        // Exact near the surface, spread outwards from there; inside is found by counting crossings along x.
        crate::par::chunks(&mut d, n[0] * n[1], |z, o| {
            let pz = low[2] + z as f32 * step;
            for t in &tris {
                let (a, b): (V3, V3) = (std::array::from_fn(|k| t[0][k].min(t[1][k]).min(t[2][k])), std::array::from_fn(|k| t[0][k].max(t[1][k]).max(t[2][k])));
                if pz < a[2] - 3.0 * step || pz > b[2] + 3.0 * step { continue; }
                let r = |k: usize| ((((a[k] - low[k]) / step - 3.0).floor().max(0.0)) as usize, ((((b[k] - low[k]) / step + 3.0).ceil()) as usize).min(n[k] - 1));
                let ((x0, x1), (y0, y1)) = (r(0), r(1));
                for y in y0..=y1 { for x in x0..=x1 { let q = [low[0] + x as f32 * step, low[1] + y as f32 * step, pz]; let e = &mut o[y * n[0] + x]; *e = e.min(to_triangle(q, t[0], t[1], t[2])); } }
            }
            for y in 0..n[1] {
                // A hair off the grid, so the ray does not run along an edge.
                let (ry, rz) = (low[1] + (y as f32 + 0.0137) * step, pz + 0.0093 * step);
                let mut hits: Vec<f32> = tris.iter().filter_map(|t| {
                    let e = |a: V3, b: V3| (b[1] - a[1]) * (rz - a[2]) - (b[2] - a[2]) * (ry - a[1]);
                    let (u, v, w) = (e(t[0], t[1]), e(t[1], t[2]), e(t[2], t[0]));
                    if !((u > 0.0 && v > 0.0 && w > 0.0) || (u < 0.0 && v < 0.0 && w < 0.0)) { return None; }
                    let s = u + v + w;
                    Some((t[2][0] * u + t[0][0] * v + t[1][0] * w) / s)
                }).collect();
                hits.sort_by(f32::total_cmp);
                for x in 0..n[0] { let px = low[0] + x as f32 * step; if hits.partition_point(|h| *h < px) % 2 == 1 { let e = &mut o[y * n[0] + x]; *e = if *e == f32::MAX { -1e9 } else { -*e }; } }
            }
        });
        for v in &mut d { if *v == f32::MAX { *v = 3.0 * step; } else if *v == -1e9 { *v = -3.0 * step; } }
        Ok(Table { low, step, n, d })
    }
    fn at(&self, p: V3) -> f32 {
        let g: V3 = std::array::from_fn(|k| (p[k] - self.low[k]) / self.step);
        let c: V3 = std::array::from_fn(|k| g[k].clamp(0.0, self.n[k] as f32 - 1.001));
        let out = len(sub(g, c)) * self.step;
        let i: [usize; 3] = c.map(|v| v as usize);
        let f: V3 = std::array::from_fn(|k| c[k] - i[k] as f32);
        let mut s = 0.0;
        for k in 0..8 { let o = [k & 1, k >> 1 & 1, k >> 2]; let w = (0..3).map(|a| if o[a] == 1 { f[a] } else { 1.0 - f[a] }).product::<f32>(); s += w * self.d[((i[2] + o[2]) * self.n[1] + i[1] + o[1]) * self.n[0] + i[0] + o[0]]; }
        s + out
    }
}

impl Shape {
    pub fn prepare(&mut self, cell: f32) -> Result<(), String> {
        if let Form::Mesh { points, faces } = &self.form { self.table = Some(std::sync::Arc::new(Table::new(points, faces, cell * 0.7)?)); }
        if self.keys.windows(2).any(|k| k[1].t <= k[0].t) { return Err("the keys of a shape must go forward in time".into()); }
        Ok(())
    }
    pub fn pose(&self, t: f32) -> (V3, [f32; 4]) {
        let k = &self.keys;
        if k.is_empty() { return (self.at, self.turn); }
        if t <= k[0].t { return (k[0].at, k[0].turn); }
        let i = k.partition_point(|q| q.t <= t);
        if i == k.len() { let l = k[i - 1]; return (l.at, l.turn); }
        let (a, b) = (k[i - 1], k[i]);
        let f = (t - a.t) / (b.t - a.t);
        let s = if a.turn.iter().zip(&b.turn).map(|(x, y)| x * y).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        let mut q: [f32; 4] = std::array::from_fn(|j| a.turn[j] * (1.0 - f) + b.turn[j] * s * f);
        let l = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        q.iter_mut().for_each(|v| *v /= l);
        (add(mul(a.at, 1.0 - f), mul(b.at, f)), q)
    }
    /// A point of the shape's own space in the world.
    pub fn to_world(&self, p: V3, t: f32) -> V3 { let (at, q) = self.pose(t); add(at, turn(q, p)) }
    pub fn moves(&self) -> bool { self.keys.len() > 1 }
    /// Distance from a point at time `t`, below 0 inside.
    pub fn distance(&self, p: V3, t: f32) -> f32 { let (at, q) = self.pose(t); self.local(turn(back(q), sub(p, at))) }
    fn local(&self, p: V3) -> f32 {
        let boxed = |p: V3, h: V3| { let d: V3 = std::array::from_fn(|k| p[k].abs() - h[k]); len(d.map(|v| v.max(0.0))) + d[0].max(d[1]).max(d[2]).min(0.0) };
        match &self.form {
            Form::Box { half, round } => boxed(p, half.map(|h| (h - round).max(0.0))) - round,
            Form::Tank { half } => -boxed(p, *half),
            Form::Sphere { r } => len(p) - r,
            Form::Plane { normal } => dot(p, unit(*normal)),
            Form::Cylinder { r, half, open } => {
                let q = p[0].hypot(p[2]);
                let solid = |q: f32, y: f32, r: f32, h: f32| { let (a, b) = (q - r, y.abs() - h); a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) };
                if *open > 0.0 { solid(q, p[1], *r, *half).max(-solid(q, p[1] - *open - *half * 0.5, *r - *open, *half * 1.5)) } else { solid(q, p[1], *r, *half) }
            }
            Form::Mesh { .. } => self.table.as_ref().map_or(1e9, |t| t.at(p)),
        }
    }
    pub fn normal(&self, p: V3, t: f32, h: f32) -> V3 { let d = |k: usize, s: f32| { let mut q = p; q[k] += s; self.distance(q, t) }; unit(std::array::from_fn(|k| d(k, h) - d(k, -h))) }
    /// How fast the shape's own material moves at a point.
    pub fn velocity(&self, p: V3, t: f32) -> V3 {
        if !self.moves() { return [0.0; 3]; }
        let h = 1.0 / 2000.0;
        let (a, q) = self.pose(t);
        let (b, r) = self.pose(t + h);
        mul(sub(add(b, turn(r, turn(back(q), sub(p, a)))), p), 1.0 / h)
    }
    /// A box in the world that holds the shape at time t, or None when it has no end.
    pub fn bounds(&self, t: f32) -> Option<(V3, V3)> {
        let (at, q) = self.pose(t);
        let (lo, hi): (V3, V3) = match &self.form {
            Form::Box { half, .. } => (half.map(|v| -v), *half),
            Form::Sphere { r } => ([-r; 3], [*r; 3]),
            Form::Cylinder { r, half, .. } => ([-r, -half, -r], [*r, *half, *r]),
            Form::Mesh { points, .. } => points.as_chunks::<3>().0.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), v| (std::array::from_fn(|k| a[k].min(v[k])), std::array::from_fn(|k| b[k].max(v[k])))),
            _ => return None,
        };
        let c = (0..8).map(|k| add(at, turn(q, [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }])));
        Some(c.fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), v| (std::array::from_fn(|k| a[k].min(v[k])), std::array::from_fn(|k| b[k].max(v[k])))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shape(j: &str) -> Shape { let mut s: Shape = serde_json::from_str(j).unwrap(); s.prepare(0.05).unwrap(); s }

    #[test]
    fn distances_and_motion() {
        let b = shape(r#"{"form":{"box":{"half":[1,1,1]}},"at":[2,0,0]}"#);
        assert!((b.distance([4.0, 0.0, 0.0], 0.0) - 1.0).abs() < 1e-6 && (b.distance([2.0, 0.5, 0.0], 0.0) + 0.5).abs() < 1e-6);
        let s = shape(r#"{"form":{"sphere":{"r":0.5}},"keys":[{"t":0,"at":[0,0,0]},{"t":2,"at":[4,0,0]}]}"#);
        assert!((s.distance([2.0, 0.0, 0.0], 1.0) + 0.5).abs() < 1e-5 && (s.velocity([2.0, 0.0, 0.0], 1.0)[0] - 2.0).abs() < 1e-2);
        let cup = shape(r#"{"form":{"cylinder":{"r":1,"half":1,"open":0.1}}}"#);
        assert!(cup.distance([0.0, 0.0, 0.0], 0.0) > 0.0 && cup.distance([0.95, 0.0, 0.0], 0.0) < 0.0 && cup.distance([0.0, -0.95, 0.0], 0.0) < 0.0 && cup.distance([0.0, 0.99, 0.0], 0.0) > 0.0);
    }

    #[test]
    fn a_mesh_knows_its_inside() {
        // An octahedron: |x| + |y| + |z| = 1.
        let s = shape(r#"{"form":{"mesh":{"points":[1,0,0,-1,0,0,0,1,0,0,-1,0,0,0,1,0,0,-1],"faces":[0,2,4,2,1,4,1,3,4,3,0,4,2,0,5,1,2,5,3,1,5,0,3,5]}}}"#);
        for p in [[0.0, 0.0, 0.0], [0.3, 0.3, 0.2], [0.6, 0.5, 0.4], [0.9, 0.0, 0.0f32]] {
            let want = (p[0].abs() + p[1].abs() + p[2].abs() - 1.0) / 3f32.sqrt();
            let got = s.distance(p, 0.0);
            assert!((got - want).abs() < 0.04 || (want < -0.1 && got < -0.08), "{p:?}: {got} {want}");
        }
    }
}
