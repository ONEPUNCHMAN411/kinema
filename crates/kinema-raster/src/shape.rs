//! Shape outlines: a rect or an ellipse stroked with an anti-aliased coverage field.
//!
//! The outline is a closed polyline. A rect's corners are arcs and an ellipse is a ring, both
//! subdivided at a fixed chord of [`STEP`] pixels, so one document always gives the same bytes.
//! A trim cuts that polyline by arc length. The stroke is then the union of a rectangle along
//! each segment and a round join disc at each vertex, anti-aliased from the distance to the
//! segment, so the edge needs no supersampling.
//!
//! The joins are the subtle part. A vertex disc only counts for the half-plane beyond the
//! vertex along an adjacent segment: a point behind a vertex on both sides is not stroke, even
//! when it is within half the width of the vertex. Without that rule, a butt cut would be
//! refilled by the disc at the next vertex, which sits a fraction of a pixel further along.
//! At an open end a butt cap admits nothing beyond the cut (its own edge is anti-aliased by
//! the segment's distance to the cut), and a round cap admits the whole disc.

use crate::Canvas;
use kinema_doc::{Blend, Rgba, ShapeKind, StrokeCap};
use std::f64::consts::{FRAC_PI_2, PI};

/// Chord length of the subdivision, in pixels.
const STEP: f64 = 0.5;

/// A stroke, already evaluated at the frame's time and scaled to the render.
#[derive(Debug, Clone, Copy)]
pub struct Outline {
    pub kind: ShapeKind,
    /// A rect's corner radius in pixels. An ellipse has no corners and ignores it.
    pub radius: f64,
    /// Width in pixels, centred on the outline.
    pub width: f64,
    pub color: Rgba,
    /// The drawn part of the outline, as fractions of its length, `[start, end]`.
    pub trim: [f64; 2],
    pub cap: StrokeCap,
}

/// Stroke the outline of the box `[x, y, w, h]`, in canvas pixels, at `alpha`.
#[allow(clippy::too_many_arguments)]
pub fn stroke_box(
    canvas: &mut Canvas,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    o: &Outline,
    alpha: f64,
    mode: Blend,
) {
    let (t0, t1) = (o.trim[0].clamp(0.0, 1.0), o.trim[1].clamp(0.0, 1.0));
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if !positive(o.width) || !positive(w) || !positive(h) || t1 <= t0 {
        return;
    }
    let closed = t0 <= 0.0 && t1 >= 1.0;
    let ring = outline(o.kind, x, y, w, h, o.radius);
    let pts = if closed { ring } else { trim(&ring, true, t0, t1) };
    stroke_polyline(canvas, &pts, closed, o, alpha, mode);
}

/// Stroke a path through `pts`, in canvas pixels. `closed` joins the last vertex to the first.
/// A path's corners are rounded by `o.radius` first, then trimmed by arc length over its
/// perimeter, so a trim of `[0, 0.5]` draws half of the outline whatever its shape.
#[allow(clippy::too_many_arguments)]
pub fn stroke_path(
    canvas: &mut Canvas,
    pts: &[[f64; 2]],
    closed: bool,
    o: &Outline,
    alpha: f64,
    mode: Blend,
) {
    let (t0, t1) = (o.trim[0].clamp(0.0, 1.0), o.trim[1].clamp(0.0, 1.0));
    if !(o.width.is_finite() && o.width > 0.0) || t1 <= t0 || pts.len() < 2 {
        return;
    }
    let ring = path_ring(pts, closed, o.radius);
    let whole = t0 <= 0.0 && t1 >= 1.0;
    if whole {
        stroke_polyline(canvas, &ring, closed, o, alpha, mode);
    } else {
        let cut = trim(&ring, closed, t0, t1);
        stroke_polyline(canvas, &cut, false, o, alpha, mode);
    }
}

