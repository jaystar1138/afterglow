//! Exercise the same public API as a second frontend, without a terminal.
#![cfg(all(target_os = "linux", not(feature = "dev-media-sim")))]

use afterglow_media::{MediaEngine, TicketState};
use std::{process::Command, sync::mpsc, time::Duration};

#[test]
#[ignore = "requires ffmpeg with lavfi and libx264"]
fn newest_selection_then_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("short.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=red:size=160x90:duration=0.4",
            "-c:v",
            "libx264",
        ])
        .arg(&video)
        .status()
        .unwrap();
    assert!(status.success());
    let engine = MediaEngine::for_build(true);
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(());
    });
    let mut paths = Vec::new();
    for i in 0..99 {
        let path = dir.path().join(format!("{i}.mp4"));
        std::fs::write(&path, b"unreadable").unwrap();
        paths.push(path);
    }
    // A stale result would be an error instead of the red frame.
    let tickets: Vec<_> = paths.iter().map(|p| engine.request(p).unwrap()).collect();
    let last = engine.request(&video).unwrap();
    drop(tickets);
    let wait = Duration::from_secs(25);
    rx.recv_timeout(wait).unwrap();
    let frame = match last.poll() {
        TicketState::Ready(frame) => frame,
        TicketState::Failed(reason) => panic!("{reason}"),
        _ => panic!("expected the newest frame"),
    };
    assert_eq!((frame.image.width(), frame.image.height()), (160, 90));
    let pixel = frame.image.to_rgb8().get_pixel(0, 0).0;
    assert!(pixel[0] > 200 && pixel[1] < 30 && pixel[2] < 30);
    let refresh = engine.refresh(&video, frame.identity.unwrap()).unwrap();
    rx.recv_timeout(wait).unwrap();
    assert!(matches!(refresh.poll(), TicketState::Unchanged));
    engine.shutdown();
    assert!(engine.join(Duration::from_secs(2)));
}
