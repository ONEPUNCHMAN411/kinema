//! SVG path data, as a path shape's points and handles.
//!
//! Accepts the subset agents draw with: `M L H V C S Q T Z`, absolute and relative, and one
//! subpath. Quadratic segments are raised to cubics, which is exact. Arcs (`A`) are refused with
//! a hint rather than approximated silently. The result is in the path's own space: the points
//! are as written, and [`SvgPath::fitted`] moves them so their box starts at the origin.

use crate::DocError;

/// A parsed subpath: anchors, one `[in_x, in_y, out_x, out_y]` handle set per anchor (all zero
/// when the path has no curves there), and whether it closes.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgPath {
    pub points: Vec<[f64; 2]>,
    pub handles: Vec<[f64; 4]>,
    pub closed: bool,
}

fn bad(code: &'static str, message: String, hint: &str) -> DocError {
    DocError::Invalid {
        code,
        message,
        hint: hint.to_string(),
    }
}

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn skip_sep(&mut self) {
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',')
        {
            self.i += 1;
        }
    }

    fn peek_number(&mut self) -> bool {
        self.skip_sep();
        self.i < self.s.len() && matches!(self.s[self.i], b'0'..=b'9' | b'.' | b'+' | b'-')
    }

    /// One number in SVG's grammar: an optional sign, digits with at most one point, and an
    /// optional exponent. `1.5.5` is two numbers, as in SVG.
    fn number(&mut self) -> Result<f64, DocError> {
        self.skip_sep();
        let start = self.i;
        let s = self.s;
        let mut j = self.i;
        if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
            j += 1;
        }
        let mut digits = 0;
        let mut point = false;
        while j < s.len() {
            match s[j] {
                b'0'..=b'9' => digits += 1,
                b'.' if !point => point = true,
                _ => break,
            }
            j += 1;
        }
        if digits == 0 {
            return Err(bad(
                "svg-bad-number",
                format!("expected a number at byte {start}"),
                "write the path as SVG path data: command letters with numbers, separated by spaces or commas",
            ));
        }
        if j < s.len() && (s[j] == b'e' || s[j] == b'E') {
            let mut k = j + 1;
            if k < s.len() && (s[k] == b'+' || s[k] == b'-') {
                k += 1;
            }
            if k < s.len() && s[k].is_ascii_digit() {
                while k < s.len() && s[k].is_ascii_digit() {
                    k += 1;
                }
                j = k;
            }
        }
        self.i = j;
        let text = std::str::from_utf8(&s[start..j]).unwrap_or("0");
        text.parse::<f64>().map_err(|_| {
            bad(
                "svg-bad-number",
                format!("`{text}` is not a number"),
                "write each coordinate as a finite decimal number",
            )
        })
    }

    fn command(&mut self) -> Option<u8> {
        self.skip_sep();
        if self.i < self.s.len() && self.s[self.i].is_ascii_alphabetic() {
            let c = self.s[self.i];
            self.i += 1;
            Some(c)
        } else {
            None
        }
    }
}

