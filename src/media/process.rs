//! Running an external program (ffmpeg) for a preview, on the worker thread.
//!
//! The contract:
//! - the child leads its own process group, so one signal reaches it and
//!   anything it started;
//! - it stops on cancellation, on the deadline, and when the runner is
//!   unwound, and it is always reaped;
//! - stdin is closed, and both output pipes are drained, so a chatty child
//!   can never block on a full pipe. What is kept is capped.
//!
//! Linux and other Unix systems only: Windows is deferred.

use {
    super::CancelToken,
    std::{
        fmt,
        io::{self, Read},
        os::unix::process::CommandExt,
        process::{Child, Command, Stdio},
        sync::mpsc::{self, Receiver},
        thread,
        time::{Duration, Instant},
    },
};

/// How often the runner looks at the child when nothing else wakes it.
/// Cancellation wakes it at once.
const POLL: Duration = Duration::from_millis(10);
/// How long to wait for a killed child to be reaped before handing it to a
/// background thread. A child in uninterruptible I/O can outlast this.
const REAP_LIMIT: Duration = Duration::from_secs(2);
/// How long to wait for the output readers once the child has ended
const DRAIN_LIMIT: Duration = Duration::from_secs(1);
/// What is kept of the child's error output
pub const STDERR_CAP: usize = 4096;

/// What a finished child printed
#[derive(Debug)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug)]
pub enum ProcessError {
    /// the token was cancelled: nobody wants a result
    Cancelled,
    /// the deadline passed
    TimedOut,
    /// the program doesn't exist, or isn't executable
    NotFound,
    /// it ran and failed. `code` is None when a signal ended it
    Failed {
        code: Option<i32>,
        stderr: String,
    },
    Io(String),
}

impl fmt::Display for ProcessError {
    fn fmt(
        &self,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        match self {
            Self::Cancelled => write!(f, "cancelled"),
            Self::TimedOut => write!(f, "took too long"),
            Self::NotFound => write!(f, "program not found"),
            Self::Failed { code, stderr } => {
                match code {
                    Some(code) => write!(f, "exited with status {code}")?,
                    None => write!(f, "ended by a signal")?,
                }
                let stderr = stderr.trim();
                if !stderr.is_empty() {
                    write!(f, ": {stderr}")?;
                }
                Ok(())
            }
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

/// Run `cmd` to its end, to `cancel`, or to `deadline`, whichever comes first.
///
/// `stdout_cap` is the most that is kept of standard output. More is read and
/// dropped, so the child never waits for room.
///
/// Check `cancel` before launching, so a superseded job never starts a process.
pub fn run(
    mut cmd: Command,
    cancel: &CancelToken,
    deadline: Instant,
    stdout_cap: usize,
) -> Result<Output, ProcessError> {
    if cancel.is_cancelled() {
        return Err(ProcessError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(ProcessError::TimedOut);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => ProcessError::NotFound,
        _ => ProcessError::Io(e.to_string()),
    })?;
    // the readers are started before anything can fail, so the pipes never fill
    let stdout = child.stdout.take().map(|p| drain(p, stdout_cap));
    let stderr = child.stderr.take().map(|p| drain(p, STDERR_CAP));
    let mut owned = Owned::new(child);
    let status = loop {
        match owned.child().try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(ProcessError::Io(e.to_string())), // `owned` kills and reaps
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(ProcessError::TimedOut);
        }
        if cancel.wait_timeout(POLL.min(deadline - now)) {
            return Err(ProcessError::Cancelled);
        }
    };
    owned.finished(); // reaped by try_wait: nothing left to kill
    let stdout = collect(stdout);
    let stderr = collect(stderr);
    if status.success() {
        Ok(Output { stdout, stderr })
    } else {
        Err(ProcessError::Failed {
            code: status.code(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }
}

/// Reads a pipe to its end, keeping only the first `cap` bytes
fn drain(
    mut pipe: impl Read + Send + 'static,
    cap: usize,
) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match pipe.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let room = cap.saturating_sub(kept.len());
                    kept.extend_from_slice(&buf[..n.min(room)]);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = tx.send(kept);
    });
    rx
}

fn collect(reader: Option<Receiver<Vec<u8>>>) -> Vec<u8> {
    reader
        .and_then(|rx| rx.recv_timeout(DRAIN_LIMIT).ok())
        .unwrap_or_default()
}

/// A running child which is killed and reaped if the runner leaves without
/// having seen it end, for any reason, including a panic.
struct Owned {
    child: Option<Child>,
    /// the group id: the child's pid, as it leads its own group
    pgid: i32,
}

impl Owned {
    fn new(child: Child) -> Self {
        let pgid = child.id() as i32;
        Self {
            child: Some(child),
            pgid,
        }
    }
    fn child(&mut self) -> &mut Child {
        self.child
            .as_mut()
            .expect("the child is owned until it is finished")
    }
    /// The child was reaped: it can't be signalled any more, its pid may be reused
    fn finished(&mut self) {
        self.child = None;
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            kill_group_and_reap(child, self.pgid);
        }
    }
}

/// Kill the child's whole group, then wait for the child, for a while.
/// The group still exists as long as the child is not reaped, so its id
/// can't belong to someone else yet.
fn kill_group_and_reap(
    mut child: Child,
    pgid: i32,
) {
    // SAFETY: plain system call. A group which is already gone gives an error
    // which is of no interest here.
    unsafe {
        libc::killpg(pgid, libc::SIGKILL);
    }
    let give_up = Instant::now() + REAP_LIMIT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => {}
        }
        if Instant::now() >= give_up {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    // still not gone (stuck in the kernel?): keep the cleanup out of the worker
    warn!("a preview process didn't end after SIGKILL, reaping it in the background");
    thread::spawn(move || {
        let _ = child.wait();
    });
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        std::{fs, path::Path},
    };

