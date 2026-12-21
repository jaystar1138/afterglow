//! Cancellable thumbnail generation with one worker and a latest-request queue.
//! The caller supplies a wake callback and owns all display and input.

mod cancel;
#[cfg(unix)]
mod metadata;
#[cfg(unix)]
pub use metadata::read_metadata;
#[cfg(unix)]
mod frame;
#[cfg(unix)]
pub use frame::FfmpegSource;
// Unix only: Windows is deferred.
#[cfg(unix)]
mod probe;
#[cfg(unix)]
mod process;

mod worker;

#[cfg(any(test, feature = "dev-media-sim"))]
pub mod sim;

pub use {
    cancel::CancelToken,
    worker::{MediaEngine, MediaTicket, TicketState, WORKER_THREAD_NAME, WakeHandle},
};

use {
    image::DynamicImage,
    std::{fmt, path::Path},
};

/// First video stream and container facts. Unknown fields remain absent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoMetadata {
    pub duration_seconds: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codec: Option<String>,
    pub fps: Option<f64>,
    pub size_bytes: Option<u64>,
}

/// What identifies one version of a file: if either changes, a picture made
/// earlier no longer shows the file. It is read on the worker, never on the
/// interface thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceIdentity {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

impl SourceIdentity {
    pub const fn new(
        len: u64,
        modified: Option<std::time::SystemTime>,
    ) -> Self {
        Self { len, modified }
    }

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
