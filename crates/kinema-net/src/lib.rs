//! A shared, file-backed request governor for asset collection.
//!
//! Agents collect assets from providers with quotas: Pexels allows 200 requests an hour,
//! Unsplash's demo tier 50. A single agent can respect that by sleeping. Several agents, or
//! several `kin` processes, cannot: each one believes it is alone, and the quota is gone in
//! a burst. This crate puts the budget in the project instead of in a process.
//!
//! A [`Governor`] keeps one JSON bucket per host under `.kinema/net/`. [`Governor::reserve`]
//! takes the host file's lock, refills the bucket from the wall clock, and either spends a
//! token or schedules a future one. The reservation is written before the caller sleeps, so
//! two processes asking at the same moment get two different grant times instead of a burst.
//!
//! [`Governor::cooldown`] is the other half: when a worker sees a 429, it blocks the host for
//! every process sharing the state, drains the bucket, and pushes the queue past the cooldown.
//! Without that, one worker backs off while its siblings keep hammering.
//!
//! This crate makes no HTTP requests. It governs requests the caller is about to make, and
//! [`retry_delay`] plans the wait after a 429. Honouring the plan is the caller's job.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A token bucket: sustained rate plus how many requests may be spent at once.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Budget {
    pub per_second: f64,
    pub burst: f64,
}

impl Budget {
    pub fn per_second(rate: f64, burst: f64) -> Result<Budget, Error> {
        Budget {
            per_second: rate,
            burst,
        }
        .checked()
    }

    pub fn per_minute(per_minute: f64, burst: f64) -> Result<Budget, Error> {
        Budget::per_second(per_minute / 60.0, burst)
    }

    pub fn per_hour(per_hour: f64, burst: f64) -> Result<Budget, Error> {
        Budget::per_second(per_hour / 3600.0, burst)
    }

    fn checked(self) -> Result<Budget, Error> {
        if !self.per_second.is_finite() || self.per_second <= 0.0 {
            return Err(Error::BadBudget(
                "the rate must be a positive number of requests per second".into(),
            ));
        }
        if !self.burst.is_finite() || self.burst < 1.0 || self.burst > 100.0 {
            return Err(Error::BadBudget(
                "burst must be between 1 and 100 requests".into(),
            ));
        }
        Ok(self)
    }

    /// The steady gap between requests, in milliseconds. One process pacing at this interval
    /// never needs a token it does not have.
    pub fn gap_ms(&self) -> i64 {
        (1000.0 / self.per_second).ceil() as i64
    }
}

/// One granted slot. `waited_ms` is how long the caller should sleep before spending it.
#[derive(Debug, Clone, Serialize)]
pub struct Lease {
    pub host: String,
    pub granted_at_ms: i64,
    pub waited_ms: i64,
    pub tokens_left: f64,
    pub next_ms: i64,
}

/// A read-only view of a host's bucket, for diagnostics.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub host: String,
    pub per_second: f64,
    pub burst: f64,
    pub tokens: f64,
    pub blocked_for_ms: i64,
    pub next_ms: i64,
    pub granted: u64,
    pub refusals: u64,
    pub state: String,
}

