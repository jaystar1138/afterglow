//! Deterministic tests: generators are gated by channels and condition
//! variables, never by sleeping, and waits only have a generous deadline so
//! that a broken implementation fails instead of hanging.

use {
    super::{
        CancelToken,
        MediaEngine,
        MediaError,
        MediaView,
        SourceIdentity,
        Thumbnail,
        ThumbnailSource,
        TicketState,
        is_media_path,
        sequence_waker,
    },
    crate::{
        app::{
            AppContext,
            PanelState,
        },
        command::Sequence,
        pattern::InputPattern,
        preview::{
            Preview,
            PreviewMode,
            PreviewState,
            PreviewTransformerConf,
            PreviewTransformers,
        },
        task_sync::{
            Dam,
            Either,
        },
    },
    image::{
        DynamicImage,
        RgbImage,
    },
    std::{
        collections::HashSet,
        fs,
        path::{
            Path,
            PathBuf,
        },
        sync::{
            Arc,
            Condvar,
            Mutex,
            atomic::{
                AtomicBool,
                AtomicUsize,
                Ordering,
            },
            mpsc::{
                self,
                Receiver,
                Sender,
                TryRecvError,
            },
        },
        thread,
        time::{
            Duration,
            Instant,
        },
    },
    termimad::{
        TimedEvent,
        crossbeam::channel,
    },
};

/// long enough to never matter on a healthy run
const DEADLINE: Duration = Duration::from_secs(20);
/// a delay which never ends during a test: the test ends it with `set_delay`
const NEVER: Duration = Duration::from_secs(3600);

#[derive(Default)]
struct Gates {
    released: Mutex<HashSet<String>>,
    cond: Condvar,
}

impl Gates {
    fn release(
        &self,
        name: &str,
    ) {
        self.released.lock().unwrap().insert(name.to_string());
        self.cond.notify_all();
    }
    fn wait(
        &self,
        name: &str,
    ) {
        let mut released = self.released.lock().unwrap();
        while !released.contains(name) {
            released = self.cond.wait(released).unwrap();
        }
    }
}

/// Behaves according to the start of the file name:
/// `gate…` waits until released, ignoring cancellation,
/// `hang…` waits for its cancellation, `boom…` panics, `fail…` fails,
/// anything else returns at once.
struct TestSource {
    /// what `unchanged` answers
    unchanged: Arc<AtomicBool>,
    /// how many times `unchanged` was asked
    checks: Arc<AtomicUsize>,
    started: Mutex<Sender<String>>,
    cancel_seen: Mutex<Sender<String>>,
    gates: Arc<Gates>,
}

impl ThumbnailSource for TestSource {
    fn generate(
        &self,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        self.started.lock().unwrap().send(name.clone()).unwrap();
        if name.starts_with("gate") {
            self.gates.wait(&name);
        } else if name.starts_with("hang") {
            assert!(cancel.wait_timeout(DEADLINE), "never cancelled");
            self.cancel_seen.lock().unwrap().send(name).unwrap();
            return Err(MediaError::Cancelled);
        } else if name.starts_with("who") {
            // reports the thread it runs on
            let thread = thread::current().name().unwrap_or("").to_string();
            self.cancel_seen.lock().unwrap().send(thread).unwrap();
        } else if name.starts_with("boom") {
            panic!("the generator panics, as a test");
        } else if name.starts_with("fail") {
            return Err(MediaError::Failed("nope".to_string()));
        }
        Ok(Thumbnail {
            image: DynamicImage::ImageRgb8(RgbImage::new(4, 2)),
            identity: Some(SOME_FILE),
        })
    }
    fn unchanged(
        &self,
        path: &Path,
        _cancel: &CancelToken,
        _known: &SourceIdentity,
    ) -> bool {
        self.checks.fetch_add(1, Ordering::SeqCst);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("gate") {
            // a look at a file on a mount which doesn't answer
            self.gates.wait(&format!("check_{name}"));
        }
        self.unchanged.load(Ordering::SeqCst)
    }
}

/// the version of every file the test source makes a picture of
const SOME_FILE: SourceIdentity = SourceIdentity {
    len: 1,
    modified: None,
};

struct Rig {
    engine: MediaEngine,
    started: Receiver<String>,
    cancel_seen: Receiver<String>,
    wakes: Receiver<()>,
    gates: Arc<Gates>,
    unchanged: Arc<AtomicBool>,
    checks: Arc<AtomicUsize>,
}

