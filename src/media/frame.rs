//! A picture of a video, from ffmpeg.
//!
//! ffmpeg writes one PNG frame to its standard output, so there is no output
//! file to share, to leave behind or to mistake for the result of an earlier
//! attempt. The picture is accepted only if ffmpeg ended cleanly and the bytes
//! decode as a picture of a sane size. Decoding happens here, on the worker.
//!
//! Unix only for now: Windows is deferred.

use {
    super::{
        CancelToken, MediaError, ThumbnailSource, identity_of,
        process::{self, ProcessError},
    },
    image::{DynamicImage, ImageFormat},
    std::{
        ffi::OsString,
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
    #[allow(dead_code)] // tests and the seek comparison
    pub fn with_program(
        mut self,
        program: impl Into<OsString>,
    ) -> Self {
        self.program = program.into();
        self
    }
    #[allow(dead_code)] // tests and the seek comparison
    pub fn with_seek(
        mut self,
        seek: Duration,
    ) -> Self {
        self.seek = seek;
        self
    }
    #[allow(dead_code)] // tests and the seek comparison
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
        let output = match process::run(self.command(path, at), cancel, deadline, OUTPUT_CAP) {
            Ok(output) => output,
            Err(ProcessError::Cancelled) => return Err(Attempt::Stop(MediaError::Cancelled)),
            Err(ProcessError::TimedOut) => {
                return Err(Attempt::Stop(MediaError::Failed(
                    "no picture within the time limit".to_string(),
                )));
            }
            Err(ProcessError::NotFound) => {
                return Err(Attempt::Stop(MediaError::Failed(
                    "ffmpeg is not installed, so videos have no preview".to_string(),
                )));
            }
            Err(ProcessError::Io(e)) => {
                return Err(Attempt::Stop(MediaError::Failed(format!(
                    "can't run ffmpeg: {e}"
                ))));
            }
            Err(ProcessError::Failed { stderr, .. }) => {
                return Err(Attempt::Retry(unreadable(&stderr)));
            }
        };
        if output.stdout.is_empty() {
            // a clean exit without a frame: the time is past the end, or the
            // stream has nothing there
            return Err(Attempt::Retry(unreadable(&String::from_utf8_lossy(
                &output.stderr,
            ))));
        }
        let image = image::load_from_memory_with_format(&output.stdout, ImageFormat::Png)
            .map_err(|_| Attempt::Retry("ffmpeg gave a damaged picture".to_string()))?;
        if image.width() == 0
            || image.height() == 0
            || image.width() > MAX_SIDE
            || image.height() > MAX_SIDE
        {
            return Err(Attempt::Retry(
                "ffmpeg gave a picture of a strange size".to_string(),
            ));
        }
        Ok(image)
    }
}

/// Why one attempt gave no picture
enum Attempt {
    /// another attempt, from the start of the file, may do
    Retry(String),
    /// no other attempt can help, or nobody wants one
    Stop(MediaError),
}

/// The panel message for a file ffmpeg can't read: its first line of complaint
fn unreadable(stderr: &str) -> String {
    let first = stderr.lines().map(str::trim).find(|l| !l.is_empty());
    match first {
        Some(line) => {
            let line: String = line.chars().take(120).collect();
            format!("can't read this video: {line}")
        }
        None => "no picture could be read from this file".to_string(),
    }
}

impl ThumbnailSource for FfmpegSource {
    fn generate(
        &self,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<DynamicImage, MediaError> {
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
            let before = identity_of(path);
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
            match picture {
                Some(image) if identity_of(path) == before => return Ok(image),
                Some(_) => last = "the file changed while it was read".to_string(),
                None => break,
            }
        }
        Err(MediaError::Failed(last))
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, thread},
    };

    const FAR: Duration = Duration::from_secs(60);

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
    ) -> Result<DynamicImage, MediaError> {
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

    fn failure(result: Result<DynamicImage, MediaError>) -> String {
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
            let image = source.generate(&video, &CancelToken::new()).unwrap();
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
        let image = source.generate(&video, &CancelToken::new()).unwrap();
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
            .unwrap();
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
                .unwrap();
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
    fn a_missing_ffmpeg_says_so() {
        let source = FfmpegSource::default().with_program("/nonexistent/ffmpeg");
        let message = failure(source.generate(Path::new("/media/a.mp4"), &CancelToken::new()));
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
        let message = failure(generate(
            &source,
            Path::new("/media/a.mp4"),
            &CancelToken::new(),
        ));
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
        let message = failure(generate(
            &source,
            Path::new("/media/a.mp4"),
            &CancelToken::new(),
        ));
        assert_eq!(message, "ffmpeg gave a damaged picture");
    }

    #[test]
    fn a_picture_with_a_failing_exit_status_is_refused() {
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
        let fake = fake_ffmpeg(
            dir.path(),
            &format!(
                "cat {}; echo 'moov atom not found' >&2; exit 1",
                png.display()
            ),
        );
        let source = FfmpegSource::default().with_program(fake);
        let message = failure(generate(
            &source,
            Path::new("/media/a.mp4"),
            &CancelToken::new(),
        ));
        assert_eq!(message, "can't read this video: moov atom not found");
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
        let _ = generate(&source, Path::new("/media/a.mp4"), &CancelToken::new());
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
        let message = failure(generate(
            &source,
            Path::new("/media/a.mp4"),
            &CancelToken::new(),
        ));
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
            thread::spawn(move || generate(&source, Path::new("/media/a.mp4"), &cancel))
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
        let image = generate(&source, &video, &CancelToken::new()).unwrap();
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