/// Stroke an already built polyline. `closed` joins its last point to its first; an open one
/// finishes at both ends with the outline's cap.
fn stroke_polyline(
    canvas: &mut Canvas,
    pts: &[[f64; 2]],
    closed: bool,
    o: &Outline,
    alpha: f64,
    mode: Blend,
) {
    if pts.len() < 2 {
        return;
    }
    let hw = o.width / 2.0;
    let reach = hw + 1.0;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    // The region of the canvas this stroke can touch, clamped to the canvas.
    let rx0 = ((min_x - reach).floor() as i64).max(0);
    let ry0 = ((min_y - reach).floor() as i64).max(0);
    let rx1 = ((max_x + reach).ceil() as i64).min(canvas.width as i64);
    let ry1 = ((max_y + reach).ceil() as i64).min(canvas.height as i64);
    if rx1 <= rx0 || ry1 <= ry0 {
        return;
    }
    let (rw, rh) = ((rx1 - rx0) as usize, (ry1 - ry0) as usize);
    let mut cov = vec![0.0f64; rw * rh];

    let n = pts.len();
    let segs = if closed { n } else { n - 1 };
    // The unit direction of each segment, or `None` for a zero-length one, which draws nothing.
    let dirs: Vec<Option<[f64; 2]>> = (0..segs)
        .map(|k| {
            let (p, q) = (pts[k], pts[(k + 1) % n]);
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let len = dx.hypot(dy);
            (len > 0.0).then(|| [dx / len, dy / len])
        })
        .collect();

    for k in 0..segs {
        let Some(u) = dirs[k] else { continue };
        let p = pts[k];
        let q = pts[(k + 1) % n];
        let len = (q[0] - p[0]).hypot(q[1] - p[1]);
        // The segments either side of each end. An open end has nothing beyond it.
        let prev = if closed {
            dirs[(k + segs - 1) % segs]
        } else if k > 0 {
            dirs[k - 1]
        } else {
            None
        };
        let next = if closed {
            dirs[(k + 1) % segs]
        } else if k + 1 < segs {
            dirs[k + 1]
        } else {
            None
        };
        let round = o.cap == StrokeCap::Round;
        let open_start = !closed && k == 0;
        let open_end = !closed && k + 1 == segs;
        let butt_start = open_start && !round;
        let butt_end = open_end && !round;

        let bx0 = (p[0].min(q[0]) - reach).floor() as i64;
        let by0 = (p[1].min(q[1]) - reach).floor() as i64;
        let bx1 = (p[0].max(q[0]) + reach).ceil() as i64 + 1;
        let by1 = (p[1].max(q[1]) + reach).ceil() as i64 + 1;
        for py in by0.max(ry0)..by1.min(ry1) {
            for px in bx0.max(rx0)..bx1.min(rx1) {
                let c = [px as f64 + 0.5 - p[0], py as f64 + 0.5 - p[1]];
                let s = c[0] * u[0] + c[1] * u[1];
                let v = if s < 0.0 {
                    // Beyond the start: only the join at `p` reaches here. It counts on the
                    // far side of `p` along the previous segment, or it is a round cap.
                    let reaches = match prev {
                        Some(a) => c[0] * a[0] + c[1] * a[1] >= 0.0,
                        None => open_start && round,
                    };
                    if !reaches {
                        continue;
                    }
                    (hw - c[0].hypot(c[1]) + 0.5).clamp(0.0, 1.0)
                } else if s > len {
                    // Beyond the end: the join at `q`, which lies beyond it along this segment.
                    let reaches = next.is_some() || (open_end && round);
                    if !reaches {
                        continue;
                    }
                    let d = [px as f64 + 0.5 - q[0], py as f64 + 0.5 - q[1]];
                    (hw - d[0].hypot(d[1]) + 0.5).clamp(0.0, 1.0)
                } else {
                    // Alongside the segment: the body, with a butt cut at an open end.
                    let e = [c[0] - u[0] * s, c[1] - u[1] * s];
                    let mut v = (hw - e[0].hypot(e[1]) + 0.5).clamp(0.0, 1.0);
                    if butt_start {
                        v *= (s + 0.5).clamp(0.0, 1.0);
                    }
                    if butt_end {
                        v *= (len - s + 0.5).clamp(0.0, 1.0);
                    }
                    v
                };
                let idx = (py - ry0) as usize * rw + (px - rx0) as usize;
                if v > cov[idx] {
                    cov[idx] = v;
                }
            }
        }
    }

    for iy in 0..rh {
        for ix in 0..rw {
            let c = cov[iy * rw + ix];
            if c > 0.0 {
                canvas.composite(
                    (rx0 + ix as i64) as u32,
                    (ry0 + iy as i64) as u32,
                    o.color,
                    c * alpha,
                    mode,
                );
            }
        }
    }
}

/// The closed outline of a box, clockwise on screen. A rect starts at its top-left corner and
/// an ellipse at its top. Consecutive duplicate points are dropped.
fn outline(kind: ShapeKind, x: f64, y: f64, w: f64, h: f64, radius: f64) -> Vec<[f64; 2]> {
    let pts: Vec<[f64; 2]> = match kind {
        ShapeKind::Ellipse => {
            let (cx, cy, rx, ry) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            // Ramanujan's approximation of the perimeter sets the sample count.
            let perimeter = PI * (3.0 * (rx + ry) - ((3.0 * rx + ry) * (rx + 3.0 * ry)).sqrt());
            let n = ((perimeter / STEP).ceil() as usize).clamp(16, 8192);
            (0..n)
                .map(|i| {
                    let th = -FRAC_PI_2 + 2.0 * PI * i as f64 / n as f64;
                    [cx + rx * th.cos(), cy + ry * th.sin()]
                })
                .collect()
        }
        ShapeKind::Path => Vec::new(),
        ShapeKind::Rect => {
            let r = radius.clamp(0.0, w.min(h) / 2.0);
            let (x1, y1) = (x + w, y + h);
            let n = ((r * FRAC_PI_2 / STEP).ceil() as usize).clamp(1, 4096);
            // Corner centres with the angle each arc starts at: top-left, top-right,
            // bottom-right, bottom-left. The arcs run clockwise on screen.
            let corners = [
                ([x + r, y + r], PI),
                ([x1 - r, y + r], -FRAC_PI_2),
                ([x1 - r, y1 - r], 0.0),
                ([x + r, y1 - r], FRAC_PI_2),
            ];
            let mut pts = Vec::with_capacity(4 * (n + 1));
            for (c, a0) in corners {
                for i in 0..=n {
                    let a = a0 + FRAC_PI_2 * i as f64 / n as f64;
                    pts.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
                }
            }
            pts
        }
    };
    tidy(pts, true)
}

