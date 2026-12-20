//! `wake_after`: a caller which decided to act later gets the event loop woken then.
use afterglow_media::{CancelToken, MediaEngine, MediaError, Thumbnail, ThumbnailSource};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

struct Nothing;
impl ThumbnailSource for Nothing {
    fn generate(
        &self,
        _: &Path,
        _: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        Err(MediaError::Failed("none".into()))
    }
}

fn engine() -> MediaEngine {
    MediaEngine::new(Arc::new(Nothing), Duration::ZERO)
}

#[test]
fn the_waker_is_called_once_after_the_delay() {
    let engine = engine();
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(Instant::now());
    });
    let start = Instant::now();
    engine.wake_after(Duration::from_millis(150));
    assert!(rx.try_recv().is_err(), "it must not be called at once");
    let at = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(at.duration_since(start) >= Duration::from_millis(140));
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "only once"
    );
}

#[test]
fn a_disabled_engine_ignores_it() {
    let engine = MediaEngine::disabled();
    engine.wake_after(Duration::from_millis(10));
    std::thread::sleep(Duration::from_millis(50));
}

#[test]
fn nothing_happens_without_a_waker() {
    let engine = engine();
    engine.wake_after(Duration::from_millis(10));
    std::thread::sleep(Duration::from_millis(60));
}

#[test]
fn a_closed_engine_wakes_nobody() {
    let engine = engine();
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    engine.set_waker(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    });
    engine.wake_after(Duration::from_millis(80));
    engine.shutdown();
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn a_waker_which_panics_does_not_take_anything_down() {
    let engine = engine();
    engine.set_waker(|| panic!("a broken waker"));
    engine.wake_after(Duration::from_millis(10));
    std::thread::sleep(Duration::from_millis(80));
    assert!(engine.is_enabled());
}
