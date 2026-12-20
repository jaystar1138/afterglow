//! What the preview panel shows for a media file: a loading line, an error
//! line, or the picture, drawn by Broot's own `ImageView`.
//!
//! The view owns the ticket of its request. When the view is replaced or
//! dropped, the request is cancelled and its result can't reach anyone else.
//!
//! The view never looks at the file: that is a system call which can hang on a
//! network mount. A refresh asks the worker whether the picture is still
//! right, and the picture stays on screen meanwhile.

use {
    super::{
        MediaEngine,
        MediaTicket,
        SourceIdentity,
        Thumbnail,
        TicketState,
        is_media_path,
    },
    crate::{
        app::DisplayContext,
        display::{
            Screen,
            W,
        },
        image::ImageView,
        program_error::ProgramError,
        skin::PanelSkin,
    },
    crokey::crossterm::{
        QueueableCommand,
        cursor,
    },
    std::{
        ffi::OsString,
        path::{
            Path,
            PathBuf,
        },
        time::{
            Duration,
            Instant,
        },
    },
    termimad::{
        Area,
        CropWriter,
        SPACE_FILLING,
    },
};

/// How long a failed preview waits before a refresh tries again: the cause may
/// be gone (ffmpeg installed, a mount back), and a refresh storm must not
/// start ffmpeg again and again on a file which can't be read.
pub const RETRY_FAILED: Duration = Duration::from_secs(10);

enum State {
    Loading(MediaTicket),
    Ready(Box<ImageView>),
    /// `at` is when the failure was seen
    Failed {
        message: String,
        at: Instant,
    },
}

pub struct MediaView {
    path: PathBuf,
    state: State,
    /// the version of the file the picture shows, when the worker knew it
    identity: Option<SourceIdentity>,
    /// the worker is checking, or making again, the picture on screen
    refreshing: Option<MediaTicket>,
    /// a refresh came while a request was running: ask again when it ends
    stale: bool,
}

impl MediaView {
    /// Start the preview of `path`, or return None when this file isn't
    /// previewed as media (not a video, or no engine): the caller then
    /// previews it as usual.
    pub fn new(
        path: &Path,
        engine: &MediaEngine,
    ) -> Option<Self> {
        if !is_media_path(path) {
            return None;
        }
        let ticket = engine.request(path)?;
        Some(Self {
            path: path.to_path_buf(),
            state: State::Loading(ticket),
            identity: None,
            refreshing: None,
            stale: false,
        })
    }

    /// Collect results which have arrived. Returns whether the view changed.
    /// Never blocks.
    pub fn poll(
        &mut self,
        engine: &MediaEngine,
    ) -> bool {
        self.poll_at(engine, Instant::now())
    }

    pub(crate) fn poll_at(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
    ) -> bool {
        let mut changed = false;
        if let State::Loading(ticket) = &self.state {
            match ticket.poll() {
                TicketState::Pending => return false,
                TicketState::Ready(thumbnail) => {
                    let id = ticket.id();
                    self.show(thumbnail, id);
                }
                // not expected for a first request: treat it as a failure
                TicketState::Unchanged => self.fail("no picture".to_string(), now),
                TicketState::Failed(message) => self.fail(message, now),
            }
            changed = true;
        } else if let Some(ticket) = &self.refreshing {
            match ticket.poll() {
                TicketState::Pending => {}
                TicketState::Unchanged => {
                    self.refreshing = None;
                }
                TicketState::Ready(thumbnail) => {
                    let id = ticket.id();
                    self.show(thumbnail, id);
                    changed = true;
                }
                TicketState::Failed(message) => {
                    self.fail(message, now);
                    changed = true;
                }
            }
        }
        // a refresh arrived while a request was running: the file may have
        // changed after that request looked at it
        if self.stale && matches!(self.state, State::Ready(_)) && self.refreshing.is_none() {
            self.stale = false;
            self.ask_refresh(engine);
        }
        changed
    }

    fn show(
        &mut self,
        thumbnail: Thumbnail,
        request_id: u64,
    ) {
        self.identity = thumbnail.identity;
        self.state = State::Ready(Box::new(ImageView::from_image(
            picture_id(&self.path, request_id),
            thumbnail.image,
        )));
        self.refreshing = None;
    }