/// Drop consecutive duplicate points. A closed ring also loses a last point that repeats its
/// first, since the closing segment already draws it.
fn tidy(mut pts: Vec<[f64; 2]>, closed: bool) -> Vec<[f64; 2]> {
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    while closed && pts.len() > 1 {
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        if (first[0] - last[0]).abs() < 1e-9 && (first[1] - last[1]).abs() < 1e-9 {
            pts.pop();
        } else {
            break;
        }
    }
    pts
}

/// The part between `t0` and `t1` of a polyline's length, as an open polyline. A closed ring
/// has its closing segment counted and wraps; an open one ends where it ends.
fn trim(ring: &[[f64; 2]], closed: bool, t0: f64, t1: f64) -> Vec<[f64; 2]> {
    let n = ring.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    let seg = |i: usize| (ring[i], ring[(i + 1) % n]);
    let total: f64 = (0..segs)
        .map(|i| {
            let (p, q) = seg(i);
            (q[0] - p[0]).hypot(q[1] - p[1])
        })
        .sum();
    let (a, b) = (t0 * total, t1 * total);
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut s = 0.0;
    for i in 0..segs {
        let (p, q) = seg(i);
        let len = (q[0] - p[0]).hypot(q[1] - p[1]);
        if len <= 0.0 {
            continue;
        }
        let end = s + len;
        if out.is_empty() && a <= end {
            out.push(lerp(p, q, ((a - s) / len).clamp(0.0, 1.0)));
        }
        if !out.is_empty() {
            if end >= b {
                out.push(lerp(p, q, ((b - s) / len).clamp(0.0, 1.0)));
                break;
            }
            out.push(q);
        }
        s = end;
    }
    out
}

/// The outline of a path, in canvas pixels, with each corner rounded by `radius`. A closed path
/// rounds every vertex. An open path keeps its two ends sharp, since they are not corners.
/// Edges are straight: curves are not part of a path.
pub fn path_ring(pts: &[[f64; 2]], closed: bool, radius: f64) -> Vec<[f64; 2]> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let corner = closed || (i > 0 && i + 1 < n);
        if corner {
            out.extend(round_corner(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], radius));
        } else {
            out.push(pts[i]);
        }
    }
    tidy(out, closed)
}

/// The points that replace the corner `p` between `prev` and `next`: an arc tangent to both
/// edges, of radius `radius` where the edges allow it. The tangent length is clamped to half the
/// shorter edge beside the corner, so a short edge never folds over itself. A corner that is
/// straight, or doubles back, is returned unchanged.
fn round_corner(prev: [f64; 2], p: [f64; 2], next: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    let a = [prev[0] - p[0], prev[1] - p[1]];
    let b = [next[0] - p[0], next[1] - p[1]];
    let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
    if radius.is_nan() || radius <= 0.0 || la <= 0.0 || lb <= 0.0 {
        return vec![p];
    }
    let (u1, u2) = ([a[0] / la, a[1] / la], [b[0] / lb, b[1] / lb]);
    let theta = (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0).acos();
    if theta >= PI - 1e-9 || theta <= 1e-9 {
        return vec![p];
    }
    let half = theta / 2.0;
    let d = (radius / half.tan()).min(la.min(lb) / 2.0);
    let rc = d * half.tan();
    let dc = d / half.cos();
    let (bx, by) = (u1[0] + u2[0], u1[1] + u2[1]);
    let bl = bx.hypot(by);
    let c = [p[0] + bx / bl * dc, p[1] + by / bl * dc];
    let t1 = [p[0] + u1[0] * d, p[1] + u1[1] * d];
    let t2 = [p[0] + u2[0] * d, p[1] + u2[1] * d];
    let a1 = (t1[1] - c[1]).atan2(t1[0] - c[0]);
    let mut sweep = (t2[1] - c[1]).atan2(t2[0] - c[0]) - a1;
    while sweep > PI {
        sweep -= 2.0 * PI;
    }
    while sweep < -PI {
        sweep += 2.0 * PI;
    }
    let steps = ((rc * sweep.abs() / STEP).ceil() as usize).clamp(1, 4096);
    (0..=steps)
        .map(|k| {
            let ang = a1 + sweep * k as f64 / steps as f64;
            [c[0] + rc * ang.cos(), c[1] + rc * ang.sin()]
        })
        .collect()
}

