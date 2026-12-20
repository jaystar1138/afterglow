//! A headless client keeps only the frame width. No terminal or ffmpeg needed.
use afterglow_core::{PreviewSession, RETRY_FAILED};
use afterglow_media::{
    CancelToken, MediaEngine, MediaError, SourceIdentity, Thumbnail, ThumbnailSource,
};
use std::{
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

struct Source;
impl ThumbnailSource for Source {
    fn generate(
        &self,
        path: &Path,
        _: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        if path.starts_with("fail.mp4") {
            return Err(MediaError::Failed("unreadable".into()));
        }
        Ok(Thumbnail {
            image: image::DynamicImage::new_rgb8(12, 8),
            identity: Some(SourceIdentity::new(20, None)),
        })
    }
    fn unchanged(
        &self,
        _: &Path,
        _: &CancelToken,
        known: &SourceIdentity,
    ) -> bool {
        *known == SourceIdentity::new(20, None)
    }
}

fn setup() -> (MediaEngine, impl Fn()) {
    let engine = MediaEngine::new(Arc::new(Source), Duration::ZERO);
    let (tx, rx) = mpsc::channel();
    engine.set_waker(move || {
        let _ = tx.send(());
    });
    (engine, move || {
        rx.recv_timeout(Duration::from_secs(5)).unwrap()
    })
}

#[test]
fn refresh_during_load_preserves_the_converted_frame() {
    let (engine, wake) = setup();
    assert!(PreviewSession::<u32>::select(Path::new("note.txt"), &engine).is_none());
    let path = Path::new("clip.MKV");
    let mut session = PreviewSession::select(path, &engine).unwrap();
    let now = Instant::now();
    session.refresh(&engine, now);
    wake();
    assert!(session.poll(&engine, now, |selected, _, frame| {
        assert_eq!(selected, path);
        frame.image.width()
    }));
    assert_eq!(session.frame(), Some(&12));
    assert!(session.is_refreshing());
    wake();
    assert!(!session.poll(&engine, now, |_, _, _| panic!("unexpected conversion")));
    assert!(!session.is_refreshing());
    assert_eq!(session.frame(), Some(&12));
}

#[test]
fn retry_is_measured_from_observed_failure() {
    let (engine, wake) = setup();
    let mut session = PreviewSession::<u32>::select(Path::new("fail.mp4"), &engine).unwrap();
    wake();
    let now = Instant::now() + Duration::from_secs(60);
    assert!(session.poll(&engine, now, |_, _, _| panic!("unexpected image")));
    assert_eq!(session.failure(), Some("unreadable"));
    session.refresh(&engine, now + RETRY_FAILED - Duration::from_millis(1));
    assert!(!session.is_loading());
    session.refresh(&engine, now + RETRY_FAILED);
    assert!(session.is_loading());
    assert!(session.failure().is_none());
    wake();
}