/// Build the path from SVG path data. The first command must be a move.
pub fn parse_svg_path(d: &str) -> Result<SvgPath, DocError> {
    let mut cur_cursor = Cursor {
        s: d.as_bytes(),
        i: 0,
    };
    let c = &mut cur_cursor;
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut ctrl_in: Vec<Option<[f64; 2]>> = Vec::new();
    let mut ctrl_out: Vec<Option<[f64; 2]>> = Vec::new();
    let mut cur = [0.0f64, 0.0];
    let mut start = [0.0f64, 0.0];
    let mut closed = false;
    let mut opened = false;
    // The last cubic's second control (for S) and the last quadratic's control (for T), reset by
    // any other command.
    let mut last_cubic: Option<[f64; 2]> = None;
    let mut last_quad: Option<[f64; 2]> = None;

    let push_anchor = |p: [f64; 2],
                       pin: Option<[f64; 2]>,
                       pts: &mut Vec<[f64; 2]>,
                       cin: &mut Vec<Option<[f64; 2]>>,
                       cout: &mut Vec<Option<[f64; 2]>>| {
        pts.push(p);
        cin.push(pin);
        cout.push(None);
    };

    while let Some(cmd) = c.command() {
        let rel = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();
        if closed && upper != b'M' {
            return Err(bad(
                "svg-after-close",
                format!("command `{}` follows a Z", cmd as char),
                "one closed subpath per shape: start a new shape for another subpath",
            ));
        }
        let base = if rel { cur } else { [0.0, 0.0] };
        let mut first = true;
        loop {
            // Implicit repeats: a command letter with more numbers after it repeats (M becomes L).
            if !first && !c.peek_number() {
                break;
            }
            let mut cmd_now = upper;
            if !first && upper == b'M' {
                cmd_now = b'L';
            }
            match cmd_now {
                b'M' => {
                    if opened {
                        return Err(bad(
                            "svg-multiple-subpaths",
                            "a second M starts another subpath".to_string(),
                            "give the path one subpath, or split it into one shape per subpath",
                        ));
                    }
                    let x = c.number()? + base[0];
                    let y = c.number()? + base[1];
                    cur = [x, y];
                    start = cur;
                    push_anchor(cur, None, &mut points, &mut ctrl_in, &mut ctrl_out);
                    opened = true;
                    last_cubic = None;
                    last_quad = None;
                }
                b'L' => {
                    require_open(opened)?;
                    let x = c.number()? + base[0];
                    let y = c.number()? + base[1];
                    cur = [x, y];
                    push_anchor(cur, None, &mut points, &mut ctrl_in, &mut ctrl_out);
                    last_cubic = None;
                    last_quad = None;
                }
                b'H' => {
                    require_open(opened)?;
                    let x = c.number()? + if rel { cur[0] } else { 0.0 };
                    cur = [x, cur[1]];
                    push_anchor(cur, None, &mut points, &mut ctrl_in, &mut ctrl_out);
                    last_cubic = None;
                    last_quad = None;
                }
                b'V' => {
                    require_open(opened)?;
                    let y = c.number()? + if rel { cur[1] } else { 0.0 };
                    cur = [cur[0], y];
                    push_anchor(cur, None, &mut points, &mut ctrl_in, &mut ctrl_out);
                    last_cubic = None;
                    last_quad = None;
                }
                b'C' | b'S' => {
                    require_open(opened)?;
                    let c1 = if cmd_now == b'C' {
                        let x = c.number()? + base[0];
                        let y = c.number()? + base[1];
                        [x, y]
                    } else {
                        match last_cubic {
                            Some(prev) => [2.0 * cur[0] - prev[0], 2.0 * cur[1] - prev[1]],
                            None => cur,
                        }
                    };
                    let c2x = c.number()? + base[0];
                    let c2y = c.number()? + base[1];
                    let p = [c.number()? + base[0], c.number()? + base[1]];
                    cubic_to(
                        cur,
                        c1,
                        [c2x, c2y],
                        p,
                        &mut points,
                        &mut ctrl_in,
                        &mut ctrl_out,
                    );
                    last_cubic = Some([c2x, c2y]);
                    last_quad = None;
                    cur = p;
                }
                b'Q' | b'T' => {
                    require_open(opened)?;
                    let q = if cmd_now == b'Q' {
                        let x = c.number()? + base[0];
                        let y = c.number()? + base[1];
                        [x, y]
                    } else {
                        match last_quad {
                            Some(prev) => [2.0 * cur[0] - prev[0], 2.0 * cur[1] - prev[1]],
                            None => cur,
                        }
                    };
                    let p = [c.number()? + base[0], c.number()? + base[1]];
                    // A quadratic with control q is the cubic with controls at 2/3 of the way to q.
                    let c1 = [
                        cur[0] + 2.0 / 3.0 * (q[0] - cur[0]),
                        cur[1] + 2.0 / 3.0 * (q[1] - cur[1]),
                    ];
                    let c2 = [
                        p[0] + 2.0 / 3.0 * (q[0] - p[0]),
                        p[1] + 2.0 / 3.0 * (q[1] - p[1]),
                    ];
                    cubic_to(cur, c1, c2, p, &mut points, &mut ctrl_in, &mut ctrl_out);
                    last_quad = Some(q);
                    last_cubic = None;
                    cur = p;
                }
                b'Z' => {
                    require_open(opened)?;
                    closed = true;
                    // A path that returns to its start has its last anchor on the first: drop
                    // the copy and carry its incoming curve onto the start, so the ring is clean.
                    if points.len() > 1 && near(cur, start) {
                        points.pop();
                        let lin = ctrl_in.pop().flatten();
                        ctrl_out.pop();
                        if lin.is_some() {
                            ctrl_in[0] = lin;
                        }
                    }
                    cur = start;
                    last_cubic = None;
                    last_quad = None;
                    break;
                }
                other => {
                    return Err(bad(
                        "svg-unsupported-command",
                        format!("the SVG command `{}` is not supported", other as char),
                        "use M, L, H, V, C, S, Q, T and Z; convert an arc (A) to cubic segments (C) first",
                    ));
                }
            }
            first = false;
            if cmd_now == b'Z' {
                break;
            }
        }
    }
    if !opened || points.len() < 2 {
        return Err(bad(
            "svg-too-few-points",
            format!(
                "the path has {} point(s); it needs at least 2",
                points.len()
            ),
            "start with M x y and add at least one more point or curve",
        ));
    }
    let handles: Vec<[f64; 4]> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (i_in, o_out) = (ctrl_in[i], ctrl_out[i]);
            let vin = i_in
                .map(|c| [c[0] - p[0], c[1] - p[1]])
                .unwrap_or([0.0, 0.0]);
            let vout = o_out
                .map(|c| [c[0] - p[0], c[1] - p[1]])
                .unwrap_or([0.0, 0.0]);
            [vin[0], vin[1], vout[0], vout[1]]
        })
        .collect();
    let curved = handles.iter().any(|h| h.iter().any(|v| *v != 0.0));
    Ok(SvgPath {
        points,
        handles: if curved { handles } else { Vec::new() },
        closed,
    })
}

