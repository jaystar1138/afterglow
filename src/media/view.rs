//! Broot-specific rendering and terminal image identifiers.
use {
    crate::{
        app::DisplayContext,
        display::{Screen, W},
        image::ImageView,
        program_error::ProgramError,
        skin::PanelSkin,
    },
    afterglow_core::PreviewSession,
    afterglow_media::MediaEngine,
    crokey::crossterm::{QueueableCommand, cursor},
    std::{
        ffi::OsString,
        path::{Path, PathBuf},
        time::Instant,
    },
    termimad::{Area, CropWriter, SPACE_FILLING},
};

pub struct MediaView {
    session: PreviewSession<Box<ImageView>>,
}

impl MediaView {
    pub fn new(
        path: &Path,
        engine: &MediaEngine,
    ) -> Option<Self> {
        PreviewSession::select(path, engine).map(|session| Self { session })
    }

    pub fn refresh(
        &mut self,
        engine: &MediaEngine,
        now: Instant,
    ) {
        self.session.refresh(engine, now);
    }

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
        self.session.poll(engine, now, |path, id, frame| {
            Box::new(ImageView::from_image(picture_id(path, id), frame.image))
        })
    }

    pub fn is_loading(&self) -> bool {
        self.session.is_loading()
    }

    pub fn is_ready(&self) -> bool {
        self.session.is_ready()
    }

    pub fn failure(&self) -> Option<&str> {
        self.session.failure()
    }

    #[cfg(test)]
    pub(crate) fn is_refreshing(&self) -> bool {
        self.session.is_refreshing()
    }

    #[cfg(test)]
    pub(crate) fn failed_at(&self) -> Option<Instant> {
        self.session.failed_at()
    }

    pub fn display(
        &mut self,
        w: &mut W,
        disc: &DisplayContext,
        area: &Area,
    ) -> Result<(), ProgramError> {
        self.poll(&disc.con.media);
        if let Some(view) = self.session.frame_mut() {
            view.display(w, disc, area)
        } else if let Some(message) = self.session.failure() {
            draw_message(w, disc, area, "No preview:", Some(message))
        } else {
            draw_message(w, disc, area, "Loading preview...", None)
        }
    }

    pub fn display_info(
        &mut self,
        w: &mut W,
        screen: Screen,
        panel_skin: &PanelSkin,
        area: &Area,
    ) -> Result<(), ProgramError> {
        match self.session.frame_mut() {
            Some(view) => view.display_info(w, screen, panel_skin, area),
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
