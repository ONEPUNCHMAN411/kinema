//! Loops a page needs at once, without waiting for a download to unpack: breaking solids (`rigid`) and the sea (`sea`). Built for the page by
//! tools/dev/bodies.sh into packages/compose/src/three/bodiescore.ts.
// Three axes, nine cells of a turn: an index says it more plainly than an iterator.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]
pub mod rigid;
pub mod sea;
use rigid::{Blast, Bond, Job, Piece};
use std::cell::RefCell;

/// Everything `destroy` gives, as numbers in a row (three/destruct.ts writes them in this order).
pub fn read(v: &[f64]) -> Option<Job> {
    let mut at = 0usize; let mut n = |k: usize| -> Option<&[f64]> { let s = v.get(at..at.checked_add(k)?)?; at += k; Some(s) }; let h: Vec<f64> = n(16)?.to_vec(); let c = |i: usize| h[i] as usize; let (total, own, solids, bonds, blasts, first, steps) = (c(0), c(1), c(2), c(3), c(4), c(5), c(14)); let v3 = |s: &[f64]| [s[0], s[1], s[2]];
    let mut pieces = Vec::with_capacity(total.min(1 << 20)); let mut sizes = vec![]; for _ in 0..total { let s = n(13)?; pieces.push(Piece { solid: s[0] as i32, fixed: s[1] > 0.5, density: s[2], strength: s[3], friction: s[4], bounce: s[5], centre: v3(&s[6..]), volume: s[9], radius: s[10], points: vec![], planes: vec![] }); sizes.push((s[11] as usize, s[12] as usize)); } for (p, (a, b)) in pieces.iter_mut().zip(sizes) { p.points = n(a.checked_mul(3)?)?.as_chunks::<3>().0.to_vec(); p.planes = n(b.checked_mul(4)?)?.as_chunks::<4>().0.to_vec(); if p.points.is_empty() || p.planes.is_empty() { return None; } }
    let mut start = vec![]; for _ in 0..solids { let s = n(6)?; start.push((v3(s), v3(&s[3..]))); } let mut bs = vec![]; for _ in 0..bonds { let s = n(10)?; bs.push(Bond { a: s[0] as usize, b: s[1] as usize, area: s[2], at: v3(&s[3..]), normal: v3(&s[6..]), strength: s[9], until: f64::INFINITY }); } let mut bl = vec![]; for _ in 0..blasts { let s = n(7)?; bl.push(Blast { t: s[0], at: v3(&s[1..]), radius: s[4], speed: s[5], up: s[6] }); } let movers = n(total.checked_sub(first)?.checked_mul(steps)?.checked_mul(7)?)?.as_chunks::<7>().0.to_vec();
    let frames = c(6); let need = (((frames.checked_sub(1)?) as f64 / h[7]) * h[8] * h[9]).ceil() as usize + 3; if own > first || first > total || own == 0 || bs.iter().any(|b| b.a >= own || b.b >= own) || (total > first && steps < need) { return None; } Some(Job { pieces, own, first_mover: first, start, bonds: bs, blasts: bl, frames, fps: h[7], rate: h[8], steps: h[9], gravity: h[10], ground: (h[11] > 0.5).then_some(h[12]), collapse: h[13] > 0.5, movers })
}
/// What came of it: counts, events, when each bond broke, then the poses.
pub fn write(job: &Job, b: &rigid::Bake) -> Vec<u8> { let mut o: Vec<f64> = vec![b.events.len() as f64, b.broken as f64, b.bodies as f64, b.deepest]; for e in &b.events { o.extend([e.t, f64::from(u8::from(e.hit))]); o.extend(e.at); o.extend(e.velocity); o.push(e.size); } o.extend(job.bonds.iter().map(|b| b.until)); o.iter().flat_map(|v| v.to_le_bytes()).chain(b.poses.iter().flat_map(|v| v.to_le_bytes())).collect() }

