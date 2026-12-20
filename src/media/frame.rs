//! A picture of a video, from ffmpeg.
//!
//! ffmpeg writes one PNG frame to its standard output, so there is no output
//! file to share, to leave behind or to mistake for the result of an earlier
//! attempt. The picture is accepted only if its bytes decode as a whole
//! picture of a sane size, whatever the exit status: a damaged video can give
//! a good frame and then an error. Decoding happens here, on the worker.
//!
//! Everything which looks at the file runs on the worker, with a time limit:
//! the interface thread never touches it.
//!
//! Unix only for now: Windows is deferred.

use {
    super::{
        CancelToken, MediaError, SourceIdentity, Thumbnail, ThumbnailSource,
        probe::{self, ProbeError},
        process::{self, ProcessError},
    },
    image::{DynamicImage, ImageFormat},
    std::{
        ffi::OsString,
        io,
        path::Path,
        process::Command,
        time::{Duration, Instant},
    },
};

/// The most that is read from ffmpeg's output. A 640 pixel wide PNG is a few
/// hundred kilobytes.
const OUTPUT_CAP: usize = 16 * 1024 * 1024;
/// Pictures larger than this, in either direction, are refused
const MAX_SIDE: u32 = 8192;
/// Pictures with more pixels than this are refused, whatever their sides
const MAX_PIXELS: u64 = 16_000_000;
/// How long looking at the file may take before the storage is called unresponsive
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// Makes the picture of a video with ffmpeg
#[derive(Debug, Clone)]
pub struct FfmpegSource {
    program: OsString,
    seek: Duration,
    width: u32,
    timeout: Duration,
}

impl Default for FfmpegSource {
    fn default() -> Self {
        Self {
            program: OsString::from("ffmpeg"),
            seek: Duration::from_secs(10),
            width: 640,
            timeout: Duration::from_secs(20),
        }
    }
}

impl FfmpegSource {
    /// Use another program than the `ffmpeg` of the path
    #[allow(dead_code)] // tests
    pub fn with_program(
        mut self,
        program: impl Into<OsString>,
    ) -> Self {
        self.program = program.into();
        self
    }
    #[allow(dead_code)] // tests
    pub fn with_seek(
        mut self,
        seek: Duration,
    ) -> Self {
        self.seek = seek;
        self
    }
    #[allow(dead_code)] // tests
    pub fn with_timeout(
        mut self,
        timeout: Duration,
    ) -> Self {
        self.timeout = timeout;
        self
    }

    fn command(
        &self,
        path: &Path,
        at: Duration,
    ) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(["-nostdin", "-v", "error"]);
        // A normal seek: the nearest keyframe, then decode up to the time. Keyframe-only
        // seeking was measured and is not used ([PERFORMANCE](../../docs/afterglow/PERFORMANCE.md)).
        // `file:` keeps a name like `a:b.mp4` or `-x.mkv` from being read as
        // something else
        let mut input = OsString::from("file:");
        input.push(path.as_os_str());
        cmd.arg("-ss")
            .arg(format!("{:.3}", at.as_secs_f64()))
            .arg("-i")
            .arg(input)
            .args(["-an", "-sn", "-dn", "-frames:v", "1", "-vf"])
            // never larger than the source, even width, height follows
            .arg(format!("scale='min({},iw)':-2", self.width))
            .args(["-f", "image2pipe", "-c:v", "png", "-"]);
        cmd
    }

    fn attempt(
        &self,
        path: &Path,
        at: Duration,
        cancel: &CancelToken,
        deadline: Instant,
    ) -> Result<DynamicImage, Attempt> {
        let stop = |message: &str| Attempt::Stop(MediaError::Failed(message.to_string()));
        match process::run(self.command(path, at), cancel, deadline, OUTPUT_CAP) {
            Ok(output) => {
                if output.stdout.is_empty() {
                    // a clean exit without a frame: the time is past the end, or
                    // the stream has nothing there
                    return Err(Attempt::Retry(unreadable(&String::from_utf8_lossy(
                        &output.stderr,
                    ))));
                }
                decode(&output.stdout).map_err(Attempt::Retry)
            }
            Err(ProcessError::Cancelled) => Err(Attempt::Stop(MediaError::Cancelled)),
            Err(ProcessError::TimedOut) => Err(stop("no picture within the time limit")),
            Err(ProcessError::NotFound) => {
                Err(stop("ffmpeg is not installed, so videos have no preview"))
            }
            Err(ProcessError::PermissionDenied) => {
                Err(stop("ffmpeg can't be run: permission denied"))
            }
            Err(ProcessError::Unresponsive) => Err(stop("the storage is not responding")),
            Err(ProcessError::Io(e)) => Err(Attempt::Stop(MediaError::Failed(format!(
                "can't run ffmpeg: {e}"
            )))),
            Err(ProcessError::Failed { stderr, stdout, .. }) => {
                // A damaged video can give a whole frame and then an error:
                // the frame is shown if it decodes.
                if !stdout.is_empty() {
                    if let Ok(image) = decode(&stdout) {
                        return Ok(image);
                    }
                }
                if stderr.contains("Permission denied") {
                    // no other attempt can read what this one couldn't
                    return Err(stop("no permission to read this file"));
                }
                Err(Attempt::Retry(unreadable(&stderr)))
            }
        }
    }
}

