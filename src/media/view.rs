//! What the preview panel shows for a media file: a loading line, an error
//! line, or the picture, drawn by Broot's own `ImageView`.
//!
//! The view owns the ticket of its request. When the view is replaced or
//! dropped, the request is cancelled and its result can't reach anyone else.

use {
    super::{
        MediaEngine,
        MediaTicket,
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
    },
    termimad::{
        Area,
        CropWriter,
        SPACE_FILLING,
    },
};

enum State {
    Loading(MediaTicket),
    Ready(Box<ImageView>),
    Failed(String),
}

pub struct MediaView {
    path: PathBuf,
    state: State,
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
        })
    }

    /// Collect the result if it has arrived. Returns whether the view changed.
    /// Never blocks.
    pub fn poll(&mut self) -> bool {
        let State::Loading(ticket) = &self.state else {
            return false;
        };
        let next = match ticket.poll() {
            TicketState::Pending => return false,
            TicketState::Ready(image) => {
                State::Ready(Box::new(ImageView::from_image(
                    picture_id(&self.path, ticket.id()),
                    image,
                )))
            }
            TicketState::Failed(message) => State::Failed(message),
        };
        self.state = next; // drops the ticket
        true
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.state, State::Loading(_))
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready(_))
    }

    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Failed(message) => Some(message),
            _ => None,
        }
    }

    pub fn display(
        &mut self,
        w: &mut W,
        disc: &DisplayContext,
        area: &Area,
    ) -> Result<(), ProgramError> {
        self.poll();
        match &mut self.state {
            State::Ready(view) => view.display(w, disc, area),
            State::Loading(_) => draw_message(w, disc, area, "Loading preview...", None),
            State::Failed(message) => draw_message(w, disc, area, "No preview:", Some(message)),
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

/// A short text filling the whole area, like the preview's error display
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