#[derive(Debug, Clone)]
pub enum Error {
    Io(String),
    BadBudget(String),
    LockTimeout(String),
    StateCorrupt(String),
    WaitTooLong { host: String, retry_after_ms: i64 },
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io(_) => "net-io",
            Error::BadBudget(_) => "bad-budget",
            Error::LockTimeout(_) => "net-lock-timeout",
            Error::StateCorrupt(_) => "net-state-corrupt",
            Error::WaitTooLong { .. } => "rate-limited",
        }
    }

    pub fn retry_after_ms(&self) -> Option<i64> {
        match self {
            Error::WaitTooLong { retry_after_ms, .. } => Some(*retry_after_ms),
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(s) => write!(f, "{s}"),
            Error::BadBudget(s) => write!(f, "{s}"),
            Error::LockTimeout(s) => write!(f, "{s}"),
            Error::StateCorrupt(s) => write!(f, "{s}"),
            Error::WaitTooLong {
                host,
                retry_after_ms,
            } => write!(
                f,
                "`{host}` has no slot within the wait limit; the next one is in {retry_after_ms} ms"
            ),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    tokens: f64,
    #[serde(default)]
    updated_ms: i64,
    #[serde(default)]
    blocked_until_ms: i64,
    #[serde(default)]
    granted: u64,
    #[serde(default)]
    refusals: u64,
}

/// The shared bucket directory, normally `<project>/.kinema/net`.
#[derive(Debug, Clone)]
pub struct Governor {
    root: PathBuf,
}

impl Governor {
    pub fn new(root: impl Into<PathBuf>) -> Governor {
        Governor { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A safe, collision-resistant file stem for a host. A host is untrusted input: it comes
    /// from a URL or a command line and must never be able to choose a path outside the
    /// bucket directory, so every character except letters, digits, dot and hyphen becomes
    /// an underscore, and a hash of the original name is appended.
    pub fn host_file(&self, host: &str) -> PathBuf {
        self.root.join(format!("{}.json", safe_host(host)))
    }

    /// Reserve one request slot. The caller sleeps `waited_ms`, then makes exactly one
    /// request. Reservations are persisted, so concurrent processes share the queue.
    pub fn reserve(
        &self,
        host: &str,
        budget: Budget,
        now_ms: i64,
        max_wait_ms: i64,
    ) -> Result<Lease, Error> {
        let host = host.trim();
        if host.is_empty() {
            return Err(Error::BadBudget("--host is empty".into()));
        }
        let budget = budget.checked()?;
        let _guard = self.lock(host)?;
        let path = self.host_file(host);
        let mut state = read_state(&path)?;
        let mut next = state.clone();

        // The queue can be ahead of the clock: a cooldown, or a slot already reserved by
        // another process. Refill up to that point, never beyond it.
        let base = now_ms.max(next.updated_ms).max(next.blocked_until_ms);
        if base > next.updated_ms {
            let elapsed_s = (base - next.updated_ms) as f64 / 1000.0;
            next.tokens = (next.tokens + elapsed_s * budget.per_second).min(budget.burst);
            next.updated_ms = base;
        }

        let granted = if next.tokens >= 1.0 {
            next.tokens -= 1.0;
            base
        } else {
            let deficit = 1.0 - next.tokens;
            let extra_ms = (deficit / budget.per_second * 1000.0).ceil() as i64;
            let at = next.updated_ms + extra_ms;
            next.tokens = 0.0;
            next.updated_ms = at;
            at
        };
        let waited_ms = (granted - now_ms).max(0);

        if max_wait_ms >= 0 && waited_ms > max_wait_ms {
            // Refusing must not consume the slot or move the queue; only record the miss.
            state.refusals += 1;
            write_state(&path, &state)?;
            return Err(Error::WaitTooLong {
                host: host.to_string(),
                retry_after_ms: waited_ms,
            });
        }

        next.granted += 1;
        write_state(&path, &next)?;
        Ok(Lease {
            host: host.to_string(),
            granted_at_ms: granted,
            waited_ms,
            tokens_left: next.tokens,
            next_ms: next.updated_ms,
        })
    }

    /// Block a host after a 429. Every process sharing this directory pauses, the bucket
    /// drains, and the queue restarts one full gap after the cooldown, so recovery is a
    /// trickle rather than a second burst.
    pub fn cooldown(&self, host: &str, seconds: u64, now_ms: i64) -> Result<i64, Error> {
        let host = host.trim();
        if host.is_empty() {
            return Err(Error::BadBudget("--host is empty".into()));
        }
        if seconds == 0 || seconds > 86_400 {
            return Err(Error::BadBudget(
                "cooldown seconds must be between 1 and 86400".into(),
            ));
        }
        let _guard = self.lock(host)?;
        let path = self.host_file(host);
        let mut state = read_state(&path)?;
        let until = now_ms.saturating_add((seconds as i64).saturating_mul(1000));
        state.blocked_until_ms = state.blocked_until_ms.max(until);
        state.updated_ms = state.updated_ms.max(state.blocked_until_ms);
        state.tokens = 0.0;
        write_state(&path, &state)?;
        Ok(state.blocked_until_ms)
    }

    pub fn status(&self, host: &str, budget: Budget, now_ms: i64) -> Result<Status, Error> {
        let host = host.trim();
        if host.is_empty() {
            return Err(Error::BadBudget("--host is empty".into()));
        }
        let budget = budget.checked()?;
        let path = self.host_file(host);
        let state = read_state(&path)?;
        let base = now_ms.max(state.updated_ms).max(state.blocked_until_ms);
        let elapsed_s = (base - state.updated_ms).max(0) as f64 / 1000.0;
        let tokens = (state.tokens + elapsed_s * budget.per_second).min(budget.burst);
        let next_ms = if tokens >= 1.0 {
            base
        } else {
            base + ((1.0 - tokens) / budget.per_second * 1000.0).ceil() as i64
        };
        Ok(Status {
            host: host.to_string(),
            per_second: budget.per_second,
            burst: budget.burst,
            tokens,
            blocked_for_ms: (state.blocked_until_ms - now_ms).max(0),
            next_ms,
            granted: state.granted,
            refusals: state.refusals,
            state: path.display().to_string(),
        })
    }

    fn lock(&self, host: &str) -> Result<LockGuard, Error> {
        fs::create_dir_all(&self.root)
            .map_err(|e| Error::Io(format!("{}: {e}", self.root.display())))?;
        let path = self.root.join(format!("{}.lock", safe_host(host)));
        for _ in 0..400 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    return Ok(LockGuard {
                        path,
                        file: Some(file),
                    })
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if stale(&path) {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(Error::Io(format!("{}: {e}", path.display()))),
            }
        }
        Err(Error::LockTimeout(format!(
            "{}: still locked after 2 s; another process may be wedged",
            path.display()
        )))
    }
}

/// A held host lock, removed on drop. The file handle is taken before removal so Windows
/// can delete it.
struct LockGuard {
    path: PathBuf,
    file: Option<fs::File>,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

fn stale(path: &Path) -> bool {
    let Ok(modified) = fs::metadata(path).and_then(|m| m.modified()) else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age > Duration::from_secs(10))
        .unwrap_or(false)
}

fn read_state(path: &Path) -> Result<State, Error> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
            Error::StateCorrupt(format!(
                "{}: {e}; inspect or remove it, because resetting a shared budget silently would cause a burst",
                path.display()
            ))
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(Error::Io(format!("{}: {e}", path.display()))),
    }
}

