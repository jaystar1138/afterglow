# Architecture

Reviewed 2026-12-18 and 2026-12-19 by reading the source: Broot at `6b2e5092`, and FVM's main branch of the same days.
**Verified** means read in the code or run. **Decided** means the owner approved it. **Proposed** means a design nobody has built yet.
FVM is a private repository. This page describes its behavior, not its code.

## Preferred hybrid workspace

Broot owns the terminal, browsing, selection, file operations and rendering. Its `src/media/` adapter connects the event loop to the renderer. The [application core](../../crates/afterglow-core/README.md) handles preview eligibility, per-selection state, refresh and retry. Each frontend chooses its own frame representation. The [unpublished library](../../crates/afterglow-media/README.md) owns the worker, file checks, cancellation and ffmpeg backend. A single workspace lets both sides evolve together and keeps the library independently testable.

FVM stays independent. The criteria below apply before sharing the library across applications or moving it into a separate repository.

## How Broot works today (verified)

**Preview panel.** [`PreviewState`](../../src/preview/preview_state.rs) is kept while the selection moves.
`AppPanelsAndInputs::update_preview` in [app_panels.rs](../../src/app/app_panels.rs) calls `PreviewState::set_selected`, which builds a [`Preview`](../../src/preview/preview.rs): an enum of `Dir`, `Image`, `Text`, `Hex`, `Tty`, `Diff`, `ZeroLen` and `IoError`.
The panel is also rebuilt by `refresh`, which runs on every `:refresh`, including the ones the file watcher sends.

**Video previews.** Automatic mode routes supported videos to the media adapter when enabled. Explicit modes and successful transformers take precedence.

**Transformers block.** [`PreviewTransformer::transform`](../../src/preview/preview_transformer.rs) runs an external command with `process.spawn().and_then(|mut p| p.wait())`.
It is called from `set_selected`, on the interface thread, with no timeout and no cancel. Results live in a `TempDir` and are lost on exit.
When a transformer matches, the preview is built from its output with an explicit mode, so the automatic branch of `Preview::new` is not used.

**Image decoding also blocks.** `ImageView::new` in [image_view.rs](../../src/image/image_view.rs) decodes on the same thread. This is existing Broot behavior.

**Event loop.** `App::run` in [app.rs](../../src/app/app.rs) draws, does pending tasks, then sleeps in `Dam::next` until a terminal event or a command sequence arrives. A finished background job does not wake it by itself.
Command sequences arrive on one channel (`tx_seqs`). The file watcher, the `--cmd` argument and the remote-control server all use it.

**Pending tasks and the Dam.** A panel can declare a pending task (`PanelState::get_pending_task`). `do_pending_tasks` runs it in a loop while no event is waiting.
[`Dam::select`](../../src/task_sync.rs) waits for a background result or a key press, whichever comes first. Git status works this way ([status_computer.rs](../../src/git/status_computer.rs)).
While a pending task waits, the sequence channel is **not** read: a watcher refresh or a `--send` command waits for the task to end.

**A trap in that hook (reproduced on Linux).** When a key interrupts `Dam::select`, the key is held inside the `Dam`, but `Dam::has_event` only looks at the channel.
`do_pending_tasks` then sees "no event" and, if the task is still pending, calls it again at once, in a loop that never handles the key.
A regression test shows `has_event` is false while an event is held. Existing tasks escape because they stop being pending when interrupted. A media task that stays pending would not.

**Drawing.** [`GraphicsManager`](../../src/graphics/mod.rs) picks one method:

| Method | Used for |
|---|---|
| Kitty graphics | Kitty, WezTerm, Ghostty, Rio, iTerm2 3.6.6 or later ([detect_support.rs](../../src/kitty/detect_support.rs)) |
| Sixel | Terminals that report it, only in builds with the optional `sixel` feature |
| Colored half blocks | Everything else |

Three details matter for media:

1. The Kitty and Sixel renderers remember images by **path** and size, so each picture needs its own path identity. The Kitty renderer also **reads the file itself** when the path ends in `.png`. A picture that only exists in memory must therefore get a path that does not end in `.png`.
2. Detecting the terminal's graphics support sends queries to the terminal, which is only safe while the input thread is parked. Broot does it right after handling an event, when `has_visible_image_preview` is true. A media preview has to count as an image preview from the moment it is created, or the first picture would trigger detection at drawing time, racing the input thread.
3. Command sequences do not take that detection path. An image shown first through `--cmd` relies on the check at startup. This is existing behavior.

## How FVM works today (verified, behavior only)

