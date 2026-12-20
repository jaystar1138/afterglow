//! Use the same fixtures as the manual preview checks without opening a terminal.
#![cfg(all(target_os = "linux", not(feature = "dev-media-sim")))]

use afterglow_media::{MediaEngine, MediaTicket, Thumbnail, TicketState};
use std::{
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

fn result(
    ticket: &MediaTicket,
    wakes: &Receiver<()>,
) -> TicketState {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        wakes
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match ticket.poll() {
            TicketState::Pending => continue, // a previous request finished during selection
            state => return state,
        }
    }
}

fn check_border(
    state: TicketState,
    expected: [u8; 3],
) -> Thumbnail {
    let frame = match state {
        TicketState::Ready(frame) => frame,
        TicketState::Failed(reason) => panic!("{reason}"),
        _ => panic!("expected a decoded frame"),
    };
    assert_eq!((frame.image.width(), frame.image.height()), (320, 180));
    let actual = frame.image.to_rgb8().get_pixel(4, 4).0;
    for (a, b) in actual.into_iter().zip(expected) {
        assert!(a.abs_diff(b) < 32, "got {actual:?}, expected {expected:?}");
    }
    frame
}

#[test]
#[ignore = "requires Python 3 and ffmpeg with the codecs listed in tests/media"]
fn newest_selection_then_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/media/generate.py"
        ))
        .arg("--stress")
        .env("TMPDIR", dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let root = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim_end());
    let engine = MediaEngine::for_build(true);
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(());
    });
    for (name, color) in [
        ("red border.mp4", [255, 0, 0]),
        ("blue border.mkv", [0, 0, 255]),
        ("green border.avi", [0, 255, 0]),
        ("yellow border.webm", [255, 255, 0]),
        ("short clip.mp4", [255, 0, 255]),
    ] {
        let ticket = engine.request(&root.join(name)).unwrap();
        check_border(result(&ticket, &rx), color);
    }
    for name in ["empty.mp4", "damaged.mkv"] {
        let ticket = engine.request(&root.join(name)).unwrap();
        assert!(matches!(result(&ticket, &rx), TicketState::Failed(msg) if !msg.is_empty()));
    }
    let mut paths: Vec<_> = root
        .join("scroll")
        .read_dir()
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 100);
    let mut tickets: Vec<_> = paths.iter().map(|p| engine.request(p).unwrap()).collect();
    let last = tickets.pop().unwrap();
    drop(tickets);
    let frame = check_border(result(&last, &rx), [255, 255, 0]);
    let refresh = engine
        .refresh(paths.last().unwrap(), frame.identity.unwrap())
        .unwrap();
    assert!(matches!(result(&refresh, &rx), TicketState::Unchanged));
    engine.shutdown();
    assert!(engine.join(Duration::from_secs(2)));
}
