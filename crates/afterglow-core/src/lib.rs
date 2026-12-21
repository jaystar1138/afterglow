//! Frontend-independent preview selection, refresh and retry policy.
//! The caller supplies time, a media engine and a conversion for ready frames.

use afterglow_media::{
    MediaEngine, MediaError, MediaTicket, SourceIdentity, Thumbnail, TicketState, VideoMetadata,
    WakeHandle,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// File extensions routed to the media preview. M1.2 uses the same list.
const MEDIA_EXTENSIONS: [&str; 4] = ["mp4", "mkv", "avi", "webm"];

/// Whether the file name says it is a video this module handles
pub fn is_media_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| MEDIA_EXTENSIONS.iter().any(|m| ext.eq_ignore_ascii_case(m)))
}

/// How long a failed preview waits before a refresh tries again: the cause may
/// be gone (ffmpeg installed, a mount back), and a refresh storm must not
/// start ffmpeg again and again on a file which can't be read.
pub const RETRY_FAILED: Duration = Duration::from_secs(10);

enum State<T> {
    Loading(MediaTicket),
    Ready(T),
    /// `at` is when the failure was seen
    Failed {
        message: String,
        at: Instant,
    },
}

/// One selected file. Dropping the session cancels its outstanding tickets.
/// T is the consumer's frame representation, owned only while ready.
pub struct PreviewSession<T = Thumbnail> {
    path: PathBuf,
    state: State<T>,
    with_metadata: bool,
    probing: Option<MediaTicket>,
    metadata: Option<VideoMetadata>,
    /// the probe failed for the picture on screen: do not run it again for this version
    probe_failed: bool,
    /// the version of the file the picture shows, when the worker knew it
    identity: Option<SourceIdentity>,
    /// the worker is checking, or making again, the picture on screen
    refreshing: Option<MediaTicket>,
    /// a refresh came while a request was running: ask again when it ends
    stale: bool,
    /// a change was seen while the preview was failed, or while the request
    /// which failed was running, and the retry window had not ended: try
    /// again when it does, so the last change is never lost
    retry_pending: bool,
    /// the engine's wake-up for the end of the retry window: dropped with the
    /// session, or when the retry is made, which cancels it
    retry_wake: Option<WakeHandle>,
    /// how long a failure waits before a refresh tries again
    retry_after: Duration,
}

fn request(
    engine: &MediaEngine,
    path: &Path,
    known: Option<SourceIdentity>,
    with_metadata: bool,
    have_metadata: bool,
) -> Option<MediaTicket> {
    #[cfg(unix)]
    if with_metadata {
        return engine.request_with_metadata(path, known, have_metadata);
    }
    #[cfg(not(unix))]
    let _ = (with_metadata, have_metadata);
    match known {
        Some(version) => engine.refresh(path, version),
        None => engine.request(path),
    }
}

impl<T> PreviewSession<T> {
    /// Select an eligible video. Return None to let the caller use its normal fallback.
    pub fn select(
        path: &Path,
        engine: &MediaEngine,
    ) -> Option<Self> {
        Self::start(path, engine, false)
    }

    /// Select a video and collect optional facts after its picture.
    #[cfg(unix)]
    pub fn select_with_metadata(
        path: &Path,
        engine: &MediaEngine,
    ) -> Option<Self> {
        Self::start(path, engine, true)
    }

    /// Facts for the displayed picture, if available.
    pub fn metadata(&self) -> Option<&VideoMetadata> {
        self.metadata.as_ref()
    }

    fn start(
        path: &Path,
        engine: &MediaEngine,
        with_metadata: bool,
    ) -> Option<Self> {
        if !is_media_path(path) {
            return None;
        }
        let ticket = request(engine, path, None, with_metadata, false)?;
        Some(Self {
            path: path.to_path_buf(),
            with_metadata,
            probing: None,
            metadata: None,
            probe_failed: false,
            state: State::Loading(ticket),
            identity: None,
            refreshing: None,
            stale: false,
            retry_pending: false,
            retry_wake: None,
            retry_after: RETRY_FAILED,
        })
    }

    /// Change how long a failure waits before a refresh tries again. A
    /// frontend which wants another delay, and a test which can't wait
    /// `RETRY_FAILED`, set it right after `select`.
    pub fn set_retry_after(
        &mut self,
        retry_after: Duration,
    ) {
        self.retry_after = retry_after;
    }