- **Frames.** ffmpeg takes a frame, trying a fast keyframe seek first and an exact seek second. It scales and pads to 16:9. Results are cached on disk by path and modification second.
- **Information.** ffprobe provides duration, size, resolution, video codec and frame rate, cached next to the frames.
- **Worker.** One background thread keeps only the newest request. A job can see that it has been superseded and stop. A job may publish an early result before the final one.
- **Processes.** Every ffmpeg process is registered, killed on cancel or exit, and killed as a whole process group. Unix only.
- **Scheduling.** A selection waits 80 ms before extraction starts, and later frames are prefetched. Filmstrip frames use a worker of their own and are skipped on rclone mounts.
- **Images.** A separate picker ("Zimage") shares the same engine through a small trait.
- **Playback.** mpv is started in its own detached window and keeps running when FVM quits. Resume positions are read from mpv's own files. Watched marks are an FVM file.
- **Interface.** FVM has its own ratatui screen, input loop and terminal handling. None of it can be used inside Broot.
- **No headless mode.** There is no option to write a thumbnail and exit.
- **Platform.** FVM does not compile on Windows: it uses Unix-only calls for process groups, waiting and sockets.

## The three strategies

| | 1. External generator | 2. Shared library from FVM | 3. Inside Broot's preview |
|---|---|---|---|
| Navigation stays responsive | **No**, through transformers | Yes, but still needs the work of 3 | Yes |
| Survives restarts | No (`TempDir`) | Yes | Yes (M2) |
| Filmstrip, scrubbing, resume | No | Yes | Yes (M3, M4) |
| Changes to Broot | None | Same as 3 | A few small ones |
| Changes to FVM | Needs a headless mode | **Large refactor** | None |
| Works on Windows | With plain ffmpeg | Not today | Deferred. Linux first, so no portable process runner is needed |
| Blocked by | Frozen interface | FVM is private and still changing its cache | Nothing technical |

**Strategy 1** is fine as a personal experiment with no code: a transformer that calls ffmpeg should show video frames today, freezing briefly on each new file (read in the code, not run). It cannot meet the rule that previews never block navigation.

**Strategy 2** is tidy but early. It does not remove any Broot work, it would change FVM (which is off limits), and a public program cannot depend on a private crate.

**Strategy 3** is decided. It still runs ffmpeg as a separate process, so a bad video cannot crash Afterglow.

## M1.1 design

The design was compared with Yazi, nnn, lf, fzf and btop afterwards. It holds, and later improvements are listed in [REFERENCE-ARCHITECTURE](REFERENCE-ARCHITECTURE.md).

