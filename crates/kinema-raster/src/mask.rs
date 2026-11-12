//! Masks: shapes that cut a layer, drawn with signed distance fields.
//!
//! A mask's coverage at a pixel comes from its distance to the outline, so edges are
//! anti-aliased exactly (no supersampling noise) and feather, expansion and inversion are
//! each one line of arithmetic. Coordinates are the layer's own pixels with the origin at its
//! box centre; the layer's position and scale carry the mask with it.
//!
//! Combining follows After Effects: masks apply in order. The first mask decides the starting
//! point: `subtract` starts from the whole layer and cuts the shape out of it; `add`,
//! `intersect` and `difference` start from nothing (an intersect or difference with nothing
//! before it has nothing to intersect, so it behaves as `add`).

use crate::Canvas;
use kinema_doc::{Doc, EvalError, Mask, MaskMode, MaskShape, PathPoint, ResolvedMask};

/// Line segments per bezier segment when a path is flattened. Fixed, so output is
/// deterministic and the cost is predictable.
const FLATTEN: usize = 24;

/// Signed distance from `p` to a rounded rectangle centred on the origin: negative inside.
fn rect_sdf(p: [f64; 2], half: [f64; 2], radius: f64) -> f64 {
    let r = radius.clamp(0.0, half[0].min(half[1]));
    let q = [p[0].abs() - (half[0] - r), p[1].abs() - (half[1] - r)];
    let outside = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt();
    outside + q[0].max(q[1]).min(0.0) - r
}

/// Approximate signed distance to an ellipse (Inigo Quilez's first-order form). It is exact
/// on the outline and within a fraction of a pixel nearby, which is all coverage needs.
fn ellipse_sdf(p: [f64; 2], radii: [f64; 2]) -> f64 {
    let (a, b) = (radii[0].max(1e-6), radii[1].max(1e-6));
    let k0 = ((p[0] / a).powi(2) + (p[1] / b).powi(2)).sqrt();
    let k1 = ((p[0] / (a * a)).powi(2) + (p[1] / (b * b)).powi(2)).sqrt();
    if k1 < 1e-12 {
        // The exact centre: the nearest outline point is along the short axis.
        return -a.min(b);
    }
    k0 * (k0 - 1.0) / k1
}

/// A closed path flattened to line segments.
struct Polygon {
    edges: Vec<([f64; 2], [f64; 2])>,
}

fn cubic(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [
        a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0],
        a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1],
    ]
}

impl Polygon {
    fn from_points(points: &[PathPoint]) -> Polygon {
        let n = points.len();
        let mut verts: Vec<[f64; 2]> = Vec::with_capacity(n * FLATTEN);
        for i in 0..n {
            let (a, b) = (&points[i], &points[(i + 1) % n]);
            let straight = a.handle_out == [0.0, 0.0] && b.handle_in == [0.0, 0.0];
            if straight {
                verts.push(a.p);
                continue;
            }
            let c1 = [a.p[0] + a.handle_out[0], a.p[1] + a.handle_out[1]];
            let c2 = [b.p[0] + b.handle_in[0], b.p[1] + b.handle_in[1]];
            for s in 0..FLATTEN {
                verts.push(cubic(a.p, c1, c2, b.p, s as f64 / FLATTEN as f64));
            }
        }
        let m = verts.len();
        let edges = (0..m).map(|i| (verts[i], verts[(i + 1) % m])).collect();
        Polygon { edges }
    }