    /// Apply one available result without blocking. Convert a new frame once,
    /// on the caller thread. An unchanged refresh keeps the previous value.
    pub fn poll(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
        convert: impl FnOnce(&Path, u64, Thumbnail) -> T,
    ) -> bool {
        let mut changed = false;
        if self.retry_due(now) {
            self.clear_retry();
            self.restart(engine, now);
            return true;
        }
        if let Some(ticket) = self.active_ticket() {
            match ticket.poll() {
                TicketState::Pending => return false,
                TicketState::Unchanged if self.is_ready() => {
                    let ticket = self.refreshing.take();
                    if self.with_metadata && self.metadata.is_none() && !self.probe_failed {
                        self.probing = ticket;
                    }
                }
                TicketState::Unchanged => {
                    self.fail("no picture".to_string(), now);
                    changed = true;
                }
                TicketState::Ready(thumbnail) => {
                    let id = ticket.id();
                    self.identity = thumbnail.identity;
                    let ready = State::Ready(convert(&self.path, id, thumbnail));
                    let ticket = match std::mem::replace(&mut self.state, ready) {
                        State::Loading(ticket) => Some(ticket),
                        _ => self.refreshing.take(),
                    };
                    self.metadata = None;
                    self.probe_failed = false;
                    if self.with_metadata && self.identity.is_some() {
                        self.probing = ticket;
                    }
                    changed = true;
                }
                TicketState::Failed(message) => {
                    self.fail(message, now);
                    changed = true;
                }
            }
        }
        if self.stale && self.is_ready() {
            self.stale = false;
            self.ask_refresh(engine, now);
            changed |= !self.is_ready();
        } else if self.stale && self.failure().is_some() {
            // the change came while the request which failed was running, so
            // that failure may be about the file as it was
            self.stale = false;
            self.defer_retry(engine, now);
        }
        if let Some(result) = self.probing.as_ref().and_then(MediaTicket::poll_metadata) {
            self.probing = None;
            match result {
                Ok(facts) => {
                    self.metadata = Some(facts);
                    changed = true;
                }
                Err(MediaError::Failed(_)) => self.probe_failed = true,
                Err(MediaError::Cancelled) => {}
            }
        }
        changed
    }

    /// Whether a change is waiting for the retry window to end, and the window has ended
    fn retry_due(
        &self,
        now: Instant,
    ) -> bool {
        match &self.state {
            State::Failed { at, .. } if self.retry_pending => {
                now.saturating_duration_since(*at) >= self.retry_after
            }
            _ => false,
        }
    }

    /// A change came inside the retry window: remember it, and have the event
    /// loop woken when the window ends. Once per failure.
    fn defer_retry(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
    ) {
        if self.retry_pending {
            return;
        }
        if let State::Failed { at, .. } = &self.state {
            let left = (*at + self.retry_after).saturating_duration_since(now);
            // pending only when a wake-up is really scheduled: a later
            // refresh tries again otherwise
            self.retry_wake = engine.wake_after(left);
            self.retry_pending = self.retry_wake.is_some();
        }
    }

    fn clear_retry(&mut self) {
        self.retry_pending = false;
        self.retry_wake = None;
    }

    fn active_ticket(&self) -> Option<&MediaTicket> {
        match &self.state {
            State::Loading(ticket) => Some(ticket),
            _ => self.refreshing.as_ref(),
        }
    }

    pub fn frame(&self) -> Option<&T> {
        match &self.state {
            State::Ready(frame) => Some(frame),
            _ => None,
        }
    }

    pub fn frame_mut(&mut self) -> Option<&mut T> {
        match &mut self.state {
            State::Ready(frame) => Some(frame),
            _ => None,
        }
    }

    fn fail(
        &mut self,
        message: String,
        now: Instant,
    ) {
        self.probing = None;
        self.metadata = None;
        self.probe_failed = false;
        self.state = State::Failed { message, at: now };
        self.refreshing = None;
    }

    fn ask_refresh(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
    ) {
        self.probing = None;
        self.refreshing = match self.identity {
            Some(known) => request(
                engine,
                &self.path,
                Some(known),
                self.with_metadata,
                self.metadata.is_some() || self.probe_failed,
            ),
            // the worker never said which version this is: make it again
            None => None,
        };
        if self.refreshing.is_none() {
            self.restart(engine, now);
        }
    }

    fn restart(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
    ) {
        self.probing = None;
        self.metadata = None;
        self.probe_failed = false;
        match request(engine, &self.path, None, self.with_metadata, false) {
            Some(ticket) => {
                self.state = State::Loading(ticket);
                self.refreshing = None;
                self.clear_retry();
            }
            None => self.fail("the preview worker is not available".to_string(), now),
        }
    }

    /// The file may have changed: the file watcher, or the user, asked for the
    /// preview of the same file again. Nothing here looks at the file.
    ///
    /// - loading: the answer may be older than the change, so ask again when it comes
    /// - showing a picture: the worker checks the file, and the picture stays
    /// - failed: tried again once `RETRY_FAILED` has passed since the failure.
    ///   A refresh before that is remembered, and the engine's waker is called
    ///   when the time comes, so a file which is fixed a moment after it failed
    ///   is not left showing the error. At most one retry per window.
    pub fn refresh(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
    ) {
        match &self.state {
            State::Loading(_) => self.stale = true,
            State::Ready(_) => {
                if self.refreshing.is_some() {
                    self.stale = true; // that check may be older than the change
                } else {
                    self.ask_refresh(engine, now);
                }
            }
            State::Failed { at, .. } => {
                if now.saturating_duration_since(*at) >= self.retry_after {
                    self.stale = false;
                    self.clear_retry();
                    self.restart(engine, now);
                } else {
                    self.defer_retry(engine, now);
                }
            }
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.state, State::Loading(_))
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }

    /// whether the worker is checking the picture on screen
    pub fn is_refreshing(&self) -> bool {
        self.refreshing.is_some()
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Failed { message, .. } => Some(message),
            _ => None,
        }
    }

    /// when the failure was seen
    pub fn failed_at(&self) -> Option<Instant> {
        match &self.state {
            State::Failed { at, .. } => Some(*at),
            _ => None,
        }
    }
}
