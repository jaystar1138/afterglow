#![cfg(target_os = "linux")]
//! A metadata probe which failed must not run again on every refresh of an
//! unchanged file, and must run again once the file has a new picture.

use afterglow_core::PreviewSession;
use afterglow_media::{
    CancelToken, MediaEngine, MediaError, SourceIdentity, Thumbnail, ThumbnailSource,
};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

static CHANGED: AtomicBool = AtomicBool::new(false);

struct Frames;
impl ThumbnailSource for Frames {
    fn generate(
        &self,
        _: &Path,
        _: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        // a new picture shows the file as it is now
        CHANGED.store(false, Ordering::SeqCst);
        Ok(Thumbnail {
            image: image::DynamicImage::new_rgb8(1, 1),
            identity: Some(SourceIdentity::new(1, None)),
        })
    }
    fn unchanged(
        &self,
        _: &Path,
        _: &CancelToken,
        _: &SourceIdentity,
    ) -> bool {
        !CHANGED.load(Ordering::SeqCst)
    }
}

fn isolated(name: &str) -> bool {
    if env::var("AFTERGLOW_CASE").as_deref() == Ok(name) {
        return true;
    }
    let dir = tempfile::tempdir().unwrap();
    let shim = dir.path().join("ffprobe");
    // every call is recorded by appending to `calls`; the probe always fails
    fs::write(&shim, "#!/bin/sh\necho x >>calls\nexit 1\n").unwrap();
    fs::set_permissions(shim, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        Command::new(env::current_exe().unwrap())
            .args(["--exact", name, "--include-ignored", "--nocapture"])
            .current_dir(dir.path())
            .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
            .env("AFTERGLOW_CASE", name)
            .status()
            .unwrap()
            .success()
    );
    false
}

fn calls() -> usize {
    fs::read_to_string("calls").map_or(0, |s| s.lines().count())
}

#[test]
fn failing_probe_is_not_repeated_on_every_refresh() {
    if !isolated("failing_probe_is_not_repeated_on_every_refresh") {
        return;
    }
    let engine = MediaEngine::new(Arc::new(Frames), Duration::ZERO);
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(());
    });
    let mut session: PreviewSession =
        PreviewSession::select_with_metadata(Path::new("a.mp4"), &engine).unwrap();
    // picture, then the failed probe
    for _ in 0..2 {
        rx.recv_timeout(Duration::from_secs(4)).unwrap();
    }
    session.poll(&engine, Instant::now(), |_, _, f| f);
    session.poll(&engine, Instant::now(), |_, _, f| f);
    assert!(session.is_ready() && session.metadata().is_none());
    assert_eq!(calls(), 1, "first probe");
    // five refreshes of a file which did not change
    for _ in 0..5 {
        session.refresh(&engine, Instant::now());
        for _ in 0..4 {
            session.poll(&engine, Instant::now(), |_, _, f| f);
            thread::sleep(Duration::from_millis(60));
        }
    }
    println!(
        "ffprobe calls after 5 refreshes of an unchanged file: {}",
        calls()
    );
    assert_eq!(
        calls(),
        1,
        "a probe which failed for this version must not run again"
    );
}

#[test]
fn a_new_picture_probes_again_after_a_failure() {
    if !isolated("a_new_picture_probes_again_after_a_failure") {
        return;
    }
    let engine = MediaEngine::new(Arc::new(Frames), Duration::ZERO);
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(());
    });
    let mut session: PreviewSession =
        PreviewSession::select_with_metadata(Path::new("a.mp4"), &engine).unwrap();
    for _ in 0..2 {
        rx.recv_timeout(Duration::from_secs(4)).unwrap();
    }
    session.poll(&engine, Instant::now(), |_, _, f| f);
    session.poll(&engine, Instant::now(), |_, _, f| f);
    assert_eq!(calls(), 1);
    // the file changed: the refresh makes a new picture, which is probed once more
    CHANGED.store(true, Ordering::SeqCst);
    session.refresh(&engine, Instant::now());
    let start = Instant::now();
    while calls() < 2 {
        session.poll(&engine, Instant::now(), |_, _, f| f);
        assert!(start.elapsed() < Duration::from_secs(4), "no second probe");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(calls(), 2);
}