    /// Signed distance: negative inside (non-zero winding), positive outside.
    fn sdf(&self, p: [f64; 2]) -> f64 {
        let mut best = f64::INFINITY;
        let mut winding = 0i32;
        for &(a, b) in &self.edges {
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let (wx, wy) = (p[0] - a[0], p[1] - a[1]);
            let len2 = ex * ex + ey * ey;
            let t = if len2 > 0.0 {
                ((wx * ex + wy * ey) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (dx, dy) = (wx - ex * t, wy - ey * t);
            best = best.min(dx * dx + dy * dy);
            // Winding number by upward/downward crossings of the horizontal ray from p.
            if a[1] <= p[1] {
                if b[1] > p[1] && ex * wy - ey * wx > 0.0 {
                    winding += 1;
                }
            } else if b[1] <= p[1] && ex * wy - ey * wx < 0.0 {
                winding -= 1;
            }
        }
        let d = best.sqrt();
        if winding != 0 {
            -d
        } else {
            d
        }
    }
}

enum Field {
    Rect([f64; 2], f64),
    Ellipse([f64; 2]),
    Path(Polygon),
}

impl Field {
    fn new(shape: &MaskShape) -> Field {
        match shape {
            MaskShape::Rect { size, radius } => {
                Field::Rect([size[0] / 2.0, size[1] / 2.0], *radius)
            }
            MaskShape::Ellipse { size } => Field::Ellipse([size[0] / 2.0, size[1] / 2.0]),
            MaskShape::Path { points, .. } => Field::Path(Polygon::from_points(points)),
        }
    }

    fn sdf(&self, p: [f64; 2]) -> f64 {
        match self {
            Field::Rect(half, r) => rect_sdf(p, *half, *r),
            Field::Ellipse(radii) => ellipse_sdf(p, *radii),
            Field::Path(poly) => poly.sdf(p),
        }
    }
}

/// Coverage 0..1 from a signed distance in layer pixels. With no feather the edge is one
/// output pixel wide (`aa`, in layer pixels); with feather the ramp is `feather` wide,
/// centred on the outline.
fn coverage(d: f64, feather: f64, aa: f64) -> f64 {
    let width = feather.max(aa);
    // Smoothstep across [-width/2, width/2], inside is positive coverage.
    let x = (0.5 - d / width).clamp(0.0, 1.0);
    if feather > 0.0 {
        x * x * (3.0 - 2.0 * x)
    } else {
        x
    }
}

/// Resolve every mask of a layer at one instant. A mask's numbers are properties, so the
/// renderer never reads the document's `Mask` directly.
pub(crate) fn resolve(masks: &[Mask], t: f64, doc: &Doc) -> Result<Vec<ResolvedMask>, EvalError> {
    masks.iter().map(|m| m.resolve(t, doc)).collect()
}

/// The combined coverage of a layer's masks at one point, 0..1.
fn combine(masks: &[(ResolvedMask, Field)], p: [f64; 2], aa: f64) -> f64 {
    let mut acc = match masks.first().map(|(m, _)| m.mode) {
        Some(MaskMode::Subtract) => 1.0,
        _ => 0.0,
    };
    for (i, (m, field)) in masks.iter().enumerate() {
        let local = [p[0] - m.position[0], p[1] - m.position[1]];
        let d = field.sdf(local) - m.expansion;
        let mut c = coverage(d, m.feather, aa);
        if m.invert {
            c = 1.0 - c;
        }
        c *= m.opacity;
        acc = match (i, m.mode) {
            (0, MaskMode::Subtract) => acc * (1.0 - c),
            (0, _) => c,
            (_, MaskMode::Add) => acc + c - acc * c,
            (_, MaskMode::Subtract) => acc * (1.0 - c),
            (_, MaskMode::Intersect) => acc * c,
            (_, MaskMode::Difference) => acc + c - 2.0 * acc * c,
        };
    }
    acc.clamp(0.0, 1.0)
}

/// Multiply `canvas`'s alpha by the layer's masks.
///
/// `centre` is the layer box centre in canvas pixels; `layer_scale` is the layer's own
/// scale (its sign mirrors the mask along with the picture) and `px_scale` the render scale.
pub(crate) fn apply(
    canvas: &mut Canvas,
    masks: &[ResolvedMask],
    centre: [f64; 2],
    layer_scale: [f64; 2],
    px_scale: f64,
) {
    if masks.is_empty() {
        return;
    }
    let fields: Vec<(ResolvedMask, Field)> = masks
        .iter()
        .map(|m| (m.clone(), Field::new(&m.shape)))
        .collect();
    let (sx, sy) = (layer_scale[0] * px_scale, layer_scale[1] * px_scale);
    if sx == 0.0 || sy == 0.0 {
        // A layer scaled to nothing has nothing to cut; leave it as it is.
        return;
    }
    // One output pixel, in layer pixels, so an unfeathered edge is exactly one pixel soft.
    let aa = 1.0 / ((sx.abs() + sy.abs()) / 2.0);
    for y in 0..canvas.height {
        for x in 0..canvas.width {
            let o = (y as usize * canvas.width as usize + x as usize) * 4 + 3;
            if canvas.data[o] == 0 {
                continue;
            }
            let p = [
                (x as f64 + 0.5 - centre[0]) / sx,
                (y as f64 + 0.5 - centre[1]) / sy,
            ];
            let c = combine(&fields, p, aa);
            canvas.data[o] = (canvas.data[o] as f64 * c).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white(w: u32, h: u32) -> Canvas {
        let mut c = Canvas::new(w, h);
        for px in c.data.chunks_mut(4) {
            px.copy_from_slice(&[255, 255, 255, 255]);
        }
        c
    }

    fn alpha(c: &Canvas, x: u32, y: u32) -> u8 {
        c.data[(y as usize * c.width as usize + x as usize) * 4 + 3]
    }

    fn mask(id: &str, shape: MaskShape) -> ResolvedMask {
        ResolvedMask {
            id: id.into(),
            shape,
            mode: MaskMode::Add,
            position: [0.0, 0.0],
            opacity: 1.0,
            feather: 0.0,
            expansion: 0.0,
            invert: false,
        }
    }

    fn circle(r: f64) -> MaskShape {
        MaskShape::Ellipse {
            size: [2.0 * r, 2.0 * r],
        }
    }

    fn run(c: &mut Canvas, masks: &[ResolvedMask]) {
        let centre = [c.width as f64 / 2.0, c.height as f64 / 2.0];
        apply(c, masks, centre, [1.0, 1.0], 1.0);
    }

    #[test]
    fn an_ellipse_keeps_its_inside_and_removes_its_outside() {
        let mut c = white(100, 100);
        run(&mut c, &[mask("m", circle(30.0))]);
        assert_eq!(alpha(&c, 50, 50), 255);
        assert_eq!(alpha(&c, 5, 5), 0);
        assert_eq!(
            alpha(&c, 50, 15),
            0,
            "20 px beyond a radius of 30 is outside"
        );
        assert_eq!(alpha(&c, 50, 25), 255, "5 px inside the radius");
    }

    #[test]
    fn an_unfeathered_edge_is_one_pixel_soft_and_the_area_is_right() {
        let mut c = white(200, 200);
        run(&mut c, &[mask("m", circle(60.0))]);
        let area: f64 = c.data.chunks(4).map(|p| p[3] as f64 / 255.0).sum();
        let exact = std::f64::consts::PI * 60.0 * 60.0;
        assert!(
            (area - exact).abs() / exact < 0.004,
            "area {area} vs pi r^2 {exact}"
        );
    }

    #[test]
    fn feather_widens_the_edge_monotonically() {
        let mut c = white(200, 20);
        let mut m = mask(
            "m",
            MaskShape::Rect {
                size: [100.0, 200.0],
                radius: 0.0,
            },
        );
        m.feather = 20.0;
        run(&mut c, &[m]);
        // Walking right from the centre across the right edge at x = 150.
        let row: Vec<u8> = (100..200).map(|x| alpha(&c, x, 10)).collect();
        assert!(
            row.windows(2).all(|w| w[0] >= w[1]),
            "coverage must fall away from the shape"
        );
        assert_eq!(row[0], 255);
        assert!(
            alpha(&c, 150, 10) > 100 && alpha(&c, 150, 10) < 155,
            "half at the outline"
        );
        assert_eq!(
            alpha(&c, 170, 10),
            0,
            "past half the feather width it is gone"
        );
        assert!(
            alpha(&c, 142, 10) > 200 && alpha(&c, 142, 10) < 255,
            "soft inside the outline too"
        );
    }

    #[test]
    fn expansion_grows_and_shrinks() {
        let mut grown = white(100, 100);
        let mut m = mask("m", circle(20.0));
        m.expansion = 10.0;
        run(&mut grown, &[m.clone()]);
        assert_eq!(
            alpha(&grown, 50, 25),
            255,
            "25 px out is inside a grown radius of 30"
        );
        let mut shrunk = white(100, 100);
        m.expansion = -10.0;
        run(&mut shrunk, &[m]);
        assert_eq!(
            alpha(&shrunk, 50, 35),
            0,
            "15 px out is outside a shrunk radius of 10"
        );
        assert_eq!(alpha(&shrunk, 50, 45), 255);
    }

    #[test]
    fn invert_swaps_inside_and_outside() {
        let mut c = white(100, 100);
        let mut m = mask("m", circle(30.0));
        m.invert = true;
        run(&mut c, &[m]);
        assert_eq!(alpha(&c, 50, 50), 0);
        assert_eq!(alpha(&c, 3, 3), 255);
    }

    #[test]
    fn subtract_cuts_a_hole_and_a_leading_subtract_starts_from_the_whole_layer() {
        let mut c = white(100, 100);
        let mut hole = mask("hole", circle(15.0));
        hole.mode = MaskMode::Subtract;
        run(&mut c, &[mask("disc", circle(40.0)), hole.clone()]);
        assert_eq!(alpha(&c, 50, 50), 0, "the hole");
        assert_eq!(alpha(&c, 50, 20), 255, "the ring that is left");
        assert_eq!(alpha(&c, 2, 2), 0, "outside the disc");

        let mut c = white(100, 100);
        run(&mut c, &[hole]);
        assert_eq!(alpha(&c, 50, 50), 0);
        assert_eq!(
            alpha(&c, 2, 2),
            255,
            "a lone subtract keeps everything else"
        );
    }

    #[test]
    fn intersect_keeps_only_the_overlap_and_difference_drops_it() {
        let a = mask(
            "a",
            MaskShape::Rect {
                size: [60.0, 60.0],
                radius: 0.0,
            },
        );
        let mut b = mask(
            "b",
            MaskShape::Rect {
                size: [60.0, 60.0],
                radius: 0.0,
            },
        );
        b.position = [30.0, 0.0];

        let mut both = b.clone();
        both.mode = MaskMode::Intersect;
        let mut c = white(160, 100);
        run(&mut c, &[a.clone(), both]);
        assert_eq!(alpha(&c, 95, 50), 255, "inside both squares");
        assert_eq!(alpha(&c, 60, 50), 0, "only in the first");
        assert_eq!(alpha(&c, 110, 50), 0, "only in the second");

        let mut diff = b;
        diff.mode = MaskMode::Difference;
        let mut c = white(160, 100);
        run(&mut c, &[a, diff]);
        assert_eq!(alpha(&c, 95, 50), 0, "the overlap is dropped");
        assert_eq!(alpha(&c, 60, 50), 255);
        assert_eq!(alpha(&c, 110, 50), 255);
    }

    #[test]
    fn opacity_scales_coverage() {
        let mut c = white(100, 100);
        let mut m = mask("m", circle(30.0));
        m.opacity = 0.5;
        run(&mut c, &[m]);
        let a = alpha(&c, 50, 50);
        assert!((127..=129).contains(&a), "half opacity, got {a}");
    }

    #[test]
    fn a_closed_path_masks_its_area_and_a_rounded_rect_cuts_its_corners() {
        let pt = |x: f64, y: f64| PathPoint {
            p: [x, y],
            handle_in: [0.0; 2],
            handle_out: [0.0; 2],
        };
        let tri = MaskShape::Path {
            points: vec![pt(-30.0, 30.0), pt(30.0, 30.0), pt(0.0, -30.0)],
            closed: true,
        };
        let mut c = white(100, 100);
        run(&mut c, &[mask("tri", tri)]);
        assert_eq!(alpha(&c, 50, 70), 255, "inside near the base");
        assert_eq!(alpha(&c, 50, 25), 255, "inside near the apex");
        assert_eq!(alpha(&c, 25, 30), 0, "outside the slanted edge");
        assert_eq!(alpha(&c, 50, 90), 0, "below the base");

        let mut c = white(100, 100);
        run(
            &mut c,
            &[mask(
                "r",
                MaskShape::Rect {
                    size: [60.0, 60.0],
                    radius: 20.0,
                },
            )],
        );
        assert_eq!(alpha(&c, 50, 50), 255);
        assert_eq!(alpha(&c, 21, 21), 0, "a rounded corner is cut away");
        assert_eq!(
            alpha(&c, 35, 21),
            255,
            "but the straight run of the edge stays"
        );
    }

    #[test]
    fn bezier_handles_make_a_curve_not_a_polygon() {
        // Four points with circle handles (kappa) approximate a circle of radius 30.
        let k = 30.0 * 0.552_284_75;
        let p = |x: f64, y: f64, hi: [f64; 2], ho: [f64; 2]| PathPoint {
            p: [x, y],
            handle_in: hi,
            handle_out: ho,
        };
        let path = MaskShape::Path {
            points: vec![
                p(30.0, 0.0, [0.0, -k], [0.0, k]),
                p(0.0, 30.0, [k, 0.0], [-k, 0.0]),
                p(-30.0, 0.0, [0.0, k], [0.0, -k]),
                p(0.0, -30.0, [-k, 0.0], [k, 0.0]),
            ],
            closed: true,
        };
        let mut c = white(100, 100);
        run(&mut c, &[mask("circle", path)]);
        let area: f64 = c.data.chunks(4).map(|px| px[3] as f64 / 255.0).sum();
        let exact = std::f64::consts::PI * 900.0;
        assert!(
            (area - exact).abs() / exact < 0.01,
            "area {area} vs {exact}"
        );
        // 45 degrees out at radius 29 (inside) and 31.5 (outside).
        let d = |r: f64| (50.0 + r * std::f64::consts::FRAC_1_SQRT_2) as u32;
        assert_eq!(alpha(&c, d(29.0), d(29.0)), 255);
        assert_eq!(alpha(&c, d(32.0) + 1, d(32.0) + 1), 0);
    }

    #[test]
    fn the_mask_follows_the_layer_position_and_scale() {
        let mut c = white(200, 100);
        // Layer centre at x = 150, scaled 2x: a radius-10 circle becomes radius 20.
        apply(
            &mut c,
            &[mask("m", circle(10.0))],
            [150.0, 50.0],
            [2.0, 2.0],
            1.0,
        );
        assert_eq!(alpha(&c, 150, 50), 255);
        assert_eq!(alpha(&c, 165, 50), 255, "15 px out is inside 20");
        assert_eq!(alpha(&c, 175, 50), 0, "25 px out is outside 20");
        assert_eq!(alpha(&c, 50, 50), 0, "nothing at the old position");
    }

    #[test]
    fn transparent_pixels_stay_transparent_and_no_masks_change_nothing() {
        let mut c = Canvas::new(40, 40);
        run(&mut c, &[mask("m", circle(10.0))]);
        assert!(c.data.iter().all(|&b| b == 0));
        let mut d = white(10, 10);
        let before = d.data.clone();
        run(&mut d, &[]);
        assert_eq!(d.data, before);
    }
}
