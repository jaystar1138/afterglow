# Reference architecture review

This is a study of how nine established programs solve problems Afterglow also has. It checks the [M1.1 design](ARCHITECTURE.md#m11-design) against them and lists what to borrow later. It changes no code.

Nothing here was copied. These programs are engineering references: we read how they behave and write our own code. See [Licenses](#licenses).

[SPEC.md](../../SPEC.md) stays the master specification. Every item below links back to a [FVM-PARITY](FVM-PARITY.md) row, a [ROADMAP](ROADMAP.md) milestone, or both.

## What was read

Each project was cloned and read on 2026-12-19. Commit ids are the ones inspected. File names are given so a reviewer can find the code. Line numbers are left out because they drift.

| Project | Commit | Language | License (read from its `LICENSE` file) | Depth |
|---|---|---|---|---|
| Broot (the base) | this repository | Rust | MIT | Full. See [ARCHITECTURE](ARCHITECTURE.md) |
| Yazi | `2e93ed7` (v26.9.1) | Rust, Tokio, Lua plugins | MIT | Deep: scheduler, preview, cache, adapter |
| nnn | `ffc8612` | C | BSD-2-Clause | Deep: traversal, spawn, preview FIFO |
| Ranger | `4bd20bb` | Python | GPL-3.0 | Preview script contract and loader |
| lf | `8b87802` | Go | MIT | Preview loop and preload |
| fzf | `24f082d` | Go | MIT | Preview process lifecycle |
| mpv | `af46702` | C | GPL-2.0 or later, LGPL for the library parts | Manual pages for resume and IPC only |
| Lazygit | `17c8c61` | Go | MIT | Context stack and refresh |
| btop | `d6bc536` | C++ | Apache-2.0 | Runner thread and shutdown |

How deep each one was read matters. Yazi and nnn were read closely. The other six were read for the one mechanism named in the table, not end to end. A claim about any of them outside that mechanism is not made here.

## The result in short

1. **The M1.1 design holds.** The reference programs that run previews off the interface thread (Yazi, lf, fzf) share three habits: the newest selection wins, an old job is cancelled and not merely ignored, and a result is accepted only if it still belongs to what is selected. M1.1 does all three, and does the third more strictly than any of them (see R1). No change to M1.1 is recommended.
2. **No async runtime is needed.** Yazi uses Tokio because it is a plugin host with many job kinds. Afterglow has one job kind today and a small fixed number planned. Plain threads with one condition variable meet every budget so far. See R10.
3. **The best things to borrow come later**, in M1.2 and M2: cheap ffmpeg flags, process groups, a better cache key, decode limits. They are listed in [the top five](#top-five-improvements).

## How to read a record

Every recommendation has the ten fields asked for: source, files, problem, Afterglow today, improvement, benefit, cost, license, milestone, decision.

Classes:

- **Adopt now.** Already in M1.1, or needs no more than a small edit to it.
- **Adapt during M1.** Fits M1.2 or M1.3.
- **Adapt during M2–M4.** Needs the cache, the panel or playback first.
- **Defer.** Wait for core stabilization (M5).
- **Reject.** Not needed, or it conflicts with a principle.

---

## Responsiveness and cancellation

### R1. A result may only reach the selection that asked for it

| Field | |
|---|---|
| Source | Yazi |
| Files | `yazi-core/src/tab/preview_mut.rs`, `yazi-actor/src/mgr/update_peeked.rs`, `yazi-core/src/tab/preview_sig.rs` |
| Problem | A slow preview for file A must not appear after the user has moved to B |
| Yazi does | Each peek gets a fresh cancellation scope and cancels the previous one. A finished result is applied only if its URL is still the hovered one and its scope is not cancelled |
| Afterglow today | Each request returns a ticket that owns its own one-slot result channel and cancel token. Dropping the ticket cancels the job and removes it from the queue. A result can only be read through the ticket that asked, so there is no shared "current result" to overwrite. Tests: `an_older_result_never_reaches_a_newer_request`, `moving_between_videos_keeps_only_the_newest_request` |
| Improvement | None. Our structure removes the need for the identity check Yazi performs at apply time |
| Benefit | Already realized |
| Cost | None |
| License | MIT. Behavior only |
| Milestone | M1.1 |
| Decision | **Adopt now** (done) |
| Cross-reference | [ROADMAP M1.1](ROADMAP.md#m11-asynchronous-preview-infrastructure), [FVM-PARITY](FVM-PARITY.md) PF-01 |

### R2. Wait briefly before starting work

| Field | |
|---|---|
| Source | Yazi, FVM, fzf |
| Files | Yazi `yazi-plugin/preset/plugins/video.lua` (`image_delay`, default 30 ms) and `yazi-config/preset/yazi-default.toml`; fzf `src/terminal.go` (a delayed-preview timer) |
| Problem | Holding the down arrow selects dozens of files a second. Starting a job for each wastes CPU and spawns processes that are cancelled at once |
| Afterglow today | The worker waits 150 ms (`SELECTION_DELAY`) and starts only the newest request. Tests: `a_request_made_during_the_delay_starts_nothing`, `rapid_requests_keep_one_thread_and_one_waiting_job` |
| Improvement | Yazi waits 30 ms and FVM about 80 ms, so 150 ms is conservative. Make it a setting and measure in M1.3 on real ffmpeg. For slow storage a longer delay is right |
| Benefit | Less wasted work on scroll; a faster first thumbnail when the user stops |
| Cost | A constant and one setting |
| License | MIT. Behavior only |
| Milestone | M1.3 (tune), settings in M2 |
| Decision | **Adopt now** (done); tune in **Adapt during M1** |
| Cross-reference | [SPEC settings](../../SPEC.md#proposed-settings), [PERFORMANCE budgets](PERFORMANCE.md#budgets-proposed) |

### R3. Coalesce requests, keep only the newest

| Field | |
|---|---|
| Source | lf, fzf |
| Files | lf `nav.go` (`previewLoop` drains `previewChan` to the last path); fzf `src/terminal.go` (a version number on each preview request, with a request box that keeps the latest) |
| Problem | A queue of stale requests grows during fast navigation |
| Afterglow today | One slot, not a queue. A new request replaces the waiting one. A running job is cancelled by the new request |
| Improvement | None. lf's channel holds 1024 requests and drains it; ours never holds more than one |
| Benefit | Work is bounded by construction, not by a limit someone must remember |
| Cost | None |
| License | MIT. Behavior only |
| Milestone | M1.1 |
| Decision | **Adopt now** (done) |
| Cross-reference | [SPEC performance](../../SPEC.md#performance-and-acceptance), FVM-PARITY PF-02 |

### R4. Kill the child process, not just the thread

| Field | |
|---|---|
| Source | fzf, nnn, FVM |
| Files | fzf `src/terminal.go` (`killPreview`, `cancelPreview`, a kill channel per preview process); nnn `src/nnn.c` (`spawn` with flags such as `F_NOWAIT`, which forks twice and calls `setsid`) |
| Problem | Cancelling a Rust thread does not stop an ffmpeg it started. A cancelled job could leave a decoder running |
| Afterglow today | Nothing yet, since M1.1 has no child process. `CancelToken` is the hook M1.2 will use |
| Improvement | In M1.2, start ffmpeg in its own process group on Unix, wait for it in a loop that also checks the cancel token and a timeout, and kill the group on cancel. The three references agree on this. Windows is deferred |
| Benefit | No orphan decoders after fast scrolling. Meets the "every external process has an owner, a timeout and a way to be cancelled" rule in [AGENTS.md](../../AGENTS.md) |
| Cost | About 80 lines of Unix-only code. Needs `std::os::unix::process::CommandExt::process_group` (stable, so no new dependency) |
| License | Behavior only. No code copied from any of them |
| Milestone | M1.2 |
| Decision | **Adapt during M1** |
| Cross-reference | [MEDIA-ENGINE](MEDIA-ENGINE.md), FVM-PARITY PF-01 |

### R5. Stop long loops cooperatively

| Field | |
|---|---|
| Source | nnn |
| Files | `src/nnn.c`: a global `interrupt` flag checked in directory-reading loops |
| Problem | A slow directory on a network mount cannot be cancelled by killing a thread safely |
| Afterglow today | `CancelToken` is checked by the job. Broot's own directory loading already uses `Dam`, which is the same idea |
| Improvement | None needed. M1.2 must poll the token while waiting on ffmpeg (see R4) |
| Benefit | Already realized for jobs |
| Cost | None |
| License | BSD-2-Clause. Behavior only |
| Milestone | M1.1 |
| Decision | **Adopt now** (done) |
| Cross-reference | [UPSTREAM](UPSTREAM.md) (`Dam`) |

### R6. Do not start work for files nobody selected

| Field | |
|---|---|
| Source | lf, Yazi, Ranger |
| Files | lf `nav.go` (`preload`, off by default, fills neighbors above and below the cursor); lf `doc.md` (`preload` option); Yazi `yazi-config/preset/yazi-default.toml` (`suppress_preload`); Ranger `ranger/core/loader.py` |
| Problem | Preloading neighbors makes scrolling feel faster on local disks and costs reads on slow ones |
| Afterglow today | Nothing is read until a file is selected. This matches the rule on [network storage](../../AGENTS.md) |
| Improvement | A later, optional setting: preload the next and previous file, only on local filesystems, only when idle. Keep it off for network mounts, as lf and Yazi do by default |
| Benefit | Faster feel on local disks |
| Cost | Moderate. Needs the priority queue (R9) and mount detection |
| License | MIT, MIT, GPL-3.0. Behavior only. Ranger is GPL, so nothing of its code may enter an MIT tree |
| Milestone | M2 to M4 |
| Decision | **Adapt during M2–M4** as an off-by-default option |
| Cross-reference | FVM-PARITY PF-05, [PERFORMANCE slow storage](PERFORMANCE.md#slow-storage-proposed) |

### R7. Show "loading" only after a short pause

| Field | |
|---|---|
| Source | fzf |
| Files | `src/terminal.go` (`printPreviewDelayed`, spinner shown only if the preview is slow) |
| Problem | A loading label that flashes for 20 ms looks like flicker |
| Afterglow today | "Loading preview..." is drawn from the first frame. The worker already waits 150 ms, so a cached or quick result still shows the label for that time |
| Improvement | Cheap option: draw nothing for the first part of the wait. Not recommended yet. Real thumbnails will take 100 to 450 ms ([PERFORMANCE](PERFORMANCE.md)), so the label will show nearly always, and an empty pane is worse than a label. Revisit when a cache makes hits instant |
| Benefit | Small |
| Cost | Small |
| License | MIT. Behavior only |
| Milestone | M2, after the cache exists |
| Decision | **Defer** (revisit in M2) |
| Cross-reference | SPEC [panel](../../SPEC.md#panel-and-controls) |

---

## Thumbnails and cache

### R8. Make the ffmpeg call cheap

| Field | |
|---|---|
| Source | Yazi |
| Files | `yazi-plugin/preset/plugins/video.lua` |
| Problem | A thumbnail should cost one keyframe decode, not a full decode with every stream |
| Yazi does | Reads the duration with ffprobe and skips cover art (`attached_pic`). Seeks by percent of the duration, 5 percent by default and never past 95 percent. Runs ffmpeg with one thread, no audio, no subtitles, no data streams, and `-skip_frame nokey`. Scales down to the pane width with a fast filter. Checks that the output file is not empty |
| Afterglow today | M1.2 is implemented in draft PRs. Afterglow seeks to 10 seconds with a normal seek, retries from zero, and does not pad. FVM seeks to 20 seconds, then refines, and pads to 16:9 |
| Improvement | Use `-an -sn -dn` in M1.2. **One decoder thread (`-threads 1`) is a trade, not a free win:** on 1080p H.264, VP9 and MKV clips here it cut CPU time by about a quarter (744 to 549 ms) and almost doubled the wait (about 300 to 550 ms). Start with the default and decide in M1.3 against a CPU budget. **Do not rely on `-skip_frame nokey`.** On a clip with a single keyframe at the start (a screen recording, a short or low frame rate clip) `-ss 20 -skip_frame nokey` exits with status 0 and writes zero bytes. This was found by Codex's validation branch and reproduced here (FFmpeg 6.1.1, 24 s clip at 5 fps, one keyframe: 0 bytes with the flag, 22,887 bytes without). Keep FVM's seek time and short-clip fallback. Always check that the output decodes to a picture, and on an empty result retry once, at the start of the file, within the same deadline. Measure the fast keyframe path against normal seeking on long real clips before choosing it. [Baseline numbers](PERFORMANCE.md) show 75 to 454 ms |
| Benefit | Lower CPU per thumbnail, fewer threads competing with the interface |
| Cost | Low. Command-line flags only |
| License | MIT. Behavior only. The flags are ffmpeg's own and are not Yazi's code |
| Milestone | M1.2 |
| Decision | **Adapt during M1** |
| Cross-reference | FVM-PARITY VP-01, VP-03, VP-09 |

### R9. Include more than the path in the cache key

| Field | |
|---|---|
| Source | Yazi, FVM |
| Files | Yazi `yazi-core/src/tab/preview_sig.rs` (key covers URL, file stat, mime type, preview area) and `yazi-plugin/src/utils/cache.rs`; FVM behavior in [FVM-PARITY](FVM-PARITY.md) VP-10 |
| Problem | A file replaced in place, or a resized pane, must not show an old frame |
| Afterglow today | No cache yet. The M1.1 refresh guard compares the path only. If a video file is replaced while selected, its preview does not restart until selection changes |
| Improvement | Key the cache by path, size, modification time, requested frame time and output size. Use the same key in memory so a refresh restarts the job only when the key changed. Hash with a stable 128-bit hash |
| Benefit | Correct invalidation, and no redundant job on every watcher refresh |
| Cost | Medium. The key type is small, but it must be decided before M2's cache format |
| License | MIT. Behavior only |
| Milestone | M2 (the in-memory guard may land in M1.3) |
| Decision | **Adapt during M2–M4** |
| Cross-reference | [SPEC storage](../../SPEC.md#preview-lifecycle-and-storage), FVM-PARITY VP-10, PF-04 |

### R10. Keep the cache bounded

| Field | |
|---|---|
| Source | Yazi (counter-example), FVM |
| Files | Yazi `yazi-plugin/src/utils/cache.rs` and the `ya cache clear` command |
| Problem | A thumbnail cache that only grows fills a disk |
| Yazi does | Writes files into the cache folder and never prunes them in the running program. The only cleanup is a manual command that removes the folder |
| Afterglow today | Nothing yet |
| Improvement | Follow SPEC and FVM instead: a size limit with oldest-first pruning down to 90 percent. Prune off the interface thread, at start and after writes. Do not copy Yazi here |
| Benefit | A cache users do not have to think about |
| Cost | Medium |
| License | MIT. Behavior only |
| Milestone | M2 |
| Decision | **Adapt during M2–M4**; Yazi's approach is **Reject** |
| Cross-reference | SPEC 500 MB default, FVM-PARITY PF-04 |

### R11. Limit image decoding

| Field | |
|---|---|
| Source | Yazi |
| Files | `yazi-config/preset/yazi-default.toml` (`image_alloc` 512 MB, `image_bound` 10000 by 10000), `yazi-adapter/src/image.rs` (limits passed to the decoder) |
| Problem | A crafted or huge image can use gigabytes of memory in the preview |
| Afterglow today | Broot's image preview has no decode cap of its own. FVM caps native decoding at 100 megapixels |
| Improvement | In the M3 image work, set decoder limits (allocation and dimensions) before decoding, and fail with a one-line message. Do the same to any image Afterglow reads for a thumbnail |
| Benefit | A bounded memory use with hostile input |
| Cost | Low. The `image` crate already supports limits, so no new dependency |
| License | MIT. Behavior only |
| Milestone | M1.2 for video frames (they are our own ffmpeg output, so low risk), M3 for image files |
| Decision | **Adapt during M2–M4** |
| Cross-reference | FVM-PARITY IM-04 |

### R12. A job queue with priorities, still on plain threads

| Field | |
|---|---|
| Source | Yazi |
| Files | `yazi-scheduler/src/scheduler.rs`, `worker.rs`. Separate queues per job kind with priorities high, normal and low, and a worker count per kind (defaults: file 3, plugin 5, preload 2) |
| Problem | M3 adds contact sheets and filmstrips next to the one selected-file thumbnail. They must never delay it |
| Afterglow today | One slot, one worker. Correct for one job kind |
| Improvement | When the second job kind arrives, replace the one slot with a small fixed set of slots, one per kind, served in priority order by the same worker or a second one, using the same mutex and condition variable. Keep the worker count constant, set at start. Do not add a general scheduler |
| Benefit | The selected file's thumbnail always goes first. Work stays bounded |
| Cost | Medium. A rewrite of `worker.rs` internals only. `MediaTicket` and `MediaView` do not change |
| License | MIT. Behavior only |
| Milestone | M3, when filmstrips arrive |
| Decision | **Adapt during M2–M4** |
| Cross-reference | SPEC [performance](../../SPEC.md#performance-and-acceptance), FVM-PARITY VP-04, VP-05, VP-08 |

### R13. Send partial results in batches

| Field | |
|---|---|
| Source | Yazi |
| Files | `yazi-shared` (`Throttle`, `Debounce`) |
| Problem | A contact sheet built frame by frame would redraw nine times |
| Afterglow today | One result per ticket |
| Improvement | For VP-08, let a job send more than one value on its ticket, and have the view show the latest. Wake the interface at most once per batch. `sequence_waker` already skips a wake when one is waiting |
| Benefit | Progressive loading without redraw storms |
| Cost | Low to medium |
| License | MIT. Behavior only |
| Milestone | M3 |
| Decision | **Adapt during M2–M4** |
| Cross-reference | FVM-PARITY VP-08 |

---

## Terminal graphics

### R14. Detect the terminal before the first image

| Field | |
|---|---|
| Source | Yazi |
| Files | `yazi-adapter` (`image_show` waits for the emulator probe to finish before drawing) |
| Problem | Sending graphics before the terminal's support is known corrupts the screen or shows nothing |
| Afterglow today | Broot detects support while its input thread is parked, right after an event is handled and an image preview is visible. A media preview reports the image mode from creation so detection runs before the first image arrives. Tested: `a_media_preview_counts_as_an_image_preview_so_graphics_are_detected_in_time` |
| Improvement | None |
| Benefit | Already realized. Confirms the M1.1 finding |
| Cost | None |
| License | MIT. Behavior only |
| Milestone | M1.1 |
| Decision | **Adopt now** (done) |
| Cross-reference | [ARCHITECTURE](ARCHITECTURE.md#m11-design), [platform order](DECISIONS.md) |

### R15. A pluggable image back end

| Field | |
|---|---|
| Source | Yazi (drivers for Kitty, iTerm2, Sixel, Ueberzug, chafa) and Ranger (`preview_images_method`) |
| Files | `yazi-adapter`; `ranger/config/rc.conf` |
| Problem | Terminals differ in how they show images |
| Afterglow today | Broot supports Kitty graphics and, behind a build feature, Sixel. Detection is by environment variables. It is disabled on non-Unix |
| Improvement | None for now. Linux with Kitty is the reference, WezTerm and Ghostty secondary, Konsole for Sixel. Extra drivers (iTerm2, Ueberzug, chafa) are not needed |
| Benefit | None yet |
| Cost | High and unneeded |
| License | MIT, GPL-3.0 |
| Milestone | none |
| Decision | **Reject** |
| Cross-reference | [platform order](DECISIONS.md), SPEC |

---

## Efficiency

### R16. Budget memory and idle CPU, and measure them

| Field | |
|---|---|
| Source | nnn |
| Files | `README.md` (about 150 KB binary, under 3.5 MB resident, "disk-IO sensitive"), `src/nnn.c` (minimal redraw, compile-time removal of features) |
| Problem | Without a number, memory and idle CPU creep up |
| Afterglow today | [PERFORMANCE](PERFORMANCE.md) has budgets for latency and CPU. It has no resident memory figure and no binary size figure |
| Improvement | Record resident memory at idle and after 1,000 selections, and the release binary size, next to the Broot baseline in every milestone. Do not chase nnn's figures: Broot is a different class of program. The point is to catch growth |
| Benefit | Regressions show up in a table |
| Cost | Low |
| License | BSD-2-Clause. Behavior only |
| Milestone | M1.3 (first numbers go in with M1.1's measurements) |
| Decision | **Adapt during M1** |
| Cross-reference | PERFORMANCE budgets |

### R17. Compile out what a build does not need

| Field | |
|---|---|
| Source | nnn |
| Files | `src/nnn.c` and `Makefile` (feature macros such as `NOFIFO`) |
| Problem | Unused features cost size and attack surface |
| Afterglow today | `dev-media-sim` is a Cargo feature. Sixel is a Cargo feature upstream |
| Improvement | Keep ffmpeg and mpv code behind plain runtime checks, not features, until a need shows up. A "media off" switch can be a runtime setting |
| Benefit | None yet |
| Cost | Adds build combinations to test |
| License | BSD-2-Clause |
| Milestone | none |
| Decision | **Reject** for now |
| Cross-reference | AGENTS.md "no new abstraction without a present need" |

### R18. Shut down without waiting

| Field | |
|---|---|
| Source | btop |
| Files | `src/btop.cpp` (`clean_quit` stops the runner thread and joins it with a five-second limit; `Runner::stop`) |
| Problem | Quitting must not hang on a worker |
| Afterglow today | `MediaEngine::shutdown` cancels the running job and tells the worker to exit. It does not join the thread, so quit never waits. Tests: `shutdown_cancels_the_job_and_stops_the_worker_without_waiting_for_it` |
| Improvement | None. btop waits up to five seconds. Ours waits zero. When M1.2 adds ffmpeg children, the group kill in R4 must run inside `shutdown` so no child outlives the program |
| Benefit | Already realized for threads |
| Cost | None |
| License | Apache-2.0. Behavior only |
| Milestone | M1.1, extended in M1.2 |
| Decision | **Adopt now** (done) |
| Cross-reference | ROADMAP M1.1 acceptance |

### R19. Wake a worker with a semaphore, not a timer

| Field | |
|---|---|
| Source | btop |
| Files | `src/btop.cpp` (`thread_wait`, `thread_trigger` on a semaphore) |
| Problem | Polling burns CPU |
| Afterglow today | The worker sleeps on a condition variable. The interface wakes through Broot's own channel with an empty command. No timers. Test: `a_finished_job_wakes_the_event_loop_without_any_key_press` |
| Improvement | None |
| Benefit | Idle CPU stays near zero (to be measured, see [PERFORMANCE](PERFORMANCE.md)) |
| Cost | None |
| License | Apache-2.0. Behavior only |
| Milestone | M1.1 |
| Decision | **Adopt now** (done) |
| Cross-reference | SPEC acceptance: idle CPU |

### R20. Tokio or another async runtime

| Field | |
|---|---|
| Source | Yazi |
| Files | The whole workspace. Tokio is a core dependency |
| Problem | Yazi needs to run many kinds of tasks and plugin code concurrently |
| Afterglow today | Plain threads, standard channels, one mutex and one condition variable. Broot is itself thread-based and synchronous |
| Improvement | None. The rule from the owner is to add a runtime only for a concrete need with a measured benefit. There is none: one worker, one slot, no network I/O in Rust |
| Benefit | Keeps the dependency list and the compile time unchanged, and keeps the upstream merge small |
| Cost | A runtime would be a large change to Broot's design |
| License | MIT |
| Milestone | none |
| Decision | **Reject** |
| Cross-reference | DECISIONS (no new dependency), AGENTS.md |

---

## Customization and interface

### R21. User-supplied preview scripts

| Field | |
|---|---|
| Source | Ranger, lf, Yazi |
| Files | Ranger `ranger/data/scope.sh` and `rc.conf` (a preview script returns an exit code that says "text", "image" or "none"); lf `doc.md` (`previewer`, `cleaner`); Yazi plugins |
| Problem | Users want to preview formats the program does not know |
| Afterglow today | Broot's `preview_transformers` already run a user command and show its text or image output. A matching transformer takes priority over the media preview. Documented in [MEDIA-ENGINE](MEDIA-ENGINE.md#interaction-with-preview-transformers) and tested |
| Improvement | Do not add a second mechanism. Later, let a transformer produce a thumbnail through the same worker so it also stops being run on the interface thread. That is an upstream-behavior change and needs the owner's review first |
| Benefit | A slow transformer no longer freezes the interface |
| Cost | Medium, and touches upstream behavior |
| License | GPL-3.0 (Ranger), MIT. Behavior only; Ranger's `scope.sh` is GPL and must not be copied |
| Milestone | M5 |
| Decision | **Defer** |
| Cross-reference | DECISIONS, UPSTREAM |

### R22. Context-sensitive shortcuts

| Field | |
|---|---|
| Source | Lazygit |
| Files | `pkg/gui/context.go` (a stack of contexts with push, pop and replace; each context owns its key bindings), `pkg/gui/controllers/helpers/window_arrangement_helper.go` |
| Problem | The same key must mean seek in the media panel and something else in the tree |
| Afterglow today | Broot verbs can already be limited to panel types (`Verb::panels`, `PanelStateType`) and keys are set in the user's configuration |
| Improvement | Define the media controls as ordinary Broot verbs restricted to the preview panel when the media panel exists in M3. Do not add a context stack |
| Benefit | Fits upstream's configuration and key system, with no new input layer |
| Cost | Low |
| License | MIT. Behavior only |
| Milestone | M3 |
| Decision | **Adapt during M2–M4** |
| Cross-reference | SPEC [panel and controls](../../SPEC.md#panel-and-controls), FVM-PARITY VP-07 |

### R23. Refresh in scopes, in the background

| Field | |
|---|---|
| Source | Lazygit |
| Files | `pkg/gui/controllers/helpers/refresh_helper.go` (a refresh names the parts to reload, runs them in parallel, and can be sync or async) |
| Problem | Reloading everything after each event is slow |
| Afterglow today | Broot already reloads by `:refresh`, and the M1.1 guard keeps a running media job across a refresh of the same file |
| Improvement | None |
| Benefit | None |
| Cost | n/a |
| License | MIT |
| Milestone | none |
| Decision | **Reject** |
| Cross-reference | n/a |

### R24. Drawing: build one string, redraw what changed

| Field | |
|---|---|
| Source | btop |
| Files | `src/btop_draw.cpp` (output is built as one string per box and written once) |
| Problem | Many small terminal writes flicker |
| Afterglow today | Broot owns rendering and writes through its own buffered writer. Media code never writes to the terminal |
| Improvement | None. This is the TUI redesign that is out of scope until M6 |
| Benefit | n/a |
| Cost | n/a |
| License | Apache-2.0 |
| Milestone | M6 |
| Decision | **Defer** |
| Cross-reference | ROADMAP M6, [AGENTS.md](../../AGENTS.md) ("Broot owns the terminal") |

---

## Playback

### R25. Resume through mpv itself

| Field | |
|---|---|
| Source | mpv |
| Files | Manual pages `DOCS/man/options.rst` (`--save-position-on-quit`, `--watch-later-dir`, `--resume-playback`, `--resume-playback-check-mtime`) and `DOCS/man/ipc.rst` (`--input-ipc-server`, the JSON commands `get_property` and `observe_property`, a request id on each command, Unix sockets and Windows named pipes) |
| Problem | Afterglow must start playback at the right place and know where it stopped |
| FVM does | Passes the saved-position option and reads mpv's own resume files |
| Afterglow today | Not started |
| Improvement | Use mpv as a separate program. Pass `--save-position-on-quit`, and read the position from mpv's resume file at the point the file list is drawn, or ask a running mpv for `time-pos` over IPC. Add `--resume-playback-check-mtime` so a replaced file does not resume midway. Either way, nothing of mpv is linked in |
| Benefit | Resume works with the user's existing mpv configuration |
| Cost | Medium. The resume file's format is mpv's and could change, so read it defensively and fall back to "no position" |
| License | GPL-2.0 or later. We run the program and talk to it. We link nothing and copy nothing. The licenses do not reach Afterglow's MIT code through a subprocess |
| Milestone | M4 |
| Decision | **Adapt during M2–M4** |
| Cross-reference | FVM-PARITY MP-01 to MP-06, DECISIONS item 1 |

---

## Top five improvements

Ranked by benefit against effort. None changes M1.1.

1. **Owned, time-limited ffmpeg children and a checked result (R4, R8), M1.2.** The biggest gain for the least work. Start ffmpeg with no audio, kill its process on cancel, timeout or quit, and accept the picture only if it decodes, with one retry from the start of the file. Without it, fast scrolling would leave decoders running, and some clips would show nothing at all.
2. **Measure memory and idle CPU in every milestone (R16), M1.3.** An hour of work. It is what keeps the program light, which is nnn's real lesson.
3. **Decode limits on images (R11), M1.2 and M3.** A few lines using the `image` crate we already have. It stops a hostile file from using gigabytes.
4. **A cache key that includes size, modification time and output size, and a size-limited cache (R9, R10), M2.** Without it, a replaced file shows an old frame and the cache grows forever, which is exactly what Yazi's cache does today.
5. **A small priority queue for the second job kind (R12), M3.** Needed only once filmstrips exist. It keeps the selected thumbnail first and keeps the thread count fixed, with no async runtime.

Honorable mention: mpv resume through its own options and IPC (R25) is the right design for M4 but is not urgent.

## What was checked against M1.1

| Question | Answer | Where |
|---|---|---|
| Does M1.1 cancel stale work? | Yes, by cancel token on drop and on supersede | R1, R3 |
| Is a stale result possible? | No. Results are read only through the owning ticket | R1 |
| Is queue growth possible? | No. One slot | R3 |
| Is polling used? | No. Condition variable and one channel wake | R19 |
| Does quit wait? | No | R18 |
| Is a runtime needed? | No | R20 |
| Does a missing step block M1.2? | No. The `ThumbnailSource` trait takes a path and a cancel token and returns an image. Real ffmpeg replaces the simulated source without changing the worker or the view | ARCHITECTURE |

**One gap found.** The refresh guard compares the path only (R9). A video replaced in place while it is selected keeps its old preview until the selection moves. Before M2 that is acceptable, since it is rare and harmless. It is recorded here and not fixed, because M1.1 is not to grow.

## Licenses

| Project | License | What we do |
|---|---|---|
| Yazi, lf, fzf, Lazygit | MIT | Read the behavior. Copy nothing. MIT would allow code with a notice, but the owner's rule is not to copy third-party source without review |
| nnn | BSD-2-Clause | Same |
| btop | Apache-2.0 | Same. Apache code would also bring a patent clause and notice duties |
| Ranger | GPL-3.0 | Behavior only. GPL code cannot go into an MIT tree |
| mpv | GPL-2.0 or later, LGPL parts | Run as a separate program. No linking, no copied code |

Flags and commands such as ffmpeg's `-skip_frame nokey` are ffmpeg's own interface, not any of these projects' code. Licenses were read from each project's `LICENSE` file on the date above. Any decision to bring in code needs the owner's review first.

## Review of Codex's validation branches

Reviewed on 2026-12-19, before any design of real frame extraction. The branches are `codex/media-validation` (`b98e91e1`), `codex/preview-research` (`82a841fb`) and `codex/media-fixtures` (`66c2b29e`), all based on `1f3abd5`, before this work existed. Nothing in them was modified or merged here. Where a result could be checked in this container it was.

| Finding in Codex's branches | Checked here | Effect on the plan |
|---|---|---|
| A successful FFmpeg exit can leave zero bytes. A keyframe-only seek on a clip with sparse keyframes gives nothing | **Reproduced.** 0 bytes with `-skip_frame nokey`, 22,887 without, exit status 0 both times | R8 corrected above. M1.2 must decode-check the output and fall back once |
| Cancelling an owned child is fast: about 1 ms right after launch, 3 to 8 ms later, reaped every time | **Reproduced** with `lifecycle.py`: median 1.1, 3.3, 3.3, 3.3 ms, maximum 7.5 ms, ten runs each | Kill and reap is cheap, so a short deadline for cleanup at quit is realistic |
| Dropping a Rust `Child` neither stops nor reaps it. A fire-and-forget shutdown needs its own cleanup path | Agrees with R4 and R18. In M1.1 there is no child yet. `MediaEngine::shutdown` is where the kill must go | M1.2 task: shutdown signals, then waits a short bounded time for the child to be reaped. Test a blocked mount separately |
| Check the cache on the worker before the 150 ms delay | Not tested (no cache yet). Sound: the current design waits first, which would make every cache hit cost 150 ms against a 100 ms budget | M2 task, recorded in R9 |
| Give the renderer a distinct path for each frame, because the Kitty and Sixel renderers cache by path | Already done in M1.1 (`picture_id` adds a request number, never ends in `.png`). Real Kitty showed the correct picture after A → B → A and after rapid changes | Nothing to change. Keep the rule for M1.2 |
| 4K H.264 at normal seek takes 301 ms median, so 150 ms of delay leaves little of a 500 ms target | Not reproduced (the 4K clip was not generated here). Noted | Measure the whole path in M1.3 on long real files |
| The benchmark tables use synthetic clips | Agrees. Both groups of numbers say so | Treat as shape, not as product figures |

Disagreement: none of substance. Differences of emphasis. Codex prefers normal seek first and zero as the fallback. FVM, and the first version of R8, prefer a fast keyframe seek then an exact one. Proposed for the M1.2 design, for review: start from Codex's order, since the empty result is a hard failure and the cost difference is small on the four clips measured, and keep FVM's seek time and short-clip rule. Not decided.

**File overlap.** `codex/preview-research` creates `docs/afterglow/REFERENCE-ARCHITECTURE.md`, the same path as this file, with different content. The two will conflict when both are merged. Suggested order, for the owner and Codex to agree: this file stays at this path because the owner named it. Codex's branch keeps its text under a new name such as `PREVIEW-STRATEGY-REVIEW.md`, and both link to each other. Nothing was changed on Codex's branch.

## What this review did not do

- It did not run any of these programs. It read source and manuals.
- It did not measure them. Yazi's thumbnail time and nnn's memory figure are the projects' own claims or defaults, not Afterglow's measurements.
- Ranger, lf, fzf, mpv, Lazygit and btop were read only for the mechanisms named above.
- Nothing here was tested on Windows or in a terminal other than the Linux container.