impl Rig {
    fn new(delay: Duration) -> Self {
        let (started_tx, started) = mpsc::channel();
        let (cancel_tx, cancel_seen) = mpsc::channel();
        let (wake_tx, wakes) = mpsc::channel();
        let gates = Arc::new(Gates::default());
        let unchanged = Arc::new(AtomicBool::new(false));
        let checks = Arc::new(AtomicUsize::new(0));
        let source = TestSource {
            unchanged: Arc::clone(&unchanged),
            checks: Arc::clone(&checks),
            started: Mutex::new(started_tx),
            cancel_seen: Mutex::new(cancel_tx),
            gates: Arc::clone(&gates),
        };
        let engine = MediaEngine::new(Arc::new(source), delay);
        engine.set_waker(move || {
            let _ = wake_tx.send(());
        });
        Self {
            engine,
            started,
            cancel_seen,
            wakes,
            gates,
            unchanged,
            checks,
        }
    }
    /// move the engine into an application context
    fn con(&mut self) -> AppContext {
        con_with(std::mem::take(&mut self.engine))
    }
    fn started(&self) -> String {
        self.started.recv_timeout(DEADLINE).expect("no job started")
    }
    fn nothing_started(&self) {
        assert_eq!(self.started.try_recv(), Err(TryRecvError::Empty));
    }
    fn woken(&self) {
        self.wakes.recv_timeout(DEADLINE).expect("no wake-up");
    }
    fn not_woken(&self) {
        assert_eq!(self.wakes.try_recv(), Err(TryRecvError::Empty));
    }
}

fn p(name: &str) -> PathBuf {
    PathBuf::from("/media").join(name)
}

fn is_ready(state: TicketState) -> bool {
    matches!(state, TicketState::Ready(_))
}

fn failure(state: TicketState) -> String {
    match state {
        TicketState::Failed(message) => message,
        TicketState::Ready(_) => panic!("unexpected picture"),
        TicketState::Unchanged => panic!("unexpected unchanged"),
        TicketState::Pending => panic!("unexpected pending"),
    }
}

// ---------------------------------------------------------------- engine

#[test]
fn a_completed_job_delivers_its_picture_and_wakes_once() {
    let rig = Rig::new(Duration::ZERO);
    let ticket = rig.engine.request(&p("a.mp4")).unwrap();
    rig.woken();
    assert!(is_ready(ticket.poll()));
    rig.not_woken();
}

#[test]
fn no_thread_exists_before_the_first_request() {
    let rig = Rig::new(Duration::ZERO);
    assert_eq!(rig.engine.workers_spawned(), 0);
    assert!(rig.engine.join(Duration::ZERO));
}

#[test]
fn a_disabled_engine_accepts_nothing() {
    let engine = MediaEngine::disabled();
    assert!(!engine.is_enabled());
    assert!(engine.request(&p("a.mp4")).is_none());
    engine.shutdown(); // harmless
}

#[test]
fn an_older_result_never_reaches_a_newer_request() {
    let rig = Rig::new(Duration::ZERO);
    let old = rig.engine.request(&p("gate_a.mp4")).unwrap();
    assert_eq!(rig.started(), "gate_a.mp4");
    // the selection moves on while the old job is busy
    let new = rig.engine.request(&p("b.mp4")).unwrap();
    rig.nothing_started(); // one job at a time
    rig.gates.release("gate_a.mp4"); // the old job ends, later than its successor was asked for
    assert_eq!(rig.started(), "b.mp4");
    rig.woken();
    assert!(is_ready(new.poll()));
    // the old job's result went nowhere, and it never woke the interface
    rig.not_woken();
    assert_eq!(failure(old.poll()), "the preview worker stopped");
}

#[test]
fn a_request_made_during_the_delay_starts_nothing() {
    let rig = Rig::new(NEVER);
    let _a = rig.engine.request(&p("a.mp4")).unwrap();
    let b = rig.engine.request(&p("b.mp4")).unwrap();
    assert_eq!(rig.engine.queued(), 1);
    rig.nothing_started();
    rig.engine.set_delay(Duration::ZERO);
    assert_eq!(rig.started(), "b.mp4");
    rig.woken();
    assert!(is_ready(b.poll()));
    rig.nothing_started(); // a.mp4 was never generated
}

