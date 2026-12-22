//! Animated roto shapes: closed Bezier paths with exact edge coverage, feather and motion blur.

use crate::image::Image;
use serde_json::Value;

type V2 = [f64; 2];

/// A point with its incoming and outgoing handles, all in absolute pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub at: V2,
    pub enter: V2,
    pub leave: V2,
}

#[derive(Debug, Clone)]
pub struct Shape {
    /// The same number of points on every key, sorted by frame.
    pub keys: Vec<(f64, Vec<Point>)>,
    pub subtract: bool,
    pub opacity: f64,
    pub feather: f64,
}

fn number(v: &Value) -> Result<f64, String> {
    v.as_f64().filter(|n| n.is_finite()).ok_or_else(|| format!("`{v}` is not a number"))
}

/// `[x, y]` is a corner; `[x, y, in_dx, in_dy, out_dx, out_dy]` adds handles relative to the point.
fn parse_points(v: &Value) -> Result<Vec<Point>, String> {
    let list = v.as_array().filter(|a| a.len() >= 3).ok_or("a roto shape needs at least three points")?;
    list.iter()
        .map(|p| {
            let n: Vec<f64> = p.as_array().ok_or("a roto point is a list of numbers")?.iter().map(number).collect::<Result<_, _>>()?;
            match n[..] {
                [x, y] => Ok(Point { at: [x, y], enter: [x, y], leave: [x, y] }),
                [x, y, a, b, c, d] => Ok(Point { at: [x, y], enter: [x + a, y + b], leave: [x + c, y + d] }),
                _ => Err("a roto point has 2 or 6 numbers".into()),
            }
        })
        .collect()
}

/// Where a followed point or surface was, frame by frame.
struct Track { rows: Vec<(f64, [[f64; 3]; 3])> }
impl Track {
    /// What `kin footage track` and `kin footage plane` write.
    fn parse(text: &str, name: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
        let keys = v["keys"].as_array().ok_or_else(|| format!("{name} has no keys: it is not a track"))?;
        let rows = keys.iter().filter_map(|k| {
            if let Some(a) = k.as_array() { let (f, x, y) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?); return Some((f, [[1.0, 0.0, x], [0.0, 1.0, y], [0.0, 0.0, 1.0]])); }
            let m = k["map"].as_array()?;
            let mut o = [[0.0; 3]; 3];
            for (r, row) in o.iter_mut().enumerate() { for (c, v) in row.iter_mut().enumerate() { *v = m.get(r)?.get(c)?.as_f64()?; } }
            Some((k["frame"].as_f64()?, o))
        }).collect::<Vec<_>>();
        if rows.is_empty() { Err(format!("{name} has no frames")) } else { Ok(Track { rows }) }
    }
    fn at(&self, f: f64) -> [[f64; 3]; 3] { let i = self.rows.partition_point(|r| r.0 < f).min(self.rows.len() - 1); if i > 0 && (self.rows[i - 1].0 - f).abs() < (self.rows[i].0 - f).abs() { self.rows[i - 1].1 } else { self.rows[i].1 } }
}
pub(crate) fn undo(a: &[[f64; 3]; 3]) -> [[f64; 3]; 3] { let c = |i: usize, j: usize| { let (p, q) = ((i + 1) % 3, (i + 2) % 3); let (r, s) = ((j + 1) % 3, (j + 2) % 3); a[p][r] * a[q][s] - a[p][s] * a[q][r] }; let d = a[0][0] * c(0, 0) + a[0][1] * c(0, 1) + a[0][2] * c(0, 2); std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / d)) }
pub(crate) fn send(m: &[[f64; 3]; 3], p: V2) -> V2 { let w = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2]; [(m[0][0] * p[0] + m[0][1] * p[1] + m[0][2]) / w, (m[1][0] * p[0] + m[1][1] * p[1] + m[1][2]) / w] }
/// The four corners of a followed surface at a frame.
pub(crate) fn corners(text: &str, name: &str, frame: f64) -> Result<[V2; 4], String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
    let keys: Vec<(f64, [V2; 4])> = v["keys"].as_array().map(|k| k.iter().filter_map(|k| { let c = k["corners"].as_array()?; let p = |i: usize| Some([c.get(i)?.get(0)?.as_f64()?, c.get(i)?.get(1)?.as_f64()?]); Some((k["frame"].as_f64()?, [p(0)?, p(1)?, p(2)?, p(3)?])) }).collect()).unwrap_or_default();
    keys.iter().min_by(|a, b| (a.0 - frame).abs().total_cmp(&(b.0 - frame).abs())).map(|k| k.1).ok_or_else(|| format!("{name} has no corners: kin footage plane writes them"))
}

