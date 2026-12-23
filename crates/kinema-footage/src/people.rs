//! Faces, hands and bodies from footage: which shapes the face makes, how the head turns, where every finger joint is.
//!
//! The networks are Google's MediaPipe ones (Apache 2.0), run by Kinema itself. A detector finds the person; from then
//! on each frame looks where the last one was, and finds again when it is lost.
use kinema_nn::tflite::{Block, Net};
use kinema_sim::par;
use std::path::Path;

pub type P3 = [f32; 3];
#[derive(Clone, Copy, Debug)]
struct Rect { x: f32, y: f32, size: f32, turn: f32 }
impl Rect { fn at(&self, u: f32, v: f32) -> [f32; 2] { let (s, c) = self.turn.sin_cos(); let (a, b) = ((u - 0.5) * self.size, (v - 0.5) * self.size); [self.x + a * c - b * s, self.y + a * s + b * c] } fn sane(&self, w: f32, h: f32) -> bool { self.size > 8.0 && self.size < 6.0 * w.max(h) && self.x > -w * 0.3 && self.y > -h * 0.3 && self.x < w * 1.3 && self.y < h * 1.3 } }
pub struct Picture<'a> { pub w: usize, pub h: usize, pub rgba: &'a [u8] }
impl Picture<'_> {
    /// A turned square of the picture as numbers from `lo` to 1; black outside. Small ones are averaged, not skipped.
    fn cut(&self, r: Rect, n: usize, lo: f32) -> Block {
        let mut v = vec![0.0; n * n * 3]; let k = ((r.size / n as f32).round() as usize).clamp(1, 6); let (w, h) = (self.w as i64, self.h as i64);
        par::chunks(&mut v, n * 3, |j, row| for i in 0..n { let mut s = [0.0f32; 3]; for b in 0..k { for a in 0..k { let p = r.at((i as f32 + (a as f32 + 0.5) / k as f32) / n as f32, (j as f32 + (b as f32 + 0.5) / k as f32) / n as f32); let (x, y) = (p[0] - 0.5, p[1] - 0.5); let (x0, y0) = (x.floor(), y.floor()); let (fx, fy) = (x - x0, y - y0); for (dx, dy, q) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] { let (xx, yy) = (x0 as i64 + dx, y0 as i64 + dy); if xx < 0 || yy < 0 || xx >= w || yy >= h { continue; } let o = (yy * w + xx) as usize * 4; for c in 0..3 { s[c] += f32::from(self.rgba[o + c]) * q; } } } } for c in 0..3 { row[i * 3 + c] = lo + (1.0 - lo) * s[c] / (255 * k * k) as f32; } }); Block::new(&[1, n, n, 3], v)
    }
}
struct Found { score: f32, x: f32, y: f32, w: f32, h: f32, points: Vec<[f32; 2]> }
/// Reads what a detector says at each of its fixed places; nearly equal finds become one.
fn detect(net: &Net, p: &Picture, n: usize, lo: f32, steps: &[usize], least: f32) -> Vec<Found> {
    let r = Rect { x: p.w as f32 / 2.0, y: p.h as f32 / 2.0, size: p.w.max(p.h) as f32, turn: 0.0 }; let o = net.run(&[p.cut(r, n, lo)]); let (boxes, scores) = (&o[0], &o[1]); let each = boxes.shape[2]; let mut places = vec![]; let mut k = 0; while k < steps.len() { let mut m = 0; while k + m < steps.len() && steps[k + m] == steps[k] { m += 1; } let g = n / steps[k]; for y in 0..g { for x in 0..g { for _ in 0..2 * m { places.push([(x as f32 + 0.5) / g as f32, (y as f32 + 0.5) / g as f32]); } } } k += m; }
    let mut l: Vec<Found> = places.iter().enumerate().filter_map(|(i, c)| { let score = 1.0 / (1.0 + (-scores.v[i].clamp(-100.0, 100.0)).exp()); if score < least { return None; } let b = &boxes.v[i * each..(i + 1) * each]; let q = |j: usize| { let u = r.at(b[j] / n as f32 + c[0], b[j + 1] / n as f32 + c[1]); [u[0], u[1]] }; let m = q(0); Some(Found { score, x: m[0], y: m[1], w: b[2] / n as f32 * r.size, h: b[3] / n as f32 * r.size, points: (2..each / 2).map(|j| q(j * 2)).collect() }) }).collect();
    l.sort_by(|a, b| b.score.total_cmp(&a.score)); let mut out: Vec<Found> = vec![]; for f in l { let hit = out.iter().any(|o| { let ix = (f.x + f.w / 2.0).min(o.x + o.w / 2.0) - (f.x - f.w / 2.0).max(o.x - o.w / 2.0); let iy = (f.y + f.h / 2.0).min(o.y + o.h / 2.0) - (f.y - f.h / 2.0).max(o.y - o.h / 2.0); let i = ix.max(0.0) * iy.max(0.0); i / (f.w * f.h + o.w * o.h - i) > 0.3 }); if !hit { out.push(f); } } out
}
/// The turn that brings the line from a to b to an angle.
fn turn(a: [f32; 2], b: [f32; 2], to: f32) -> f32 { let t = to - (-(b[1] - a[1])).atan2(b[0] - a[0]); t - std::f32::consts::TAU * ((t + std::f32::consts::PI) / std::f32::consts::TAU).floor() }
const UP: f32 = std::f32::consts::FRAC_PI_2;