#[test]
fn dropping_a_waiting_ticket_removes_its_job() {
    let rig = Rig::new(NEVER);
    let a = rig.engine.request(&p("a.mp4")).unwrap();
    drop(a);
    assert_eq!(rig.engine.queued(), 0);
    let b = rig.engine.request(&p("b.mp4")).unwrap();
    rig.engine.set_delay(Duration::ZERO);
    assert_eq!(rig.started(), "b.mp4");
    rig.woken();
    assert!(is_ready(b.poll()));
    rig.nothing_started();
}

#[test]
fn dropping_a_running_ticket_cancels_the_job() {
    let rig = Rig::new(Duration::ZERO);
    let ticket = rig.engine.request(&p("hang_a.mp4")).unwrap();
    assert_eq!(rig.started(), "hang_a.mp4");
    drop(ticket);
    assert_eq!(rig.cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_a.mp4");
    rig.not_woken(); // a cancelled job doesn't wake anyone
}

#[test]
fn a_new_request_cancels_the_running_job() {
    let rig = Rig::new(Duration::ZERO);
    let _old = rig.engine.request(&p("hang_a.mp4")).unwrap();
    assert_eq!(rig.started(), "hang_a.mp4");
    let new = rig.engine.request(&p("b.mp4")).unwrap();
    assert_eq!(rig.cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_a.mp4");
    assert_eq!(rig.started(), "b.mp4");
    rig.woken();
    assert!(is_ready(new.poll()));
}

#[test]
fn rapid_requests_keep_one_thread_and_one_waiting_job() {
    const COUNT: usize = 10_000;
    let rig = Rig::new(NEVER);
    // the tickets are kept: the engine must not depend on them being dropped
    let mut tickets = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        tickets.push(rig.engine.request(&p(&format!("clip_{i}.mp4"))).unwrap());
        assert!(rig.engine.queued() <= 1);
    }
    assert_eq!(rig.engine.requests_made(), COUNT);
    assert_eq!(rig.engine.workers_spawned(), 1);
    rig.nothing_started();
    rig.engine.set_delay(Duration::ZERO);
    assert_eq!(rig.started(), format!("clip_{}.mp4", COUNT - 1));
    rig.woken();
    rig.nothing_started(); // 9,999 requests were never generated
    let last = tickets.pop().unwrap();
    assert!(is_ready(last.poll()));
    assert_eq!(failure(tickets[0].poll()), "the preview worker stopped");
    assert_eq!(rig.engine.workers_spawned(), 1);
}

#[test]
fn a_failing_generator_gives_a_message() {
    let rig = Rig::new(Duration::ZERO);
    let ticket = rig.engine.request(&p("fail_a.mp4")).unwrap();
    rig.woken();
    assert_eq!(failure(ticket.poll()), "nope");
}

#[test]
fn a_panicking_generator_costs_one_preview_not_the_worker() {
    let rig = Rig::new(Duration::ZERO);
    let ticket = rig.engine.request(&p("boom_a.mp4")).unwrap();
    rig.woken();
    assert_eq!(failure(ticket.poll()), "the preview generator crashed");
    let next = rig.engine.request(&p("b.mp4")).unwrap();
    rig.woken();
    assert!(is_ready(next.poll()));
    assert_eq!(rig.engine.workers_spawned(), 1);
}

#[test]
fn the_worker_thread_has_the_name_the_panic_hook_looks_for() {
    let rig = Rig::new(Duration::ZERO);
    let _ticket = rig.engine.request(&p("who_a.mp4")).unwrap();
    assert_eq!(
        rig.cancel_seen.recv_timeout(DEADLINE).unwrap(),
        super::WORKER_THREAD_NAME
    );
}

#[test]
fn shutdown_cancels_the_job_and_stops_the_worker_without_waiting_for_it() {
    let rig = Rig::new(Duration::ZERO);
    let _ticket = rig.engine.request(&p("hang_a.mp4")).unwrap();
    assert_eq!(rig.started(), "hang_a.mp4");
    rig.engine.shutdown(); // returns at once, the job is still stopping
    assert_eq!(rig.cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_a.mp4");
    assert!(rig.engine.join(DEADLINE), "the worker is still running");
    assert!(rig.engine.request(&p("b.mp4")).is_none());
}

#[test]
fn dropping_the_engine_cancels_the_job() {
    let rig = Rig::new(Duration::ZERO);
    let Rig {
        engine,
        started,
        cancel_seen,
        ..
    } = rig;
    let _ticket = engine.request(&p("hang_a.mp4")).unwrap();
    started.recv_timeout(DEADLINE).unwrap();
    drop(engine);
    assert_eq!(cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_a.mp4");
}

#[test]
fn shutdown_disconnects_a_waiting_ticket() {
    let rig = Rig::new(NEVER);
    let ticket = rig.engine.request(&p("a.mp4")).unwrap();
    rig.engine.shutdown();
    assert_eq!(failure(ticket.poll()), "the preview worker stopped");
    rig.nothing_started();
}

#[test]
fn a_worker_which_dies_wakes_the_interface_so_the_failure_is_drawn() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (started_tx, _started) = mpsc::channel();
    let (cancel_tx, _cancel_seen) = mpsc::channel();
    let source = TestSource {
        unchanged: Arc::default(),
        checks: Arc::default(),
        started: Mutex::new(started_tx),
        cancel_seen: Mutex::new(cancel_tx),
        gates: Arc::default(),
    };
    let engine = MediaEngine::new(Arc::new(source), Duration::ZERO);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    // the first wake-up panics and ends the worker, the next one must still happen
    engine.set_waker(move || {
        if counted.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("the waker panics, as a test");
        }
    });
    let ticket = engine.request(&p("a.mp4")).unwrap();
    assert!(engine.join(DEADLINE), "the worker should have ended");
    assert_eq!(calls.load(Ordering::SeqCst), 2, "no wake-up after the death");
    drop(ticket);
}

#[test]
fn a_normal_shutdown_does_not_wake_the_interface() {
    let rig = Rig::new(NEVER);
    let _ticket = rig.engine.request(&p("a.mp4")).unwrap();
    rig.engine.shutdown();
    assert!(rig.engine.join(DEADLINE));
    rig.not_woken();
}

#[test]
fn a_worker_which_dies_closes_the_engine_instead_of_leaving_requests_waiting() {
    let rig = Rig::new(Duration::ZERO);
    // a waker which panics ends the worker thread outside the generator
    let (started_tx, _started) = mpsc::channel();
    let (cancel_tx, _cancel_seen) = mpsc::channel();
    let source = TestSource {
        unchanged: Arc::default(),
        checks: Arc::default(),
        started: Mutex::new(started_tx),
        cancel_seen: Mutex::new(cancel_tx),
        gates: Arc::default(),
    };
    let engine = MediaEngine::new(Arc::new(source), Duration::ZERO);
    engine.set_waker(|| panic!("the waker panics, as a test"));
    let ticket = engine.request(&p("a.mp4")).unwrap();
    assert!(engine.join(DEADLINE), "the worker should have ended");
    assert!(engine.request(&p("b.mp4")).is_none(), "a dead worker must close the engine");
    drop(ticket);
    drop(rig);
}

#[test]
fn the_media_extensions() {
    for name in ["a.mp4", "a.MKV", "a.avi", "a.webm", "a.b.Mp4"] {
        assert!(is_media_path(Path::new(name)), "{name}");
    }
    for name in ["a.txt", "a.png", "mp4", "a.mp4.txt", "a", ""] {
        assert!(!is_media_path(Path::new(name)), "{name}");
    }
}

// ---------------------------------------------------------------- waking the loop

#[test]
fn a_finished_job_wakes_the_event_loop_without_any_key_press() {
    let (tx_seqs, rx_seqs) = channel::unbounded::<Sequence>();
    let (_tx_events, rx_events) = channel::unbounded::<TimedEvent>(); // kept open, never used
    let mut dam = Dam::from(rx_events);
    let rig = Rig::new(Duration::ZERO);
    let (started_tx, _started) = mpsc::channel();
    let (cancel_tx, _cancel_seen) = mpsc::channel();
    let engine = MediaEngine::new(
        Arc::new(TestSource {
            unchanged: Arc::default(),
            checks: Arc::default(),
            started: Mutex::new(started_tx),
            cancel_seen: Mutex::new(cancel_tx),
            gates: Arc::default(),
        }),
        Duration::ZERO,
    );
    engine.set_waker(sequence_waker(tx_seqs));
    drop(rig);
    // the loop, as App::run does, blocks in Dam::next
    let (result_tx, result_rx) = mpsc::channel();
    let waiting = thread::spawn(move || {
        let woken = matches!(dam.next(&rx_seqs), Either::Second(Some(_)));
        result_tx.send((woken, rx_seqs.len())).unwrap();
    });
    let ticket = engine.request(&p("a.mp4")).unwrap();
    let (woken, _) = result_rx.recv_timeout(DEADLINE).expect("the loop was not woken");
    assert!(woken);
    waiting.join().unwrap();
    assert!(is_ready(ticket.poll()));
}

#[test]
fn the_wake_up_sequence_executes_nothing() {
    let con = AppContext::default();
    let (tx, rx) = channel::unbounded::<Sequence>();
    let wake = sequence_waker(tx);
    wake();
    let sequence = rx.try_recv().unwrap();
    assert!(sequence.parse(&con).unwrap().is_empty());
}

#[test]
fn wake_ups_are_not_piled_up() {
    let (tx, rx) = channel::unbounded::<Sequence>();
    let wake = sequence_waker(tx);
    for _ in 0..100 {
        wake();
    }
    assert_eq!(rx.len(), 1);
}

#[test]
fn waking_a_closed_application_is_harmless() {
    let (tx, rx) = channel::unbounded::<Sequence>();
    let wake = sequence_waker(tx);
    drop(rx);
    wake();
}

// ---------------------------------------------------------------- views

#[test]
fn a_view_goes_from_loading_to_ready() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = MediaView::new(&p("a.mp4"), &rig.engine).unwrap();
    rig.woken();
    assert!(view.poll(&rig.engine));
    assert!(view.is_ready());
    assert!(!view.poll(&rig.engine), "nothing more to collect");
}

