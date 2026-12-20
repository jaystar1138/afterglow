//! Running an external program (ffmpeg) for a preview, on the worker thread.
//!
//! The contract:
//! - the child is owned from the moment it is spawned, and leads its own
//!   process group, so one signal reaches it and anything it started;
//! - it stops on cancellation, on the deadline, and when the runner is
//!   unwound, and it is always reaped;
//! - when the child ends, what it started is killed too, before the child is
//!   reaped: while the child is not reaped its group id can't belong to anyone
//!   else;
//! - stdin is closed, and both output pipes are drained, so a chatty child
//!   can never block on a full pipe. What is kept is capped. A reader never
//!   outlives the run, even when a process which left the group keeps the
//!   pipe open.
//!
//! Linux and other Unix systems only: Windows is deferred.

use {
    super::CancelToken,
    std::{
        fmt,
        io::{self, Read},
        os::{
            fd::{AsRawFd, RawFd},
            unix::process::CommandExt,
        },
        process::{Child, Command, ExitStatus, Stdio},
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
            mpsc::{self, Receiver},
        },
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
/// How long to wait for the output readers once they were told to stop
const DRAIN_LIMIT: Duration = Duration::from_millis(500);
/// How often a reader looks at its stop flag when nothing arrives
const READER_TICK: Duration = Duration::from_millis(50);
/// What a reader still takes from a pipe after it was told to stop. A process
/// which left the group can keep writing: this bounds what it costs.
const AFTER_STOP_LIMIT: usize = 1 << 20;
/// What is kept of the child's error output
pub const STDERR_CAP: usize = 4096;
/// Children which didn't die after SIGKILL and are still being waited for in
/// the background. A mount which doesn't answer can leave some. With this many
/// no new child is started: the storage isn't responding.
const MAX_STUCK: usize = 3;

static STUCK_CHILDREN: AtomicUsize = AtomicUsize::new(0);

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
    /// the program doesn't exist
    NotFound,
    /// the program exists and can't be run
    PermissionDenied,
    /// earlier children are still stuck, so the storage isn't responding
    Unresponsive,
    /// it ran and failed. `code` is None when a signal ended it. What it wrote
    /// to its standard output before failing is kept: a frame may be in it.
    Failed {
        code: Option<i32>,
        stderr: String,
        stdout: Vec<u8>,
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
            Self::PermissionDenied => write!(f, "permission denied"),
            Self::Unresponsive => write!(f, "the storage is not responding"),
            Self::Failed { code, stderr, .. } => {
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
    if too_many_stuck(STUCK_CHILDREN.load(Ordering::Relaxed)) {
        return Err(ProcessError::Unresponsive);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let child = cmd.spawn().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ProcessError::NotFound,
        io::ErrorKind::PermissionDenied => ProcessError::PermissionDenied,
        _ => ProcessError::Io(e.to_string()),
    })?;
    // Owned at once: from here on, any way out kills and reaps the child.
    let mut owned = Owned::new(child);
    let stdout = owned.child().stdout.take();
    let stderr = owned.child().stderr.take();
    let stdout = stdout
        .map(|p| Reader::start(p, stdout_cap))
        .transpose()
        .map_err(|e| ProcessError::Io(e.to_string()))?;
    let stderr = stderr
        .map(|p| Reader::start(p, STDERR_CAP))
        .transpose()
        .map_err(|e| ProcessError::Io(e.to_string()))?;
    loop {
        match owned.leader_has_ended() {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => return Err(ProcessError::Io(e.to_string())), // `owned` kills and reaps
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(ProcessError::TimedOut);
        }
        if cancel.wait_timeout(POLL.min(deadline - now)) {
            return Err(ProcessError::Cancelled);
        }
    }
    // The leader has ended but is not reaped yet, so its group id is still
    // ours. What it started is of no use to anyone: kill it, then reap.
    let status = owned.end_group_and_reap();
    let stdout = collect(stdout);
    let stderr = collect(stderr);
    let status = status.map_err(|e| ProcessError::Io(e.to_string()))?;
    if status.success() {
        Ok(Output { stdout, stderr })
    } else {
        Err(ProcessError::Failed {
            code: status.code(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            stdout,
        })
    }
}

/// A thread reading a pipe to its end, keeping only the first `cap` bytes
struct Reader {
    stop: Arc<AtomicBool>,
    rx: Receiver<Vec<u8>>,
}

impl Reader {
    fn start(
        mut pipe: impl Read + AsRawFd + Send + 'static,
        cap: usize,
    ) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("media-pipe".to_string())
            .spawn(move || {
                let fd = pipe.as_raw_fd();
                let mut kept = Vec::new();
                let mut buf = [0u8; 8192];
                let mut read_after_stop = 0usize;
                loop {
                    let stopped = stopping.load(Ordering::Acquire);
                    let ready =
                        match poll_readable(fd, if stopped { Duration::ZERO } else { READER_TICK })
                        {
                            Ok(ready) => ready,
                            Err(_) => break,
                        };
                    if !ready {
                        if stopped {
                            break;
                        }
                        continue;
                    }
                    match pipe.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let room = cap.saturating_sub(kept.len());
                            kept.extend_from_slice(&buf[..n.min(room)]);
                            if stopped {
                                read_after_stop += n;
                                if read_after_stop >= AFTER_STOP_LIMIT {
                                    break;
                                }
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
                let _ = tx.send(kept);
            })?;
        Ok(Self { stop, rx })
    }
}

impl Drop for Reader {
    /// A reader never outlives the run, whatever way the run ends
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Whether `fd` can be read without waiting, or has hung up. Waits at most `timeout`.
fn poll_readable(
    fd: RawFd,
    timeout: Duration,
) -> io::Result<bool> {
    let mut pfd = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        // SAFETY: one valid pollfd, and a count of one
        let r = unsafe {
            libc::poll(
                &mut pfd,
                1,
                timeout.as_millis().min(i32::MAX as u128) as i32,
            )
        };
        if r >= 0 {
            return Ok(r > 0);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// Tell the reader to stop, then take what it kept, waiting a little
fn collect(reader: Option<Reader>) -> Vec<u8> {
    let Some(reader) = reader else {
        return Vec::new();
    };
    reader.stop.store(true, Ordering::Release);
    reader.rx.recv_timeout(DRAIN_LIMIT).unwrap_or_default()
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
    /// Whether the child has ended, without reaping it: a child which ended
    /// and wasn't reaped still holds its group id.
    fn leader_has_ended(&mut self) -> io::Result<bool> {
        let pid = self.child().id();
        loop {
            // SAFETY: an all-zero siginfo is valid for waitid to fill in
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            // SAFETY: waitid with a valid pointer. WNOWAIT leaves the child waitable.
            let r = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if r == 0 {
                // SAFETY: the call succeeded, the field is meaningful
                return Ok(unsafe { info.si_pid() } != 0);
            }
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }
    /// The leader ended and is not reaped: kill what is left of its group,
    /// then reap it.
    fn end_group_and_reap(&mut self) -> io::Result<ExitStatus> {
        if let Err(e) = signal_group(self.pgid) {
            log::warn!("can't signal the preview process group {}: {e}", self.pgid);
        }
        let status = self.child().wait();
        self.child = None; // reaped: its pid may be reused
        status
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            kill_group_and_reap(child, self.pgid);
        }
    }
}

/// SIGKILL to the whole group. A group which is already gone is not an error.
fn signal_group(pgid: i32) -> io::Result<()> {
    // SAFETY: plain system call
    let ret = unsafe { libc::killpg(pgid, libc::SIGKILL) };
    killpg_result(ret, io::Error::last_os_error())
}

/// What the result of `killpg` means: gone already is fine, anything else is an error
fn killpg_result(
    ret: i32,
    error: io::Error,
) -> io::Result<()> {
    if ret == 0 || error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(error)
    }
}

/// With this many children stuck, the storage is not answering
fn too_many_stuck(stuck: usize) -> bool {
    stuck >= MAX_STUCK
}

/// Kill the child's whole group, then wait for the child, for a while.
/// The group id is ours as long as the child is not reaped.
fn kill_group_and_reap(
    mut child: Child,
    pgid: i32,
) {
    if let Err(e) = signal_group(pgid) {
        // the group can't be signalled: at least stop the child itself
        log::warn!("can't signal the preview process group {pgid}: {e}");
        if let Err(e) = child.kill() {
            log::warn!("can't kill the preview process {pgid}: {e}");
        }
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
    // still not gone (stuck in the kernel?): keep the cleanup out of the worker,
    // and remember it, so that no more children are started meanwhile
    log::warn!("a preview process didn't end after SIGKILL, reaping it in the background");
    STUCK_CHILDREN.fetch_add(1, Ordering::Relaxed);
    thread::spawn(move || {
        let _ = child.wait();
        STUCK_CHILDREN.fetch_sub(1, Ordering::Relaxed);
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
            matches!(&err, ProcessError::Failed { code: Some(3), stderr, .. } if stderr.contains("broken file"))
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
mod ownership_tests {
    use {
        super::*,
        std::{fs, path::Path},
    };

    const FAR: Duration = Duration::from_secs(60);

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    fn alive(pid: i32) -> bool {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => stat
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.trim_start().chars().next())
                .is_some_and(|state| state != 'Z' && state != 'X'),
            Err(_) => false,
        }
    }

    fn wait_gone(
        pid: i32,
        limit: Duration,
    ) -> bool {
        let end = Instant::now() + limit;
        while alive(pid) {
            if Instant::now() >= end {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }

    fn pid_in(path: &Path) -> i32 {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(text) = fs::read_to_string(path) {
                if text.ends_with('\n') {
                    return text.trim().parse().unwrap();
                }
            }
            assert!(Instant::now() < end, "{path:?} never appeared");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn what_the_leader_started_is_killed_when_the_leader_ends_first() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        // the leader leaves at once, its child sleeps on and holds both pipes
        let script = format!(
            "sleep 60 & echo $! > {f}; echo >> {f}; exit 0",
            f = pidfile.display()
        );
        let started = Instant::now();
        let out = run(sh(&script), &CancelToken::new(), Instant::now() + FAR, 100).unwrap();
        // it didn't wait for the pipes, which the sleeper holds open
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "{:?}",
            started.elapsed()
        );
        assert!(out.stdout.is_empty());
        let sleeper = pid_in(&pidfile);
        assert!(
            wait_gone(sleeper, Duration::from_secs(3)),
            "the leader's child is still running"
        );
    }

    #[test]
    fn a_process_which_left_the_group_cannot_keep_a_reader_alive() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        // setsid puts the writer in a group of its own, out of our reach. It
        // writes to our pipe for ever.
        let script = format!(
            "setsid sh -c 'echo $$ > {f}; echo >> {f}; while true; do echo spam; sleep 0.05; done' & sleep 0.3; exit 0",
            f = pidfile.display()
        );
        let started = Instant::now();
        run(sh(&script), &CancelToken::new(), Instant::now() + FAR, 100).unwrap();
        assert!(
            started.elapsed() < Duration::from_millis(1800),
            "{:?}",
            started.elapsed()
        );
        let writer = pid_in(&pidfile);
        // the reader ended and closed the pipe: the writer's next write kills it
        assert!(
            wait_gone(writer, Duration::from_secs(5)),
            "the pipe is still being read"
        );
    }

    #[test]
    fn a_reader_ends_with_the_run_even_when_the_run_is_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        let script = format!(
            "setsid sh -c 'echo $$ > {f}; echo >> {f}; while true; do echo spam; sleep 0.05; done' & wait",
            f = pidfile.display()
        );
        let cancel = CancelToken::new();
        let runner = {
            let cancel = cancel.clone();
            thread::spawn(move || run(sh(&script), &cancel, Instant::now() + FAR, 100))
        };
        let writer = pid_in(&pidfile);
        cancel.cancel();
        assert!(matches!(
            runner.join().unwrap(),
            Err(ProcessError::Cancelled)
        ));
        assert!(
            wait_gone(writer, Duration::from_secs(5)),
            "the pipe is still being read"
        );
    }

    #[test]
    fn a_group_which_is_gone_is_not_an_error_and_other_errors_are_reported() {
        // a group which doesn't exist
        assert!(signal_group(i32::MAX).is_ok());
        let esrch = io::Error::from_raw_os_error(libc::ESRCH);
        let eperm = io::Error::from_raw_os_error(libc::EPERM);
        assert!(killpg_result(-1, esrch).is_ok());
        assert!(killpg_result(0, io::Error::from_raw_os_error(0)).is_ok());
        let err = killpg_result(-1, eperm).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::EPERM));
    }

    #[test]
    fn with_stuck_children_no_new_one_is_started() {
        assert!(!too_many_stuck(0));
        assert!(!too_many_stuck(MAX_STUCK - 1));
        assert!(too_many_stuck(MAX_STUCK));
        assert!(too_many_stuck(MAX_STUCK + 5));
    }

    #[test]
    fn a_program_which_cannot_be_run_is_not_reported_as_missing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-executable");
        fs::write(&file, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        let err = run(
            Command::new(&file),
            &CancelToken::new(),
            Instant::now() + FAR,
            10,
        )
        .unwrap_err();
        assert!(matches!(err, ProcessError::PermissionDenied), "{err:?}");
    }

    #[test]
    fn the_output_of_a_failing_child_is_kept() {
        let err = run(
            sh("printf frame; exit 2"),
            &CancelToken::new(),
            Instant::now() + FAR,
            100,
        )
        .unwrap_err();
        assert!(
            matches!(err, ProcessError::Failed { code: Some(2), stdout, .. } if stdout == b"frame")
        );
    }
}

#[cfg(test)]
mod engine_tests {
    use {
        super::*,
        crate::{MediaEngine, MediaError, Thumbnail, ThumbnailSource},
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
        ) -> Result<Thumbnail, MediaError> {
            let script = format!(
                "echo $$ > {}; echo >> {}; sleep 60",
                self.pidfile.display(),
                self.pidfile.display()
            );
            let mut cmd = Command::new("sh");
            cmd.arg("-c").arg(script);
            match run(cmd, cancel, Instant::now() + Duration::from_secs(120), 10) {
                Ok(_) => Ok(Thumbnail::new(DynamicImage::ImageRgb8(RgbImage::new(2, 2)))),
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
