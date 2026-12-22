//! Ground rises, rivers cut it, slopes slide.
use crate::{grid::{flow, Grid}, noise::{fbm, grad, smooth}, Spec};
use kinema_sim::par;

/// How fast the ground rises at a place (0 to 1), or below 0 for sea: how far out, as a share of the square.
pub fn rise(s: &Spec, u: f32, v: f32) -> f32 {
    let (wx, wy) = (fbm(u * 2.3, v * 2.3, 4, s.seed + 50) * 0.22, fbm(u * 2.3 + 7.0, v * 2.3, 4, s.seed + 51) * 0.22); let (a, b) = (u + wx, v + wy);
    match s.kind.as_str() {
        "coast" => { let land = 0.62 - v + fbm(u * 3.1 + 3.0, 0.3 + v * 0.9, 5, s.seed + 9) * 0.3; if land < 0.0 { land } else { (0.6 + 0.9 * fbm(a * 3.2, b * 3.2, 3, s.seed)).clamp(0.12, 1.3) * (0.45 + 0.55 * smooth(0.0, 0.5, land)) } }
        "island" => { let land = 0.33 - (u - 0.5).hypot(v - 0.5) + fbm(u * 3.0, v * 3.0, 5, s.seed + 9) * 0.22; if land < 0.0 { land } else { smooth(-0.05, 0.3, land) * (0.55 + 0.6 * fbm(a * 3.0, b * 3.0, 3, s.seed)).max(0.1) } }
        "canyon" => 0.9 + 0.1 * fbm(a * 3.0, b * 3.0, 3, s.seed),
        "hills" => 0.55 + 0.5 * fbm(a * 3.4, b * 3.4, 3, s.seed),
        _ => { let r = 1.0 - (grad(a * 1.9, b * 1.9, s.seed) * 1.6).abs(); (0.25 + 0.75 * r * r + 0.25 * fbm(a * 4.0, b * 4.0, 3, s.seed + 3)).max(0.08) }
    }
}
/// How hard the rock is at a height: layers, a little bent. 1 is usual.
fn hardness(s: &Spec, u: f32, v: f32, h: f32) -> f32 {
    let patch = 1.0 + 0.35 * fbm(u * 6.0, v * 6.0, 3, s.seed + 21); if s.layers <= 0.0 { return patch; }
    let t = h / (s.height * 0.09) + 1.3 * fbm(u * 2.0, v * 2.0, 2, s.seed + 22) + (u - 0.5) * if s.kind == "canyon" { 0.5 } else { 6.0 }; let bed = grad(t, 0.5, s.seed + 23) * 0.75 + grad(t * 2.7, 9.5, s.seed + 24) * 0.45; patch * (bed * 2.2 * s.layers).exp()
}

struct Step<'a> { up: &'a Grid, hard: &'a Grid, dt: f32, gain: f32, talus: f32, soft: f32, hill: f32 }
fn step(g: &mut Grid, o: &Step, out: &(dyn Fn(usize) -> bool + Sync), seed: u32) {
    let n = g.n; let f = flow(g, out, seed); let c = g.cell;
    for i in &f.order {
        let i = *i as usize; let t = f.to[i] as usize; if t == i { continue; }
        let d = if i % n != t % n && i / n != t / n { c * std::f32::consts::SQRT_2 } else { c }; let low = g.v[t]; let h = g.v[i] + o.dt * o.gain * o.up.v[i].max(0.0); if h <= low { g.v[i] = low + 1e-4 * d; continue; }
        let k = o.dt * (f.area[i] + o.hill * o.hill).sqrt() / (d * o.hard.v[i]); let steep = o.talus * (0.75 + 0.35 * o.hard.v[i].min(3.5)); g.v[i] = ((h + k * low) / (1.0 + k)).min(low + d * steep);
    }
    if o.soft > 0.0 { let src = g.v.clone(); par::chunks(&mut g.v, n, |y, row| for (x, v) in row.iter_mut().enumerate() { let i = y * n + x; if out(i) { continue; } let q = |x: usize, y: usize| src[y * n + x]; let m = (q(x.max(1) - 1, y) + q((x + 1).min(n - 1), y) + q(x, y.max(1) - 1) + q(x, (y + 1).min(n - 1))) / 4.0; *v += (m - src[i]) * o.soft; }); }
}