thread_local! { static OUT: RefCell<Vec<u8>> = const { RefCell::new(vec![]) }; static SEAS: RefCell<Vec<Option<sea::Sea>>> = const { RefCell::new(vec![]) }; static WET: RefCell<Vec<f32>> = const { RefCell::new(vec![]) }; }
/// Room for numbers from the page.
#[unsafe(no_mangle)]
pub extern "C" fn body_hold(doubles: usize) -> *mut f64 { Box::into_raw(vec![0f64; doubles].into_boxed_slice()).cast() }
/// # Safety
/// `p` came from `body_hold(n)` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn body_drop(p: *mut f64, n: usize) { unsafe { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n))) }; }
/// # Safety
/// `p` holds `n` numbers from `body_hold`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn body_run(p: *const f64, n: usize) -> usize { let v = unsafe { std::slice::from_raw_parts(p, n) }; let Some(mut j) = read(v) else { return 0 }; let b = rigid::run(&mut j); let o = write(&j, &b); OUT.with(|x| { *x.borrow_mut() = o; x.borrow().len() }) }
#[unsafe(no_mangle)]
pub extern "C" fn body_out() -> *const u8 { OUT.with(|x| x.borrow().as_ptr()) }
/// A sea from its waves: for each patch how many, then eight rows (kx kz k w ar ai br bi) after the places.
/// # Safety
/// `p` holds `n` numbers from `body_hold`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sea_open(p: *const f64, n: usize) -> i32 { let v = unsafe { std::slice::from_raw_parts(p, n) }; let mut at = 0; let mut patches = vec![]; while at < v.len() { let m = v[at] as usize; at += 1; let Some(s) = v.get(at..at + m * 9) else { return -1 }; at += m * 9; let row = |i: usize| s[i * m..(i + 1) * m].iter().map(|x| *x as f32).collect::<Vec<_>>(); if s[..m].iter().any(|x| *x < 0.0 || *x >= (sea::N * sea::N) as f64) { return -1; } patches.push(sea::Patch { at: s[..m].iter().map(|x| *x as u32).collect(), kx: row(1), kz: row(2), k: row(3), w: row(4), ar: row(5), ai: row(6), br: row(7), bi: row(8) }); } SEAS.with(|s| { let mut s = s.borrow_mut(); let i = s.iter().position(Option::is_none).unwrap_or_else(|| { s.push(None); s.len() - 1 }); s[i] = Some(sea::Sea::new(patches)); i as i32 }) }
#[unsafe(no_mangle)]
pub extern "C" fn sea_at(id: usize, patch: usize, t: f64, chop: f32, slopes: u32) -> *const f32 { SEAS.with(|s| { let mut s = s.borrow_mut(); let Some(Some(q)) = s.get_mut(id) else { return std::ptr::null() }; if patch >= q.patches.len() { return std::ptr::null(); } WET.with(|w| { q.at(patch, t, chop, slopes != 0, &mut w.borrow_mut()); w.borrow().as_ptr() }) }) }
/// # Safety
/// `p` holds a square field from `body_hold`: 65536 real parts, then 65536 imaginary ones. The answer takes their place.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sea_inverse(p: *mut f64) { let n = sea::N * sea::N; let v = unsafe { std::slice::from_raw_parts_mut(p, n * 2) }; let mut s = sea::Sea::new(vec![]); { let (re, im) = s.field(); for i in 0..n { re[i] = v[i] as f32; im[i] = v[n + i] as f32; } } s.inverse(); let (re, im) = s.field(); for i in 0..n { v[i] = f64::from(re[i]); v[n + i] = f64::from(im[i]); } }
#[unsafe(no_mangle)]
pub extern "C" fn sea_close(id: usize) { SEAS.with(|s| if let Some(q) = s.borrow_mut().get_mut(id) { *q = None; }); }

#[cfg(test)]
mod tests {
    use super::*;
    fn cube(c: [f64; 3], s: f64, solid: i32) -> Piece { let r = s / 2.0; Piece { solid, fixed: false, density: 1000.0, strength: 1e12, friction: 0.6, bounce: 0.0, centre: c, volume: s * s * s, radius: r * 3f64.sqrt(), points: (0..8).map(|i| [c[0] + if i & 1 == 0 { -r } else { r }, c[1] + if i & 2 == 0 { -r } else { r }, c[2] + if i & 4 == 0 { -r } else { r }]).collect(), planes: (0..6).map(|i| { let mut n = [0.0; 4]; let q = if i % 2 == 0 { 1.0 } else { -1.0 }; n[i / 2] = q; n[3] = r + q * c[i / 2]; n }).collect() } }
    fn job(pieces: Vec<Piece>, frames: usize) -> Job { let n = pieces.len(); Job { own: n, first_mover: n, start: vec![([0.0; 3], [0.0; 3]); n], pieces, bonds: vec![], blasts: vec![], frames, fps: 24.0, rate: 1.0, steps: 120.0, gravity: 9.81, ground: Some(0.0), collapse: true, movers: vec![] } }
    #[test]
    fn a_cube_falls_as_it_should_and_a_stack_stands() {
        let b = rigid::run(&mut job(vec![cube([0.0, 5.0, 0.0], 1.0, 0)], 72)); assert!((f64::from(b.poses[12 * 7 + 1]) + 4.905 * 0.25).abs() < 0.06, "{}", b.poses[12 * 7 + 1]); assert!((f64::from(b.poses[71 * 7 + 1]) + 4.5).abs() < 0.01); let b = rigid::run(&mut job((0..8).map(|i| cube([0.0, 0.25 + f64::from(i) * 0.501, 0.0], 0.5, i)).collect(), 120)); for i in 0..8 { let p = &b.poses[(119 * 8 + i) * 7..]; assert!(p[0].abs() < 0.02 && p[2].abs() < 0.02 && (p[1] + i as f32 * 0.001).abs() < 0.02, "{i}: {:?}", &p[..3]); }
    }
    #[test]
    fn numbers_that_do_not_add_up_are_refused() { assert!(read(&[]).is_none()); assert!(read(&[1.0; 16]).is_none()); assert!(read(&[f64::MAX; 40]).is_none()); assert!(read(&[f64::NAN; 400]).is_none()); }
    #[test]
    fn the_transform_is_the_sum_it_stands_for() { let mut s = sea::Sea::new(vec![]); { let (re, im) = s.field(); re[3 * 256 + 5] = 1.0; im[250 * 256 + 2] = 0.5; } s.inverse(); let (re, im) = s.field(); for (x, y) in [(0, 0), (17, 3), (200, 99), (255, 254)] { let a = std::f64::consts::TAU * f64::from(3 * y + 5 * x) / 256.0; let b = std::f64::consts::TAU * f64::from(250 * y + 2 * x) / 256.0; let i = (y * 256 + x) as usize; assert!((f64::from(re[i]) - (a.cos() - 0.5 * b.sin())).abs() < 1e-4); assert!((f64::from(im[i]) - (a.sin() + 0.5 * b.cos())).abs() < 1e-4); } }
}