fn write_state(path: &Path, state: &State) -> Result<(), Error> {
    let body =
        serde_json::to_vec(state).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    let tmp = path.with_extension(format!("json.tmp{}", std::process::id()));
    fs::write(&tmp, body).map_err(|e| Error::Io(format!("{}: {e}", tmp.display())))?;
    fs::rename(&tmp, path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))
}

/// The on-disk name for a host: readable prefix, sanitised to one path component, plus a
/// hash so `api.example.com` and `api_example_com` never share a bucket.
pub fn safe_host(host: &str) -> String {
    use std::hash::{Hash, Hasher};
    let lower = host.trim().to_ascii_lowercase();
    let mut stem: String = lower
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() {
        stem.push_str("host");
    }
    stem.truncate(80);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    lower.hash(&mut hasher);
    format!("{stem}-{:08x}", hasher.finish() as u32)
}

/// Backoff policy for a retried request.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub base_ms: u64,
    pub cap_ms: u64,
    pub max_attempts: u32,
}

impl Default for RetryPolicy {
    fn default() -> RetryPolicy {
        RetryPolicy {
            base_ms: 500,
            cap_ms: 30_000,
            max_attempts: 6,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RetryDecision {
    pub delay_ms: u64,
    pub retrying: bool,
    pub source: &'static str,
    pub attempt: u32,
    pub note: String,
}

/// Plan the wait after a failed attempt.
///
/// `failed_attempts` is 1 after the first failure. A `Retry-After` value is a floor, not a
/// suggestion; without one the delay is capped exponential backoff with full jitter, so a
/// fleet of agents that failed together does not retry together.
pub fn retry_delay(
    policy: RetryPolicy,
    failed_attempts: u32,
    retry_after_s: Option<u64>,
    seed: u64,
) -> RetryDecision {
    let attempt = failed_attempts.max(1);
    if attempt >= policy.max_attempts {
        return RetryDecision {
            delay_ms: 0,
            retrying: false,
            source: "give-up",
            attempt,
            note: format!(
                "{} failed attempts reached the limit of {}; report the failure instead of retrying",
                attempt, policy.max_attempts
            ),
        };
    }
    let shift = (attempt - 1).min(20);
    let exp = policy
        .base_ms
        .saturating_mul(1u64 << shift)
        .min(policy.cap_ms);
    let jittered = 0..=exp;
    let noise = if exp == 0 {
        0
    } else {
        splitmix64(seed ^ attempt as u64) % (jittered.end() + 1)
    };
    match retry_after_s {
        Some(secs) => {
            // Honor the server's floor; add only a little jitter so workers do not line up
            // on the same millisecond after the window opens.
            let floor = secs.saturating_mul(1000).saturating_add(noise % 250);
            RetryDecision {
                delay_ms: floor,
                retrying: true,
                source: "retry-after",
                attempt,
                note: "Retry-After is a floor; make one request after the delay, never a parallel batch"
                    .into(),
            }
        }
        None => RetryDecision {
            delay_ms: noise,
            retrying: true,
            source: "exponential-jitter",
            attempt,
            note: format!(
                "full jitter over a {} ms ceiling; cap the total time spent retrying",
                exp
            ),
        },
    }
}

/// SplitMix64: enough randomness for jitter, with no dependency and a seed the caller can
/// reproduce in a test.
fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Epoch milliseconds. The governor is wall-clock based because separate processes share it;
/// tests pass their own clock instead of calling this.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn dir(name: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let p =
            std::env::temp_dir().join(format!("kinema-net-{}-{}-{n}", std::process::id(), name));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn budget(rate: f64, burst: f64) -> Budget {
        Budget::per_second(rate, burst).unwrap()
    }

    /// A realistic wall clock. Starting a bucket at epoch zero would mean only a second's
    /// worth of tokens has accrued, which is not how a bucket behaves on a real machine.
    const T: i64 = 1_700_000_000_000;

    #[test]
    fn a_burst_is_spent_then_the_rate_holds() {
        let g = Governor::new(dir("burst"));
        let b = budget(1.0, 2.0);
        let first = g.reserve("api.test", b, T, -1).unwrap();
        assert_eq!(first.waited_ms, 0);
        let second = g.reserve("api.test", b, T, -1).unwrap();
        assert_eq!(second.waited_ms, 0);
        let third = g.reserve("api.test", b, T, -1).unwrap();
        assert_eq!(third.waited_ms, 1000, "third request waits a full gap");
        assert_eq!(third.granted_at_ms, T + 1000);
    }

    #[test]
    fn reservations_are_shared_by_separate_handles() {
        let root = dir("shared");
        let b = budget(2.0, 1.0);
        let a = Governor::new(&root).reserve("api.test", b, T, -1).unwrap();
        let z = Governor::new(&root).reserve("api.test", b, T, -1).unwrap();
        assert_eq!(a.waited_ms, 0);
        assert_eq!(z.waited_ms, 500);
        assert_eq!(z.granted_at_ms, T + 500);
    }

    #[test]
    fn a_refusal_reports_the_wait_without_consuming_a_slot() {
        let g = Governor::new(dir("refuse"));
        let b = budget(1.0, 1.0);
        g.reserve("api.test", b, T, -1).unwrap();
        let err = g.reserve("api.test", b, T, 100).unwrap_err();
        assert_eq!(err.code(), "rate-limited");
        assert_eq!(err.retry_after_ms(), Some(1000));
        // The refused call did not move the queue: the next allowed call still waits 1 s.
        let ok = g.reserve("api.test", b, T, 2000).unwrap();
        assert_eq!(ok.waited_ms, 1000);
    }

    #[test]
    fn a_cooldown_pauses_every_worker_and_drains_the_bucket() {
        let root = dir("cool");
        let g = Governor::new(&root);
        let b = budget(1.0, 4.0);
        for _ in 0..4 {
            assert_eq!(g.reserve("api.test", b, T, -1).unwrap().waited_ms, 0);
        }
        let until = g.cooldown("api.test", 60, T).unwrap();
        assert_eq!(until, T + 60_000);
        // No token survives the cooldown, and the next slot is one gap after it.
        let lease = Governor::new(&root)
            .reserve("api.test", b, T + 10_000, -1)
            .unwrap();
        assert_eq!(lease.waited_ms, 51_000);
        assert_eq!(lease.granted_at_ms, T + 61_000);
        let status = g.status("api.test", b, T + 10_000).unwrap();
        assert_eq!(status.blocked_for_ms, 50_000);
    }

    #[test]
    fn the_queue_never_drifts_later_than_reserved_slots() {
        let g = Governor::new(dir("queue"));
        let b = budget(1.0, 1.0);
        let mut last = 0;
        for i in 0..5 {
            let lease = g.reserve("api.test", b, T, -1).unwrap();
            assert_eq!(lease.granted_at_ms, T + i * 1000);
            assert!(lease.granted_at_ms >= last);
            last = lease.granted_at_ms;
        }
    }

    #[test]
    fn a_corrupt_bucket_is_reported_not_silently_reset() {
        let g = Governor::new(dir("corrupt"));
        fs::create_dir_all(g.root()).unwrap();
        let path = g.host_file("api.test");
        fs::write(&path, b"not json").unwrap();
        let err = g.reserve("api.test", budget(1.0, 1.0), T, -1).unwrap_err();
        assert_eq!(err.code(), "net-state-corrupt");
        assert!(path.exists(), "the bad file is left for inspection");
    }

    #[test]
    fn host_names_cannot_escape_the_bucket_directory() {
        let g = Governor::new(PathBuf::from("state"));
        for host in ["../evil", "..\\evil", "a/b", "", "АПИ"] {
            let p = g.host_file(host);
            assert_eq!(p.parent(), Some(Path::new("state")));
            let name = p.file_name().unwrap().to_string_lossy();
            assert!(!name.contains('/') && !name.contains('\\'));
        }
        assert_ne!(safe_host("api.example.com"), safe_host("api_example_com"));
    }

    #[test]
    fn retry_after_is_a_floor() {
        let p = RetryPolicy::default();
        let d = retry_delay(p, 1, Some(12), 7);
        assert!(d.retrying);
        assert_eq!(d.source, "retry-after");
        assert!(d.delay_ms >= 12_000);
        assert!(d.delay_ms < 12_250);
    }

    #[test]
    fn backoff_is_capped_and_jittered() {
        let p = RetryPolicy {
            base_ms: 500,
            cap_ms: 4_000,
            max_attempts: 10,
        };
        let d = retry_delay(p, 6, None, 42);
        assert!(d.delay_ms <= 4_000, "got {}", d.delay_ms);
        let again = retry_delay(p, 6, None, 42);
        assert_eq!(d.delay_ms, again.delay_ms, "the same seed is reproducible");
        let other = retry_delay(p, 6, None, 43);
        assert_ne!(
            d.delay_ms, other.delay_ms,
            "different agents get different waits"
        );
    }

    #[test]
    fn retries_give_up_at_the_limit() {
        let p = RetryPolicy {
            max_attempts: 3,
            ..RetryPolicy::default()
        };
        let d = retry_delay(p, 3, Some(30), 0);
        assert!(!d.retrying);
        assert_eq!(d.delay_ms, 0);
        assert_eq!(d.source, "give-up");
    }

    #[test]
    fn budgets_are_checked() {
        assert!(Budget::per_second(0.0, 1.0).is_err());
        assert!(Budget::per_second(-1.0, 1.0).is_err());
        assert!(Budget::per_second(1.0, 0.5).is_err());
        assert!(Budget::per_hour(200.0, 1.0).is_ok());
        assert!((Budget::per_hour(3600.0, 1.0).unwrap().per_second - 1.0).abs() < 1e-9);
        assert_eq!(Budget::per_hour(200.0, 1.0).unwrap().gap_ms(), 18_000);
    }
}