pub const SHAPES: [&str; 52] = ["_neutral", "browDownLeft", "browDownRight", "browInnerUp", "browOuterUpLeft", "browOuterUpRight", "cheekPuff", "cheekSquintLeft", "cheekSquintRight", "eyeBlinkLeft", "eyeBlinkRight", "eyeLookDownLeft", "eyeLookDownRight", "eyeLookInLeft", "eyeLookInRight", "eyeLookOutLeft", "eyeLookOutRight", "eyeLookUpLeft", "eyeLookUpRight", "eyeSquintLeft", "eyeSquintRight", "eyeWideLeft", "eyeWideRight", "jawForward", "jawLeft", "jawOpen", "jawRight", "mouthClose", "mouthDimpleLeft", "mouthDimpleRight", "mouthFrownLeft", "mouthFrownRight", "mouthFunnel", "mouthLeft", "mouthLowerDownLeft", "mouthLowerDownRight", "mouthPressLeft", "mouthPressRight", "mouthPucker", "mouthRight", "mouthRollLower", "mouthRollUpper", "mouthShrugLower", "mouthShrugUpper", "mouthSmileLeft", "mouthSmileRight", "mouthStretchLeft", "mouthStretchRight", "mouthUpperUpLeft", "mouthUpperUpRight", "noseSneerLeft", "noseSneerRight"];
const SOME: [usize; 146] = [0, 1, 4, 5, 6, 7, 8, 10, 13, 14, 17, 21, 33, 37, 39, 40, 46, 52, 53, 54, 55, 58, 61, 63, 65, 66, 67, 70, 78, 80, 81, 82, 84, 87, 88, 91, 93, 95, 103, 105, 107, 109, 127, 132, 133, 136, 144, 145, 146, 148, 149, 150, 152, 153, 154, 155, 157, 158, 159, 160, 161, 162, 163, 168, 172, 173, 176, 178, 181, 185, 191, 195, 197, 234, 246, 249, 251, 263, 267, 269, 270, 276, 282, 283, 284, 285, 288, 291, 293, 295, 296, 297, 300, 308, 310, 311, 312, 314, 317, 318, 321, 323, 324, 332, 334, 336, 338, 356, 361, 362, 365, 373, 374, 375, 377, 378, 379, 380, 381, 382, 384, 385, 386, 387, 388, 389, 390, 397, 398, 400, 402, 405, 409, 415, 454, 466, 468, 469, 470, 471, 472, 473, 474, 475, 476, 477];