Written after reading the source, and different from the first proposal in one respect: the first plan completed the preview through the pending-task hook and `Dam::select`.
That blocks the sequence channel for as long as the job runs (up to the job's timeout), so file watching and remote commands would stall, and it also depends on the `has_event` fix.
The chosen design does not wait in the main loop at all.

```text
selection moves ─► PreviewState::set_selected ─► Preview::Media (state: loading)
                                                    │  owns a Ticket
                                                    ▼
                      MediaEngine: one slot, newest request wins
                                                    │
                        worker thread: wait 150 ms, still newest?
                                                    │ generate (cancellable)
                                                    ▼
                    result ─► the ticket's own channel ─► wake the app
                                                    │
 tx_seqs: empty sequence ─► Dam::next wakes ─► redraw ─► view polls its ticket ─► picture
```

- **`crates/afterglow-media/src/`** contains the worker, generator and cancellation token. The terminal adapter stays in `src/media/view.rs`.
- **One engine, one worker, one slot.** `AppContext` owns the engine, as it owns `preview_transformers`. A new request replaces the one in the slot and cancels it. At most one job runs and one waits. Nothing else is queued, so the queue cannot grow.
- **Each request has its own result channel**, owned by the `Preview::Media` that asked for it. Replacing or dropping the preview drops the channel, which also cancels the job. A result can only reach the view that asked, so an old result cannot overwrite a newer selection. There is no shared "current request" to compare.
- **Waiting for the delay happens on the worker.** If the slot changes during the 150 ms, nothing is started. Fast scrolling starts no work.
- **Waking the interface.** When a job finishes, the worker sends the result, then sends an empty command sequence through the existing `tx_seqs` channel. `Dam::next` wakes, the loop redraws, and the view collects its result. No polling, no key press, no new internal command, no change to the main loop's structure. The wake is skipped when a sequence is already queued, as the watcher does.
- **Drawing stays in the view.** `MediaView` shows a loading line, an error line, or the picture through Broot's own `ImageView`, built from the already decoded image so the interface thread never decodes.
- **Shutdown.** `shutdown()` signals the worker and returns at once. Dropping the engine, which the application does on exit, then waits up to two seconds for the worker, so a running ffmpeg is killed and reaped before Broot ends. A job which ignores its cancellation costs those two seconds at exit, no more. A timeout does not guarantee that a child blocked on storage has exited.
- **Frames.** `crates/afterglow-media/src/frame.rs` runs ffmpeg for one PNG frame on its standard output, so there is no output file to leave behind. A picture is accepted when it decodes as a whole picture, whatever the exit status, because a damaged video can give a good frame and then an error. The size is read from the PNG header first: a picture over 8192 pixels either way, or over 16 million pixels, is refused before any decoding. Past the seek time or on any failure, one more attempt starts from the beginning of the file inside the same deadline. A missing ffmpeg, a program which cannot be run, a file which cannot be read, a damaged file, an unresponsive storage and a timeout each give their own panel message, and a cancelled job gives none. For a damaged file the message is the first line of ffmpeg's complaint that says something, without its address tag. The seek is a normal one, chosen by the comparison in [PERFORMANCE](PERFORMANCE.md#m12-seek-comparison-linux).
- **Child processes.** `crates/afterglow-media/src/process.rs` runs an external program in its own process group with a deadline, closed stdin and capped output. The child has an owner from the moment it is spawned. Cancellation, the deadline and a panic in the runner kill the whole group and reap the child. The leader is not reaped until the group has been killed, so a leader which exits before its descendants cannot free its group id for another process. The pipe readers poll a stop flag and are bounded: a process which left the group and keeps writing cannot keep a reader alive past the run, and it dies when it next writes to the closed pipe. A kill error other than "no such process" is reported, and the child is then killed on its own. A child which cannot be reaped within two seconds is handed to a background thread and counted, and with three of them stuck no new ffmpeg is started. Unix only.
- **Failure.** A panic in the generator becomes an error result and the worker survives. Broot's panic hook runs before the panic is caught and restores the terminal, so it skips that step for a panic on the worker thread (found in review, reproduced in a pseudo-terminal with `dev-media-sim`: before the change the hook left the alternate screen, after it the interface stays). A dead worker disconnects the ticket's channel and wakes the interface, so the view shows the error without another key press.
- **Routing.** In automatic mode, a path with a supported video extension goes to `Preview::Media`, unless a user transformer matched (it supplies an explicit mode) or the user chose a mode. Everything else is untouched. A transformer that succeeds wins. One that fails falls back to the media preview. A `:refresh` on the same file keeps the media preview and asks it to check itself, so a busy directory under the file watcher cannot restart it forever.
- **Sources.** `ThumbnailSource` provides generation and an optional identity check. The production generator is `FfmpegSource` (Unix only). Media routing is on by default and off with `media_previews: false` in the configuration. Builds with the development feature `dev-media-sim` use a two-second fake instead, and tests use their own sources.

- **Refresh and changed files (M1.2).** The view never looks at the file. The worker reads the file's size and modification time, with a time limit, on a helper thread (`crates/afterglow-media/src/probe.rs`), and returns them with the picture. A refresh asks the worker whether the file still has that version, with no selection delay. The old picture stays on screen while it checks. If the file changed, the worker makes the picture again and it replaces the old one. A refresh while a request is running is remembered, and the check starts when that request ends, so a change made after the job looked at the file is not missed. A failed preview is tried again on a refresh only once 10 s have passed since the failure was seen. A refresh inside that window, or a change which arrived while the failing request was running, is not dropped: the core remembers it and the engine's `wake_after` has the worker call the waker when the window ends, so the next redraw starts the retry. The wake-up is one replaceable deadline on the worker's own wait, owned by the session through a handle: dropping the session, starting the retry or shutting the engine down cancels it, and no thread sleeps for it. A waker which panics is caught on the worker thread, which the panic hook already exempts. At most one retry per window, and the last change is never lost. Helper threads which are blocked on an unresponsive mount are counted, and with four of them the storage is reported unresponsive and nothing new is tried. The M2 cache key reuses the same size and time. A replacement which keeps both the size and the modification time can go undetected.

The change to `Dam::has_event` is **not** needed by this design. It is kept as a separate commit with its regression test, because the hazard is real and a pending-task design (M3 timeline work, for example) would need it.

Upstream files expected to change are listed once, in [UPSTREAM](UPSTREAM.md#where-we-touch-broot).

## M1.2 design

The M1.2 behavior is described in the bullets of the M1.1 design above (frames, child processes, routing, refresh and changed files), because it fills in the generator and the view that M1.1 left as a seam. Measurements and checks are in [PERFORMANCE](PERFORMANCE.md#m12-and-m13-checks-on-linux).

## When to extract a shared library

Only when all of these are true:

1. Afterglow's media module has been stable for a full milestone.
2. FVM's owner wants FVM to use the same code, and its cache format has settled.
3. The same bug has had to be fixed in both places.
4. License and publication are decided.

Until then, keep the library local to Afterglow.

## Selected-file metadata in the single worker

A consumer that needs metadata selects with `PreviewSession::select_with_metadata`.
Ordinary thumbnail requests (including today's picture-only panel) start no ffprobe.
Submitting a second request from the view would cancel whatever is newest by then.
Instead the worker publishes the picture first, then probes under the same request
ID and cancellation token, without another debounce or queue entry. A separate
one-result channel lets the session keep the ticket after converting the frame.
Replacement, ticket drop and shutdown cancel both phases. Ignore buffered metadata
after replacement. Check the picture's file identity before and after probing.
A refresh takes priority. Keep completed facts for an unchanged file and resume
an interrupted probe if needed. A new picture clears the previous facts.

Keep a decodable frame even on decoder failure. A complete image can be validated
by decoding it. A truncated numeric field can still parse as a plausible duration
or size, so discard stdout on nonzero ffprobe exit. On success keep valid fields
independently. Metadata errors never replace the picture or trigger a frame retry.
