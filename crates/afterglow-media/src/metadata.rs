//! Selected-file metadata adapted from FVM, copyright (c) 2026 jaystar1138.
//! Distributed under the MIT license in ../LICENSE-FVM.

use crate::{
    CancelToken, MediaError,
    process::{self, ProcessError},
};
use std::{
    ffi::{OsStr, OsString},
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(15);
const OUTPUT_LIMIT: usize = 8192;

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

fn rate(value: &str) -> Option<f64> {
    let (num, den) = value.split_once('/')?;
    let n = num.parse::<u64>().ok()?;
    let d = den.parse::<u64>().ok()?;
    if n == 0 || d == 0 {
        return None;
    }
    Some(n as f64 / d as f64)
}

fn parse(text: &str) -> Result<VideoMetadata, MediaError> {
    let mut info = VideoMetadata::default();
    for (key, val) in text.lines().filter_map(|line| line.split_once('=')) {
        match key {
            "width" => info.width = val.parse().ok().filter(|v| *v > 0),
            "height" => info.height = val.parse().ok().filter(|v| *v > 0),
            "codec_name"
                if !matches!(val, "" | "N/A" | "unknown") && !val.chars().any(char::is_control) =>
            {
                info.codec = Some(val.to_owned())
            }
            "avg_frame_rate" => info.fps = rate(val),
            "duration" => {
                info.duration_seconds = val
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)
            }
            "size" => info.size_bytes = val.parse().ok(),
            _ => {}
        }
    }
    if info == VideoMetadata::default() {
        return Err(MediaError::Failed("no usable media information".into()));
    }
    Ok(info)
}

/// Read one selected file on a background thread. This blocks the caller.
/// The caller owns cancellation. Thumbnail delivery is independent of this call.
pub fn read_metadata(
    path: &Path,
    cancel: &CancelToken,
) -> Result<VideoMetadata, MediaError> {
    run_probe(
        OsStr::new("ffprobe"),
        path,
        cancel,
        Instant::now() + TIMEOUT,
    )
}

fn run_probe(
    program: &OsStr,
    path: &Path,
    cancel: &CancelToken,
    deadline: Instant,
) -> Result<VideoMetadata, MediaError> {
    let mut input = OsString::from("file:");
    input.push(path);
    let mut cmd = Command::new(program);
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height,codec_name,avg_frame_rate:format=duration,size",
        "-of",
        "default=nw=1",
        "-i",
    ])
    .arg(input);
    let output =
        process::run(cmd, cancel, deadline, OUTPUT_LIMIT + 1).map_err(|err| match err {
            ProcessError::Cancelled => MediaError::Cancelled,
            ProcessError::NotFound => MediaError::Failed("ffprobe is not installed".into()),
            ProcessError::Failed { .. } => {
                MediaError::Failed("ffprobe could not read this file".into())
            }
            other => MediaError::Failed(format!("ffprobe: {other}")),
        })?;
    if cancel.is_cancelled() {
        return Err(MediaError::Cancelled);
    }
    if output.stdout.len() > OUTPUT_LIMIT {
        return Err(MediaError::Failed("ffprobe returned too much data".into()));
    }
    parse(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_fields_and_fractional_rates() {
        let info = parse("width=0\nheight=N/A\ncodec_name=h264\navg_frame_rate=30000/1001\nduration=NaN\nsize=4294967297\n").unwrap();
        assert_eq!(
            info,
            VideoMetadata {
                codec: Some("h264".into()),
                fps: Some(30000.0 / 1001.0),
                size_bytes: Some(4294967297),
                ..Default::default()
            }
        );
    }

    #[test]
    fn no_invented_values() {
        for val in ["0/0", "0/1", "1/0", "N/A", "-1/2", "inf/1"] {
            assert_eq!(rate(val), None);
        }
        assert!(parse("duration=-1\ncodec_name=N/A\nunknown=22\n").is_err());
        assert!(parse("duration=inf\ncodec_name=bad\x1b[2J").is_err());
        assert_eq!(parse("duration=0.4").unwrap().duration_seconds, Some(0.4));
    }

    #[test]
    fn cancellation_deadline_and_missing_tool_are_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("absent");
        let call = |cancel: &CancelToken, when| {
            run_probe(program.as_os_str(), Path::new("a.mp4"), cancel, when)
        };
        let token = CancelToken::new();
        let later = Instant::now() + TIMEOUT;
        assert_eq!(
            call(&token, later),
            Err(MediaError::Failed("ffprobe is not installed".into()))
        );
        assert_eq!(
            call(&token, Instant::now()),
            Err(MediaError::Failed("ffprobe: took too long".into()))
        );
        token.cancel();
        assert_eq!(call(&token, later), Err(MediaError::Cancelled));
    }

    #[test]
    #[ignore = "requires ffmpeg, libx264 and ffprobe"]
    fn real_silent_clip_with_non_utf8_filename() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(OsStr::from_bytes(b"-a:b \xff.mp4"));
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=blue:size=160x90:rate=25:duration=0.4",
                    "-c:v",
                    "libx264"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let info = read_metadata(&path, &CancelToken::new()).unwrap();
        assert_eq!(info.width, Some(160));
        assert_eq!(info.height, Some(90));
        assert_eq!(info.codec.as_deref(), Some("h264"));
        assert_eq!(info.fps, Some(25.0));
        assert_eq!(info.size_bytes, Some(path.metadata().unwrap().len()));
        assert!((info.duration_seconds.unwrap() - 0.4).abs() < 0.01);
        std::fs::write(&path, b"broken").unwrap();
        assert!(read_metadata(&path, &CancelToken::new()).is_err());
    }
}
