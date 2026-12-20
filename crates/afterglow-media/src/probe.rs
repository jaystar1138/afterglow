//! Looking at a file from the worker without being able to hang on it.
//!
//! A `stat` on a mount which doesn't answer can block for a very long time,
//! and nothing can interrupt it. The call runs on a helper thread, and the
//! worker waits for it with a time limit and for cancellation. The helper
//! threads which are still blocked are counted: with too many of them the
//! storage is declared unresponsive and nothing new is tried.
//!
//! Unix only for now: Windows is deferred.

use {
    super::{CancelToken, SourceIdentity},
    std::{
        io,
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        thread,
        time::{Duration, Instant},
    },
};

/// How many helper threads may be running, blocked or not, at once
const MAX_RUNNING: usize = 4;
const TICK: Duration = Duration::from_millis(10);

/// The helpers which are running, and how many may
struct Limiter {
    running: AtomicUsize,
    max: usize,
}

impl Limiter {
    fn new(max: usize) -> Arc<Self> {
        Arc::new(Self {
            running: AtomicUsize::new(0),
            max,
        })
    }
    #[cfg(test)]
    fn running(&self) -> usize {
        self.running.load(Ordering::Acquire)
    }
}

/// The limiter of the application. Tests which block helpers use their own, so
/// that other tests never see an unresponsive storage.
#[cfg(not(test))]
fn global() -> &'static Arc<Limiter> {
    use std::sync::OnceLock;
    static GLOBAL: OnceLock<Arc<Limiter>> = OnceLock::new();
    GLOBAL.get_or_init(|| Limiter::new(MAX_RUNNING))
}

#[derive(Debug)]
pub enum ProbeError {
    Cancelled,
    /// no answer in time: the storage is slow or gone
    TimedOut,
    /// earlier calls are still blocked
    Unresponsive,
    Io(io::Error),
}

/// Counts a running helper, and stops counting it when it ends, however it ends
struct Running(Arc<Limiter>);