/// Fill the polygon through `pts`, in canvas pixels, with the non-zero winding rule. An open
/// path is filled as if its last point joined its first. The coverage of a pixel is its signed
/// distance to the nearest edge, negative inside, so the boundary is anti-aliased without
/// supersampling. `paint` gives each pixel's colour, as for `fill_rounded_rect`.
pub fn fill_polygon(
    canvas: &mut Canvas,
    pts: &[[f64; 2]],
    alpha: f64,
    mode: Blend,
    paint: &dyn Fn(u32, u32) -> kinema_doc::Rgba,
) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    let rx0 = (min_x.floor() as i64 - 1).max(0);
    let ry0 = (min_y.floor() as i64 - 1).max(0);
    let rx1 = (max_x.ceil() as i64 + 1).min(canvas.width as i64);
    let ry1 = (max_y.ceil() as i64 + 1).min(canvas.height as i64);
    for py in ry0..ry1 {
        for px in rx0..rx1 {
            let c = [px as f64 + 0.5, py as f64 + 0.5];
            let mut winding = 0i32;
            let mut d2 = f64::MAX;
            for k in 0..n {
                let (a, b) = (pts[k], pts[(k + 1) % n]);
                // The crossing rule: an upward edge with the pixel on its left adds one, a
                // downward edge with the pixel on its right takes one away.
                let side = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                if a[1] <= c[1] {
                    if b[1] > c[1] && side > 0.0 {
                        winding += 1;
                    }
                } else if b[1] <= c[1] && side < 0.0 {
                    winding -= 1;
                }
                let e = [b[0] - a[0], b[1] - a[1]];
                let l2 = e[0] * e[0] + e[1] * e[1];
                let u = if l2 > 0.0 {
                    (((c[0] - a[0]) * e[0] + (c[1] - a[1]) * e[1]) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let q = [a[0] + e[0] * u - c[0], a[1] + e[1] * u - c[1]];
                d2 = d2.min(q[0] * q[0] + q[1] * q[1]);
            }
            let d = d2.sqrt();
            let signed = if winding != 0 { -d } else { d };
            let coverage = (0.5 - signed).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let (ux, uy) = (px as u32, py as u32);
                canvas.composite(ux, uy, paint(ux, uy), coverage * alpha, mode);
            }
        }
    }
}

fn lerp(p: [f64; 2], q: [f64; 2], u: f64) -> [f64; 2] {
    [p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u]
}

