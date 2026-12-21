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
    let _wake = engine.wake_after(Duration::from_millis(150));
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
    let _wake = engine.wake_after(Duration::from_millis(10));
    std::thread::sleep(Duration::from_millis(50));
}

#[test]
fn nothing_happens_without_a_waker() {
    let engine = engine();
    let _wake = engine.wake_after(Duration::from_millis(10));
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
    let _wake = engine.wake_after(Duration::from_millis(80));
    engine.shutdown();
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn a_waker_which_panics_does_not_take_anything_down() {
    let engine = engine();
    engine.set_waker(|| panic!("a broken waker"));
    let _wake = engine.wake_after(Duration::from_millis(10));
    std::thread::sleep(Duration::from_millis(80));
    assert!(engine.is_enabled());
}

fn counting(engine: &MediaEngine) -> Arc<AtomicUsize> {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    engine.set_waker(move || {
        seen.fetch_add(1, Ordering::SeqCst);
    });
    count
}

#[test]
fn dropping_the_handle_cancels_the_wake_up() {
    let engine = engine();
    let count = counting(&engine);
    drop(engine.wake_after(Duration::from_millis(80)));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn a_later_request_replaces_the_wake_up_and_the_old_handle_cannot_cancel_it() {
    let engine = engine();
    let count = counting(&engine);
    let old = engine.wake_after(Duration::from_millis(60));
    let _new = engine.wake_after(Duration::from_millis(150));
    drop(old);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(count.load(Ordering::SeqCst), 1, "one wake-up, from the newer request");
}

/// threads of this process whose name is `name`
fn threads_named(name: &str) -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|task| {
            std::fs::read_to_string(task.path().join("comm"))
                .is_ok_and(|comm| comm.trim() == name)
        })
        .count()
}

#[test]
fn rapid_wake_ups_start_no_threads() {
    let engine = engine();
    let _count = counting(&engine);
    let mut last = None;
    for _ in 0..300 {
        last = engine.wake_after(Duration::from_secs(60));
    }
    assert_eq!(threads_named("media-wake"), 0);
    drop(last);
}

#[test]
fn shutdown_with_a_pending_wake_up_ends_promptly_and_calls_nobody() {
    let engine = engine();
    let count = counting(&engine);
    let _wake = engine.wake_after(Duration::from_millis(400));
    let start = Instant::now();
    engine.shutdown();
    assert!(engine.join(Duration::from_secs(2)));
    assert!(start.elapsed() < Duration::from_millis(300), "{:?}", start.elapsed());
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(count.load(Ordering::SeqCst), 0, "no callback after join");
}

#[test]
fn a_closed_engine_schedules_nothing() {
    let engine = engine();
    engine.shutdown();
    assert!(engine.wake_after(Duration::from_millis(10)).is_none());
}

#[test]
fn a_panicking_waker_leaves_the_worker_running_for_the_next_request() {
    let engine = engine();
    let first = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&first);
    engine.set_waker(move || {
        if seen.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("a broken waker, once");
        }
    });
    let _wake = engine.wake_after(Duration::from_millis(10));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(first.load(Ordering::SeqCst), 1);
    let ticket = engine.request(Path::new("a.mp4")).expect("the worker is alive");
    let start = Instant::now();
    loop {
        if !matches!(ticket.poll(), afterglow_media::TicketState::Pending) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(3), "no answer");
        std::thread::sleep(Duration::from_millis(10));
    }
}