#[test]
fn a_view_shows_a_failure() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = MediaView::new(&p("fail_a.mp4"), &rig.engine).unwrap();
    rig.woken();
    assert!(view.poll(&rig.engine));
    assert_eq!(view.failure(), Some("nope"));
}

#[test]
fn a_view_never_blocks_while_loading() {
    let rig = Rig::new(NEVER);
    let mut view = MediaView::new(&p("a.mp4"), &rig.engine).unwrap();
    assert!(!view.poll(&rig.engine));
    assert!(view.is_loading());
}

#[test]
fn files_which_are_not_media_are_left_alone() {
    let rig = Rig::new(Duration::ZERO);
    assert!(MediaView::new(&p("a.txt"), &rig.engine).is_none());
    assert_eq!(rig.engine.requests_made(), 0);
    let disabled = MediaEngine::disabled();
    assert!(MediaView::new(&p("a.mp4"), &disabled).is_none());
}

#[test]
fn replacing_a_view_cancels_its_job_and_it_cannot_overwrite_the_new_one() {
    let rig = Rig::new(Duration::ZERO);
    let old = MediaView::new(&p("hang_a.mp4"), &rig.engine).unwrap();
    assert_eq!(rig.started(), "hang_a.mp4");
    // the selection moves: the old view is replaced
    let mut view = MediaView::new(&p("b.mp4"), &rig.engine).unwrap();
    drop(old);
    assert_eq!(rig.cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_a.mp4");
    rig.woken();
    assert!(view.poll(&rig.engine));
    assert!(view.is_ready());
}

// ---------------------------------------------------------------- previews and states

fn con_with(engine: MediaEngine) -> AppContext {
    AppContext {
        media: engine,
        ..AppContext::default()
    }
}

struct Files {
    _dir: tempfile::TempDir,
    mp4: PathBuf,
    other_mp4: PathBuf,
    hang_mp4: PathBuf,
    text: PathBuf,
    folder: PathBuf,
}

fn files() -> Files {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mp4 = root.join("a.mp4");
    let other_mp4 = root.join("b.mp4");
    let hang_mp4 = root.join("hang_c.mp4");
    let text = root.join("notes.txt");
    let folder = root.join("folder");
    for path in [&mp4, &other_mp4, &hang_mp4] {
        fs::write(path, b"not really a video").unwrap();
    }
    fs::write(&text, "some text\n").unwrap();
    fs::create_dir(&folder).unwrap();
    Files {
        _dir: dir,
        mp4,
        other_mp4,
        hang_mp4,
        text,
        folder,
    }
}

fn new_state(
    path: &Path,
    con: &AppContext,
) -> PreviewState {
    PreviewState::new(
        path.to_path_buf(),
        None,
        InputPattern::none(),
        None,
        con.initial_tree_options.clone(),
        con,
    )
}

#[test]
fn only_videos_are_previewed_as_media_and_only_in_automatic_mode() {
    let mut rig = Rig::new(Duration::ZERO);
    let con = rig.con();
    let f = files();
    let new = |path: &Path, mode| Preview::new(path, None, &InputPattern::none(), mode, &con);
    assert!(new(&f.mp4, None).is_media());
    assert!(!new(&f.text, None).is_media());
    assert!(!new(&f.folder, None).is_media());
    // an explicit mode, which is also what a user transformer imposes, wins
    assert!(!new(&f.mp4, Some(PreviewMode::Hex)).is_media());
    assert!(!new(&f.mp4, Some(PreviewMode::Text)).is_media());
    assert!(!new(&f.mp4, Some(PreviewMode::Image)).is_media());
}

#[test]
fn with_a_disabled_engine_videos_are_previewed_as_before() {
    let con = con_with(MediaEngine::disabled());
    let f = files();
    let preview = Preview::new(&f.mp4, None, &InputPattern::none(), None, &con);
    assert!(!preview.is_media());
}

#[test]
fn a_media_preview_counts_as_an_image_preview_so_graphics_are_detected_in_time() {
    let mut rig = Rig::new(NEVER);
    let con = rig.con();
    let f = files();
    let state = new_state(&f.mp4, &con);
    assert!(state.is_previewing_image());
}

#[test]
fn moving_between_videos_keeps_only_the_newest_request() {
    let mut rig = Rig::new(NEVER);
    let con = rig.con();
    let f = files();
    let mut state = new_state(&f.mp4, &con); // A
    state.set_selected(f.other_mp4.clone(), None, &con); // B
    state.set_selected(f.mp4.clone(), None, &con); // A again
    assert!(state.is_previewing_media());
    assert_eq!(con.media.requests_made(), 3);
    assert_eq!(con.media.queued(), 1);
    assert_eq!(con.media.workers_spawned(), 1);
    con.media.set_delay(Duration::ZERO);
    assert_eq!(rig.started(), "a.mp4");
    rig.woken();
    rig.nothing_started();
}

#[test]
fn a_refresh_on_the_same_video_does_not_restart_the_job() {
    let mut rig = Rig::new(NEVER);
    let con = rig.con();
    let f = files();
    let mut state = new_state(&f.mp4, &con);
    for _ in 0..50 {
        state.set_selected(f.mp4.clone(), None, &con); // what :refresh does
    }
    assert_eq!(con.media.requests_made(), 1);
}

#[test]
fn switching_to_a_text_file_or_a_folder_drops_the_media_and_cancels_its_job() {
    for pick in [|f: &Files| f.text.clone(), |f: &Files| f.folder.clone()] {
        let mut rig = Rig::new(Duration::ZERO);
        let con = rig.con();
        let f = files();
        let mut state = new_state(&f.hang_mp4, &con);
        assert_eq!(rig.started(), "hang_c.mp4");
        state.set_selected(pick(&f), None, &con);
        assert!(!state.is_previewing_media());
        assert_eq!(rig.cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_c.mp4");
        rig.not_woken();
    }
}

#[test]
fn closing_the_preview_while_loading_cancels_the_job() {
    let mut rig = Rig::new(Duration::ZERO);
    let con = rig.con();
    let f = files();
    let state = new_state(&f.hang_mp4, &con);
    assert_eq!(rig.started(), "hang_c.mp4");
    drop(state); // closing the preview panel
    assert_eq!(rig.cancel_seen.recv_timeout(DEADLINE).unwrap(), "hang_c.mp4");
    rig.not_woken();
}

#[test]
fn a_media_preview_does_not_ask_for_a_pending_task() {
    // completion is event driven: the main loop must not spin on a pending task
    let mut rig = Rig::new(NEVER);
    let con = rig.con();
    let f = files();
    let state = new_state(&f.mp4, &con);
    assert!(state.get_pending_task().is_none());
}

// ---------------------------------------------------------------- transformers

fn text_copy_transformer(command: &[&str]) -> PreviewTransformers {
    PreviewTransformers::new(&[PreviewTransformerConf {
        input_extensions: vec!["mp4".to_string()],
        output_extension: "txt".to_string(),
        command: command.iter().map(ToString::to_string).collect(),
        mode: PreviewMode::Text,
    }])
    .unwrap()
}

#[test]
fn a_transformer_which_succeeds_keeps_the_video_away_from_the_media_preview() {
    let mut rig = Rig::new(Duration::ZERO);
    let mut con = rig.con();
    con.preview_transformers = text_copy_transformer(&["cp", "{input-path}", "{output-path}"]);
    let f = files();
    let mut state = new_state(&f.mp4, &con);
    assert!(!state.is_previewing_media());
    // a new selection takes the same road
    state.set_selected(f.text.clone(), None, &con);
    state.set_selected(f.other_mp4.clone(), None, &con);
    assert!(!state.is_previewing_media());
    assert_eq!(con.media.requests_made(), 0);
    rig.nothing_started();
}

#[test]
fn a_transformer_which_fails_leaves_the_video_to_the_media_preview() {
    let mut rig = Rig::new(Duration::ZERO);
    let mut con = rig.con();
    con.preview_transformers = text_copy_transformer(&["false", "{input-path}", "{output-path}"]);
    let f = files();
    let state = new_state(&f.mp4, &con);
    assert!(state.is_previewing_media());
    assert_eq!(con.media.requests_made(), 1);
    assert_eq!(rig.started(), "a.mp4");
}

// ---------------------------------------------------------------- refresh and settings

fn ready_view(
    rig: &Rig,
    name: &str,
) -> MediaView {
    let mut view = MediaView::new(&p(name), &rig.engine).unwrap();
    assert_eq!(rig.started(), name);
    rig.woken();
    assert!(view.poll(&rig.engine));
    assert!(view.is_ready());
    view
}

#[test]
fn a_refresh_keeps_the_picture_while_the_worker_checks_the_file() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = ready_view(&rig, "a.mp4");
    rig.unchanged.store(true, Ordering::SeqCst);
    view.refresh(&rig.engine, Instant::now());
    // nothing was looked at here: the picture is still the one on screen
    assert!(view.is_ready() && view.is_refreshing());
    rig.woken();
    assert!(!view.poll(&rig.engine), "an unchanged file changes nothing on screen");
    assert!(view.is_ready() && !view.is_refreshing());
    assert_eq!(rig.checks.load(Ordering::SeqCst), 1);
    rig.nothing_started(); // no picture was made again
    assert_eq!(rig.engine.requests_made(), 2);
}

#[test]
fn a_refresh_on_a_changed_file_makes_the_picture_again() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = ready_view(&rig, "a.mp4");
    rig.unchanged.store(false, Ordering::SeqCst);
    view.refresh(&rig.engine, Instant::now());
    assert!(view.is_ready(), "the old picture stays until the new one is there");
    assert_eq!(rig.started(), "a.mp4");
    rig.woken();
    assert!(view.poll(&rig.engine), "the new picture replaces it");
    assert!(view.is_ready() && !view.is_refreshing());
}

