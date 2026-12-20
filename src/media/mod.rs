//! Broot owns routing, terminal output and the event loop.

#[cfg(test)]
mod tests;
mod view;

pub use afterglow_core::is_media_path;

#[cfg(test)]
use afterglow_media::{CancelToken, MediaError, ThumbnailSource};
pub use afterglow_media::{
    MediaEngine, MediaTicket, SourceIdentity, Thumbnail, TicketState, WORKER_THREAD_NAME,
};
pub use view::MediaView;

use {crate::command::Sequence, termimad::crossbeam::channel::Sender};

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
