//! Asynchronous media previews.
//!
//! This module turns a path into a decoded picture on a worker thread, and
//! tells the application when the picture is ready. It never reads input and
//! never draws, except in `view`, which hands a finished picture to Broot's own
//! image view.
//!
//! The rules, in short:
//! - the interface thread never waits for a generator;
//! - only the newest request is kept, so work cannot pile up;
//! - a result goes to the one view that asked for it, so an old result can
//!   never replace a newer selection;
//! - dropping a ticket cancels its job;
//! - the interface is woken through the ordinary command sequence channel.
//!
//! The generator of a normal build is ffmpeg (`frame`), on Unix. The engine
//! is disabled when the user sets `media_previews: false`, and then no file
//! is routed here.

mod cancel;
#[cfg(unix)]
mod frame;
// Unix only: Windows is deferred.
#[cfg(unix)]
mod probe;
#[cfg(unix)]
mod process;
mod view;
mod worker;

#[cfg(any(test, feature = "dev-media-sim"))]
pub mod sim;

#[cfg(test)]
mod tests;

pub use {
    cancel::CancelToken,
    view::MediaView,
    worker::{
        MediaEngine,
        MediaTicket,
        TicketState,
        WORKER_THREAD_NAME,
    },
};

use {
    crate::command::Sequence,
    image::DynamicImage,
    std::{
        fmt,
        path::Path,
    },
    termimad::crossbeam::channel::Sender,
};

/// What identifies one version of a file: if either changes, a picture made
/// earlier no longer shows the file. It is read on the worker, never on the
/// interface thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceIdentity {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

impl SourceIdentity {
    pub fn from_metadata(meta: &std::fs::Metadata) -> Self {
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

/// A picture, and the version of the file it shows when that is known
pub struct Thumbnail {
    pub image: DynamicImage,
    pub identity: Option<SourceIdentity>,
}

impl Thumbnail {
    pub fn new(image: DynamicImage) -> Self {
        Self {
            image,
            identity: None,
        }
    }
}

/// Why a picture could not be produced
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// the job saw its cancellation. Nobody is waiting for the result.
    Cancelled,
    /// the generator failed, with a message fit for the preview panel
    Failed(String),
}

impl fmt::Display for MediaError {
    fn fmt(
        &self,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        match self {
            Self::Cancelled => write!(f, "cancelled"),
            Self::Failed(msg) => write!(f, "{msg}"),
        }
    }
}

/// Something able to produce a picture for a media file.
///
/// It runs on the worker thread, so it may take its time, but it must look at
/// `cancel` regularly and return `MediaError::Cancelled` when asked.
pub trait ThumbnailSource: Send + Sync + 'static {
    fn generate(
        &self,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<Thumbnail, MediaError>;

    /// Whether the file still is the version `known`, for a refresh. Runs on
    /// the worker, so it may look at the file. False when it can't tell, and
    /// then the picture is made again.
    fn unchanged(
        &self,
        _path: &Path,
        _cancel: &CancelToken,
        _known: &SourceIdentity,
    ) -> bool {
        false
    }
}

/// File extensions routed to the media preview. M1.2 uses the same list.
const MEDIA_EXTENSIONS: [&str; 4] = ["mp4", "mkv", "avi", "webm"];

/// Whether the file name says it is a video this module handles
pub fn is_media_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| MEDIA_EXTENSIONS.iter().any(|m| ext.eq_ignore_ascii_case(m)))
}

/// Build the function a worker calls when a result is ready.
///
/// It sends an empty command sequence, which wakes the application loop
/// (blocked in `Dam::next`) with nothing to execute: the loop then redraws, and
/// the view collects its result. A sequence already waiting would redraw
/// anyway, so another one is not queued.
pub fn sequence_waker(tx: Sender<Sequence>) -> impl Fn() + Send + Sync + 'static {
    move || {
        if tx.is_empty() {
            let wake = Sequence {
                commands: Vec::new(),
                separator: String::new(),
            };
            if tx.send(wake).is_err() {
                debug!("media wake-up dropped, the application is closing");
            }
        }
    }
}