impl Shape {
    /// `text` reads a file named by `follow`: the shape then rides on what was tracked. `on` is the frame it was drawn on.
    pub fn load(v: &Value, text: &dyn Fn(&str) -> Result<String, String>) -> Result<Self, String> {
        let mut plain = v.clone();
        let (follow, on) = match plain.as_object_mut() { Some(o) => (o.remove("follow"), o.remove("on")), None => (None, None) };
        let mut s = Self::parse(&plain)?;
        let Some(f) = follow else { return Ok(s) };
        let name = f.as_str().ok_or("`follow` names a file from kin footage track or plane")?;
        let t = Track::parse(&text(name)?, name)?;
        let on = on.map_or(Ok(t.rows[0].0), |v| number(&v))?;
        let home = undo(&t.at(on));
        s.keys = t.rows.iter().map(|(f, m)| (*f, s.at(*f).iter().map(|p| { let go = |q: V2| send(m, send(&home, q)); Point { at: go(p.at), enter: go(p.enter), leave: go(p.leave) } }).collect())).collect();
        Ok(s)
    }
    pub fn parse(v: &Value) -> Result<Self, String> {
        let o = v.as_object().ok_or("a roto shape is an object")?;
        for k in o.keys() {
            if !["points", "keys", "mode", "opacity", "feather", "name"].contains(&k.as_str()) {
                return Err(format!("roto shape has no field `{k}` (use points or keys, follow, on, mode, opacity, feather, name)"));
            }
        }
        let mut keys = match (o.get("points"), o.get("keys").and_then(Value::as_array)) {
            (Some(p), None) => vec![(0.0, parse_points(p)?)],
            (None, Some(k)) if !k.is_empty() => k
                .iter()
                .map(|k| Ok((number(&k["frame"]).map_err(|_| "a roto key needs a frame number")?, parse_points(&k["points"])?)))
                .collect::<Result<Vec<_>, String>>()?,
            _ => return Err("a roto shape needs `points`, or `keys` with a frame and points each".into()),
        };
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        if keys.windows(2).any(|w| w[0].1.len() != w[1].1.len()) {
            return Err("every key of a roto shape needs the same number of points".into());
        }
        if keys.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err("two roto keys share a frame".into());
        }
        let opt = |k: &str, d: f64| o.get(k).map_or(Ok(d), number);
        Ok(Shape {
            keys,
            subtract: match o.get("mode").and_then(Value::as_str).unwrap_or("add") {
                "add" => false,
                "subtract" => true,
                m => return Err(format!("roto mode is add or subtract, not `{m}`")),
            },
            opacity: opt("opacity", 1.0)?.clamp(0.0, 1.0),
            feather: opt("feather", 0.0)?.max(0.0),
        })
    }

    /// The path at a frame. Between keys, points follow a Catmull-Rom curve through time, so a shape
    /// keyed every few frames moves smoothly instead of ticking.
    pub fn at(&self, frame: f64) -> Vec<Point> {
        let n = self.keys.len();
        let i = self.keys.partition_point(|k| k.0 <= frame);
        if i == 0 || i == n {
            return self.keys[i.min(n - 1)].1.clone();
        }
        let (k1, k2) = (&self.keys[i - 1], &self.keys[i]);
        let (k0, k3) = (&self.keys[i.saturating_sub(2)], &self.keys[(i + 1).min(n - 1)]);
        let span = k2.0 - k1.0;
        let t = (frame - k1.0) / span;
        let (t2, t3) = (t * t, t * t * t);
        let mix = |a: f64, b: f64, c: f64, d: f64| {
            let slope = |hi: f64, lo: f64, dt: f64| if dt > 0.0 { (hi - lo) / dt * span } else { 0.0 };
            let (m1, m2) = (slope(c, a, k2.0 - k0.0), slope(d, b, k3.0 - k1.0));
            (2.0 * t3 - 3.0 * t2 + 1.0) * b + (t3 - 2.0 * t2 + t) * m1 + (3.0 * t2 - 2.0 * t3) * c + (t3 - t2) * m2
        };
        (0..k1.1.len())
            .map(|p| {
                let v = |f: &dyn Fn(&Point) -> V2| -> V2 { std::array::from_fn(|c| mix(f(&k0.1[p])[c], f(&k1.1[p])[c], f(&k2.1[p])[c], f(&k3.1[p])[c])) };
                Point { at: v(&|q| q.at), enter: v(&|q| q.enter), leave: v(&|q| q.leave) }
            })
            .collect()
    }
}

