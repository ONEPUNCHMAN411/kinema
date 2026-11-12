//! Layer rotation.
//!
//! A layer is drawn upright on its own canvas, cut by its masks, and then turned about its
//! centre. Positive angles turn clockwise on screen (the After Effects convention, with y
//! pointing down). Turning is an inverse-mapped bilinear resample in premultiplied colour,
//! so edges stay soft without a dark or light fringe.
//!
//! Resampling an already-rasterised layer is slightly softer than rasterising it rotated.
//! That is the price of drawing every layer kind (text, shapes, gradients, pictures, nested
//! comps) with one rotation path instead of one per kind.

use crate::Canvas;

/// True when turning by `degrees` would change anything.
pub(crate) fn is_turned(degrees: f64) -> bool {
    degrees.is_finite()
        && degrees.rem_euclid(360.0).abs() > 1e-9
        && (360.0 - degrees.rem_euclid(360.0)).abs() > 1e-9
}

/// Rotate `canvas` by `degrees` clockwise about `(cx, cy)`, in place.
pub(crate) fn rotate(canvas: &mut Canvas, degrees: f64, cx: f64, cy: f64) {
    if !is_turned(degrees) {
        return;
    }
    let (w, h) = (canvas.width as i64, canvas.height as i64);
    // Where the layer actually has pixels: no point visiting the rest of a 1080p canvas.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1i64, -1i64);
    for y in 0..h {
        for x in 0..w {
            if canvas.data[((y * w + x) * 4 + 3) as usize] != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x1 < 0 {
        return;
    }

    let (sin, cos) = degrees.to_radians().sin_cos();
    // The turned bounding box: the four corners of the source box, turned.
    let corners = [
        (x0 as f64, y0 as f64),
        ((x1 + 1) as f64, y0 as f64),
        (x0 as f64, (y1 + 1) as f64),
        ((x1 + 1) as f64, (y1 + 1) as f64),
    ];
    let (mut dx0, mut dy0, mut dx1, mut dy1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (px, py) in corners {
        let (rx, ry) = (px - cx, py - cy);
        let (tx, ty) = (cx + rx * cos - ry * sin, cy + rx * sin + ry * cos);
        dx0 = dx0.min(tx);
        dy0 = dy0.min(ty);
        dx1 = dx1.max(tx);
        dy1 = dy1.max(ty);
    }
    let (dx0, dy0) = (
        (dx0.floor() as i64 - 1).max(0),
        (dy0.floor() as i64 - 1).max(0),
    );
    let (dx1, dy1) = (
        (dx1.ceil() as i64 + 1).min(w),
        (dy1.ceil() as i64 + 1).min(h),
    );

    let src = canvas.data.clone();
    canvas.data.iter_mut().for_each(|b| *b = 0);
    // Premultiplied sample of the source at a pixel, zero outside the canvas.
    let fetch = |x: i64, y: i64| -> [f32; 4] {
        if x < 0 || y < 0 || x >= w || y >= h {
            return [0.0; 4];
        }
        let o = ((y * w + x) * 4) as usize;
        let a = src[o + 3] as f32 / 255.0;
        [
            src[o] as f32 * a,
            src[o + 1] as f32 * a,
            src[o + 2] as f32 * a,
            a,
        ]
    };
    for y in dy0..dy1 {
        for x in dx0..dx1 {
            // Inverse map: turn the destination pixel centre back by -degrees.
            let (rx, ry) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
            let sx = cx + rx * cos + ry * sin - 0.5;
            let sy = cy - rx * sin + ry * cos - 0.5;
            let (fx, fy) = (sx.floor(), sy.floor());
            let (tx, ty) = ((sx - fx) as f32, (sy - fy) as f32);
            let (ix, iy) = (fx as i64, fy as i64);
            let (p00, p10, p01, p11) = (
                fetch(ix, iy),
                fetch(ix + 1, iy),
                fetch(ix, iy + 1),
                fetch(ix + 1, iy + 1),
            );
            let mut acc = [0f32; 4];
            for k in 0..4 {
                acc[k] = (p00[k] * (1.0 - tx) + p10[k] * tx) * (1.0 - ty)
                    + (p01[k] * (1.0 - tx) + p11[k] * tx) * ty;
            }
            if acc[3] > 1e-6 {
                let o = ((y * w + x) * 4) as usize;
                canvas.data[o] = (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8;
                canvas.data[o + 1] = (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8;
                canvas.data[o + 2] = (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8;
                canvas.data[o + 3] = (acc[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(w: u32, h: u32) -> Canvas {
        // A horizontal bar, 40 px long and 6 px thick, centred on the canvas.
        let mut c = Canvas::new(w, h);
        let (cx, cy) = (w / 2, h / 2);
        for y in cy - 3..cy + 3 {
            for x in cx - 20..cx + 20 {
                let o = ((y * w + x) * 4) as usize;
                c.data[o..o + 4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        c
    }

    fn alpha(c: &Canvas, x: u32, y: u32) -> u8 {
        c.data[((y * c.width + x) * 4 + 3) as usize]
    }

    #[test]
    fn a_quarter_turn_makes_the_horizontal_bar_vertical() {
        let mut c = bar(100, 100);
        rotate(&mut c, 90.0, 50.0, 50.0);
        assert_eq!(alpha(&c, 50, 35), 255, "the bar now reaches up");
        assert_eq!(alpha(&c, 50, 65), 255, "and down");
        assert_eq!(alpha(&c, 30, 50), 0, "and no longer sideways");
        assert_eq!(alpha(&c, 70, 50), 0);
    }

    #[test]
    fn positive_is_clockwise_on_screen() {
        // A marker right of centre, turned 90 degrees clockwise, ends up below centre.
        let mut c = Canvas::new(100, 100);
        for y in 48..52 {
            for x in 70..74 {
                let o = ((y * 100 + x) * 4) as usize;
                c.data[o..o + 4].copy_from_slice(&[0, 255, 0, 255]);
            }
        }
        rotate(&mut c, 90.0, 50.0, 50.0);
        assert_eq!(
            alpha(&c, 50, 72),
            255,
            "the marker moved from the right to below"
        );
        assert_eq!(alpha(&c, 72, 50), 0);
    }

    #[test]
    fn a_full_turn_and_zero_change_nothing() {
        let original = bar(64, 64);
        for angle in [0.0, 360.0, -360.0, 720.0] {
            let mut c = original.clone();
            rotate(&mut c, angle, 32.0, 32.0);
            assert_eq!(c.data, original.data, "{angle} degrees must be a no-op");
        }
    }

    #[test]
    fn a_half_turn_about_the_centre_maps_the_bar_onto_itself() {
        let mut c = bar(100, 100);
        let before = c.data.clone();
        rotate(&mut c, 180.0, 50.0, 50.0);
        let diff = c
            .data
            .iter()
            .zip(&before)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap();
        assert!(diff <= 1, "differs by {diff}");
    }

    #[test]
    fn rotation_keeps_the_area_and_leaves_no_colour_fringe() {
        let mut c = bar(160, 160);
        let area = |c: &Canvas| -> f64 { c.data.chunks(4).map(|p| p[3] as f64 / 255.0).sum() };
        let before = area(&c);
        rotate(&mut c, 33.0, 80.0, 80.0);
        let after = area(&c);
        assert!(
            (after - before).abs() / before < 0.02,
            "area {before} became {after}"
        );
        for p in c.data.chunks(4).filter(|p| p[3] > 0) {
            assert!(
                p[0] >= 250 && p[1] <= 2,
                "soft edge pixel {p:?} is not pure red"
            );
        }
    }

    #[test]
    fn an_empty_canvas_and_a_turn_about_a_far_point_do_not_panic() {
        let mut empty = Canvas::new(50, 50);
        rotate(&mut empty, 45.0, 25.0, 25.0);
        assert!(empty.data.iter().all(|&b| b == 0));
        let mut c = bar(100, 100);
        rotate(&mut c, 45.0, 5000.0, -3000.0);
        assert_eq!(c.data.len(), 100 * 100 * 4);
    }

    #[test]
    fn is_turned_recognises_multiples_of_a_full_turn() {
        assert!(!is_turned(0.0) && !is_turned(360.0) && !is_turned(-720.0));
        assert!(is_turned(0.01) && is_turned(-90.0) && is_turned(359.9));
        assert!(!is_turned(f64::NAN));
    }
}

/// The axis-aligned box that bounds `boxed` (`[x, y, w, h]`) after it is turned by `degrees`
/// about `(cx, cy)`. Modifiers limit their work to a layer's box; for a turned layer that
/// box has to be the turned one, or a glow is cut off where the layer used to be.
pub(crate) fn turned_bounds(boxed: [f64; 4], degrees: f64, cx: f64, cy: f64) -> [f64; 4] {
    if !is_turned(degrees) {
        return boxed;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let [x, y, w, h] = boxed;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
        let (rx, ry) = (px - cx, py - cy);
        let (tx, ty) = (cx + rx * cos - ry * sin, cy + rx * sin + ry * cos);
        x0 = x0.min(tx);
        y0 = y0.min(ty);
        x1 = x1.max(tx);
        y1 = y1.max(ty);
    }
    [x0, y0, x1 - x0, y1 - y0]
}

#[cfg(test)]
mod bounds_tests {
    use super::*;

    #[test]
    fn a_quarter_turn_swaps_width_and_height_about_the_centre() {
        let b = turned_bounds([40.0, 45.0, 20.0, 10.0], 90.0, 50.0, 50.0);
        assert!(
            (b[0] - 45.0).abs() < 1e-9 && (b[1] - 40.0).abs() < 1e-9,
            "{b:?}"
        );
        assert!(
            (b[2] - 10.0).abs() < 1e-9 && (b[3] - 20.0).abs() < 1e-9,
            "{b:?}"
        );
    }

    #[test]
    fn no_turn_returns_the_box_unchanged() {
        assert_eq!(
            turned_bounds([1.0, 2.0, 3.0, 4.0], 0.0, 9.0, 9.0),
            [1.0, 2.0, 3.0, 4.0]
        );
    }

    #[test]
    fn a_thirty_degree_bar_has_a_taller_box() {
        let b = turned_bounds([240.0, 480.0, 520.0, 40.0], 30.0, 500.0, 500.0);
        assert!(b[3] > 250.0 && b[2] < 520.0 + 1.0 && b[2] > 440.0, "{b:?}");
    }
}