    fn fail(
        &mut self,
        message: String,
        now: Instant,
    ) {
        self.state = State::Failed {
            message,
            at: now,
        };
        self.refreshing = None;
    }

    fn ask_refresh(
        &mut self,
        engine: &MediaEngine,
    ) {
        self.refreshing = match self.identity {
            Some(known) => engine.refresh(&self.path, known),
            // the worker never said which version this is: make it again
            None => None,
        };
        if self.refreshing.is_none() {
            self.restart(engine);
        }
    }

    fn restart(
        &mut self,
        engine: &MediaEngine,
    ) {
        match engine.request(&self.path) {
            Some(ticket) => {
                self.state = State::Loading(ticket);
                self.refreshing = None;
            }
            None => self.fail("the preview worker is not available".to_string(), Instant::now()),
        }
    }

    /// The file may have changed: the file watcher, or the user, asked for the
    /// preview of the same file again. Nothing here looks at the file.
    ///
    /// - loading: the answer may be older than the change, so ask again when it comes
    /// - showing a picture: the worker checks the file, and the picture stays
    /// - failed: tried again once `RETRY_FAILED` has passed since the failure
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
                    self.ask_refresh(engine);
                }
            }
            State::Failed { at, .. } => {
                if now.saturating_duration_since(*at) >= RETRY_FAILED {
                    self.stale = false;
                    self.restart(engine);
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
    #[cfg(test)]
    pub(crate) fn is_refreshing(&self) -> bool {
        self.refreshing.is_some()
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Failed { message, .. } => Some(message),
            _ => None,
        }
    }

    /// when the failure was seen
    #[cfg(test)]
    pub(crate) fn failed_at(&self) -> Option<Instant> {
        match &self.state {
            State::Failed { at, .. } => Some(*at),
            _ => None,
        }
    }

    pub fn display(
        &mut self,
        w: &mut W,
        disc: &DisplayContext,
        area: &Area,
    ) -> Result<(), ProgramError> {
        self.poll(&disc.con.media);
        match &mut self.state {
            State::Ready(view) => view.display(w, disc, area),
            State::Loading(_) => draw_message(w, disc, area, "Loading preview...", None),
            State::Failed { message, .. } => draw_message(w, disc, area, "No preview:", Some(message)),
        }
    }

    pub fn display_info(
        &mut self,
        w: &mut W,
        screen: Screen,
        panel_skin: &PanelSkin,
        area: &Area,
    ) -> Result<(), ProgramError> {
        match &mut self.state {
            State::Ready(view) => view.display_info(w, screen, panel_skin, area),
            _ => Ok(()),
        }
    }
}

/// The path under which the graphics renderers remember this picture.
///
/// It is unique to the request, so a later picture of the same file is never
/// taken for this one. It must not end in `.png`: the Kitty renderer reads
/// such a path from disk.
fn picture_id(
    path: &Path,
    request_id: u64,
) -> PathBuf {
    let mut id = OsString::from(path.as_os_str());
    id.push(format!("#media-{request_id}"));
    PathBuf::from(id)
}

fn draw_message(
    w: &mut W,
    disc: &DisplayContext,
    area: &Area,
    title: &str,
    detail: Option<&str>,
) -> Result<(), ProgramError> {
    let styles = &disc.panel_skin.styles;
    let mut y = area.top;
    let end = area.top + area.height;
    w.queue(cursor::MoveTo(area.left, y))?;
    let mut cw = CropWriter::new(w, area.width as usize);
    cw.queue_str(&styles.default, title)?;
    cw.fill(&styles.default, &SPACE_FILLING)?;
    y += 1;
    if let Some(detail) = detail {
        if y < end {
            w.queue(cursor::MoveTo(area.left, y))?;
            let mut cw = CropWriter::new(w, area.width as usize);
            cw.queue_g_string(&styles.status_error, detail.to_string())?;
            cw.fill(&styles.default, &SPACE_FILLING)?;
            y += 1;
        }
    }
    while y < end {
        w.queue(cursor::MoveTo(area.left, y))?;
        let mut cw = CropWriter::new(w, area.width as usize);
        cw.fill(&styles.default, &SPACE_FILLING)?;
        y += 1;
    }
    Ok(())
}