fn flatten(points: &[Point]) -> Vec<V2> {
    let mut out = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let q = &points[(i + 1) % points.len()];
        let len: f64 = [(p.at, p.leave), (p.leave, q.enter), (q.enter, q.at)].iter().map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum();
        let steps = if p.leave == p.at && q.enter == q.at { 1 } else { (len.sqrt() * 2.5).ceil().clamp(6.0, 400.0) as usize };
        for s in 0..steps {
            let t = s as f64 / steps as f64;
            let u = 1.0 - t;
            out.push(std::array::from_fn(|c| u * u * u * p.at[c] + 3.0 * u * u * t * p.leave[c] + 3.0 * u * t * t * q.enter[c] + t * t * t * q.at[c]));
        }
    }
    out
}

/// Exact pixel coverage of a closed polygon, by signed trapezoid areas accumulated along each row.
fn cover(poly: &[V2], w: usize, h: usize, add: &mut [f32], weight: f32) {
    let mut acc = vec![0.0f64; (w + 2) * h];
    for (i, a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if a[1] == b[1] {
            continue;
        }
        let (dir, p, q) = if a[1] < b[1] { (1.0, *a, b) } else { (-1.0, b, *a) };
        let slope = (q[0] - p[0]) / (q[1] - p[1]);
        let (top, bottom) = (p[1].max(0.0), q[1].min(h as f64));
        let mut y = top.floor() as usize;
        while (y as f64) < bottom && y < h {
            let (y0, y1) = (top.max(y as f64), bottom.min(y as f64 + 1.0));
            if y1 > y0 {
                let x_at = |v: f64| (p[0] + (v - p[1]) * slope).clamp(0.0, w as f64);
                let (xa, xb) = (x_at(y0), x_at(y1));
                let (lo, hi) = if xa < xb { (xa, xb) } else { (xb, xa) };
                let d = dir * (y1 - y0);
                let row = &mut acc[y * (w + 2)..(y + 1) * (w + 2)];
                let (c0, c1) = (lo.floor() as usize, (hi.ceil() as usize).max(lo.floor() as usize + 1));
                // Area each cell gains, stored as a change from the cell before it, so a running sum fills right.
                let mut before = 0.0;
                for (c, cell) in row.iter_mut().enumerate().take(c1 + 1).skip(c0) {
                    let right = c as f64 + 1.0;
                    let area = if hi - lo < 1e-9 {
                        (right - lo).clamp(0.0, 1.0)
                    } else {
                        let part = |x: f64| { let u = (x - lo).clamp(0.0, hi - lo); u * u / (2.0 * (hi - lo)) + (x - hi).max(0.0) };
                        part(right) - part(right - 1.0)
                    };
                    *cell += d * (area - before);
                    before = area;
                }
            }
            y += 1;
        }
    }
    for y in 0..h {
        let mut sum = 0.0;
        for x in 0..w {
            sum += acc[y * (w + 2) + x];
            add[y * w + x] += sum.abs().min(1.0) as f32 * weight;
        }
    }
}

