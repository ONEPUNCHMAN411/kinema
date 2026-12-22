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