#[test]
fn a_refresh_while_loading_asks_again_when_the_picture_arrives() {
    // the file may have changed after the running job looked at it
    let rig = Rig::new(Duration::ZERO);
    let mut view = MediaView::new(&p("gate_a.mp4"), &rig.engine).unwrap();
    assert_eq!(rig.started(), "gate_a.mp4");
    view.refresh(&rig.engine, Instant::now());
    view.refresh(&rig.engine, Instant::now());
    assert_eq!(rig.engine.requests_made(), 1, "nothing is asked while the job runs");
    rig.gates.release("check_gate_a.mp4");
    rig.gates.release("gate_a.mp4");
    rig.woken();
    assert!(view.poll(&rig.engine));
    assert!(view.is_refreshing(), "it asked again at once");
    assert_eq!(rig.engine.requests_made(), 2);
    rig.woken();
    assert!(view.poll(&rig.engine));
    assert!(view.is_ready() && !view.is_refreshing());
}

#[test]
fn a_storm_of_refreshes_asks_the_worker_once_at_a_time() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = ready_view(&rig, "a.mp4");
    rig.unchanged.store(true, Ordering::SeqCst);
    for _ in 0..50 {
        view.refresh(&rig.engine, Instant::now());
    }
    assert_eq!(rig.engine.requests_made(), 2);
    rig.woken();
    view.poll(&rig.engine);
    // the refreshes which came meanwhile are answered by one more check
    assert_eq!(rig.engine.requests_made(), 3);
    rig.woken();
    view.poll(&rig.engine);
    assert!(view.is_ready() && !view.is_refreshing());
}

