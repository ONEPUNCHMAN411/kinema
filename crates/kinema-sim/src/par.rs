//! Work split over the machine's cores, with one rule: the result never depends on how many there are.
//! Pieces have fixed sizes, and sums add their parts in order. In the page everything runs on one core.

#[cfg(not(target_arch = "wasm32"))]
mod pool {
    use std::cell::UnsafeCell;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
    use std::sync::{Arc, Condvar, Mutex, OnceLock};

    type Work = &'static (dyn Fn(usize) + Sync);
    /// A solver hands out thousands of short jobs a second. Workers therefore wait awake for a moment before
    /// they sleep, and take pieces off a counter instead of a locked list.
    pub struct Pool { job: UnsafeCell<Option<Work>>, next: AtomicUsize, total: AtomicUsize, left: AtomicUsize, inside: AtomicUsize, open: AtomicBool, round: AtomicU64, asleep: AtomicUsize, door: Mutex<()>, bell: Condvar, failed: AtomicBool, pub size: usize, busy: Mutex<()> }
    // SAFETY: `job` is written only while `open` is false and nobody is inside, and read only by workers that
    // entered while it was open.
    unsafe impl Sync for Pool {}
    // SAFETY: as above.
    unsafe impl Send for Pool {}

    pub fn get() -> &'static Arc<Pool> {
        static P: OnceLock<Arc<Pool>> = OnceLock::new();
        P.get_or_init(|| {
            let size = std::env::var("KINEMA_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get())).clamp(1, 64);
            let p = Arc::new(Pool { job: UnsafeCell::new(None), next: AtomicUsize::new(0), total: AtomicUsize::new(0), left: AtomicUsize::new(0), inside: AtomicUsize::new(0), open: AtomicBool::new(false), round: AtomicU64::new(0), asleep: AtomicUsize::new(0), door: Mutex::new(()), bell: Condvar::new(), failed: AtomicBool::new(false), size, busy: Mutex::new(()) });
            for _ in 1..size { let q = Arc::clone(&p); std::thread::spawn(move || q.work()); }
            p
        })
    }

    impl Pool {
        fn pieces(&self, f: Work) {
            loop {
                let i = self.next.fetch_add(1, SeqCst);
                if i >= self.total.load(SeqCst) { return; }
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(i))).is_err() { self.failed.store(true, SeqCst); }
                self.left.fetch_sub(1, SeqCst);
            }
        }
        fn work(&self) {
            let mut seen = 0;
            loop {
                let mut tries = 0;
                while self.round.load(SeqCst) == seen {
                    tries += 1;
                    if tries < 4000 { std::hint::spin_loop(); continue; }
                    let g = self.door.lock().expect("pool");
                    self.asleep.fetch_add(1, SeqCst);
                    let g = self.bell.wait_while(g, |()| self.round.load(SeqCst) == seen).expect("pool");
                    self.asleep.fetch_sub(1, SeqCst);
                    drop(g);
                }
                seen = self.round.load(SeqCst);
                self.inside.fetch_add(1, SeqCst);
                if self.open.load(SeqCst) {
                    // SAFETY: open, and we are counted as inside: the job stays until we leave.
                    if let Some(f) = unsafe { *self.job.get() } { self.pieces(f); }
                }
                self.inside.fetch_sub(1, SeqCst);
            }
        }
        /// Run `f(0..n)` and return when all are done. The caller helps.
        pub fn run(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
            let _one = self.busy.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: this function does not return before every call to `f` has ended, so the borrow outlives its use.
            let f: Work = unsafe { std::mem::transmute(f) };
            // SAFETY: closed and empty: see the end of this function.
            unsafe { *self.job.get() = Some(f); }
            self.next.store(0, SeqCst); self.total.store(n, SeqCst); self.left.store(n, SeqCst); self.failed.store(false, SeqCst);
            self.open.store(true, SeqCst);
            self.round.fetch_add(1, SeqCst);
            if self.asleep.load(SeqCst) > 0 { drop(self.door.lock().expect("pool")); self.bell.notify_all(); }
            self.pieces(f);
            let wait = |done: &dyn Fn() -> bool| { let mut tries = 0; while !done() { tries += 1; if tries < 4000 { std::hint::spin_loop(); } else { std::thread::yield_now(); } } };
            wait(&|| self.left.load(SeqCst) == 0);
            self.open.store(false, SeqCst);
            wait(&|| self.inside.load(SeqCst) == 0);
            // SAFETY: nobody is inside and nobody can come in.
            unsafe { *self.job.get() = None; }
            assert!(!self.failed.load(SeqCst), "a simulation worker failed");
        }
    }
}

/// How many cores work here.
pub fn cores() -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    return pool::get().size;
    #[cfg(target_arch = "wasm32")]
    1
}

/// `f(i)` for every i below n, in any order.
pub fn run(n: usize, f: impl Fn(usize) + Sync) {
    #[cfg(not(target_arch = "wasm32"))]
    if n > 1 && pool::get().size > 1 { pool::get().run(n, &f); return; }
    for i in 0..n { f(i); }
}

/// Like `run`, on one core when there is too little work to be worth waking the others.
pub fn run_for(work: usize, n: usize, f: impl Fn(usize) + Sync) { if work < 12_000 { for i in 0..n { f(i); } } else { run(n, f); } }

/// Pieces of `size` items, each given to `f` with its number.
pub fn chunks<T: Send>(data: &mut [T], size: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if data.len() < 6000 && size > 1 { for (i, c) in data.chunks_mut(size).enumerate() { f(i, c); } return; }
    let parts: Vec<std::sync::Mutex<&mut [T]>> = data.chunks_mut(size.max(1)).map(std::sync::Mutex::new).collect();
    run(parts.len(), |i| f(i, &mut parts[i].lock().expect("chunk")));
}

/// One value per i, in order.
pub fn map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    chunks(&mut out, 1, |i, o| o[0] = Some(f(i)));
    out.into_iter().map(|v| v.expect("made")).collect()
}

/// Sum of `f(i)`, added in order: the same to the last bit on every machine.
pub fn sum(n: usize, f: impl Fn(usize) -> f64 + Sync) -> f64 { map(n, f).into_iter().sum() }

#[cfg(test)]
mod tests {
    #[test]
    fn many_short_jobs_all_get_done() {
        for round in 0..20_000usize {
            let n = 1 + round % 37;
            let mut v = vec![0usize; n];
            super::chunks(&mut v, 1, |i, o| o[0] = i + round);
            assert!(v.iter().enumerate().all(|(i, x)| *x == i + round));
        }
        assert_eq!(super::sum(1000, |i| i as f64), 499_500.0);
    }
}