#[derive(Clone, Default)]
pub struct Face { pub sure: f32, /** One number for each of `SHAPES`. */ pub shapes: Vec<f32>, /** Across to their left, up, and out of the face: rows of a turn, y up and z to the camera. */ pub head: [P3; 3], pub at: [f32; 2], pub wide: f32 }
#[derive(Clone, Default)]
pub struct Hand { pub sure: f32, pub left: bool, /** 21 joints in metres from the middle of the hand, y up, z to the camera. */ pub joints: Vec<P3>, /** The wrist in the picture. */ pub wrist: [f32; 2] }
#[derive(Clone, Default)]
pub struct Body { pub sure: f32, /** 33 points in metres from between the hips, y up, z to the camera, and how well each is seen. */ pub joints: Vec<([f32; 3], f32)>, pub hips: [f32; 2], pub tall: f32 }
#[derive(Clone, Default)]
pub struct Seen { pub face: Option<Face>, pub hands: Vec<Hand>, pub body: Option<Body> }

pub struct Watcher { face: Option<(Net, Net, Net)>, hands: Option<(Net, Net)>, body: Option<(Net, Net)>, last_face: Option<Rect>, last_hands: Vec<Rect>, last_body: Option<Rect>, since: usize }
impl Watcher {
    pub fn open(dir: &Path, face: bool, hands: bool, body: bool) -> Result<Watcher, String> { let n = |f: &str| Net::open(&dir.join(format!("{f}.tflite"))); Ok(Watcher { face: if face { Some((n("face_landmarker/face_detector")?, n("face_landmarker/face_landmarks_detector")?, n("face_landmarker/face_blendshapes")?)) } else { None }, hands: if hands { Some((n("hand_landmarker/hand_detector")?, n("hand_landmarker/hand_landmarks_detector")?)) } else { None }, body: if body { Some((n("pose_landmarker_heavy/pose_detector")?, n("pose_landmarker_heavy/pose_landmarks_detector")?)) } else { None }, last_face: None, last_hands: vec![], last_body: None, since: 0 }) }
    pub fn see(&mut self, p: &Picture) -> Seen { let s = Seen { face: self.face_in(p), hands: self.hands_in(p), body: self.body_in(p) }; self.since += 1; s }

