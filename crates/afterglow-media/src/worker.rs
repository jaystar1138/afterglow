//! The engine and its single worker thread.
//!
//! One slot holds the newest request. A new request replaces the one in the
//! slot, cancels the job that is running, and wakes the worker. So there is
//! never more than one job running and one waiting, whatever the rate of
//! requests.

use {
    super::{
        CancelToken,
        MediaError,
        SourceIdentity,
        Thumbnail,
        ThumbnailSource,
        VideoMetadata,
    },
    std::{
        panic::{
            self,
            AssertUnwindSafe,
        },
        path::{
            Path,
            PathBuf,
        },
        sync::{
            Arc,
            Condvar,
            Mutex,
            MutexGuard,
            OnceLock,
            PoisonError,
            atomic::{
                AtomicUsize,
                Ordering,
            },
            mpsc::{
                self,
                Receiver,
                SyncSender,
                TryRecvError,
            },
        },
        thread,
        time::{
            Duration,
            Instant,
        },
    },
};

/// How long a selection must rest before a job starts, so that scrolling
/// through a folder starts nothing. Matches the specification.
pub const SELECTION_DELAY: Duration = Duration::from_millis(150);

/// What a job gives back
enum Outcome {
    Picture(Thumbnail),
    /// the refresh found the file as it was: the picture shown is still right
    Unchanged,
    Failed(String),
}

/// The name of the worker thread. Broot's panic hook reads it: a panic on this
/// thread is caught and costs one preview, so it must not tear down the
/// terminal the interface is still using.
pub const WORKER_THREAD_NAME: &str = "media-worker";

type Facts = Result<VideoMetadata, MediaError>;

struct Job {
    id: u64,
    path: PathBuf,
    submitted: Instant,
    /// the version of the file shown now, for a refresh
    known: Option<SourceIdentity>,
    cancel: CancelToken,
    tx: SyncSender<Outcome>,
    metadata: Option<SyncSender<Facts>>,
    probe_unchanged: bool,
}

#[derive(Default)]
struct Slot {
    /// the newest request, not started yet
    pending: Option<Job>,
    /// the cancellation of the job being generated
    running: Option<CancelToken>,
    closed: bool,
    spawned: bool,
    next_id: u64,
    delay: Duration,
    /// the one wake-up asked for by a caller, replaced by the next one
    wake: Option<Wake>,
    next_wake: u64,
}

struct Wake {
    id: u64,
    at: Instant,
}

struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
    waker: OnceLock<Box<dyn Fn() + Send + Sync>>,
    source: Arc<dyn ThumbnailSource>,
    /// disconnects when the worker thread ends
    done: Mutex<Option<Receiver<()>>>,
    workers_spawned: AtomicUsize,
    requests_made: AtomicUsize,
}