/// Even ground of even rock, cut for a long time: what the numbers can be checked on.
pub fn plain(n: usize, cell: f32) -> Grid { let mut g = Grid::new(n, cell, |x, y| crate::noise::unit(x as i32, y as i32, 5) + y as f32 * 0.01); let (up, hard) = (Grid::new(n, cell, |_, _| 1.0), Grid::new(n, cell, |_, _| 1.0)); for i in 0..220 { step(&mut g, &Step { up: &up, hard: &hard, dt: 0.5, gain: 1.0, talus: 1e9, soft: 0.0, hill: 0.0 }, &|i| i < n, i); } g }

/// The ground, and how hard its rock is.
pub fn carve(s: &Spec, sea: bool) -> (Grid, Grid) {
    let mut n = s.cells + 1; let mut sizes = vec![n]; while n > 200 { n = (n - 1) / 2 + 1; sizes.push(n); } sizes.reverse();
    let field = |n: usize| Grid::new(n, s.size / (n - 1) as f32, |x, y| rise(s, x as f32 / (n - 1) as f32, y as f32 / (n - 1) as f32));
    let mut up = field(sizes[0]); let mut g = Grid::new(n, up.cell, |x, y| { let i = y * n + x; if up.v[i] < 0.0 { up.v[i] * s.height * 0.2 } else { s.height * 0.02 * (1.0 + fbm(x as f32 * 0.09, y as f32 * 0.09, 4, s.seed + 5)) } }); let mut gain = s.height * 0.4; let mut hard = Grid::new(n, up.cell, |_, _| 1.0);
    for (l, n) in sizes.iter().copied().enumerate() {
        if l > 0 { up = field(n);
            // Slopes that slide only know eight directions; bending the square between sizes lets ridges curve, and the next steps settle it.
            let old = g.finer(n); let (a, sd) = (if l == 1 { 9.0 } else if l == 2 { 7.0 } else { 3.0 }, s.seed + 80 + 2 * l as u32); g = Grid::new(n, old.cell, |x, y| { let (u, v) = (x as f32 / 34.0, y as f32 / 34.0); let e = smooth(0.0, 24.0, x.min(y).min(n - 1 - x).min(n - 1 - y) as f32); old.at(x as f32 + e * a * fbm(u, v, 3, sd), y as f32 + e * a * fbm(u, v, 3, sd + 1)) }); let c = g.cell; for (i, v) in g.v.iter_mut().enumerate() { if up.v[i] >= 0.0 { *v += c * 0.25 * grad((i % n) as f32 * 0.37, (i / n) as f32 * 0.37, s.seed + 60 + l as u32); } } }
        let upr = &up; let drains = s.drains.as_bytes(); let out = move |i: usize| { let (x, y) = (i % n, i / n); if sea { return upr.v[i] < 0.0; } (y == 0 && drains.contains(&b'n')) || (y == n - 1 && drains.contains(&b's')) || (x == n - 1 && drains.contains(&b'e')) || (x == 0 && drains.contains(&b'w')) };
        if sea { for i in 0..n * n { if up.v[i] < 0.0 { g.v[i] = up.v[i] * s.height * 0.2; } } }
        let grown = s.age; let (steps, dt) = match l { 0 => (70, 0.18 * grown), 1 => (30, 0.1 * grown), 2 => (14, 0.06), 3 => (8, 0.04), _ => (5, 0.025) };
        for i in 0..steps {
            if i % 4 == 0 { let gr = &g; let sz = (n - 1) as f32; hard = Grid::new(n, g.cell, |x, y| hardness(s, x as f32 / sz, y as f32 / sz, gr.v[y * n + x])); }
            step(&mut g, &Step { up: &up, hard: &hard, dt, gain, talus: s.talus.to_radians().tan(), soft: s.soft * 0.25, hill: 25.0 + 120.0 * s.soft }, &out, s.seed.wrapping_mul(977).wrapping_add((l * 100 + i) as u32));
            // The rise is set so the tops come out as high as asked.
            if l < 2 { let mut top: Vec<f32> = g.v.iter().step_by(7).copied().collect(); let k = top.len() - 1 - top.len() / 2000; let t = *top.select_nth_unstable_by(k, f32::total_cmp).1; gain *= (s.height / t.max(1.0)).clamp(0.5, 2.0).powf(0.35); }
        }
    }
    // The last steps leave noise of one cell; and the tops are put to the height asked for.
    let top = g.v.iter().fold(1.0f32, |a, b| a.max(*b)); let k = s.height / top; for v in &mut g.v { if *v > 0.0 { *v *= k; } } (g, hard)
}
