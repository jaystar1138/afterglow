# Architecture

Reviewed 2026-12-18 by reading the source: Broot at `6b2e5092`, FVM at `8c83d897`.
**Verified** means read in the code or run. **Proposed** means a design nobody has built yet.
FVM is a private repository, so its paths are named here but cannot be opened by the public.

## Summary

Build media previews **directly into Broot's preview panel, from a separate module** (strategy 3), bringing over only the FVM logic that is needed.
Broot's configurable preview transformers are not enough: they freeze the interface while they work.
A shared library can come later, if two programs really need it.

## How Broot works today (verified)

**Preview panel.** [`PreviewState`](../../src/preview/preview_state.rs) is kept while the selection moves.
`AppPanelsAndInputs::update_preview` in [app_panels.rs](../../src/app/app_panels.rs) calls `PreviewState::set_selected`, which builds a [`Preview`](../../src/preview/preview.rs): an enum of `Dir`, `Image`, `Text`, `Hex`, `Tty`, `Diff`, `ZeroLen` and `IoError`.

**Videos today.** `Preview::new` tries an image, then text, then falls back to hex. A video has no useful preview.

**Transformers block.** [`PreviewTransformer::transform`](../../src/preview/preview_transformer.rs) runs an external command with `process.spawn().and_then(|mut p| p.wait())`.
It is called from `set_selected`, on the interface thread, with no timeout and no cancel. Results live in a `TempDir` and are lost on exit.

**Image decoding also blocks.** `ImageView::new` in [image_view.rs](../../src/image/image_view.rs) decodes on the same thread. This is existing Broot behavior.

**Event loop.** `App::run` in [app.rs](../../src/app/app.rs) draws, does pending tasks, then sleeps in `Dam::next` until a terminal event or a command sequence arrives.
A finished background job does not wake it by itself.

**The useful hook.** A panel can declare a pending task (`PanelState::get_pending_task`). For previews this leads to `Preview::is_partial` and `Preview::complete_loading(con, dam)`.
[`Dam::select`](../../src/task_sync.rs) waits for either a background result or a key press, whichever is first. Git status already works this way ([status_computer.rs](../../src/git/status_computer.rs)).

**A trap in that hook.** When a key interrupts `Dam::select`, the key is stored in `in_dam`, but `Dam::has_event` only looks at the channel.
`do_pending_tasks` then sees "no event" and, if the task is still pending, calls it again at once, in a busy loop that never handles the key.
Existing tasks escape because they stop being pending when interrupted. A media job would not.
A throwaway test reproduced the mismatch; making `has_event` also check `in_dam` fixed it, with all 176 upstream tests still passing. The change is *not* in this repository.

**Drawing.** [`GraphicsManager`](../../src/graphics/mod.rs) picks one method:

| Method | Used for |
|---|---|
| Kitty graphics | Kitty, WezTerm, Ghostty, Rio, iTerm2 3.6.6 or later ([detect_support.rs](../../src/kitty/detect_support.rs)) |
| Sixel | Terminals that report it, only in builds with the optional `sixel` feature |
| Colored half blocks | Everything else |

The Kitty and Sixel renderers remember images by *path* and size. Two frames of one video must therefore be handed over under different paths: use the cached frame's path, never the video's.

## How FVM works today (verified)

- **Extraction** (`src/thumb/`): `thumbnail`, `frame_at`, `strip_frame_at` and `sheet` run ffmpeg; `info_cancellable` runs ffprobe. Results are cached on disk.
- **Workers** (`src/worker.rs`): `Worker` keeps only the newest request. `JobCtx::is_cancelled` turns true once a newer one arrives.
- **Processes** (`src/proc.rs`): `Registry` owns every ffmpeg process and kills whole process groups. Unix only.
- **Scheduling** (`src/browse/preview.rs`): `Engine` waits 80 ms on a selection before extracting, and prefetches later. It is private to the crate.
- **Images** (`src/image_kind/`): Zimage shares the same engine through the `Kind` trait.
- **Interface** (`src/tui/`): its own ratatui screen, input loop and terminal guard. None of it can be used inside Broot.
- **No headless mode.** `src/cli.rs` has no option to write a thumbnail and exit.

## The three strategies

| | 1. External generator | 2. Shared library from FVM | 3. Inside Broot's preview |
|---|---|---|---|
| Navigation stays responsive | **No**, through transformers | Yes, but still needs the work of 3 | Yes |
| Survives restarts | No (`TempDir`) | Yes | Yes |
| Filmstrip, scrubbing, resume | No | Yes | Yes |
| Changes to Broot | None | Same as 3 | A few small ones |
| Changes to FVM | Needs a headless mode | **Large refactor** | None |
| Works on Windows | With plain ffmpeg | Not today | Yes, with a small portable process runner |
| Blocked by | Frozen interface | FVM is private, unlicensed and still changing its cache | Nothing technical |

**Strategy 1** is fine as a personal experiment with no code: a transformer that calls ffmpeg should show video frames today, freezing briefly on each new file (read in the code, not run).
It cannot meet the rule that previews never block navigation.

**Strategy 2** is tidy but early. It does not remove any Broot work, it would change FVM (which is off limits), and a public program cannot depend on a private, unlicensed crate.
FVM also plans to rework its cache keys, so a library extracted now would be unstable.

**Strategy 3** is recommended. It still runs ffmpeg as a separate process, so a bad video cannot crash Afterglow.

## Proposed design

```text
selection moves ─► PreviewState::set_selected ─► Preview::Media (shows "loading")
                                                     │ newest request only
                                                     ▼
                              media worker thread ─► cache hit? ─► ffmpeg ─► decode
                                                     │
   key press ──► Dam::select ◄── finished picture ───┘
                     │
                     └─► redraw with Broot's own ImageView
```

- All new logic lives in `src/media/`. It knows nothing about panels, keys or the terminal.
- `AppContext` owns the media engine, as it already owns `preview_transformers`.
- A new selection cancels the old job: the request is replaced and its ffmpeg process is killed.
- Waits have an upper limit, because command sequences (remote control, file watching) are not handled during `Dam::select`.
- User-configured transformers keep priority over media previews, and files that are not media never reach the new code.

Upstream files expected to change are listed once, in [UPSTREAM](UPSTREAM.md#where-we-touch-broot).

**Fallback.** If the pending-task hook proves unsuitable, a worker can wake the loop through the existing `tx_seqs` channel, as `Watcher` does.
It must not reuse `:refresh`, which clears caches and rebuilds every panel. It would need a new internal command and more edits in `app.rs`.

## When to extract a shared library

Only when all of these are true:

1. Afterglow's media module has been stable for a full milestone.
2. FVM's owner wants FVM to use the same code, and its cache format has settled.
3. The same bug has had to be fixed in both places.
4. License and publication are decided.

Until then, two small copies cost less than one premature library.