impl Running {
    fn enter(limiter: &Arc<Limiter>) -> Option<Self> {
        if limiter.running.fetch_add(1, Ordering::AcqRel) >= limiter.max {
            limiter.running.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self(Arc::clone(limiter)))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Run `f` on a helper thread and wait for it at most `timeout`.
/// The helper is left alone when the wait is over: it ends when the call does.
pub fn with_timeout<T: Send + 'static>(
    cancel: &CancelToken,
    timeout: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ProbeError> {
    #[cfg(not(test))]
    return with_limiter(global(), cancel, timeout, f);

    // Each unit test models a separate application. Parallel ffmpeg tests
    // must not consume one another's four probe slots.
    #[cfg(test)]
    {
        thread_local! {
            static LIMIT: Arc<Limiter> = Limiter::new(MAX_RUNNING);
        }
        LIMIT.with(|limit| with_limiter(limit, cancel, timeout, f))
    }
}

fn with_limiter<T: Send + 'static>(
    limiter: &Arc<Limiter>,
    cancel: &CancelToken,
    timeout: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ProbeError> {
    if cancel.is_cancelled() {
        return Err(ProbeError::Cancelled);
    }
    let Some(running) = Running::enter(limiter) else {
        return Err(ProbeError::Unresponsive);
    };
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("media-probe".to_string())
        .spawn(move || {
            let value = f();
            drop(running);
            let _ = tx.send(value);
        })
        .map_err(ProbeError::Io)?;
    let deadline = Instant::now() + timeout;
    loop {
        match rx.try_recv() {
            Ok(value) => return Ok(value),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(ProbeError::Io(io::Error::other(
                    "the probe ended without an answer",
                )));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(ProbeError::TimedOut);
        }
        if cancel.wait_timeout(TICK.min(deadline - now)) {
            return Err(ProbeError::Cancelled);
        }
    }
}

/// The identity of the file now, looked at on a helper thread
pub fn identity(
    path: &Path,
    cancel: &CancelToken,
    timeout: Duration,
) -> Result<SourceIdentity, ProbeError> {
    let path = path.to_path_buf();
    with_timeout(cancel, timeout, move || std::fs::metadata(path))?
        .map(|meta| SourceIdentity::from_metadata(&meta))
        .map_err(ProbeError::Io)
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        std::sync::{Arc, Mutex},
    };

    #[test]
    fn a_quick_call_gives_its_answer() {
        let limiter = Limiter::new(MAX_RUNNING);
        let r = with_limiter(&limiter, &CancelToken::new(), Duration::from_secs(5), || 42).unwrap();
        assert_eq!(r, 42);
    }

    #[test]
    fn a_call_which_never_returns_times_out_and_does_not_hold_the_worker() {
        let limiter = Limiter::new(MAX_RUNNING);
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let started = Instant::now();
        let held = Arc::clone(&release_rx);
        let r = with_limiter(
            &limiter,
            &CancelToken::new(),
            Duration::from_millis(100),
            move || {
                let _ = held.lock().unwrap().recv(); // a stat on a dead mount
            },
        );
        assert!(matches!(r, Err(ProbeError::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(2));
        // the blocked helper is counted until it ends
        assert!(limiter.running() >= 1);
        drop(release_tx); // the mount comes back: the helper ends
        let end = Instant::now() + Duration::from_secs(5);
        while limiter.running() != 0 {
            assert!(Instant::now() < end, "the helper never ended");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn with_too_many_blocked_calls_the_storage_is_declared_unresponsive() {
        let limiter = Limiter::new(MAX_RUNNING);
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        for _ in 0..MAX_RUNNING {
            let held = Arc::clone(&release_rx);
            let _ = with_limiter(
                &limiter,
                &CancelToken::new(),
                Duration::from_millis(20),
                move || {
                    let _ = held.lock().unwrap().recv();
                },
            );
        }
        let started = Instant::now();
        let r = with_limiter(&limiter, &CancelToken::new(), Duration::from_secs(5), || 1);
        assert!(matches!(r, Err(ProbeError::Unresponsive)), "{r:?}");
        assert!(started.elapsed() < Duration::from_millis(500), "it waited");
        drop(release_tx);
        let end = Instant::now() + Duration::from_secs(5);
        while limiter.running() != 0 {
            assert!(Instant::now() < end, "the helpers never ended");
            thread::sleep(Duration::from_millis(5));
        }
        // and it works again
        assert_eq!(
            with_limiter(&limiter, &CancelToken::new(), Duration::from_secs(5), || 2).unwrap(),
            2
        );
    }

    #[test]
    fn cancelling_stops_the_wait() {
        let limiter = Limiter::new(MAX_RUNNING);
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let cancel = CancelToken::new();
        let waiter = {
            let cancel = cancel.clone();
            let limiter = Arc::clone(&limiter);
            let held = Arc::clone(&release_rx);
            thread::spawn(move || {
                with_limiter(&limiter, &cancel, Duration::from_secs(30), move || {
                    let _ = held.lock().unwrap().recv();
                })
            })
        };
        thread::sleep(Duration::from_millis(100));
        let started = Instant::now();
        cancel.cancel();
        assert!(matches!(waiter.join().unwrap(), Err(ProbeError::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(2));
        drop(release_tx);
        let end = Instant::now() + Duration::from_secs(5);
        while limiter.running() != 0 {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_identity_of_a_real_file_changes_with_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mp4");
        std::fs::write(&file, b"one").unwrap();
        let cancel = CancelToken::new();
        let a = identity(&file, &cancel, Duration::from_secs(5)).unwrap();
        assert_eq!(a, identity(&file, &cancel, Duration::from_secs(5)).unwrap());
        std::fs::write(&file, b"another one").unwrap();
        assert_ne!(a, identity(&file, &cancel, Duration::from_secs(5)).unwrap());
        assert!(matches!(
            identity(&dir.path().join("missing"), &cancel, Duration::from_secs(5)),
            Err(ProbeError::Io(e)) if e.kind() == io::ErrorKind::NotFound
        ));
    }
}