/// Draw every shape in order into one matte (in all four channels). `shutter` is the open time in
/// frames, centred on `frame`.
pub fn draw(shapes: &[Shape], w: usize, h: usize, frame: f64, shutter: f64) -> Image {
    let mut out = vec![0.0f32; w * h];
    for s in shapes {
        let samples = if shutter > 0.0 && s.keys.len() > 1 { 12 } else { 1 };
        let mut m = vec![0.0f32; w * h];
        for i in 0..samples {
            let t = frame + shutter * ((f64::from(i) + 0.5) / f64::from(samples) - 0.5);
            cover(&flatten(&s.at(t)), w, h, &mut m, 1.0 / samples as f32);
        }
        if s.feather > 0.0 {
            let soft = Image { w, h, px: m.iter().map(|&v| [v; 4]).collect() }.blur(s.feather / 2.0, s.feather / 2.0);
            m.iter_mut().zip(&soft.px).for_each(|(v, p)| *v = p[0]);
        }
        for (o, v) in out.iter_mut().zip(m) {
            let v = v * s.opacity as f32;
            *o = if s.subtract { *o * (1.0 - v) } else { *o + v - *o * v };
        }
    }
    Image { w, h, px: out.into_iter().map(|v| [v; 4]).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_rides_on_a_track() {
        let track = r#"{"keys": [[10, 100, 50, 1], [11, 104, 52, 1], [12, 110, 49, 1]]}"#;
        let s = Shape::load(&serde_json::json!({"points": [[90, 40], [110, 40], [100, 60]], "follow": "t.json", "on": 11}), &|_| Ok(track.into())).unwrap();
        assert_eq!(s.at(11.0)[0].at, [90.0, 40.0]);
        assert_eq!(s.at(10.0)[0].at, [86.0, 38.0]);
        assert_eq!(s.at(12.0)[2].at, [106.0, 57.0]);
        let plane = r#"{"keys": [{"frame": 0, "corners": [[0,0],[10,0],[10,10],[0,10]], "map": [[1,0,0],[0,1,0],[0,0,1]]}, {"frame": 1, "corners": [[5,0],[25,0],[25,20],[5,20]], "map": [[2,0,5],[0,2,0],[0,0,1]]}]}"#;
        let s = Shape::load(&serde_json::json!({"points": [[1, 1], [2, 1], [2, 2]], "follow": "p.json"}), &|_| Ok(plane.into())).unwrap();
        assert_eq!(s.at(1.0)[1].at, [9.0, 2.0]);
        assert_eq!(corners(plane, "p", 1.0).unwrap()[2], [25.0, 20.0]);
        assert!(Shape::load(&serde_json::json!({"points": [[1, 1], [2, 1], [2, 2]], "follow": "x"}), &|_| Ok("{}".into())).unwrap_err().contains("not a track"));
    }
    use serde_json::json;

    fn area(i: &Image) -> f64 {
        i.px.iter().map(|p| f64::from(p[3])).sum()
    }

    #[test]
    fn coverage_is_exact_area() {
        let s = Shape::parse(&json!({"points": [[10.25, 5.5], [50.75, 5.5], [50.75, 40.1], [10.25, 40.1]]})).unwrap();
        let m = draw(&[s], 64, 48, 0.0, 0.0);
        assert!((area(&m) - 40.5 * 34.6).abs() < 1e-3, "{}", area(&m));
        assert!((m.at(10, 20)[3] - 0.75).abs() < 1e-5);
        let t = Shape::parse(&json!({"points": [[3.0, 2.0], [60.0, 11.0], [20.0, 45.0]]})).unwrap();
        let want = 0.5 * ((60.0f64 - 3.0) * (45.0 - 2.0) - (20.0 - 3.0) * (11.0 - 2.0)).abs();
        assert!((area(&draw(&[t], 64, 48, 0.0, 0.0)) - want).abs() < 0.01);
    }

    #[test]
    fn a_bezier_circle_has_the_area_of_a_circle() {
        let (r, k) = (20.0, 20.0 * 0.552_284_75);
        let s = json!({"points": [[52, 32, 0, -k, 0, k], [32, 52, k, 0, -k, 0], [12, 32, 0, k, 0, -k], [32, 12, -k, 0, k, 0]]});
        let m = draw(&[Shape::parse(&s).unwrap()], 64, 64, 0.0, 0.0);
        assert!((area(&m) / (std::f64::consts::PI * r * r) - 1.0).abs() < 0.003, "{}", area(&m));
    }

    #[test]
    fn shapes_cut_by_the_frame_stay_inside_it() {
        let s = Shape::parse(&json!({"points": [[-20, -20], [30, -20], [30, 30], [-20, 30]]})).unwrap();
        assert!((area(&draw(&[s], 64, 48, 0.0, 0.0)) - 900.0).abs() < 1e-3);
    }

    #[test]
    fn keys_move_smoothly_and_motion_blur_keeps_area() {
        let at = |x: f64| json!([[x, 10], [x + 10.0, 10], [x + 10.0, 20], [x, 20]]);
        let s = Shape::parse(&json!({"keys": [{"frame": 0, "points": at(0.0)}, {"frame": 10, "points": at(20.0)}, {"frame": 20, "points": at(40.0)}]})).unwrap();
        assert!((s.at(5.0)[0].at[0] - 10.0).abs() < 1.3);
        assert!((s.at(10.0)[0].at[0] - 20.0).abs() < 1e-9);
        let m = draw(&[s], 64, 32, 10.0, 0.5);
        assert!((area(&m) - 100.0).abs() < 0.1);
        assert!(m.at(20, 15)[3] < 0.99);
    }

    #[test]
    fn mistakes_are_named() {
        assert!(Shape::parse(&json!({"points": [[0, 0], [1, 1]]})).unwrap_err().contains("three points"));
        assert!(Shape::parse(&json!({"points": [[0, 0], [1, 1], [2, 0]], "fether": 2})).unwrap_err().contains("fether"));
    }
}
