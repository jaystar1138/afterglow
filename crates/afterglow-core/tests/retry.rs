//! The retry policy for a failed preview, with injected time and a source which can be
//! made to fail and then to work: a file which is damaged now and fixed a moment later.
//! No terminal, no ffmpeg, no ten-second sleep.
use afterglow_core::{PreviewSession, RETRY_FAILED};
use afterglow_media::{
    CancelToken, MediaEngine, MediaError, SourceIdentity, Thumbnail, ThumbnailSource,
};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

struct Flaky(Arc<AtomicBool>);
impl ThumbnailSource for Flaky {
    fn generate(
        &self,
        _: &Path,
        _: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        if self.0.load(Ordering::SeqCst) {
            return Err(MediaError::Failed("unreadable".into()));
        }
        Ok(Thumbnail {
            image: image::DynamicImage::new_rgb8(12, 8),
            identity: Some(SourceIdentity::new(20, None)),
        })
    }
}

struct Setup {
    engine: MediaEngine,
    broken: Arc<AtomicBool>,
    wakes: Receiver<()>,
}

impl Setup {
    fn new() -> Self {
        let broken = Arc::new(AtomicBool::new(true));
        let engine = MediaEngine::new(Arc::new(Flaky(Arc::clone(&broken))), Duration::ZERO);
        let (tx, wakes) = mpsc::channel();
        engine.set_waker(move || {
            let _ = tx.send(());
        });
        Self {
            engine,
            broken,
            wakes,
        }
    }
    fn wake(&self) {
        self.wakes.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    fn fix(&self) {
        self.broken.store(false, Ordering::SeqCst);
    }
    /// a session which has failed at `now`
    fn failed_session(
        &self,
        now: Instant,
    ) -> PreviewSession<u32> {
        let mut session = PreviewSession::<u32>::select(Path::new("a.mp4"), &self.engine).unwrap();
        self.wake();
        assert!(session.poll(&self.engine, now, |_, _, _| panic!("no picture expected")));
        assert_eq!(session.failure(), Some("unreadable"));
        session
    }
}

#[test]
fn a_change_inside_the_window_is_applied_when_it_ends() {
    let t = Setup::new();
    let now = Instant::now();
    let mut session = t.failed_session(now);
    assert_eq!(t.engine.requests_made(), 1);
    // the file is fixed, and the watcher says so, a second after the failure
    t.fix();
    session.refresh(&t.engine, now + Duration::from_secs(1));
    assert!(session.failure().is_some(), "the window has not ended");
    assert_eq!(
        t.engine.requests_made(),
        1,
        "nothing may start inside the window"
    );
    // the window ends, and nothing else has happened: the next poll acts on the change
    assert!(session.poll(&t.engine, now + RETRY_FAILED, |_, _, _| 7));
    assert!(session.is_loading());
    assert_eq!(t.engine.requests_made(), 2);
    t.wake();
    assert!(session.poll(&t.engine, now + RETRY_FAILED, |_, _, frame| {
        frame.image.width()
    }));
    assert_eq!(session.frame(), Some(&12));
}

#[test]
fn a_poll_before_the_window_ends_changes_nothing() {
    let t = Setup::new();
    let now = Instant::now();
    let mut session = t.failed_session(now);
    t.fix();
    session.refresh(&t.engine, now + Duration::from_secs(1));
    let almost = now + RETRY_FAILED - Duration::from_millis(1);
    assert!(!session.poll(&t.engine, almost, |_, _, _| 7));
    assert!(session.failure().is_some());
    assert_eq!(t.engine.requests_made(), 1);
}

#[test]
fn a_change_seen_while_the_request_runs_is_applied_after_it_fails() {
    let t = Setup::new();
    let now = Instant::now();
    let mut session = PreviewSession::<u32>::select(Path::new("a.mp4"), &t.engine).unwrap();
    // the file changes while the first look at it is under way
    session.refresh(&t.engine, now);
    t.wake();
    t.fix();
    assert!(session.poll(&t.engine, now, |_, _, _| panic!("no picture expected")));
    assert_eq!(session.failure(), Some("unreadable"));
    assert_eq!(t.engine.requests_made(), 1);
    assert!(session.poll(&t.engine, now + RETRY_FAILED, |_, _, _| 7));
    assert!(
        session.is_loading(),
        "the change which arrived during the failed look was lost"
    );
    assert_eq!(t.engine.requests_made(), 2);
}

#[test]
fn many_refreshes_cost_one_retry_per_window() {
    let t = Setup::new();
    let now = Instant::now();
    let mut session = t.failed_session(now);
    for ms in 0..200 {
        session.refresh(&t.engine, now + Duration::from_millis(ms * 40));
    }
    assert_eq!(
        t.engine.requests_made(),
        1,
        "a storm inside the window starts nothing"
    );
    let due = now + RETRY_FAILED;
    assert!(session.poll(&t.engine, due, |_, _, _| 7));
    assert_eq!(t.engine.requests_made(), 2);
    // still broken: the new failure opens a new window, and a new storm costs nothing
    t.wake();
    assert!(session.poll(&t.engine, due, |_, _, _| 7));
    assert_eq!(session.failure(), Some("unreadable"));
    for ms in 0..200 {
        session.refresh(&t.engine, due + Duration::from_millis(ms * 40));
    }
    assert_eq!(t.engine.requests_made(), 2);
    assert!(session.poll(&t.engine, due + RETRY_FAILED, |_, _, _| 7));
    assert_eq!(t.engine.requests_made(), 3);
}

#[test]
fn no_change_means_no_retry() {
    let t = Setup::new();
    let now = Instant::now();
    let mut session = t.failed_session(now);
    // nothing asked for a refresh: time alone starts nothing
    assert!(!session.poll(&t.engine, now + RETRY_FAILED * 3, |_, _, _| 7));
    assert!(session.failure().is_some());
    assert_eq!(t.engine.requests_made(), 1);
}

#[test]
fn the_event_loop_is_woken_when_the_window_ends() {
    let t = Setup::new();
    let mut session = {
        let mut s = PreviewSession::<u32>::select(Path::new("a.mp4"), &t.engine).unwrap();
        s.set_retry_after(Duration::from_millis(120));
        s
    };
    t.wake();
    let failed = Instant::now();
    assert!(session.poll(&t.engine, failed, |_, _, _| panic!("no picture expected")));
    t.fix();
    session.refresh(&t.engine, Instant::now());
    // no key is pressed and no other event comes: the engine's waker has to do it
    t.wake();
    assert!(
        failed.elapsed() >= Duration::from_millis(100),
        "woken at {:?}, before the window ended",
        failed.elapsed()
    );
    assert!(session.poll(&t.engine, Instant::now(), |_, _, _| 7));
    assert!(session.is_loading());
    t.wake();
    assert!(session.poll(&t.engine, Instant::now(), |_, _, frame| frame.image.width()));
    assert_eq!(session.frame(), Some(&12));
}
