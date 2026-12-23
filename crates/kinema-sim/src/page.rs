//! The door for the page: plain functions over WebAssembly memory, no glue code needed.
//! `sim_open` takes a JSON text; `sim_frame` leaves an uncompressed frame (see `cache`) in the outbox.

use crate::{open, Sim};
use std::cell::RefCell;

thread_local! {
    static SIMS: RefCell<Vec<Option<Box<dyn Sim>>>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}
fn say(v: Vec<u8>) -> usize { OUT.with(|o| { *o.borrow_mut() = v; o.borrow().len() }) }

/// Room for `n` bytes from the page.
#[no_mangle]
pub extern "C" fn sim_room(n: usize) -> *mut u8 { let mut v = Vec::<u8>::with_capacity(n); let p = v.as_mut_ptr(); std::mem::forget(v); p }

/// Start a simulation. A number from 0, or -1 with the reason in the outbox.
/// # Safety
/// `p` came from `sim_room(n)` and is given back here.
#[no_mangle]
pub unsafe extern "C" fn sim_open(p: *mut u8, n: usize) -> i32 {
    let text = Vec::from_raw_parts(p, n, n);
    match serde_json::from_slice(&text).map_err(|e| e.to_string()).and_then(|v| open(&v)) {
        Ok(s) => SIMS.with(|a| { let mut a = a.borrow_mut(); a.push(Some(s)); a.len() as i32 - 1 }),
        Err(e) => { say(e.into_bytes()); -1 }
    }
}
#[no_mangle]
pub extern "C" fn sim_advance(id: usize, to: f32) { SIMS.with(|a| if let Some(Some(s)) = a.borrow_mut().get_mut(id) { s.advance(to); }); }
/// Length of the frame now in the outbox.
#[no_mangle]
pub extern "C" fn sim_frame(id: usize) -> usize { let v = SIMS.with(|a| a.borrow().get(id).and_then(|s| s.as_ref().map(|s| s.frame().bytes()))).unwrap_or_default(); say(v) }
#[no_mangle]
pub extern "C" fn sim_out() -> *const u8 { OUT.with(|o| o.borrow().as_ptr()) }
#[no_mangle]
pub extern "C" fn sim_out_len() -> usize { OUT.with(|o| o.borrow().len()) }
#[no_mangle]
pub extern "C" fn sim_close(id: usize) { SIMS.with(|a| if let Some(s) = a.borrow_mut().get_mut(id) { *s = None; }); }

/// Room for numbers from the page, kept until `sim_drop`. Aligned for any of them.
#[no_mangle]
pub extern "C" fn sim_hold(bytes: usize) -> *mut u64 { let mut v = vec![0u64; bytes.div_ceil(8)].into_boxed_slice(); let p = v.as_mut_ptr(); std::mem::forget(v); p }
/// # Safety
/// `p` and `bytes` are from one call of `sim_hold`.
#[no_mangle]
pub unsafe extern "C" fn sim_drop(p: *mut u64, bytes: usize) { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, bytes.div_ceil(8)))); }

/// The outbox gets the number of nodes (u32), the nodes (32 bytes each), then the order (u32 each).
fn tell(t: &crate::bvh::Tree) -> usize {
    let mut v = Vec::with_capacity(4 + t.nodes.len() * 32 + t.order.len() * 4);
    v.extend((t.nodes.len() as u32).to_le_bytes());
    for q in &t.nodes { for x in q.lo { v.extend(x.to_le_bytes()); } v.extend(q.a.to_le_bytes()); for x in q.hi { v.extend(x.to_le_bytes()); } v.extend(q.n.to_le_bytes()); }
    for i in &t.order { v.extend(i.to_le_bytes()); }
    say(v)
}
/// Search tree over triangles. `v` may be null; else the triangles move by `v` times up to `time` either way.
/// # Safety
/// The pointers hold `points * 3` floats, `faces * 3` numbers and `points * 3` floats.
#[no_mangle]
pub unsafe extern "C" fn tree_faces(p: *const f32, points: usize, f: *const u32, faces: usize, v: *const f32, time: f32, leaf: usize) -> usize {
    let s = |p: *const f32| if p.is_null() { &[][..] } else { std::slice::from_raw_parts(p, points * 3) };
    let b = crate::bvh::triangles(s(p), std::slice::from_raw_parts(f, faces * 3), s(v), time);
    tell(&crate::bvh::build(&b, leaf))
}
/// Search tree over boxes, six floats each.
/// # Safety
/// `p` holds `n * 6` floats.
#[no_mangle]
pub unsafe extern "C" fn tree_boxes(p: *const f32, n: usize, leaf: usize) -> usize {
    let b: Vec<crate::bvh::Bounds> = std::slice::from_raw_parts(p, n * 6).as_chunks::<6>().0.iter().map(|q| crate::bvh::Bounds { lo: [q[0], q[1], q[2]], hi: [q[3], q[4], q[5]] }).collect();
    tell(&crate::bvh::build(&b, leaf))
}