    /// long enough to never matter on a healthy run
    const FAR: Duration = Duration::from_secs(60);

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    /// the process exists and isn't a zombie waiting for its parent
    fn alive(pid: i32) -> bool {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => stat
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.trim_start().chars().next())
                .is_some_and(|state| state != 'Z' && state != 'X'),
            Err(_) => false,
        }
    }

    fn wait_gone(pid: i32) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while alive(pid) {
            if Instant::now() >= end {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }

    fn wait_for_file(path: &Path) -> String {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(text) = fs::read_to_string(path) {
                if text.ends_with('\n') {
                    return text.trim().to_string();
                }
            }
            assert!(Instant::now() < end, "{path:?} never appeared");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_child_which_succeeds_gives_its_output() {
        let out = run(
            sh("printf hello; printf warn >&2"),
            &CancelToken::new(),
            Instant::now() + FAR,
            100,
        )
        .unwrap();
        assert_eq!(out.stdout, b"hello");
        assert_eq!(out.stderr, b"warn");
    }

    #[test]
    fn a_failing_child_reports_status_and_stderr() {
        let err = run(
            sh("echo broken file >&2; exit 3"),
            &CancelToken::new(),
            Instant::now() + FAR,
            100,
        )
        .unwrap_err();
        assert!(
            matches!(&err, ProcessError::Failed { code: Some(3), stderr } if stderr.contains("broken file"))
        );
        assert_eq!(err.to_string(), "exited with status 3: broken file");
    }

    #[test]
    fn a_missing_program_is_reported_as_such() {
        let err = run(
            Command::new("/nonexistent/afterglow-test"),
            &CancelToken::new(),
            Instant::now() + FAR,
            100,
        )
        .unwrap_err();
        assert!(matches!(err, ProcessError::NotFound));
    }

    #[test]
    fn a_job_cancelled_before_launch_starts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("started");
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = run(
            sh(&format!("touch {}", marker.display())),
            &cancel,
            Instant::now() + FAR,
            100,
        )
        .unwrap_err();
        assert!(matches!(err, ProcessError::Cancelled));
        assert!(!marker.exists(), "the program ran");
    }

    #[test]
    fn an_expired_deadline_starts_nothing() {
        let err = run(sh("exit 0"), &CancelToken::new(), Instant::now(), 100).unwrap_err();
        assert!(matches!(err, ProcessError::TimedOut));
    }

    #[test]
    fn cancelling_mid_run_stops_the_child_and_what_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let pids = dir.path().join("pids");
        // the shell starts a grandchild and waits for it
        let script = format!(
            "sleep 60 & echo $$ $! > {}; echo >> {}; wait",
            pids.display(),
            pids.display()
        );
        let cancel = CancelToken::new();
        let runner = {
            let cancel = cancel.clone();
            thread::spawn(move || run(sh(&script), &cancel, Instant::now() + FAR, 100))
        };
        let text = wait_for_file(&pids);
        let nums: Vec<i32> = text
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        assert_eq!(nums.len(), 2, "{text}");
        let started = Instant::now();
        cancel.cancel();
        let result = runner.join().unwrap();
        assert!(matches!(result, Err(ProcessError::Cancelled)));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "slow stop: {:?}",
            started.elapsed()
        );
        assert!(wait_gone(nums[0]), "the shell is still there");
        assert!(wait_gone(nums[1]), "what the shell started is still there");
    }

    #[test]
    fn the_deadline_stops_a_child_which_never_ends() {
        let started = Instant::now();
        let err = run(
            sh("sleep 60"),
            &CancelToken::new(),
            Instant::now() + Duration::from_millis(150),
            100,
        )
        .unwrap_err();
        assert!(matches!(err, ProcessError::TimedOut));
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_child_writing_far_more_than_the_pipes_hold_is_not_blocked() {
        // 5 MB on each stream: it would hang on a 64 KB pipe nobody reads
        let out = run(
            sh("head -c 5000000 /dev/zero; head -c 5000000 /dev/zero >&2"),
            &CancelToken::new(),
            Instant::now() + Duration::from_secs(30),
            1000,
        )
        .unwrap();
        assert_eq!(out.stdout.len(), 1000);
        assert_eq!(out.stderr.len(), STDERR_CAP);
    }

    #[test]
    fn the_child_cannot_read_the_terminal() {
        // stdin is closed: `cat` ends at once instead of waiting for a key
        let out = run(
            sh("cat"),
            &CancelToken::new(),
            Instant::now() + Duration::from_secs(10),
            100,
        )
        .unwrap();
        assert!(out.stdout.is_empty());
    }

    #[test]
    fn a_child_which_ends_is_reaped_and_leaves_no_zombie() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        run(
            sh(&format!("echo $$ > {}", pidfile.display())),
            &CancelToken::new(),
            Instant::now() + FAR,
            100,
        )
        .unwrap();
        let pid: i32 = wait_for_file(&pidfile).parse().unwrap();
        assert!(wait_gone(pid));
    }

    #[test]
    fn unwinding_out_of_the_runner_kills_the_child() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        let mut cmd = sh(&format!(
            "echo $$ > {}; echo >> {}; sleep 60",
            pidfile.display(),
            pidfile.display()
        ));
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let child = cmd.spawn().unwrap();
        let pid = child.id() as i32;
        let owned = Owned::new(child);
        wait_for_file(&pidfile);
        drop(owned); // what a panic in the runner does
        assert!(wait_gone(pid));
    }
}

