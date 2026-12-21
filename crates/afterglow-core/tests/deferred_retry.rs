//! The wake-up for a deferred retry belongs to its session.
use afterglow_core::PreviewSession;
use afterglow_media::{CancelToken, MediaEngine, MediaError, Thumbnail, ThumbnailSource};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct Broken;
impl ThumbnailSource for Broken {
    fn generate(
        &self,
        _: &Path,
        _: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        Err(MediaError::Failed("broken".into()))
    }
}

/// A session which failed a moment ago and was refreshed inside its retry
/// window, so a wake-up is scheduled at the end of the window.
fn deferred(window: Duration) -> (MediaEngine, Arc<AtomicUsize>, PreviewSession) {
    let engine = MediaEngine::new(Arc::new(Broken), Duration::ZERO);
    let wakes = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&wakes);
    engine.set_waker(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    });
    let mut session: PreviewSession =
        PreviewSession::select(Path::new("a.mp4"), &engine).expect("a video");
    session.set_retry_after(window);
    let start = Instant::now();
    while !session.failure().is_some() {
        session.poll(&engine, Instant::now(), |_, _, f| f);
        assert!(start.elapsed() < Duration::from_secs(3), "no failure");
        thread::sleep(Duration::from_millis(5));
    }
    let failed = wakes.load(Ordering::SeqCst);
    session.refresh(&engine, Instant::now());
    // the wakes of the failure itself are not the retry's
    wakes.fetch_sub(failed, Ordering::SeqCst);
    (engine, wakes, session)
}

#[test]
fn the_end_of_the_window_wakes_the_loop_once() {
    let (_engine, wakes, mut session) = deferred(Duration::from_millis(150));
    for _ in 0..5 {
        session.refresh(&_engine, Instant::now()); // coalesced
    }
    thread::sleep(Duration::from_millis(500));
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
}

#[test]
fn dropping_the_session_cancels_the_wake_up() {
    let (_engine, wakes, session) = deferred(Duration::from_millis(250));
    drop(session);
    thread::sleep(Duration::from_millis(600));
    assert_eq!(wakes.load(Ordering::SeqCst), 0);
}
