//! Steadying a shot: the picture's own movement from frame to frame is measured, the wanted path is a calm
//! version of it, and every frame is moved by the difference.

use crate::lin::{inverse, mul, through, M3, ONE};
use crate::track::{agree, Trail};
use crate::Colour;

/// The movement of the whole picture from each frame to the next. None where it could not be told (a cut).
pub fn steps(trails: &[Trail], frames: usize) -> Vec<Option<M3>> {
    kinema_sim::par::map(frames.saturating_sub(1), |f| {
        let (a, b): (Vec<[f64; 2]>, Vec<[f64; 2]>) = trails.iter().filter_map(|t| Some((t.on(f)?.map(f64::from), t.on(f + 1)?.map(f64::from)))).unzip();
        let (h, ok) = agree(&a, &b, 1.0, f as u64 * 77 + 3)?;
        (ok.iter().filter(|o| **o).count() >= 8).then_some(h)
    })
}

pub struct Plan { /** From a place in the steady picture to the place in the frame. */ pub to_source: Vec<M3>, /** How much is cut off for no edge to show, 1 nothing. */ pub zoom: f64, pub before: f64, pub after: f64 }

/// `calm`: seconds over which shakes are smoothed. 0 locks the shot to its middle frame, as if on a tripod.
pub fn plan(steps: &[Option<M3>], w: usize, h: usize, fps: f64, calm: f64, most_zoom: f64) -> Plan {
    let n = steps.len() + 1;
    let step = |f: usize| steps[f].unwrap_or(ONE);
    let mut to_source = Vec::with_capacity(n);
    if calm <= 0.0 {
        let mid = n / 2;
        let mut to = vec![ONE; n];
        for f in (0..mid).rev() { to[f] = mul(&inverse(&step(f)).unwrap_or(ONE), &to[f + 1]); }
        for f in mid..n - 1 { to[f + 1] = mul(&step(f), &to[f]); }
        to_source = to;
    } else {
        let sigma = (calm * fps).max(0.5);
        let r = (sigma * 2.5).ceil() as usize;
        for f in 0..n {
            // The mean of where the neighbours would put this frame.
            let mut s = [[0.0; 3]; 3];
            let mut all = 0.0;
            let mut add = |m: &M3, d: usize| { let g = (-((d * d) as f64) / (2.0 * sigma * sigma)).exp(); let k = m[2][2]; for i in 0..3 { for j in 0..3 { s[i][j] += g * m[i][j] / k; } } all += g; };
            add(&ONE, 0);
            let mut m = ONE;
            // Past the ends the shot is thought to go on as it came, or it would brake there.
            let on = |i: isize| { let l = steps.len() as isize; let i = if i < 0 { -1 - i } else if i >= l { 2 * l - 1 - i } else { i }; step(i.clamp(0, l - 1) as usize) };
            for d in 1..=r { m = mul(&on((f + d) as isize - 1), &m); add(&m, d); }
            let mut m = ONE;
            for d in 1..=r { let Some(i) = inverse(&on(f as isize - d as isize)) else { break }; m = mul(&i, &m); add(&m, d); }
            let s = s.map(|r| r.map(|v| v / all));
            to_source.push(inverse(&s).unwrap_or(ONE));
        }
    }
    // Zoom in until no frame shows its edge.
    let (cx, cy) = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
    let fits = |z: f64| to_source.iter().all(|m| (0..8).all(|k| { let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)][k]; let q = through(m, [cx + (x * (w as f64 - 1.0) - cx) / z, cy + (y * (h as f64 - 1.0) - cy) / z]); q[0] >= -0.5 && q[1] >= -0.5 && q[0] <= w as f64 - 0.5 && q[1] <= h as f64 - 0.5 }));
    let mut zoom = 1.0;
    while zoom < most_zoom && !fits(zoom) { zoom += 0.005; }
    let z: M3 = [[1.0 / zoom, 0.0, cx - cx / zoom], [0.0, 1.0 / zoom, cy - cy / zoom], [0.0, 0.0, 1.0]];
    // Shake: how much the middle of the picture jumps about its own path.
    let jump = |at: &dyn Fn(usize) -> M3| -> f64 { let c: Vec<[f64; 2]> = (0..n - 1).map(|f| { let p = through(&at(f), [cx, cy]); [p[0] - cx, p[1] - cy] }).collect(); let s: f64 = c.windows(2).map(|w| (w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sum(); (s / c.len().max(2) as f64).sqrt() };
    let before = jump(&|f| step(f));
    let after = jump(&|f| mul(&inverse(&to_source[f + 1]).unwrap_or(ONE), &mul(&step(f), &to_source[f])));
    Plan { to_source: to_source.iter().map(|m| mul(m, &z)).collect(), zoom, before, after }
}

/// Draw a frame through a map from the new picture to the old one.
pub fn draw(c: &Colour, to_source: &M3) -> Colour { let (w, h) = (c.w(), c.h()); Colour::build(w, h, |x, y| { let q = through(to_source, [x as f64, y as f64]); if q[0] < -1.0 || q[1] < -1.0 || q[0] > w as f64 || q[1] > h as f64 { return [0.0; 3]; } std::array::from_fn(|k| c.c[k].fine(q[0] as f32, q[1] as f32).clamp(0.0, 1.0)) }) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::{tests::scene, trails};
    #[test]
    fn shakes_go_and_the_pan_stays() {
        let shake = |f: usize| { let t = f as f64; [1.5 * t + 3.0 * (t * 2.1).sin() + 2.0 * (t * 3.7).cos(), 2.5 * (t * 2.6).sin() + 1.5 * (t * 4.4).cos()] };
        let look = |f: usize| scene(320, 200, |x, y| { let s = shake(f); (x + s[0], y + s[1]) });
        let tr = trails(40, &mut |f| look(f), 160, &|_, _, _| true);
        let p = plan(&steps(&tr, 40), 320, 200, 24.0, 0.35, 1.4);
        assert!(p.after < p.before * 0.12, "{:.2} -> {:.2}", p.before, p.after);
        assert!(p.zoom > 1.02 && p.zoom < 1.12, "{}", p.zoom);
        // Watched: what stands still in the scene glides evenly.
        let at: Vec<f64> = (8..32).map(|f| { let m = inverse(&p.to_source[f]).unwrap(); through(&m, [200.0 - shake(f)[0], 100.0 - shake(f)[1]])[0] }).collect();
        let v: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        assert!((mean + 1.5 * p.zoom).abs() < 0.12 && v.iter().all(|x| (x - mean).abs() < 0.6), "{mean} {v:?}");
        let lock = plan(&steps(&tr, 40), 320, 200, 24.0, 0.0, 2.0);
        assert!(lock.after < 0.12, "{}", lock.after);
    }
}