#[cfg(test)]
mod engine_tests {
    use {
        super::*,
        crate::media::{MediaEngine, MediaError, ThumbnailSource},
        image::{DynamicImage, RgbImage},
        std::{fs, path::Path, sync::Arc},
    };

    /// A source which runs a real child, as the ffmpeg source will
    struct ChildSource {
        pidfile: std::path::PathBuf,
    }

    impl ThumbnailSource for ChildSource {
        fn generate(
            &self,
            _path: &Path,
            cancel: &CancelToken,
        ) -> Result<DynamicImage, MediaError> {
            let script = format!(
                "echo $$ > {}; echo >> {}; sleep 60",
                self.pidfile.display(),
                self.pidfile.display()
            );
            let mut cmd = Command::new("sh");
            cmd.arg("-c").arg(script);
            match run(cmd, cancel, Instant::now() + Duration::from_secs(120), 10) {
                Ok(_) => Ok(DynamicImage::ImageRgb8(RgbImage::new(2, 2))),
                Err(ProcessError::Cancelled) => Err(MediaError::Cancelled),
                Err(e) => Err(MediaError::Failed(e.to_string())),
            }
        }
    }

    fn pid_in(path: &Path) -> i32 {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(text) = fs::read_to_string(path) {
                if text.ends_with('\n') {
                    return text.trim().parse().unwrap();
                }
            }
            assert!(Instant::now() < end, "the child never started");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn gone(pid: i32) -> bool {
        !fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| {
                stat.rsplit_once(')')
                    .and_then(|(_, r)| r.trim_start().chars().next())
            })
            .is_some_and(|state| state != 'Z' && state != 'X')
    }

    #[test]
    fn dropping_the_engine_during_extraction_leaves_no_child_when_it_returns() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        let engine = MediaEngine::new(
            Arc::new(ChildSource {
                pidfile: pidfile.clone(),
            }),
            Duration::ZERO,
        );
        let _ticket = engine.request(Path::new("/media/a.mp4")).unwrap();
        let pid = pid_in(&pidfile);
        let started = Instant::now();
        drop(engine); // the application quits
        // checked at once: no waiting for the child to disappear
        assert!(gone(pid), "the child outlived the engine");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn selecting_another_file_stops_the_running_child_and_the_next_job_starts() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        let engine = MediaEngine::new(
            Arc::new(ChildSource {
                pidfile: pidfile.clone(),
            }),
            Duration::ZERO,
        );
        let first = engine.request(Path::new("/media/a.mp4")).unwrap();
        let pid = pid_in(&pidfile);
        fs::remove_file(&pidfile).unwrap();
        let _second = engine.request(Path::new("/media/b.mp4")).unwrap();
        let next = pid_in(&pidfile); // a new child, for the new file
        assert_ne!(pid, next);
        assert!(gone(pid), "the first child is still running");
        drop(first);
    }
}