fn require_open(opened: bool) -> Result<(), DocError> {
    if opened {
        Ok(())
    } else {
        Err(bad(
            "svg-no-move",
            "the path data does not start with M".to_string(),
            "begin the path with a move: M x y",
        ))
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[allow(clippy::too_many_arguments)]
fn cubic_to(
    from: [f64; 2],
    c1: [f64; 2],
    c2: [f64; 2],
    to: [f64; 2],
    points: &mut Vec<[f64; 2]>,
    ctrl_in: &mut Vec<Option<[f64; 2]>>,
    ctrl_out: &mut Vec<Option<[f64; 2]>>,
) {
    // The previous anchor is the segment's start: its out control is c1. The new anchor's in
    // control is c2. A straight edge that follows leaves the out control empty.
    let last = points.len() - 1;
    debug_assert!(near(points[last], from));
    ctrl_out[last] = Some(c1);
    points.push(to);
    ctrl_in.push(Some(c2));
    ctrl_out.push(None);
}

impl SvgPath {
    /// The same path moved so its box, the anchors and every control point, starts at (0, 0).
    /// Returns the moved path and the box's size, which is the size a layer needs for it.
    pub fn fitted(&self) -> (SvgPath, [f64; 2]) {
        let mut lo = [f64::MAX, f64::MAX];
        let mut hi = [f64::MIN, f64::MIN];
        let mut take = |p: [f64; 2]| {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        };
        for (p, h) in self
            .points
            .iter()
            .zip(self.handles.iter().chain(std::iter::repeat(&[0.0; 4])))
        {
            take(*p);
            take([p[0] + h[0], p[1] + h[1]]);
            take([p[0] + h[2], p[1] + h[3]]);
        }
        let points = self
            .points
            .iter()
            .map(|p| [p[0] - lo[0], p[1] - lo[1]])
            .collect();
        let handles = self.handles.clone();
        (
            SvgPath {
                points,
                handles,
                closed: self.closed,
            },
            [hi[0] - lo[0], hi[1] - lo[1]],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_triangle_has_no_handles() {
        let p = parse_svg_path("M 10 8 L 54 32 L 10 56 Z").unwrap();
        assert_eq!(p.points, vec![[10.0, 8.0], [54.0, 32.0], [10.0, 56.0]]);
        assert!(p.handles.is_empty(), "a straight path writes no handles");
        assert!(p.closed);
    }

    #[test]
    fn relative_and_absolute_commands_agree() {
        let abs = parse_svg_path("M 10 10 L 50 10 L 50 50 L 10 50 Z").unwrap();
        let rel = parse_svg_path("m 10 10 l 40 0 l 0 40 l -40 0 z").unwrap();
        assert_eq!(abs, rel);
    }

    #[test]
    fn a_closed_cubic_circle_drops_its_repeated_start() {
        // A circle of radius 50 as four quarter arcs. The last arc returns to the start, so the
        // closing point is dropped and its incoming curve lands on the first anchor.
        let d = "M 100 50 C 100 77.614 77.614 100 50 100 C 22.386 100 0 77.614 0 50 \
                 C 0 22.386 22.386 0 50 0 C 77.614 0 100 22.386 100 50 Z";
        let p = parse_svg_path(d).unwrap();
        assert_eq!(
            p.points.len(),
            4,
            "four anchors: the closing point is the start"
        );
        assert_eq!(p.handles.len(), 4);
        assert!(p.closed);
        let h0 = p.handles[0];
        assert!(
            (h0[0]).abs() < 1e-9 && (h0[1] + 27.614).abs() < 1e-9,
            "in handle {h0:?}"
        );
        assert!(
            (h0[2]).abs() < 1e-9 && (h0[3] - 27.614).abs() < 1e-9,
            "out handle {h0:?}"
        );
    }

    #[test]
    fn quadratics_raise_to_the_same_cubic() {
        let quad = parse_svg_path("M 0 0 Q 50 100 100 0").unwrap();
        let cub =
            parse_svg_path("M 0 0 C 33.333333333 66.666666667 66.666666667 66.666666667 100 0")
                .unwrap();
        for (h1, h2) in quad.handles.iter().zip(&cub.handles) {
            for k in 0..4 {
                assert!((h1[k] - h2[k]).abs() < 1e-6, "{h1:?} vs {h2:?}");
            }
        }
    }

    #[test]
    fn smooth_cubics_reflect_the_previous_control() {
        let p = parse_svg_path("M 0 0 C 0 10 10 10 10 0 S 20 -10 20 0").unwrap();
        // The first curve's second control is (10, 10), so the anchor (10, 0) has in (0, 10).
        // S reflects it about (10, 0) to (10, -10), so that anchor has out (0, -10).
        assert_eq!(p.handles[1], [0.0, 10.0, 0.0, -10.0]);
    }

    #[test]
    fn an_arc_is_refused_with_a_hint() {
        let err = parse_svg_path("M 0 0 A 10 10 0 0 1 20 0").unwrap_err();
        assert!(
            matches!(
                err,
                DocError::Invalid {
                    code: "svg-unsupported-command",
                    ..
                }
            ),
            "{err}"
        );
    }

    #[test]
    fn a_path_must_start_with_a_move_and_hold_two_points() {
        assert!(matches!(
            parse_svg_path("L 1 1 2 2").unwrap_err(),
            DocError::Invalid {
                code: "svg-no-move",
                ..
            }
        ));
        assert!(matches!(
            parse_svg_path("M 1 1").unwrap_err(),
            DocError::Invalid {
                code: "svg-too-few-points",
                ..
            }
        ));
    }

    #[test]
    fn fitting_moves_the_box_to_the_origin() {
        let p = parse_svg_path("M 110 60 L 150 60 L 150 90 Z").unwrap();
        let (f, size) = p.fitted();
        assert_eq!(f.points[0], [0.0, 0.0]);
        assert_eq!(size, [40.0, 30.0]);
    }
}
