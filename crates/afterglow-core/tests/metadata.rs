#![cfg(target_os = "linux")]

use afterglow_core::PreviewSession;
use afterglow_media::{
    CancelToken, MediaEngine, MediaError, SourceIdentity, Thumbnail, ThumbnailSource, TicketState,
};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Command,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

struct Frames;
impl ThumbnailSource for Frames {
    fn generate(
        &self,
        _: &Path,
        _: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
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
        true
    }
}

// Run each case in a private test process so PATH never changes under other tests.
fn isolated(name: &str) -> bool {
    if env::var("AFTERGLOW_CASE").as_deref() == Ok(name) {
        return true;
    }
    let dir = tempfile::tempdir().unwrap();
    let shim = dir.path().join("ffprobe");
    fs::write(
        &shim,
        r#"#!/bin/sh
for arg do input=$arg; done
case "$input" in
  file:old.mp4) echo width=111 ;;
  file:new.mp4) echo width=222 ;;
  file:broken.mp4) printf duration=12; exit 1 ;;
  file:hang.mp4)
    sleep 60 &
    echo "$$ $!" >starting
    mv starting pids
    wait ;;
  *) exit 2 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(shim, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        Command::new(env::current_exe().unwrap())
            .args(["--exact", name, "--include-ignored"])
            .current_dir(dir.path())
            .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
            .env("AFTERGLOW_CASE", name)
            .status()
            .unwrap()
            .success()
    );
    false
}

fn engine() -> (MediaEngine, mpsc::Receiver<()>) {
    let engine = MediaEngine::new(Arc::new(Frames), Duration::ZERO);
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(());
    });
    (engine, rx)
}
fn until(mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(4));
        thread::sleep(Duration::from_millis(10));
    }
}
fn running() -> Vec<u32> {
    until(|| Path::new("pids").exists());
    let ids: Vec<u32> = fs::read_to_string("pids")
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|id| live(*id)));
    ids
}
fn live(pid: u32) -> bool {
    // An orphaned zombie is dead even if PID 1 has yet to reap it.
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z "))
}
fn stopped(ids: &[u32]) {
    until(|| !Path::new(&format!("/proc/{}", ids[0])).exists() && !live(ids[1]));
}
fn select(
    engine: &MediaEngine,
    path: &str,
) -> PreviewSession {
    PreviewSession::select_with_metadata(Path::new(path), engine).unwrap()
}
fn poll(
    session: &mut PreviewSession,
    engine: &MediaEngine,
) {
    session.poll(engine, Instant::now(), |_, _, frame| frame);
}
#[test]
fn new_selection_cancels_probe() {
    if !isolated("new_selection_cancels_probe") {
        return;
    }
    let (engine, _rx) = engine();
    let mut old = select(&engine, "hang.mp4");
    let ids = running();
    poll(&mut old, &engine);
    assert!(old.is_ready());
    let mut new = select(&engine, "new.mp4");
    stopped(&ids);
    until(|| {
        poll(&mut new, &engine);
        new.metadata().is_some()
    });
    assert_eq!(new.metadata().unwrap().width, Some(222));
    poll(&mut old, &engine);
    assert!(old.metadata().is_none());
}
#[test]
fn drop_engine_during_probe() {
    if !isolated("drop_engine_during_probe") {
        return;
    }
    let (engine, _rx) = engine();
    let _session = select(&engine, "hang.mp4");
    let ids = running();
    drop(engine);
    stopped(&ids);
}
#[test]
fn drop_session_during_probe() {
    if !isolated("drop_session_during_probe") {
        return;
    }
    let (engine, _rx) = engine();
    let session = select(&engine, "hang.mp4");
    let ids = running();
    drop(session);
    stopped(&ids);
}
#[test]
fn buffered_facts_are_obsolete() {
    if !isolated("buffered_facts_are_obsolete") {
        return;
    }
    let (engine, rx) = engine();
    let old = engine
        .request_with_metadata(Path::new("old.mp4"), None, false)
        .unwrap();
    for _ in 0..2 {
        rx.recv_timeout(Duration::from_secs(4)).unwrap();
    }
    let mut new = select(&engine, "new.mp4");
    assert_eq!(old.poll_metadata(), Some(Err(MediaError::Cancelled)));
    until(|| {
        poll(&mut new, &engine);
        new.metadata().is_some()
    });
    assert_eq!(new.metadata().unwrap().width, Some(222));
}
#[test]
fn failed_probe_keeps_picture() {
    if !isolated("failed_probe_keeps_picture") {
        return;
    }
    let (engine, rx) = engine();
    let mut session = select(&engine, "broken.mp4");
    for _ in 0..2 {
        rx.recv_timeout(Duration::from_secs(4)).unwrap();
    }
    poll(&mut session, &engine);
    assert!(session.is_ready() && session.metadata().is_none());
}
#[test]
#[ignore = "exercises the full 15 second deadline"]
fn deadline_kills_probe_group() {
    if !isolated("deadline_kills_probe_group") {
        return;
    }
    let (engine, rx) = engine();
    let ticket = engine
        .request_with_metadata(Path::new("hang.mp4"), None, false)
        .unwrap();
    let ids = running();
    assert!(matches!(ticket.poll(), TicketState::Ready(_)));
    for _ in 0..2 {
        rx.recv_timeout(Duration::from_secs(20)).unwrap();
    }
    assert_eq!(
        ticket.poll_metadata(),
        Some(Err(MediaError::Failed("ffprobe: took too long".into())))
    );
    stopped(&ids);
}

#[test]
#[ignore = "requires ffmpeg, libx264 and ffprobe"]
fn real_frame_and_facts_survive_refresh() {
    use afterglow_media::FfmpegSource;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generated.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue:size=160x90:rate=25:duration=0.4",
                "-c:v",
                "libx264"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let engine = MediaEngine::new(Arc::new(FfmpegSource::default()), Duration::ZERO);
    let mut session = PreviewSession::select_with_metadata(&path, &engine).unwrap();
    until(|| {
        poll(&mut session, &engine);
        session.metadata().is_some()
    });
    let facts = session.metadata().unwrap().clone();
    assert_eq!(facts.width, Some(160));
    assert_eq!(facts.height, Some(90));
    assert!(session.is_ready());
    session.refresh(&engine, Instant::now());
    until(|| {
        poll(&mut session, &engine);
        !session.is_refreshing()
    });
    assert_eq!(session.metadata(), Some(&facts));
    fs::write(path, b"broken").unwrap();
    session.refresh(&engine, Instant::now());
    until(|| {
        poll(&mut session, &engine);
        session.failure().is_some()
    });
    assert!(session.metadata().is_none());
}