impl Shared {
    /// Call the waker. A waker which panics must not take the worker with it.
    fn call_waker(&self) {
        if let Some(waker) = self.waker.get() {
            let _ = panic::catch_unwind(AssertUnwindSafe(waker));
        }
    }
    fn lock(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Produces pictures for media files on a worker thread.
///
/// The engine is disabled (it accepts no request) unless a generator was
/// given to it. The worker thread is only started by the first request.
#[derive(Default)]
pub struct MediaEngine {
    shared: Option<Arc<Shared>>,
}

impl MediaEngine {
    /// an engine which accepts no request: no file is routed to the media preview
    pub fn disabled() -> Self {
        Self::default()
    }
    pub fn new(
        source: Arc<dyn ThumbnailSource>,
        delay: Duration,
    ) -> Self {
        let slot = Slot {
            delay,
            ..Slot::default()
        };
        Self {
            shared: Some(Arc::new(Shared {
                slot: Mutex::new(slot),
                wake: Condvar::new(),
                waker: OnceLock::new(),
                source,
                done: Mutex::new(None),
                workers_spawned: AtomicUsize::new(0),
                requests_made: AtomicUsize::new(0),
            })),
        }
    }
    /// The engine of this build, or a disabled one when the user switched
    /// media previews off. A build with the development feature
    /// `dev-media-sim` uses a fake slow generator. Otherwise ffmpeg makes the
    /// pictures, on Unix. Elsewhere there is no media preview (Windows is
    /// deferred).
    pub fn for_build(enabled: bool) -> Self {
        if !enabled {
            return Self::disabled();
        }
        #[cfg(feature = "dev-media-sim")]
        {
            Self::new(
                Arc::new(super::sim::SimulatedSource::default()),
                SELECTION_DELAY,
            )
        }
        #[cfg(all(not(feature = "dev-media-sim"), unix))]
        {
            Self::new(
                Arc::new(super::frame::FfmpegSource::default()),
                SELECTION_DELAY,
            )
        }
        #[cfg(all(not(feature = "dev-media-sim"), not(unix)))]
        {
            Self::disabled()
        }
    }
    pub fn is_enabled(&self) -> bool {
        self.shared.is_some()
    }
    /// Set the function called, on the worker thread, each time a result is
    /// ready. Only the first call has an effect.
    pub fn set_waker(
        &self,
        waker: impl Fn() + Send + Sync + 'static,
    ) {
        if let Some(shared) = &self.shared {
            let _ = shared.waker.set(Box::new(waker));
        }
    }
    /// Have the waker called once, `delay` from now, on the worker thread. For
    /// a caller which has decided to act at a later time (a retry which is not
    /// yet allowed) and has no timer of its own: the event loop wakes, redraws,
    /// and the caller sees that the time has come.
    ///
    /// There is one wake-up at a time: asking again replaces the earlier one.
    /// Dropping the returned handle cancels it, so a caller which no longer
    /// cares gets no redraw, and nothing sleeps on a thread of its own. Nothing
    /// is called after the engine is closed. None when the engine is disabled
    /// or closed, or the worker can't be started: nothing is scheduled then.
    #[must_use = "dropping the handle cancels the wake-up"]
    pub fn wake_after(
        &self,
        delay: Duration,
    ) -> Option<WakeHandle> {
        let shared = self.shared.as_ref()?;
        let mut slot = shared.lock();
        if slot.closed {
            return None;
        }
        if !slot.spawned {
            if let Err(e) = spawn_worker(shared) {
                log::warn!("can't start the media worker: {e}");
                return None;
            }
            slot.spawned = true;
        }
        slot.next_wake += 1;
        let id = slot.next_wake;
        slot.wake = Some(Wake {
            id,
            at: Instant::now() + delay,
        });
        drop(slot);
        shared.wake.notify_all();
        Some(WakeHandle {
            id,
            shared: Arc::clone(shared),
        })
    }

    /// Ask for a picture of `path`, replacing any previous request.
    ///
    /// Returns None when the engine is disabled or closed, or when the worker
    /// can't be started: the caller then previews the file as usual.
    /// Never blocks.
    pub fn request(
        &self,
        path: &Path,
    ) -> Option<MediaTicket> {
        self.submit(path, None, false, false)
    }
    /// Ask whether the picture of `path` is still right, which the worker
    /// finds out by looking at the file, and make it again if it isn't.
    /// The answer comes through the ticket like any other. Replaces any
    /// previous request, as `request` does, and doesn't wait for the
    /// selection to rest: it starts no process.
    pub fn refresh(
        &self,
        path: &Path,
        known: SourceIdentity,
    ) -> Option<MediaTicket> {
        self.submit(path, Some(known), false, false)
    }
    /// Request a picture and then metadata. On refresh, supply the identity
    /// of the displayed picture and whether it already has metadata.
    #[cfg(unix)]
    pub fn request_with_metadata(
        &self,
        path: &Path,
        known: Option<SourceIdentity>,
        have_metadata: bool,
    ) -> Option<MediaTicket> {
        self.submit(path, known, true, !have_metadata)
    }

    fn submit(
        &self,
        path: &Path,
        known: Option<SourceIdentity>,
        with_metadata: bool,
        probe_unchanged: bool,
    ) -> Option<MediaTicket> {
        let shared = self.shared.as_ref()?;
        let mut slot = shared.lock();
        if slot.closed {
            return None;
        }
        if !slot.spawned {
            if let Err(e) = spawn_worker(shared) {
                log::warn!("can't start the media worker: {e}");
                return None;
            }
            slot.spawned = true;
        }
        // the previous request, whatever its state, is obsolete
        if let Some(running) = &slot.running {
            running.cancel();
        }
        if let Some(old) = slot.pending.take() {
            old.cancel.cancel();
        }
        slot.next_id += 1;
        let id = slot.next_id;
        let (tx, rx) = mpsc::sync_channel(1);
        let (metadata, facts) = if with_metadata {
            let (tx, rx) = mpsc::sync_channel(1);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let cancel = CancelToken::new();
        let submitted = match known {
            Some(_) => Instant::now().checked_sub(slot.delay).unwrap_or_else(Instant::now),
            None => Instant::now(),
        };
        slot.pending = Some(Job {
            id,
            path: path.to_path_buf(),
            submitted,
            known,
            cancel: cancel.clone(),
            tx,
            metadata,
            probe_unchanged,
        });
        drop(slot);
        shared.requests_made.fetch_add(1, Ordering::Relaxed);
        shared.wake.notify_all();
        Some(MediaTicket {
            id,
            rx,
            facts,
            cancel,
            shared: Arc::clone(shared),
        })
    }
    /// Stop the worker and cancel its job, without waiting for either.
    pub fn shutdown(&self) {
        if let Some(shared) = &self.shared {
            let mut slot = shared.lock();
            slot.closed = true;
            slot.wake = None;
            if let Some(running) = &slot.running {
                running.cancel();
            }
            if let Some(job) = slot.pending.take() {
                job.cancel.cancel();
            }
            drop(slot);
            shared.wake.notify_all();
        }
    }
}

impl MediaEngine {
    /// Wait until the worker thread has ended, or `timeout`. False on timeout.
    /// True when no worker was ever started.
    pub fn join(
        &self,
        timeout: Duration,
    ) -> bool {
        let Some(shared) = &self.shared else {
            return true;
        };
        let done = shared.done.lock().unwrap_or_else(PoisonError::into_inner);
        match done.as_ref() {
            None => true, // never started
            Some(rx) => !matches!(
                rx.recv_timeout(timeout),
                Err(mpsc::RecvTimeoutError::Timeout)
            ),
        }
    }
}

/// How long dropping the engine waits for the worker to clean up: a child
/// process is killed and reaped before the application exits. A job which
/// ignores its cancellation costs this much at exit, no more.
const EXIT_WAIT: Duration = Duration::from_secs(2);

impl Drop for MediaEngine {
    fn drop(&mut self) {
        self.shutdown();
        if !self.join(EXIT_WAIT) {
            log::warn!("the media worker was still busy at exit");
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl MediaEngine {
    /// change the delay, and let the worker see it
    pub fn set_delay(
        &self,
        delay: Duration,
    ) {
        if let Some(shared) = &self.shared {
            shared.lock().delay = delay;
            shared.wake.notify_all();
        }
    }
    pub fn workers_spawned(&self) -> usize {
        self.shared
            .as_ref()
            .map_or(0, |s| s.workers_spawned.load(Ordering::Relaxed))
    }
    pub fn requests_made(&self) -> usize {
        self.shared
            .as_ref()
            .map_or(0, |s| s.requests_made.load(Ordering::Relaxed))
    }
    /// 0 or 1: the request waiting for its delay
    pub fn queued(&self) -> usize {
        self.shared
            .as_ref()
            .map_or(0, |s| usize::from(s.lock().pending.is_some()))
    }
}

/// What a ticket knows about its request
pub enum TicketState {
    Pending,
    Ready(Thumbnail),
    /// a refresh: the file is as it was
    Unchanged,
    Failed(String),
}

/// The claim on one request's result. It belongs to the view which asked.
///
/// Dropping it cancels the request: a job not yet started is removed, a
/// running job is told to stop.
pub struct MediaTicket {
    id: u64,
    rx: Receiver<Outcome>,
    facts: Option<Receiver<Facts>>,
    cancel: CancelToken,
    shared: Arc<Shared>,
}

impl MediaTicket {
    pub fn id(&self) -> u64 {
        self.id
    }
    /// Poll the optional second phase. Even a queued result becomes obsolete
    /// when a newer request has taken the slot.
    pub fn poll_metadata(&self) -> Option<Facts> {
        let rx = self.facts.as_ref()?;
        let result = rx.try_recv();
        if self.shared.lock().next_id != self.id || self.cancel.is_cancelled() {
            return Some(Err(MediaError::Cancelled));
        }
        match result {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(MediaError::Cancelled)),
        }
    }

    /// Take the result if it is there. Never blocks.
    pub fn poll(&self) -> TicketState {
        match self.rx.try_recv() {
            Ok(Outcome::Picture(thumbnail)) => TicketState::Ready(thumbnail),
            Ok(Outcome::Unchanged) => TicketState::Unchanged,
            Ok(Outcome::Failed(message)) => TicketState::Failed(message),
            Err(TryRecvError::Empty) => TicketState::Pending,
            // the worker ended, or the job was dropped without a result
            Err(TryRecvError::Disconnected) => {
                TicketState::Failed("the preview worker stopped".to_string())
            }
        }
    }
}

impl Drop for MediaTicket {
    fn drop(&mut self) {
        self.cancel.cancel();
        let mut slot = self.shared.lock();
        if slot.pending.as_ref().is_some_and(|job| job.id == self.id) {
            slot.pending = None;
        }
    }
}

/// A wake-up asked for with [`MediaEngine::wake_after`]. Dropping it cancels
/// the wake-up if it has not happened yet.
pub struct WakeHandle {
    id: u64,
    shared: Arc<Shared>,
}

impl Drop for WakeHandle {
    fn drop(&mut self) {
        let mut slot = self.shared.lock();
        if slot.wake.as_ref().is_some_and(|wake| wake.id == self.id) {
            slot.wake = None;
        }
    }
}

fn spawn_worker(shared: &Arc<Shared>) -> std::io::Result<()> {
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let for_thread = Arc::clone(shared);
    thread::Builder::new()
        .name(WORKER_THREAD_NAME.to_string())
        .spawn(move || {
            let _done = done_tx;
            let _exit = ExitGuard(Arc::clone(&for_thread));
            run(&for_thread);
        })?;
    *shared.done.lock().unwrap_or_else(PoisonError::into_inner) = Some(done_rx);
    shared.workers_spawned.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

/// Closes the engine when the worker ends for any reason, so that no
/// request is left waiting for a thread that is gone.
struct ExitGuard(Arc<Shared>);

impl Drop for ExitGuard {
    fn drop(&mut self) {
        let unexpected = {
            let mut slot = self.0.lock();
            let unexpected = !slot.closed; // not a shutdown
            slot.closed = true;
            slot.pending = None; // disconnects the waiting ticket
            slot.wake = None;
            unexpected
        };
        if unexpected {
            // the view shows the failure when it is polled, so the loop must
            // wake and redraw even if no key is pressed. The waker may be what
            // panicked: it can't be allowed to panic again while unwinding.
            if let Some(waker) = self.0.waker.get() {
                let _ = panic::catch_unwind(AssertUnwindSafe(waker));
            }
        }
    }
}

fn run(shared: &Shared) {
    while let Some(job) = next_job(shared) {
        run_job(shared, job);
        shared.lock().running = None;
    }
}

/// Wait for a request to have rested for the delay, and take it. A wake-up
/// which is due is called on the way, outside the lock.
/// None when the engine is closed.
fn next_job(shared: &Shared) -> Option<Job> {
    let mut slot = shared.lock();
    loop {
        if slot.closed {
            return None;
        }
        let now = Instant::now();
        if slot.wake.as_ref().is_some_and(|wake| wake.at <= now) {
            slot.wake = None;
            drop(slot);
            shared.call_waker();
            slot = shared.lock();
            continue;
        }
        let wake_at = slot.wake.as_ref().map(|wake| wake.at);
        let job_at = slot.pending.as_ref().map(|job| job.submitted + slot.delay);
        if job_at.is_some_and(|at| now >= at) {
            let job = slot.pending.take()?;
            slot.running = Some(job.cancel.clone());
            return Some(job);
        }
        // a newer request, a new wake-up, or a shutdown, wakes us early
        slot = match job_at.into_iter().chain(wake_at).min() {
            Some(at) => shared
                .wake
                .wait_timeout(slot, at - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0,
            None => shared.wake.wait(slot).unwrap_or_else(PoisonError::into_inner),
        };
    }
}

fn run_job(
    shared: &Shared,
    job: Job,
) {
    let Job {
        path,
        known,
        cancel,
        tx,
        ..
    } = job;
    let outcome = if cancel.is_cancelled() {
        Err(MediaError::Cancelled)
    } else {
        panic::catch_unwind(AssertUnwindSafe(|| match &known {
            Some(known) if shared.source.unchanged(&path, &cancel, known) => Ok(Outcome::Unchanged),
            _ => shared.source.generate(&path, &cancel).map(Outcome::Picture),
        }))
        .unwrap_or_else(|_| {
            log::warn!("the media generator panicked on {path:?}");
            Err(MediaError::Failed(
                "the preview generator crashed".to_string(),
            ))
        })
    };
    if cancel.is_cancelled() {
        return; // superseded or closed: nobody wants this result
    }
    let message = match outcome {
        Ok(outcome) => outcome,
        Err(MediaError::Failed(message)) => Outcome::Failed(message),
        Err(MediaError::Cancelled) => return,
    };
    #[cfg(unix)]
    let identity = match &message {
        Outcome::Picture(frame) => frame.identity,
        Outcome::Unchanged if job.probe_unchanged => known,
        _ => None,
    };
    // the view may be gone already, and the channel has room for one message
    if tx.try_send(message).is_ok() {
        shared.call_waker();
    }

    #[cfg(unix)]
    if let (Some(tx), Some(version)) = (job.metadata, identity) {
        let current =
            || !cancel.is_cancelled() && shared.source.unchanged(&path, &cancel, &version);
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            if current() {
                let facts = super::read_metadata(&path, &cancel)?;
                if current() {
                    return Ok(facts);
                }
            }
            Err(MediaError::Cancelled)
        }))
        .unwrap_or_else(|_| Err(MediaError::Failed("metadata worker crashed".into())));
        if !cancel.is_cancelled() && tx.try_send(result).is_ok() {
            shared.call_waker();
        }
    }
}