    fn face_in(&mut self, p: &Picture) -> Option<Face> {
        let (find, marks, shapes) = self.face.as_ref()?; let (w, h) = (p.w as f32, p.h as f32);
        for again in 0..2 {
            let r = match self.last_face { Some(r) if again == 0 && r.sane(w, h) => r, _ => { let l = detect(find, p, 128, -1.0, &[8, 16, 16, 16], 0.5); let f = l.iter().max_by(|a, b| (a.w * a.score).total_cmp(&(b.w * b.score)))?; Rect { x: f.x, y: f.y, size: f.w.max(f.h) * 1.5, turn: turn(f.points[0], f.points[1], 0.0) } } };
            let o = marks.run(&[p.cut(r, 256, 0.0)]); let sure = 1.0 / (1.0 + (-o[1].v[0]).exp()); if sure < 0.5 { self.last_face = None; continue; }
            let l: Vec<P3> = o[0].v.as_chunks::<3>().0.iter().map(|c| { let q = r.at(c[0] / 256.0, c[1] / 256.0); [q[0], q[1], c[2] / 256.0 * r.size] }).collect();
            let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]); for q in &l[..468] { for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } } self.last_face = Some(Rect { x: (lo[0] + hi[0]) / 2.0, y: (lo[1] + hi[1]) / 2.0, size: (hi[0] - lo[0]).max(hi[1] - lo[1]) * 1.5, turn: turn([l[33][0], l[33][1]], [l[263][0], l[263][1]], 0.0) });
            let v = shapes.run(&[Block::new(&[1, 146, 2], SOME.iter().flat_map(|i| [l[*i][0], l[*i][1]]).collect())]).remove(0).v;
            let world = |i: usize| -> P3 { [l[i][0], -l[i][1], -l[i][2]] }; let sub = |a: P3, b: P3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]]; let unit = |a: P3| { let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-9); [a[0] / n, a[1] / n, a[2] / n] }; let cross = |a: P3, b: P3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            // Several lines across and down the face, so no single point decides.
            let mean = |s: &[(usize, usize)]| { let mut m = [0.0; 3]; for (a, b) in s { let d = unit(sub(world(*a), world(*b))); for k in 0..3 { m[k] += d[k]; } } unit(m) }; let x = mean(&[(454, 234), (263, 33), (356, 127), (361, 132)]); let up = mean(&[(10, 152), (168, 2), (9, 164)]); let z = unit(cross(x, up)); let y = cross(z, x); let wide = { let d = sub(world(454), world(234)); (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() };
            return Some(Face { sure, shapes: v, head: [x, y, z], at: [l[168][0], l[168][1]], wide });
        } None
    }
    fn hands_in(&mut self, p: &Picture) -> Vec<Hand> {
        let Some((find, marks)) = self.hands.as_ref() else { return vec![] }; let (w, h) = (p.w as f32, p.h as f32); let mut tries: Vec<Rect> = self.last_hands.iter().copied().filter(|r| r.sane(w, h)).collect();
        if tries.len() < 2 && (tries.is_empty() || self.since.is_multiple_of(5)) { for f in detect(find, p, 192, 0.0, &[8, 16, 16, 16], 0.5).iter().take(4) { let t = turn(f.points[0], f.points[2], UP); let s = f.w.max(f.h); let (sn, cs) = t.sin_cos(); let r = Rect { x: f.x + s * 0.5 * sn, y: f.y - s * 0.5 * cs, size: s * 2.6, turn: t }; if tries.iter().all(|o| ((o.x - r.x).powi(2) + (o.y - r.y).powi(2)).sqrt() > 0.35 * r.size.min(o.size)) { tries.push(r); } } }
        let mut out: Vec<Hand> = vec![]; self.last_hands.clear();
        for r in tries { if out.len() == 2 { break; } let o = marks.run(&[p.cut(r, 224, 0.0)]); let sure = o[1].v[0]; if sure < 0.5 { continue; } let l: Vec<[f32; 2]> = o[0].v.as_chunks::<3>().0.iter().map(|c| r.at(c[0] / 224.0, c[1] / 224.0)).collect(); let (s, c) = r.turn.sin_cos(); let joints: Vec<P3> = o[3].v.as_chunks::<3>().0.iter().map(|q| { let (x, y) = (q[0] * c - q[1] * s, q[0] * s + q[1] * c); [x, -y, -q[2]] }).collect();
            if out.iter().any(|h: &Hand| ((h.wrist[0] - l[0][0]).powi(2) + (h.wrist[1] - l[0][1]).powi(2)).sqrt() < 0.12 * r.size) { continue; }
            let to = [((l[6][0] + l[14][0]) / 2.0 + l[10][0]) / 2.0, ((l[6][1] + l[14][1]) / 2.0 + l[10][1]) / 2.0]; let t = turn(l[0], to, UP); let (sn, cs) = t.sin_cos(); let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]); for i in [0, 1, 2, 3, 5, 6, 9, 10, 13, 14, 17, 18] { let q = [l[i][0] * cs + l[i][1] * sn, -l[i][0] * sn + l[i][1] * cs]; for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } } let size = (hi[0] - lo[0]).max(hi[1] - lo[1]); let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0 - 0.1 * (hi[1] - lo[1])]; self.last_hands.push(Rect { x: m[0] * cs - m[1] * sn, y: m[0] * sn + m[1] * cs, size: size * 2.0, turn: t });
            // Above a half is the right hand, as seen in a picture that is not mirrored.
            out.push(Hand { sure, left: o[2].v[0] < 0.5, joints, wrist: l[0] }); }
        out
    }
    fn body_in(&mut self, p: &Picture) -> Option<Body> {
        let (find, marks) = self.body.as_ref()?; let (w, h) = (p.w as f32, p.h as f32); let of = |a: [f32; 2], b: [f32; 2]| Rect { x: a[0], y: a[1], size: 2.5 * ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt(), turn: turn(a, b, UP) };
        for again in 0..2 {
            let r = match self.last_body { Some(r) if again == 0 && r.sane(w, h) => r, _ => { let l = detect(find, p, 224, -1.0, &[8, 16, 32, 32, 32], 0.5); let f = l.first()?; of(f.points[0], f.points[1]) } };
            let o = marks.run(&[p.cut(r, 256, 0.0)]); let sure = o[1].v[0]; if sure < 0.5 { self.last_body = None; continue; } let s = |v: f32| 1.0 / (1.0 + (-v).exp()); let l: Vec<([f32; 2], f32)> = o[0].v.as_chunks::<5>().0.iter().map(|c| (r.at(c[0] / 256.0, c[1] / 256.0), s(c[3]).min(s(c[4])))).collect(); self.last_body = Some(of(l[33].0, l[34].0)); let (sn, cs) = r.turn.sin_cos(); let joints = o[4].v.as_chunks::<3>().0.iter().take(33).zip(&l).map(|(q, v)| ([q[0] * cs - q[1] * sn, -(q[0] * sn + q[1] * cs), -q[2]], v.1)).collect(); return Some(Body { sure, joints, hips: [(l[23].0[0] + l[24].0[0]) / 2.0, (l[23].0[1] + l[24].0[1]) / 2.0], tall: r.size });
        } None
    }
}