/// Fill the box `[x, y, w, h]` with a rounded rectangle, anti-aliased from the signed distance
/// to its outline. The radius is clamped to half the shorter side. `paint` gives each pixel's
/// colour, so a solid fill and a gradient share one mask.
///
/// A zero radius is not routed here: the exact-area rectangle in `Canvas::fill_rect` is what
/// a square-cornered box has always drawn, and it stays byte-identical.
#[allow(clippy::too_many_arguments)]
pub fn fill_rounded_rect(
    canvas: &mut Canvas,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    alpha: f64,
    mode: Blend,
    paint: &dyn Fn(u32, u32) -> kinema_doc::Rgba,
) {
    if !(w > 0.0 && h > 0.0) {
        return;
    }
    let r = radius.clamp(0.0, w.min(h) / 2.0);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    // Half-extents of the straight part, before the corner radius is added back.
    let (hx, hy) = (w / 2.0 - r, h / 2.0 - r);
    let x0 = x.floor().max(0.0) as u32;
    let y0 = y.floor().max(0.0) as u32;
    let x1 = ((x + w).ceil() as i64).clamp(0, canvas.width as i64) as u32;
    let y1 = ((y + h).ceil() as i64).clamp(0, canvas.height as i64) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            let (dx, dy) = (px as f64 + 0.5 - cx, py as f64 + 0.5 - cy);
            // The signed distance to a rounded box: negative inside, zero on the outline.
            let (qx, qy) = (dx.abs() - hx, dy.abs() - hy);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let coverage = (0.5 - d).clamp(0.0, 1.0);
            if coverage > 0.0 {
                canvas.composite(px, py, paint(px, py), coverage * alpha, mode);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas() -> Canvas {
        Canvas::new(64, 64)
    }

    fn alpha_at(c: &Canvas, x: u32, y: u32) -> u8 {
        c.data[(y as usize * c.width as usize + x as usize) * 4 + 3]
    }

    fn ring(kind: ShapeKind, width: f64, trim: [f64; 2], cap: StrokeCap) -> Outline {
        Outline {
            kind,
            radius: 0.0,
            width,
            color: Rgba::opaque(255, 0, 0),
            trim,
            cap,
        }
    }

    #[test]
    fn rounded_fill_leaves_corners_empty_and_paints_edge_midpoints() {
        let mut c = canvas();
        // A 40x40 box at (10,10) with radius 12: the corner pixel is outside the arc, the middle
        // of each side is well inside the straight part.
        fill_rounded_rect(&mut c, 10.0, 10.0, 40.0, 40.0, 12.0, 1.0, Blend::Normal, &|_, _| {
            Rgba::opaque(255, 0, 0)
        });
        assert_eq!(alpha_at(&c, 10, 10), 0, "the corner pixel is outside the arc");
        assert_eq!(alpha_at(&c, 49, 49), 0, "the opposite corner too");
        assert_eq!(alpha_at(&c, 10, 30), 255, "the left edge midpoint is painted");
        assert_eq!(alpha_at(&c, 30, 10), 255, "the top edge midpoint is painted");
        assert_eq!(alpha_at(&c, 30, 30), 255, "the centre is painted");
    }

    /// Fill a path the way the renderer does: its rounded outline, then the polygon.
    fn fill_path(c: &mut Canvas, pts: &[[f64; 2]], closed: bool, radius: f64) {
        let ring = path_ring(pts, closed, radius);
        fill_polygon(c, &ring, 1.0, Blend::Normal, &|_, _| Rgba::opaque(255, 0, 0));
    }

    fn path_outline(width: f64, trim: [f64; 2]) -> Outline {
        Outline {
            kind: ShapeKind::Path,
            radius: 0.0,
            width,
            color: Rgba::opaque(255, 0, 0),
            trim,
            cap: StrokeCap::Butt,
        }
    }

    #[test]
    fn a_rounded_play_button_is_full_inside_and_cut_at_its_tip() {
        let mut c = canvas();
        // A triangle with a sharp tip at (54, 32). With radius 8 the tip is an arc centred near
        // x 37, so the pixel at x 52 lies inside the sharp triangle but outside the rounded one.
        let play = [[10.0, 8.0], [54.0, 32.0], [10.0, 56.0]];
        fill_path(&mut c, &play, true, 8.0);
        assert_eq!(alpha_at(&c, 25, 32), 255, "the inside is painted");
        assert_eq!(alpha_at(&c, 52, 32), 0, "past the rounded tip, the sharp tip would paint it");
        assert_eq!(alpha_at(&c, 5, 32), 0, "outside the triangle, to the left");
    }

    #[test]
    fn an_oversized_radius_is_clamped_and_leaves_a_painted_shape() {
        let mut c = canvas();
        let play = [[10.0, 8.0], [54.0, 32.0], [10.0, 56.0]];
        fill_path(&mut c, &play, true, 500.0);
        assert_eq!(alpha_at(&c, 25, 32), 255, "the body survives a radius far past the edges");
    }

    #[test]
    fn a_closed_path_fills_its_polygon_and_nothing_outside_it() {
        let mut c = canvas();
        let square = [[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]];
        fill_path(&mut c, &square, true, 0.0);
        assert_eq!(alpha_at(&c, 20, 20), 255, "inside");
        assert_eq!(alpha_at(&c, 10, 10), 255, "the sharp corner is painted to its point");
        assert_eq!(alpha_at(&c, 5, 5), 0, "outside");
        assert_eq!(alpha_at(&c, 35, 20), 0, "outside, to the right");
    }

    #[test]
    fn an_open_path_strokes_its_line_and_fills_nothing() {
        let mut c = canvas();
        let line = [[5.0, 32.0], [59.0, 32.0]];
        stroke_path(&mut c, &line, false, &path_outline(4.0, [0.0, 1.0]), 1.0, Blend::Normal);
        assert_eq!(alpha_at(&c, 30, 32), 255, "on the line");
        assert_eq!(alpha_at(&c, 30, 20), 0, "well off the line");
        assert_eq!(alpha_at(&c, 3, 32), 0, "the butt end stops at x 5, so x 3 is clear");
    }

    #[test]
    fn a_half_trim_on_a_closed_path_draws_half_its_perimeter() {
        let mut c = canvas();
        // The perimeter is 80 px, clockwise from (10,10): the top edge then the right edge.
        let square = [[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]];
        stroke_path(&mut c, &square, true, &path_outline(2.0, [0.0, 0.5]), 1.0, Blend::Normal);
        assert_eq!(alpha_at(&c, 20, 10), 255, "the top edge is drawn");
        assert_eq!(alpha_at(&c, 30, 20), 255, "the right edge is drawn");
        assert_eq!(alpha_at(&c, 20, 30), 0, "the bottom edge is past the half");
        assert_eq!(alpha_at(&c, 10, 20), 0, "and so is the left edge");
    }

    #[test]
    fn rect_ring_paints_its_edge_and_not_its_inside_or_outside() {
        let mut c = canvas();
        // A 40x40 box at (10,10), a 4 px ring centred on its edge: the edge is x=10 and x=50.
        let o = ring(ShapeKind::Rect, 4.0, [0.0, 1.0], StrokeCap::Butt);
        stroke_box(&mut c, 10.0, 10.0, 40.0, 40.0, &o, 1.0, Blend::Normal);
        assert_eq!(alpha_at(&c, 10, 30), 255, "on the left edge");
        assert_eq!(alpha_at(&c, 49, 30), 255, "on the right edge");
        assert_eq!(
            alpha_at(&c, 30, 30),
            0,
            "inside the box, away from the ring"
        );
        assert_eq!(alpha_at(&c, 3, 30), 0, "outside, beyond the half width");
    }

    #[test]
    fn ellipse_ring_paints_its_rim() {
        let mut c = canvas();
        let o = ring(ShapeKind::Ellipse, 4.0, [0.0, 1.0], StrokeCap::Butt);
        stroke_box(&mut c, 8.0, 8.0, 48.0, 48.0, &o, 1.0, Blend::Normal);
        assert_eq!(alpha_at(&c, 8, 32), 255, "left rim");
        assert_eq!(alpha_at(&c, 32, 32), 0, "centre");
    }

    #[test]
    fn a_half_trim_paints_only_half_of_an_ellipse() {
        let mut c = canvas();
        // From the top, clockwise through the right side: the right half is drawn, the left is not.
        let o = ring(ShapeKind::Ellipse, 4.0, [0.0, 0.5], StrokeCap::Butt);
        stroke_box(&mut c, 8.0, 8.0, 48.0, 48.0, &o, 1.0, Blend::Normal);
        assert_eq!(alpha_at(&c, 55, 32), 255, "right rim is drawn");
        assert_eq!(alpha_at(&c, 8, 32), 0, "left rim is trimmed away");
    }

    #[test]
    fn round_and_butt_caps_differ_at_a_trim_end() {
        let draw = |cap| {
            let mut c = canvas();
            let o = ring(ShapeKind::Ellipse, 6.0, [0.0, 0.25], cap);
            stroke_box(&mut c, 8.0, 8.0, 48.0, 48.0, &o, 1.0, Blend::Normal);
            c
        };
        let (butt, round) = (draw(StrokeCap::Butt), draw(StrokeCap::Round));
        let count = |c: &Canvas| c.data.chunks(4).filter(|px| px[3] > 0).count();
        assert!(
            count(&round) > count(&butt),
            "a round cap adds ink past the end"
        );
        // The butt cut sits at the top of the ellipse, so the pixel just behind it stays clear.
        assert_eq!(
            alpha_at(&butt, 30, 8),
            0,
            "a butt cut admits nothing behind the start"
        );
        assert_eq!(
            alpha_at(&round, 30, 8),
            255,
            "a round cap reaches behind the start"
        );
        assert_ne!(butt.data, round.data);
    }

    #[test]
    fn rendering_twice_gives_identical_bytes() {
        let o = ring(ShapeKind::Rect, 3.0, [0.1, 0.8], StrokeCap::Round);
        let (mut a, mut b) = (canvas(), canvas());
        stroke_box(&mut a, 5.5, 6.25, 37.0, 29.0, &o, 0.7, Blend::Normal);
        stroke_box(&mut b, 5.5, 6.25, 37.0, 29.0, &o, 0.7, Blend::Normal);
        assert_eq!(a.data, b.data);
    }
}

/// Stroke through the whole pipeline: a document, its evaluator, set-prop and the renderer.
#[cfg(test)]
mod doc_tests {
    use crate::{render_frame, RenderOutput};
    use kinema_doc::model::Layer;
    use kinema_doc::{
        Blend, Doc, Keyframe, LayerKind, Op, Prop, Shape, ShapeKind, Stroke, StrokeCap, Transform,
    };
    use serde_json::json;

    fn layer(id: &str, kind: LayerKind) -> Layer {
        Layer {
            id: id.into(),
            kind,
            start: 0.0,
            duration: 4.0,
            transform: Transform::default(),
            opacity: Prop::number(1.0),
            blend: Blend::Normal,
            solid: None,
            text: None,
            shape: None,
            mattes: None,
            modifiers: vec![],
            source: None,
            media: None,
            audio: None,
            masks: Vec::new(),
        }
    }

    /// A 320x180 comp holding one 40x40 shape layer `ring`, centred: its box is x 140..180, y 70..110.
    fn doc_with(kind: ShapeKind, fill: Option<&str>, stroke: Option<Stroke>) -> Doc {
        let mut doc = Doc::starter();
        let mut ring = layer("ring", LayerKind::Shape);
        ring.shape = Some(Shape {
            kind,
            size: Prop::constant(json!([40.0, 40.0])),
            color: fill.map(|c| Prop::constant(json!(c))),
            radius: Prop::number(0.0),
            gradient: None,
            stroke,
            points: Vec::new(),
            closed: false,
        });
        let c = doc.comps.get_mut("main").unwrap();
        c.size = [320, 180];
        c.duration = 4.0;
        c.shutter = 0.0;
        c.layers = vec![ring];
        doc
    }

    fn stroke(width: Prop, color: &str) -> Stroke {
        Stroke {
            width,
            color: Prop::constant(json!(color)),
            trim_start: Prop::number(0.0),
            trim_end: Prop::number(1.0),
            cap: StrokeCap::Butt,
        }
    }

    fn px(out: &RenderOutput, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * out.width + x) * 4) as usize;
        [
            out.pixels[i],
            out.pixels[i + 1],
            out.pixels[i + 2],
            out.pixels[i + 3],
        ]
    }

    const BLUE: &str = "#0000ff";
    const RED: &str = "#ff0000";

    #[test]
    fn a_stroke_only_shape_has_an_outline_and_no_fill() {
        let doc = doc_with(ShapeKind::Rect, None, Some(stroke(Prop::number(4.0), BLUE)));
        let out = render_frame(&doc, "main", 0, 1.0).unwrap();
        assert_eq!(
            px(&out, 140, 90),
            [0, 0, 255, 255],
            "on the left edge, in the stroke colour"
        );
        assert_eq!(px(&out, 160, 90)[3], 0, "the inside has no fill");
        assert_eq!(px(&out, 136, 90)[3], 0, "outside the half width is clear");
    }

    #[test]
    fn the_stroke_composes_over_the_fill() {
        let doc = doc_with(
            ShapeKind::Rect,
            Some(RED),
            Some(stroke(Prop::number(4.0), BLUE)),
        );
        let out = render_frame(&doc, "main", 0, 1.0).unwrap();
        assert_eq!(px(&out, 160, 90), [255, 0, 0, 255], "the fill shows inside");
        assert_eq!(
            px(&out, 140, 90),
            [0, 0, 255, 255],
            "the stroke sits over it"
        );
    }

    #[test]
    fn an_animated_width_changes_the_pixels_across_frames() {
        let width = Prop::keyframed(
            vec![
                Keyframe {
                    t: 0.0,
                    v: json!(0.0),
                },
                Keyframe {
                    t: 2.0,
                    v: json!(8.0),
                },
            ],
            Some("linear".into()),
        );
        let doc = doc_with(ShapeKind::Rect, None, Some(stroke(width, BLUE)));
        let fps = doc.fps.as_f64();
        let at_start = render_frame(&doc, "main", 0, 1.0).unwrap();
        let at_end = render_frame(&doc, "main", (2.0 * fps).round() as u32, 1.0).unwrap();
        // Width 0 draws nothing; width 8 covers x 136..144 around the left edge at x=140.
        assert_eq!(px(&at_start, 138, 90)[3], 0, "no stroke at frame 0");
        assert_eq!(
            px(&at_end, 138, 90),
            [0, 0, 255, 255],
            "a wide stroke at the end"
        );
        assert_ne!(at_start.pixels, at_end.pixels);
    }

    #[test]
    fn a_trim_draws_only_the_fraction_of_the_outline_asked_for() {
        let mut s = stroke(Prop::number(4.0), BLUE);
        s.trim_end = Prop::number(0.5);
        let doc = doc_with(ShapeKind::Ellipse, None, Some(s));
        let out = render_frame(&doc, "main", 0, 1.0).unwrap();
        // The ellipse is inscribed in x 140..180, y 70..110. Clockwise from the top, half
        // the length ends at the bottom: the right rim is drawn and the left rim is not.
        assert_eq!(px(&out, 178, 90)[3], 255, "the right rim is drawn");
        assert_eq!(px(&out, 142, 90)[3], 0, "the left rim is trimmed away");
    }

    /// A path in a 100x100 box, which `doc_with` centres at canvas (110, 40).
    fn path_doc(
        points: Vec<[f64; 2]>,
        closed: bool,
        fill: Option<&str>,
        stroke: Option<Stroke>,
        radius: f64,
    ) -> Doc {
        let mut doc = doc_with(ShapeKind::Path, fill, stroke);
        let s = doc.comps.get_mut("main").unwrap().layers[0]
            .shape
            .as_mut()
            .unwrap();
        s.size = Prop::constant(json!([100.0, 100.0]));
        s.points = points;
        s.closed = closed;
        s.radius = Prop::number(radius);
        doc
    }

    /// A play button: a triangle with a sharp tip at local (54, 32).
    fn play_points() -> Vec<[f64; 2]> {
        vec![[10.0, 8.0], [54.0, 32.0], [10.0, 56.0]]
    }

    #[test]
    fn a_path_shape_fills_and_strokes_on_the_canvas() {
        let s = stroke(Prop::number(4.0), BLUE);
        let doc = path_doc(play_points(), true, Some(RED), Some(s), 8.0);
        let out = render_frame(&doc, "main", 0, 1.0).unwrap();
        let body = px(&out, 125, 72);
        assert_eq!([body[0], body[3]], [255, 255], "the body, local (15, 32), is red and opaque");
        assert_eq!(px(&out, 162, 72)[3], 0, "past the rounded tip, local (52, 32)");
    }

    #[test]
    fn a_rounded_trimmed_round_capped_path_renders_to_identical_bytes_twice() {
        let s = Stroke {
            width: Prop::number(4.0),
            color: Prop::constant(json!(BLUE)),
            trim_start: Prop::number(0.0),
            trim_end: Prop::number(0.5),
            cap: StrokeCap::Round,
        };
        let doc = path_doc(play_points(), true, Some(RED), Some(s), 8.0);
        let a = render_frame(&doc, "main", 0, 1.0).unwrap();
        let b = render_frame(&doc, "main", 0, 1.0).unwrap();
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn path_points_are_set_whole_and_a_bad_set_leaves_the_document_unchanged() {
        let mut doc = doc_with(ShapeKind::Path, Some(RED), None);
        let path = "comp:main/layer:ring/shape.points";
        doc.apply(&Op::SetProp {
            path: path.into(),
            value: serde_json::from_value(json!([[10.0, 8.0], [54.0, 32.0], [10.0, 56.0]])).unwrap(),
            reason: "test".into(),
        })
        .unwrap();
        let shape = doc.comps["main"].layers[0].shape.clone().unwrap();
        assert_eq!(shape.points.len(), 3);
        let before = serde_json::to_value(&doc).unwrap();
        let err = doc
            .apply(&Op::SetProp {
                path: path.into(),
                value: serde_json::from_value(json!([[1.0, 2.0]])).unwrap(),
                reason: "test".into(),
            })
            .unwrap_err();
        assert!(
            matches!(err, kinema_doc::DocError::Invalid { code: "bad-path-points", .. }),
            "{err}"
        );
        assert_eq!(serde_json::to_value(&doc).unwrap(), before);
    }

    #[test]
    fn invalid_paths_are_refused_with_their_own_codes() {
        let code = |points: Vec<[f64; 2]>, closed: bool, fill: Option<&str>| {
            let mut s = doc_with(ShapeKind::Path, fill, None).comps["main"].layers[0]
                .shape
                .clone()
                .unwrap();
            s.points = points;
            s.closed = closed;
            match s.check_path() {
                Ok(()) => None,
                Err(kinema_doc::DocError::Invalid { code, .. }) => Some(code),
                Err(other) => panic!("{other}"),
            }
        };
        assert_eq!(code(vec![[1.0, 2.0]], false, None), Some("bad-path-points"));
        assert_eq!(code(vec![], false, None), Some("bad-path-points"));
        assert_eq!(code(vec![[f64::NAN, 0.0], [1.0, 1.0]], false, None), Some("bad-path-coords"));
        assert_eq!(code(vec![[0.0, 0.0], [f64::INFINITY, 1.0]], true, None), Some("bad-path-coords"));
        assert_eq!(code(vec![[0.0, 0.0], [1.0, 1.0]], true, Some(RED)), Some("bad-path-fill"));
        assert_eq!(code(vec![[0.0, 0.0], [1.0, 1.0]], true, None), None, "a stroke-only ring of 2 is valid");
        assert_eq!(code(vec![[0.0, 0.0], [1.0, 1.0]], false, Some(RED)), None, "an open 2-point fill is valid");
    }

    #[test]
    fn a_stroked_document_renders_to_identical_bytes_twice() {
        let s = stroke(Prop::number(3.0), BLUE);
        let doc = doc_with(ShapeKind::Ellipse, Some(RED), Some(s));
        let a = render_frame(&doc, "main", 0, 1.0).unwrap();
        let b = render_frame(&doc, "main", 0, 1.0).unwrap();
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn a_stroke_is_created_by_set_prop_and_its_fields_are_reachable() {
        let mut doc = doc_with(ShapeKind::Rect, None, None);
        let set = |doc: &mut Doc, path: &str, value: serde_json::Value| {
            doc.apply(&Op::SetProp {
                path: path.into(),
                value: serde_json::from_value(value).unwrap(),
                reason: "test".into(),
            })
            .unwrap();
        };
        set(
            &mut doc,
            "comp:main/layer:ring/shape.stroke",
            json!({"width": 4.0, "color": BLUE}),
        );
        set(
            &mut doc,
            "comp:main/layer:ring/shape.stroke.width",
            json!(8.0),
        );
        set(
            &mut doc,
            "comp:main/layer:ring/shape.stroke.trim_end",
            json!(0.5),
        );
        set(
            &mut doc,
            "comp:main/layer:ring/shape.stroke.cap",
            json!("round"),
        );
        let s = doc.comps["main"].layers[0]
            .shape
            .as_ref()
            .unwrap()
            .stroke
            .as_ref()
            .unwrap();
        assert_eq!(s.width_at(0.0, &doc).unwrap(), 8.0);
        assert_eq!(s.trim_at(0.0, &doc).unwrap(), [0.0, 0.5]);
        assert_eq!(s.cap, StrokeCap::Round);
        assert_eq!(s.color_at(0.0, &doc).unwrap().to_hex(), BLUE);
    }

    #[test]
    fn a_shape_without_a_stroke_has_no_stroke_key_on_the_wire() {
        let doc = doc_with(ShapeKind::Rect, Some(RED), None);
        let v = serde_json::to_value(&doc).unwrap();
        let shape = &v["comps"]["main"]["layers"][0]["shape"];
        assert!(shape.get("stroke").is_none(), "{shape}");
        let with = doc_with(
            ShapeKind::Rect,
            Some(RED),
            Some(stroke(Prop::number(2.0), BLUE)),
        );
        let v = serde_json::to_value(&with).unwrap();
        let s = &v["comps"]["main"]["layers"][0]["shape"]["stroke"];
        assert_eq!(s["width"], json!(2.0));
        assert_eq!(s["color"], json!(BLUE));
        assert_eq!(s["cap"], json!("butt"));
    }
}