/// Why one attempt gave no picture
enum Attempt {
    /// another attempt, from the start of the file, may do
    Retry(String),
    /// no other attempt can help, or nobody wants one
    Stop(MediaError),
}

/// The width and height a PNG says it has, read from its header without
/// decoding anything
fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

/// A whole picture of a sane size, or why not. The size is checked from the
/// header, before any decoding.
fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    let Some((width, height)) = png_dimensions(bytes) else {
        return Err("ffmpeg gave a damaged picture".to_string());
    };
    if width == 0
        || height == 0
        || width > MAX_SIDE
        || height > MAX_SIDE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err("ffmpeg gave a picture of a strange size".to_string());
    }
    image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|_| "ffmpeg gave a damaged picture".to_string())
}

/// `[mov,mp4 @ 0x5567c84de200] moov atom not found` without the tag, whose
/// address means nothing to the person looking at the panel
fn without_tag(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix('[') {
        if let Some((tag, text)) = rest.split_once("] ") {
            if tag.contains(" @ 0x") {
                return text;
            }
        }
    }
    line
}

/// The panel message for a file ffmpeg can't read: the first line of
/// complaint which says something. ffmpeg's last lines only repeat the file
/// name, and some demuxers print a line about packet sizes first.
fn unreadable(stderr: &str) -> String {
    let line = stderr.lines().map(str::trim).map(without_tag).find(|l| {
        !l.is_empty()
            && !l.starts_with("Truncating packet")
            && !l.starts_with("Error opening input file")
    });
    match line {
        Some(line) => {
            let line: String = line.chars().take(120).collect();
            format!("can't read this video: {line}")
        }
        None => "no picture could be read from this file".to_string(),
    }
}

/// What a failed look at the file means for the panel
fn probe_failure(error: ProbeError) -> MediaError {
    match error {
        ProbeError::Cancelled => MediaError::Cancelled,
        ProbeError::TimedOut | ProbeError::Unresponsive => {
            MediaError::Failed("the storage is not responding".to_string())
        }
        ProbeError::Io(e) => MediaError::Failed(match e.kind() {
            io::ErrorKind::NotFound => "the file is not there any more".to_string(),
            io::ErrorKind::PermissionDenied => "no permission to read this file".to_string(),
            _ => format!("can't read this file: {e}"),
        }),
    }
}

impl ThumbnailSource for FfmpegSource {
    fn generate(
        &self,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        // one deadline for all attempts
        let deadline = Instant::now() + self.timeout;
        let mut starts = vec![self.seek];
        if !self.seek.is_zero() {
            // a clip shorter than the asked time has no frame there
            starts.push(Duration::ZERO);
        }
        let mut last = "no picture could be read from this file".to_string();
        // A file replaced while it is read gives a picture of neither version:
        // read it again, once.
        for _ in 0..2 {
            let before = probe::identity(path, cancel, PROBE_TIMEOUT).map_err(probe_failure)?;
            let mut picture = None;
            for &at in &starts {
                match self.attempt(path, at, cancel, deadline) {
                    Ok(image) => {
                        picture = Some(image);
                        break;
                    }
                    Err(Attempt::Stop(e)) => return Err(e),
                    Err(Attempt::Retry(message)) => last = message,
                }
            }
            let Some(image) = picture else {
                break;
            };
            match probe::identity(path, cancel, PROBE_TIMEOUT) {
                Ok(after) if after != before => {
                    last = "the file changed while it was read".to_string();
                }
                Err(ProbeError::Cancelled) => return Err(MediaError::Cancelled),
                // unchanged, or the storage went quiet after the picture was made
                _ => {
                    return Ok(Thumbnail {
                        image,
                        identity: Some(before),
                    });
                }
            }
        }
        Err(MediaError::Failed(last))
    }