/// Takes the shiver out of a row of numbers without making it late: what moves little is evened, what moves on purpose stays.
pub fn calm(x: &mut [f32], fps: f32, amount: f32) {
    let n = x.len(); if n < 5 || amount <= 0.0 { return; } let raw = x.to_vec(); let mut d: Vec<f32> = raw.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).collect(); d.sort_by(f32::total_cmp); let shiver = d[d.len() / 2] / 1.65; let sig = 0.045 * fps * amount; let r = (sig * 3.0).ceil() as i64;
    let smooth = |s: f32| -> Vec<f32> { (0..n as i64).map(|i| { let (mut a, mut w) = (0.0, 0.0); for k in -r..=r { let j = i + k; if j < 0 || j >= n as i64 { continue; } let q = (-(k * k) as f32 / (2.0 * s * s)).exp(); a += q * raw[j as usize]; w += q; } a / w }).collect() }; let (wide, near) = (smooth(sig.max(0.6)), smooth((sig * 0.35).max(0.4))); for i in 0..n { let gap = (wide[i] - near[i]).abs() / (shiver * 1.5 + 1e-6); let k = ((gap - 0.6) / 1.4).clamp(0.0, 1.0); x[i] = wide[i] + (near[i] - wide[i]) * k; }
}
/// Evens out a whole shot and fills moments of up to a quarter second that were lost. Shapes are measured against the face at rest.
pub fn tidy(l: &mut [Seen], fps: f32, amount: f32) {
    let n = l.len(); let gap = (fps * 0.25).ceil() as usize; let fill = |have: Vec<bool>| -> Vec<(usize, usize, usize)> { let mut o = vec![]; let mut last: Option<usize> = None; for (i, h) in have.iter().enumerate() { if *h { if let Some(a) = last { if i - a > 1 && i - a <= gap { for k in a + 1..i { o.push((k, a, i)); } } } last = Some(i); } } o };
    for (k, a, b) in fill(l.iter().map(|s| s.face.is_some()).collect()) { let t = (k - a) as f32 / (b - a) as f32; let (p, q) = (l[a].face.clone().unwrap_or_default(), l[b].face.clone().unwrap_or_default()); let m = |x: f32, y: f32| x + (y - x) * t; l[k].face = Some(Face { sure: 0.3, shapes: p.shapes.iter().zip(&q.shapes).map(|(x, y)| m(*x, *y)).collect(), head: std::array::from_fn(|i| std::array::from_fn(|j| m(p.head[i][j], q.head[i][j]))), at: [m(p.at[0], q.at[0]), m(p.at[1], q.at[1])], wide: m(p.wide, q.wide) }); }
    // Stretches without a break are evened one by one.
    let mut i = 0; while i < n { if l[i].face.is_none() { i += 1; continue; } let mut j = i; while j < n && l[j].face.is_some() { j += 1; } let m = l[i].face.as_ref().map_or(0, |f| f.shapes.len()); let mut run = |get: &dyn Fn(&mut Face) -> &mut f32, rest: bool, k: f32| { let mut v: Vec<f32> = l[i..j].iter_mut().filter_map(|s| s.face.as_mut()).map(|f| *get(f)).collect(); calm(&mut v, fps, amount * k); if rest && v.len() > 40 { let mut s = v.clone(); s.sort_by(f32::total_cmp); let low = s[s.len() / 10] * 0.85; for x in &mut v { *x = ((*x - low) / (1.0 - low).max(0.2)).clamp(0.0, 1.0); } } for (s, x) in l[i..j].iter_mut().zip(v) { if let Some(f) = s.face.as_mut() { *get(f) = x; } } }; for c in 0..m { let quick = SHAPES[c].starts_with("eyeBlink"); run(&move |f: &mut Face| &mut f.shapes[c], !SHAPES[c].starts_with("eyeLook"), if quick { 0.3 } else { 0.7 }); } for a in 0..3 { for b in 0..3 { run(&move |f: &mut Face| &mut f.head[a][b], false, 1.3); } } for a in 0..2 { run(&move |f: &mut Face| &mut f.at[a], false, 1.0); } run(&|f: &mut Face| &mut f.wide, false, 2.0); i = j; }
    for left in [true, false] { let mut i = 0; let has = |s: &Seen| s.hands.iter().position(|h| h.left == left); while i < n { if has(&l[i]).is_none() { i += 1; continue; } let mut j = i; while j < n && has(&l[j]).is_some() { j += 1; } for q in 0..21 { for c in 0..3 { let mut v: Vec<f32> = l[i..j].iter().map(|s| s.hands[has(s).unwrap_or(0)].joints[q][c]).collect(); calm(&mut v, fps, amount); for (s, x) in l[i..j].iter_mut().zip(v) { let k = has(s).unwrap_or(0); s.hands[k].joints[q][c] = x; } } } i = j; } }
    let mut i = 0; while i < n { if l[i].body.is_none() { i += 1; continue; } let mut j = i; while j < n && l[j].body.is_some() { j += 1; } for q in 0..33 { for c in 0..3 { let mut v: Vec<f32> = l[i..j].iter().filter_map(|s| s.body.as_ref()).map(|b| b.joints[q].0[c]).collect(); calm(&mut v, fps, amount * 1.2); for (s, x) in l[i..j].iter_mut().zip(v) { if let Some(b) = s.body.as_mut() { b.joints[q].0[c] = x; } } } } i = j; }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_square_is_cut_and_turned() { let (w, h) = (40, 30); let rgba: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 6) as u8, (i / w * 8) as u8, 0, 255]).collect(); let p = Picture { w, h, rgba: &rgba }; let b = p.cut(Rect { x: 20.0, y: 15.0, size: 8.0, turn: 0.0 }, 8, 0.0); assert!((b.v[0] - 16.0 * 6.0 / 255.0).abs() < 0.01 && (b.v[1] - 11.0 * 8.0 / 255.0).abs() < 0.01); let t = p.cut(Rect { x: 20.0, y: 15.0, size: 8.0, turn: UP }, 8, 0.0); assert!(t.v[0] > b.v[0], "a quarter turn starts at the upper right"); assert!((turn([0.0, 0.0], [0.0, -1.0], UP)).abs() < 1e-5); }
    #[test] fn shiver_goes_and_movement_stays() { let mut r = 7u32; let clean: Vec<f32> = (0..120).map(|i| if i < 60 { 0.1 } else { 0.8 }).collect(); let mut x: Vec<f32> = clean.iter().map(|v| { r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); v + 0.02 * (r as f32 / 2_147_483_648.0 - 1.0) }).collect(); let before = x.iter().zip(&clean).take(50).map(|(a, b)| (a - b).abs()).sum::<f32>(); calm(&mut x, 24.0, 1.0); let after = x.iter().zip(&clean).take(50).map(|(a, b)| (a - b).abs()).sum::<f32>(); assert!(after < before * 0.65, "{after} {before}"); assert!((x[57] - 0.1).abs() < 0.1 && (x[62] - 0.8).abs() < 0.1, "the step stays sharp: {:?}", &x[55..65]); }
}
