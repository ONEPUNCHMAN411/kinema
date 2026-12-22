//! Finds the same spots in photographs taken from very different places: corners of light with a size and a direction, each told
//! by the slopes around it (Lowe 2004), compared by the square root of their numbers (Arandjelovic and Zisserman 2012).
use crate::{plane::Plane, solve::two, track::Trail};
use kinema_sim::par;

#[derive(Clone)]
pub struct Mark { pub at: [f32; 2], pub size: f32, pub turn: f32, pub tells: [u8; 128] }

const PER: usize = 3; // sizes to a doubling
pub fn marks(p: &Plane, most: usize) -> Vec<Mark> {
    let mut out: Vec<(f32, Mark)> = Vec::new(); let k = 2f32.powf(1.0 / PER as f32); let mut base = p.blur((1.6f32 * 1.6 - 0.5 * 0.5).sqrt()); let mut scale = 1.0f32;
    while base.w.min(base.h) >= 24 {
        let mut g = vec![base.clone()]; for i in 1..PER + 3 { let s = 1.6 * k.powi(i as i32 - 1); g.push(g[i - 1].blur(s * (k * k - 1.0).sqrt())); }
        let (w, h) = (base.w, base.h); let d: Vec<Vec<f32>> = (1..g.len()).map(|i| g[i].v.iter().zip(&g[i - 1].v).map(|(a, b)| a - b).collect()).collect();
        for s in 1..=PER {
            let rows: Vec<Vec<(f32, Mark)>> = par::map(h, |y| { let mut row = Vec::new(); if y < 5 || y >= h - 5 { return row; } for x in 5..w - 5 {
                let i = y * w + x; let v = d[s][i]; if v.abs() < 0.006 { continue; } let top = v > 0.0; let mut peak = true; 'all: for l in s - 1..=s + 1 { for yy in y - 1..=y + 1 { for xx in x - 1..=x + 1 { let q = d[l][yy * w + xx]; if (l != s || yy != y || xx != x) && (if top { q >= v } else { q <= v }) { peak = false; break 'all; } } } } if !peak { continue; }
                // The peak of a curve through the 27 numbers.
                let f = |l: usize, dx: isize, dy: isize| d[l][((y as isize + dy) as usize) * w + (x as isize + dx) as usize]; let gr = [(f(s, 1, 0) - f(s, -1, 0)) / 2.0, (f(s, 0, 1) - f(s, 0, -1)) / 2.0, (f(s + 1, 0, 0) - f(s - 1, 0, 0)) / 2.0]; let (xx, yy, ss) = (f(s, 1, 0) + f(s, -1, 0) - 2.0 * v, f(s, 0, 1) + f(s, 0, -1) - 2.0 * v, f(s + 1, 0, 0) + f(s - 1, 0, 0) - 2.0 * v); let xy = (f(s, 1, 1) - f(s, -1, 1) - f(s, 1, -1) + f(s, -1, -1)) / 4.0; let xs = (f(s + 1, 1, 0) - f(s + 1, -1, 0) - f(s - 1, 1, 0) + f(s - 1, -1, 0)) / 4.0; let ys = (f(s + 1, 0, 1) - f(s + 1, 0, -1) - f(s - 1, 0, 1) + f(s - 1, 0, -1)) / 4.0;
                let (tr, dt) = (xx + yy, xx * yy - xy * xy); if dt <= 0.0 || tr * tr * 10.0 >= 121.0 * dt { continue; } let m = [[f64::from(xx), f64::from(xy), f64::from(xs)], [f64::from(xy), f64::from(yy), f64::from(ys)], [f64::from(xs), f64::from(ys), f64::from(ss)]]; let Some(inv) = crate::lin::inverse(&m) else { continue }; let o = crate::lin::apply(&inv, gr.map(|v| -f64::from(v))).map(|v| v as f32); if o.iter().any(|v| v.abs() > 0.9) { continue; } let val = v + 0.5 * (gr[0] * o[0] + gr[1] * o[1] + gr[2] * o[2]); if val.abs() < 0.008 { continue; }
                let (px, py) = (x as f32 + o[0], y as f32 + o[1]); let sg = 1.6 * k.powf(s as f32 + o[2]); let im = &g[s]; let slope = |a: isize, b: isize| -> (f32, f32) { let (a, b) = (a.clamp(1, w as isize - 2), b.clamp(1, h as isize - 2)); (im.at(a + 1, b) - im.at(a - 1, b), im.at(a, b + 1) - im.at(a, b - 1)) };
                let mut hist = [0f32; 36]; let r = (4.5 * sg).round() as isize; for b in -r..=r { for a in -r..=r { let q = (a * a + b * b) as f32; if q > (r * r) as f32 { continue; } let (gx, gy) = slope(x as isize + a, y as isize + b); let an = gy.atan2(gx).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 36.0; hist[an as usize % 36] += gx.hypot(gy) * (-q / (2.0 * (1.5 * sg).powi(2))).exp(); } } for _ in 0..3 { let c = hist; for i in 0..36 { hist[i] = (c[(i + 35) % 36] + c[i] * 2.0 + c[(i + 1) % 36]) / 4.0; } } let high = hist.iter().fold(0.0f32, |a, b| a.max(*b));
                for i in 0..36 { let (l, c, n) = (hist[(i + 35) % 36], hist[i], hist[(i + 1) % 36]); if c < 0.8 * high || c <= l || c < n { continue; } let turn = (i as f32 + 0.5 + 0.5 * (l - n) / (l - 2.0 * c + n)) / 36.0 * std::f32::consts::TAU; let (sn, cs) = turn.sin_cos(); let cell = 3.0 * sg; let r = (cell * 2.5 * std::f32::consts::SQRT_2).ceil() as isize; let mut t = [0f32; 128];
                    for b in -r..=r { for a in -r..=r { let (dx, dy) = (x as f32 + a as f32 - px, y as f32 + b as f32 - py); let (u, v) = ((cs * dx + sn * dy) / cell + 1.5, (-sn * dx + cs * dy) / cell + 1.5); if u <= -1.0 || v <= -1.0 || u >= 4.0 || v >= 4.0 { continue; } let (gx, gy) = slope(x as isize + a, y as isize + b); let mag = gx.hypot(gy) * (-((u - 1.5).powi(2) + (v - 1.5).powi(2)) / 8.0).exp(); let o = (gy.atan2(gx) - turn).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 8.0; let (u0, v0, o0) = (u.floor(), v.floor(), o.floor()); let (fu, fv, fo) = (u - u0, v - v0, o - o0); for (iu, wu) in [(u0, 1.0 - fu), (u0 + 1.0, fu)] { if !(0.0..4.0).contains(&iu) { continue; } for (iv, wv) in [(v0, 1.0 - fv), (v0 + 1.0, fv)] { if !(0.0..4.0).contains(&iv) { continue; } for (io, wo) in [(o0 as usize % 8, 1.0 - fo), ((o0 as usize + 1) % 8, fo)] { t[(iv as usize * 4 + iu as usize) * 8 + io] += mag * wu * wv * wo; } } } } }
                    let l = t.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9); for v in &mut t { *v = (*v / l).min(0.2); } let l = t.iter().sum::<f32>().max(1e-9); let mut tells = [0u8; 128]; for (o, v) in tells.iter_mut().zip(&t) { *o = ((v / l).sqrt() * 512.0).min(255.0) as u8; } row.push((val.abs(), Mark { at: [px * scale, py * scale], size: sg * scale, turn, tells })); }
            } row }); out.extend(rows.into_iter().flatten());
        }
        let b = &g[PER]; base = Plane::build(b.w.div_ceil(2), b.h.div_ceil(2), |x, y| b.v[2 * y * b.w + 2 * x]); scale *= 2.0;
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0)); out.truncate(most); out.into_iter().map(|m| m.1).collect()
}
/// Pairs that are each other's best and clearly better than the next.
pub fn pairs(a: &[Mark], b: &[Mark]) -> Vec<(u32, u32)> {
    if a.len() < 2 || b.len() < 2 { return vec![]; } let dot = |x: &[u8; 128], y: &[u8; 128]| -> i32 { let mut s = 0i32; for k in 0..128 { s += i32::from(x[k]) * i32::from(y[k]); } s }; let full = 512.0f32 * 512.0; let mut back = vec![(0i32, u32::MAX); b.len()]; let mut fore = Vec::with_capacity(a.len());
    for (i, x) in a.iter().enumerate() { let (mut p, mut q, mut at) = (0, 0, 0); for (j, y) in b.iter().enumerate() { let d = dot(&x.tells, &y.tells); if d > p { q = p; p = d; at = j; } else if d > q { q = d; } if d > back[j].0 { back[j] = (d, i as u32); } } fore.push((p, q, at)); }
    let far = |d: i32| (2.0 - 2.0 * (d as f32 / full).min(1.0)).max(1e-6); fore.iter().enumerate().filter(|(i, (p, q, at))| back[*at].1 == *i as u32 && far(*p) < 0.66 * far(*q) && far(*p) < 0.5).map(|(i, f)| (i as u32, f.2 as u32)).collect()
}
/// Spots followed through a heap of photographs, whatever their order: what `solve` needs. `focal` is a guess in pixels, for telling
/// true pairs from chance. Also says how many pairs every two pictures share.
pub fn trails(all: &[Vec<Mark>], w: usize, h: usize, focal: f64) -> (Vec<Trail>, Vec<(usize, usize, usize)>) {
    let n = all.len(); let list: Vec<(usize, usize)> = (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))).collect(); let c = [(w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0]; let dir = |m: &Mark| [(f64::from(m.at[0]) - c[0]) / focal, (f64::from(m.at[1]) - c[1]) / focal];
    let raw: Vec<Vec<(u32, u32)>> = par::map(list.len(), |k| pairs(&all[list[k].0], &all[list[k].1])); let good: Vec<Vec<(u32, u32)>> = raw.iter().zip(&list).map(|(p, (a, b))| { if p.len() < 16 { return vec![]; } let (x, y): (Vec<_>, Vec<_>) = p.iter().map(|(i, j)| (dir(&all[*a][*i as usize]), dir(&all[*b][*j as usize]))).unzip(); let Some(ok) = two_ok(&x, &y, 4.0 / focal) else { return vec![] }; if ok.len() < 14 || ok.len() * 4 < p.len() { return vec![]; } ok.into_iter().map(|i| p[i]).collect() }).collect();
    // Chains of pairs are one spot; a chain that holds two marks of one picture has a mistake in it.
    let start: Vec<usize> = all.iter().scan(0, |s, m| { let v = *s; *s += m.len(); Some(v) }).collect(); let total: usize = all.iter().map(Vec::len).sum(); let mut up: Vec<u32> = (0..total as u32).collect(); fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
    for (p, (a, b)) in good.iter().zip(&list) { for (i, j) in p { let (x, y) = (root(&mut up, (start[*a] + *i as usize) as u32), root(&mut up, (start[*b] + *j as usize) as u32)); if x != y { up[x.max(y) as usize] = x.min(y); } } }
    let mut group: std::collections::HashMap<u32, Vec<(usize, usize)>> = std::collections::HashMap::new(); for (v, m) in all.iter().enumerate() { for i in 0..m.len() { let r = root(&mut up, (start[v] + i) as u32); group.entry(r).or_default().push((v, i)); } }
    let mut keys: Vec<u32> = group.iter().filter(|g| g.1.len() >= 2).map(|g| *g.0).collect(); keys.sort_unstable(); let mut out = Vec::new(); for k in keys { let g = &group[&k]; let mut at = vec![[f32::NAN; 2]; n]; let mut twice = false; for (v, i) in g { let q = all[*v][*i].at; if at[*v][0].is_finite() && (at[*v][0] - q[0]).hypot(at[*v][1] - q[1]) > 3.0 { twice = true; } at[*v] = q; } if !twice { out.push(Trail { start: 0, at }); } }
    (out, good.iter().zip(&list).filter(|(p, _)| !p.is_empty()).map(|(p, (a, b))| (*a, *b, p.len())).collect())
}
fn two_ok(a: &[[f64; 2]], b: &[[f64; 2]], off: f64) -> Option<Vec<usize>> { two(a, b, off).map(|t| t.2) }