    fn unchanged(
        &self,
        path: &Path,
        cancel: &CancelToken,
        known: &SourceIdentity,
    ) -> bool {
        matches!(probe::identity(path, cancel, PROBE_TIMEOUT), Ok(now) if now == *known)
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        std::{fs, io::Write, os::unix::fs::PermissionsExt, path::PathBuf, thread},
    };

    const FAR: Duration = Duration::from_secs(60);

    /// a file which exists, for tests where ffmpeg is a stand-in
    fn dummy(dir: &Path) -> PathBuf {
        let path = dir.join("a.mp4");
        fs::write(&path, b"not really a video").unwrap();
        path
    }

    /// Tests with a real ffmpeg run where ffmpeg is installed. Set
    /// AFTERGLOW_REQUIRE_FFMPEG to make its absence a failure.
    fn have_ffmpeg() -> bool {
        let found = Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !found {
            assert!(
                std::env::var_os("AFTERGLOW_REQUIRE_FFMPEG").is_none(),
                "ffmpeg is required and missing"
            );
            eprintln!("ffmpeg not found: test not run");
        }
        found
    }

    fn make_video(
        dir: &Path,
        name: &str,
        seconds: &str,
        codec: &[&str],
    ) -> PathBuf {
        let path = dir.join(name);
        let status = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size=320x180:rate=10:duration={seconds}"))
            .args(codec)
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "can't make {name}");
        path
    }

    /// An executable script standing in for ffmpeg
    fn fake_ffmpeg(
        dir: &Path,
        body: &str,
    ) -> PathBuf {
        let path = dir.join("fake-ffmpeg");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// A script written a moment ago can't be run while another test thread
    /// still holds the file open in a child it is starting (ETXTBSY). Retry.
    fn generate(
        source: &FfmpegSource,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        for _ in 0..50 {
            match source.generate(path, cancel) {
                Err(MediaError::Failed(m)) if m.contains("Text file busy") => {
                    thread::sleep(Duration::from_millis(20));
                }
                other => return other,
            }
        }
        source.generate(path, cancel)
    }

    fn failure(result: Result<Thumbnail, MediaError>) -> String {
        match result {
            Err(MediaError::Failed(message)) => message,
            Err(MediaError::Cancelled) => panic!("cancelled"),
            Ok(_) => panic!("a picture"),
        }
    }

    #[test]
    fn the_four_formats_each_give_a_picture() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let source = FfmpegSource::default().with_seek(Duration::from_secs(1));
        for (name, codec) in [
            ("a.mp4", vec!["-c:v", "libx264", "-pix_fmt", "yuv420p"]),
            ("a.mkv", vec!["-c:v", "libx264", "-pix_fmt", "yuv420p"]),
            ("a.avi", vec!["-c:v", "mpeg4"]),
            (
                "a.webm",
                vec![
                    "-c:v",
                    "libvpx-vp9",
                    "-deadline",
                    "realtime",
                    "-cpu-used",
                    "8",
                ],
            ),
        ] {
            let video = make_video(dir.path(), name, "3", &codec);
            let image = source.generate(&video, &CancelToken::new()).unwrap().image;
            assert_eq!((image.width(), image.height()), (320, 180), "{name}");
        }
    }

    #[test]
    fn a_picture_is_never_wider_than_asked_and_never_upscaled() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let video = make_video(
            dir.path(),
            "wide.mp4",
            "2",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        let mut source = FfmpegSource::default().with_seek(Duration::ZERO);
        source.width = 160;
        let image = source.generate(&video, &CancelToken::new()).unwrap().image;
        assert_eq!((image.width(), image.height()), (160, 90));
    }

    #[test]
    fn a_clip_shorter_than_the_seek_time_gives_its_first_frame() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let video = make_video(
            dir.path(),
            "short.mp4",
            "0.4",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        // ten seconds into a 0.4 second clip
        let image = FfmpegSource::default()
            .generate(&video, &CancelToken::new())
            .unwrap()
            .image;
        assert_eq!(image.width(), 320);
    }

    #[test]
    fn names_with_spaces_colons_and_dashes_work() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        for name in ["with space.mp4", "a:b.mp4", "-dash.mp4"] {
            let video = make_video(
                dir.path(),
                name,
                "1",
                &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
            );
            // the dash name is handed over as it is, not as an option
            let absolute = fs::canonicalize(&video).unwrap();
            let image = FfmpegSource::default()
                .generate(&absolute, &CancelToken::new())
                .unwrap()
                .image;
            assert_eq!(image.width(), 320, "{name}");
        }
    }

    #[test]
    fn empty_damaged_and_truncated_files_give_a_message_and_not_a_picture() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty.mp4");
        fs::write(&empty, b"").unwrap();
        let junk = dir.path().join("junk.mkv");
        fs::write(&junk, b"this is not a video at all").unwrap();
        let good = make_video(
            dir.path(),
            "good.mp4",
            "3",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        let bytes = fs::read(&good).unwrap();
        let cut = dir.path().join("cut.mp4");
        fs::write(&cut, &bytes[..bytes.len() / 20]).unwrap(); // the index is at the end: none
        for path in [&empty, &junk, &cut] {
            let message = failure(FfmpegSource::default().generate(path, &CancelToken::new()));
            assert!(!message.is_empty(), "{path:?}");
        }
        assert!(
            failure(FfmpegSource::default().generate(&junk, &CancelToken::new()))
                .starts_with("can't read this video")
        );
    }

    #[test]
    fn the_message_for_an_unreadable_video_is_the_line_which_says_something() {
        let moov = "[mov,mp4,m4a,3gp,3g2,mj2 @ 0x557eac5b31c0] moov atom not found\n\
            [in#0 @ 0x557eac5b2f00] Error opening input: Invalid data found when processing input\n\
            Error opening input file file:a.mp4.\n";
        assert_eq!(
            unreadable(moov),
            "can't read this video: moov atom not found"
        );
        let junk = "Truncating packet of size 10611 to 23\n\
            [matroska,webm @ 0x56014b85d1c0] EBML header parsing failed\n\
            Error opening input file file:b.mkv.\n";
        assert_eq!(
            unreadable(junk),
            "can't read this video: EBML header parsing failed"
        );
        // nothing which says something
        assert_eq!(
            unreadable("Error opening input file file:c.mp4.\n"),
            "no picture could be read from this file"
        );
        assert_eq!(unreadable(""), "no picture could be read from this file");
        // a line which only looks like a tag is left alone
        assert_eq!(
            unreadable("[not a tag] hello"),
            "can't read this video: [not a tag] hello"
        );
        // and a long line is cut
        assert!(unreadable(&"x".repeat(500)).len() < 160);
    }

    #[test]
    fn a_missing_ffmpeg_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let source = FfmpegSource::default().with_program("/nonexistent/ffmpeg");
        let message = failure(source.generate(&dummy(dir.path()), &CancelToken::new()));
        assert_eq!(
            message,
            "ffmpeg is not installed, so videos have no preview"
        );
    }

    #[test]
    fn a_clean_exit_with_no_bytes_is_not_a_picture() {
        let dir = tempfile::tempdir().unwrap();
        let fake = fake_ffmpeg(dir.path(), "exit 0");
        let source = FfmpegSource::default().with_program(fake);
        let message = failure(generate(&source, &dummy(dir.path()), &CancelToken::new()));
        assert_eq!(message, "no picture could be read from this file");
    }

    #[test]
    fn bytes_which_are_not_a_whole_picture_are_refused() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // a real PNG, cut in half
        let video = make_video(
            dir.path(),
            "v.mp4",
            "1",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        let png = dir.path().join("frame.png");
        assert!(
            Command::new("ffmpeg")
                .args(["-y", "-v", "error", "-i"])
                .arg(&video)
                .args(["-frames:v", "1"])
                .arg(&png)
                .status()
                .unwrap()
                .success()
        );
        let len = fs::metadata(&png).unwrap().len();
        let fake = fake_ffmpeg(
            dir.path(),
            &format!("head -c {} {}", len / 2, png.display()),
        );
        let source = FfmpegSource::default().with_program(fake);
        let message = failure(generate(&source, &dummy(dir.path()), &CancelToken::new()));
        assert_eq!(message, "ffmpeg gave a damaged picture");
    }

    /// a real PNG of the video's first frame
    fn frame_png(dir: &Path) -> PathBuf {
        let video = make_video(
            dir,
            "v.mp4",
            "1",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        let png = dir.join("frame.png");
        assert!(
            Command::new("ffmpeg")
                .args(["-y", "-v", "error", "-i"])
                .arg(&video)
                .args(["-frames:v", "1"])
                .arg(&png)
                .status()
                .unwrap()
                .success()
        );
        png
    }

    #[test]
    fn a_whole_frame_from_a_damaged_video_is_shown_even_when_ffmpeg_ends_with_an_error() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let png = frame_png(dir.path());
        let fake = fake_ffmpeg(
            dir.path(),
            &format!(
                "cat {}; echo 'moov atom not found' >&2; exit 1",
                png.display()
            ),
        );
        let source = FfmpegSource::default().with_program(fake);
        let thumbnail = generate(&source, &dummy(dir.path()), &CancelToken::new()).unwrap();
        assert_eq!(thumbnail.image.width(), 320);
    }

    #[test]
    fn half_a_frame_with_an_error_gives_the_error_and_no_picture() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let png = frame_png(dir.path());
        let len = fs::metadata(&png).unwrap().len();
        let fake = fake_ffmpeg(
            dir.path(),
            &format!(
                "head -c {} {}; echo 'moov atom not found' >&2; exit 1",
                len / 2,
                png.display()
            ),
        );
        let source = FfmpegSource::default().with_program(fake);
        let message = failure(generate(&source, &dummy(dir.path()), &CancelToken::new()));
        assert_eq!(message, "can't read this video: moov atom not found");
    }

    #[test]
    fn a_program_which_cannot_be_run_says_so_and_not_that_it_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ffmpeg");
        fs::write(&file, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        let source = FfmpegSource::default().with_program(file);
        let message = failure(source.generate(&dummy(dir.path()), &CancelToken::new()));
        assert_eq!(message, "ffmpeg can't be run: permission denied");
    }

    #[test]
    fn a_video_which_cannot_be_read_says_so_after_one_attempt() {
        if !have_ffmpeg() || unsafe { libc::geteuid() } == 0 {
            return; // root reads everything
        }
        let dir = tempfile::tempdir().unwrap();
        let video = make_video(
            dir.path(),
            "locked.mp4",
            "1",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        fs::set_permissions(&video, fs::Permissions::from_mode(0o000)).unwrap();
        let log = dir.path().join("log");
        // counts the runs, then does what ffmpeg does
        let fake = fake_ffmpeg(
            dir.path(),
            &format!("echo run >> {}; exec ffmpeg \"$@\"", log.display()),
        );
        let source = FfmpegSource::default().with_program(fake);
        let message = failure(generate(&source, &video, &CancelToken::new()));
        assert_eq!(message, "no permission to read this file");
        assert_eq!(
            fs::read_to_string(&log).unwrap().lines().count(),
            1,
            "no second attempt"
        );
    }

    #[test]
    fn a_file_which_is_not_there_says_so() {
        let message = failure(
            FfmpegSource::default().generate(Path::new("/nonexistent/a.mp4"), &CancelToken::new()),
        );
        assert_eq!(message, "the file is not there any more");
    }

    /// a PNG header which claims a size, with nothing behind it
    fn png_claiming(
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 2, 0, 0, 0]);
        bytes
    }

    #[test]
    fn the_size_is_read_from_the_header_before_anything_is_decoded() {
        let started = Instant::now();
        // 60,000 by 60,000 pixels: decoding it would need gigabytes
        assert_eq!(
            decode(&png_claiming(60_000, 60_000)).unwrap_err(),
            "ffmpeg gave a picture of a strange size"
        );
        // within each side's limit, but too many pixels together
        assert_eq!(
            decode(&png_claiming(8000, 8000)).unwrap_err(),
            "ffmpeg gave a picture of a strange size"
        );
        assert_eq!(
            decode(&png_claiming(0, 10)).unwrap_err(),
            "ffmpeg gave a picture of a strange size"
        );
        assert!(started.elapsed() < Duration::from_millis(200));
        // a size which is fine passes the check, and then fails as a damaged picture
        assert_eq!(
            decode(&png_claiming(640, 360)).unwrap_err(),
            "ffmpeg gave a damaged picture"
        );
        assert_eq!(png_dimensions(&png_claiming(640, 360)), Some((640, 360)));
        assert_eq!(png_dimensions(b"not a png at all, not at all"), None);
    }

    #[test]
    fn a_picture_comes_with_the_version_of_the_file_it_shows() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let video = make_video(
            dir.path(),
            "v.mp4",
            "2",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        let source = FfmpegSource::default();
        let cancel = CancelToken::new();
        let thumbnail = source.generate(&video, &cancel).unwrap();
        let known = thumbnail.identity.expect("the worker looked at the file");
        assert!(source.unchanged(&video, &cancel, &known));
        fs::OpenOptions::new()
            .append(true)
            .open(&video)
            .unwrap()
            .write_all(b"x")
            .unwrap();
        assert!(
            !source.unchanged(&video, &cancel, &known),
            "a changed file is not the same file"
        );
        assert!(!source.unchanged(&dir.path().join("gone.mp4"), &cancel, &known));
    }

    #[test]
    fn the_second_attempt_starts_from_the_beginning_inside_the_same_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        // fails whatever it is asked, and records the seek time it was given
        let fake = fake_ffmpeg(
            dir.path(),
            &format!("echo \"$5\" >> {}; exit 0", log.display()),
        );
        let source = FfmpegSource::default().with_program(fake);
        let _ = generate(&source, &dummy(dir.path()), &CancelToken::new());
        let seeks = fs::read_to_string(&log).unwrap();
        assert_eq!(seeks.lines().collect::<Vec<_>>(), ["10.000", "0.000"]);
    }

    #[test]
    fn a_timeout_covers_both_attempts_together() {
        let dir = tempfile::tempdir().unwrap();
        let fake = fake_ffmpeg(dir.path(), "sleep 60");
        let source = FfmpegSource::default()
            .with_program(fake)
            .with_timeout(Duration::from_millis(400));
        let started = Instant::now();
        let message = failure(generate(&source, &dummy(dir.path()), &CancelToken::new()));
        assert_eq!(message, "no picture within the time limit");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn cancelling_stops_ffmpeg_at_once_and_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let fake = fake_ffmpeg(dir.path(), "sleep 60");
        let source = FfmpegSource::default().with_program(fake).with_timeout(FAR);
        let cancel = CancelToken::new();
        let runner = {
            let cancel = cancel.clone();
            thread::spawn(move || generate(&source, &dummy(dir.path()), &cancel))
        };
        thread::sleep(Duration::from_millis(100));
        let started = Instant::now();
        cancel.cancel();
        assert!(matches!(runner.join().unwrap(), Err(MediaError::Cancelled)));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_file_replaced_while_it_is_read_is_read_again() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let video = make_video(
            dir.path(),
            "v.mp4",
            "1",
            &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
        );
        let png = dir.path().join("frame.png");
        assert!(
            Command::new("ffmpeg")
                .args(["-y", "-v", "error", "-i"])
                .arg(&video)
                .args(["-frames:v", "1"])
                .arg(&png)
                .status()
                .unwrap()
                .success()
        );
        let runs = dir.path().join("runs");
        // the first run appends to the video while it "reads" it, the second doesn't
        let body = format!(
            "echo run >> {runs}\nif [ $(wc -l < {runs}) -eq 1 ]; then for a; do case $a in file:*) echo more >> \"${{a#file:}}\";; esac; done; fi\ncat {png}",
            runs = runs.display(),
            png = png.display()
        );
        let fake = fake_ffmpeg(dir.path(), &body);
        let source = FfmpegSource::default().with_program(fake);
        let image = generate(&source, &video, &CancelToken::new())
            .unwrap()
            .image;
        assert_eq!(image.width(), 320);
        assert_eq!(fs::read_to_string(&runs).unwrap().lines().count(), 2);
    }

    #[test]
    fn a_file_which_keeps_changing_gives_a_message_after_two_reads() {
        if !have_ffmpeg() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("v.mp4");
        fs::write(&video, b"x").unwrap();
        let png = dir.path().join("frame.png");
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-y",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=64x64:rate=1:duration=1",
                    "-frames:v",
                    "1"
                ])
                .arg(&png)
                .status()
                .unwrap()
                .success()
        );
        let body = format!(
            "for a; do case $a in file:*) echo more >> \"${{a#file:}}\";; esac; done\ncat {}",
            png.display()
        );
        let fake = fake_ffmpeg(dir.path(), &body);
        let source = FfmpegSource::default().with_program(fake);
        let message = failure(generate(&source, &video, &CancelToken::new()));
        assert_eq!(message, "the file changed while it was read");
    }

    #[test]
    fn the_message_for_a_damaged_file_is_short() {
        let long = "x".repeat(500);
        let message = unreadable(&format!("\n  {long}\nsecond line"));
        assert!(message.len() < 160, "{}", message.len());
        assert_eq!(
            unreadable("  \n"),
            "no picture could be read from this file"
        );
    }
}