#[test]
fn the_interface_thread_never_waits_for_a_file_which_does_not_answer() {
    let rig = Rig::new(Duration::ZERO);
    rig.gates.release("gate_b.mp4"); // making the picture is quick
    let mut view = ready_view(&rig, "gate_b.mp4");
    // the worker now looks at the file, and the look never returns (a dead mount)
    let started = Instant::now();
    view.refresh(&rig.engine, Instant::now());
    for _ in 0..20 {
        view.poll(&rig.engine);
        view.refresh(&rig.engine, Instant::now());
    }
    assert!(started.elapsed() < Duration::from_millis(500), "{:?}", started.elapsed());
    assert!(view.is_ready(), "the picture stays on screen");
    // the mount comes back
    rig.gates.release("check_gate_b.mp4");
    let end = Instant::now() + DEADLINE;
    while view.is_refreshing() {
        assert!(Instant::now() < end, "never answered");
        view.poll(&rig.engine);
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_failed_preview_is_tried_again_after_ten_seconds_and_not_before() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = MediaView::new(&p("fail_a.mp4"), &rig.engine).unwrap();
    rig.woken();
    assert!(view.poll(&rig.engine));
    let failed_at = view.failed_at().unwrap();
    let ten = super::view::RETRY_FAILED;
    assert_eq!(ten, Duration::from_secs(10), "the production value");
    view.refresh(&rig.engine, failed_at + ten - Duration::from_millis(1));
    assert_eq!(rig.engine.requests_made(), 1);
    assert!(view.failure().is_some());
    view.refresh(&rig.engine, failed_at + ten);
    assert_eq!(rig.engine.requests_made(), 2);
    assert!(view.is_loading());
}

#[test]
fn the_time_of_a_failure_is_when_it_was_seen_not_when_the_preview_began() {
    let rig = Rig::new(Duration::ZERO);
    let mut view = MediaView::new(&p("fail_a.mp4"), &rig.engine).unwrap();
    rig.woken();
    // the failure is noticed much later than the request was made
    let later = Instant::now() + Duration::from_secs(60);
    assert!(view.poll_at(&rig.engine, later));
    assert_eq!(view.failed_at(), Some(later));
    view.refresh(&rig.engine, later + Duration::from_secs(1));
    assert_eq!(rig.engine.requests_made(), 1, "one second after the failure is too soon");
}

#[test]
fn a_refresh_through_the_preview_state_keeps_the_view() {
    let mut rig = Rig::new(Duration::ZERO);
    rig.unchanged.store(true, Ordering::SeqCst);
    let con = rig.con();
    let f = files();
    let mut state = new_state(&f.mp4, &con);
    rig.woken();
    state.preview_mut().media_view_mut().unwrap().poll(&con.media);
    for _ in 0..5 {
        state.set_selected(f.mp4.clone(), None, &con); // what :refresh and the file watcher do
    }
    assert!(state.is_previewing_media());
    assert!(state.preview_mut().media_view_mut().unwrap().is_ready());
    assert_eq!(con.media.requests_made(), 2, "one picture, and one check for the refreshes");
}

#[test]
fn media_previews_can_be_switched_off_and_are_on_by_default() {
    assert!(!MediaEngine::for_build(false).is_enabled());
    #[cfg(unix)]
    assert!(MediaEngine::for_build(true).is_enabled());
}

#[test]
fn the_setting_is_read_from_the_configuration() {
    use crate::conf::Conf;
    let off: Conf = deser_hjson::from_str("media_previews: false").unwrap();
    assert_eq!(off.media_previews, Some(false));
    let dashed: Conf = deser_hjson::from_str("media-previews: true").unwrap();
    assert_eq!(dashed.media_previews, Some(true));
    let none: Conf = deser_hjson::from_str("{}").unwrap();
    assert_eq!(none.media_previews, None);
}
