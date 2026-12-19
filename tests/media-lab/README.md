# Media validation and next engineering decisions

Runs against local synthetic inputs, independent of the application. Based on
[Afterglow 1f3abd5](https://github.com/jaystar1138/afterglow/tree/1f3abd5c12a8ce97f09efaa2e9d1f32041dafe45).
See the [product spec](../../SPEC.md), [milestones](../../docs/afterglow/ROADMAP.md)
and [open decisions](../../docs/afterglow/DECISIONS.md). These recommendations
leave milestone approvals and product acceptance boxes unchanged.

## Reproduce

From the repository root on Linux with Python 3.9+ and FFmpeg on PATH, run

```sh
python3 tests/media-lab/bench.py
python3 tests/media-lab/lifecycle.py
```

The benchmark needs lavfi, libx264, libx265, libvpx-vp9 and PNG encoding.
It creates temporary files, uses CPU and removes the files on normal exit.
The lifecycle test needs procfs. It kills only child processes it creates.

## M1.2 decision — normal seeking first

Linux, FFmpeg 7.1.6. Each cell reports median / maximum milliseconds over
five runs per mode after one warmup per mode. The modes alternate order.
Times include process launch, input seek, scaling, PNG encoding and reading
the output into Python. No selection delay, terminal rendering or network I/O.
Script checks PNG framing and 640×360 dimensions, without decoding the pixels.

| Synthetic input | Seek | Normal ms | Keyframes only ms | Valid output normal / key |
|---|---:|---:|---:|---:|
| H.264 1080p, 12 s | 7 s | 133 / 165 | 94 / 112 | 5/5 and 5/5 |
| H.264 2160p, 9 s | 7 s | 301 / 340 | 121 / 148 | 5/5 and 0/5 |
| HEVC 1080p, 9 s | 7 s | 190 / 214 | 89 / 96 | 5/5 and 0/5 |
| VP9 1080p, 12 s | 7 s | 192 / 247 | 190 / 223 | 5/5 and 5/5 |
| H.264 360p, 1 hour at 2 fps | 3547 s | 75 / 83 | 78 / 115 | 5/5 and 5/5 |

The 9-second samples end before the next scheduled five-second keyframe
boundary. The results illustrate sparse keyframes near EOF, not a general
codec or resolution penalty. The long clip tests seeking near the end of an
indexed file at low frame rate. It does not represent an hour of HD footage.
The HEVC encoder reported CPU affinity warnings in this environment.
At the slowest normal 4K result, adding the proposed 150 ms delay leaves
only 10 ms of the 500 ms target for everything else. Measure the whole path.

**Recommendation:** normal input seek with bounded output. Check successful
exit and decode the image before publishing it. If the requested position
produces no frame, try zero once within the same deadline while still selected.
Never retry cancellation or timeout. Test exact timestamps separately with a
visible counter. Compare long real clips and rclone before tuning keyframe use.

## Cancellation and shutdown

Ten runs per scenario. Python launched a directly owned FFmpeg child with
real-time paced input, then killed and waited for that child and checked its
PID was absent from procfs. Without pacing the synthetic input can finish
before the planned cancellation. The unread raw-video pipe case waits for
readability and pauses consumption. Pipe occupancy was not instrumented.

| Cancel point | Median / max kill-to-wait ms | Reaped |
|---|---:|---:|
| Immediately after launch | 1.1 / 1.1 | 10/10 |
| After 200 ms | 3.4 / 7.5 | 10/10 |
| After a 150 ms wait timeout | 3.3 / 3.5 | 10/10 |
| Unread output pipe | 5.7 / 15.6 | 10/10 |

The timer excludes cancellation detection and the initial timeout. The next
Rust test should measure from selection change through child exit. Include
application quit, fallback cancellation, both output streams, and a slow mount.
A detached worker can lose its chance to clean up when the app exits.
Require an explicit shutdown signal and bounded acknowledgement. Do not use
process-name matching or kill unrelated playback sessions.

## M2 — persistent cache

- Give each frame a stable identity including source path, size, precise
  modification time, seek position, dimensions, mode and format revision.
  Use the file identity available from the directory listing where possible.
  Add a refresh bypass for unreliable mount timestamps.
- Check cache before the 150 ms delay on the worker. Treat corrupt entries
  as misses. Publish validated files by same-directory atomic rename after
  rechecking the request and source. Bound simultaneous work. Prune owned
  cache entries from 500 MB toward 450 MB and preserve playback state.
- Supply a distinct frame path to the renderer. The [Kitty temporary file
  cache](../../src/kitty/image_renderer.rs#L499) and [Sixel encode
  cache](../../src/sixel/sixel_renderer.rs#L219) use the source path.
  A single video path can show the previous frame after a seek.
- Test same-path replacement, seek A → B → A, interrupted writes, cache
  corruption, resize and two concurrent instances. On rclone check actual
  read counts. Avoid proactive probing when navigating remote folders.

## M3 — rendering matrix

[Kitty detection](../../src/kitty/detect_support.rs) and [graphics
selection](../../src/graphics/mod.rs) guide these manual checks. No graphical
terminal was available here. Record OS, terminal version and actual renderer.

| Environment | Check |
|---|---|
| Linux Kitty, WezTerm and Ghostty separately | Verify detected Kitty path, rapid seeks, resize, switching to text and closing a panel without stray images. |
| Konsole with sixel feature | Verify [capability reply](../../src/sixel/detect_support.rs), aspect ratio and cleanup after resizing. |
| Native Windows | Kitty detection exits early here. Test Sixel if available and verify the text fallback without assuming protocol support. |
| No graphics | Keep metadata and controls usable with text rendering. |

## M4 — mpv recommendation pending owner decision

Start mpv in its own window and keep browsing. Preserve the current selection
if playback ends after the user navigates elsewhere. Update progress for the
played file only. Track player sessions separately from cancellable preview
workers. Leave playback alive on browser exit if using detached mode.

Use [mpv watch later](https://mpv.io/manual/stable/#watch-later) for ordinary
resume with save-position-on-quit. Do not infer completion solely from a
missing resume file. For explicit seeking, bypass resume and pass the selected
start time. For short peeks, disable position saving and resume and test that
existing history survives. Use separate path arguments and no shell. Add
[JSON IPC](https://mpv.io/manual/stable/#json-ipc) when tracking playback
events, with a private per-session endpoint and bounded reconnects.

Before acceptance, exercise launch failure, spaces in filenames, playlist
order, normal quit, abrupt player termination, seek overriding resume, a peek
during a saved session and EOF versus early quit. mpv was unavailable here.

## Review order

1. Review M1.1 once published. Verify the newest selection wins, completion
   wakes an idle UI, file watching continues and exit stays responsive.
2. Run the Rust M1.2 cases above on Linux including short and damaged clips.
3. Complete M1.3 on real terminals and storage before adding persistent cache.
4. Keep the visual redesign behind the full M5 playback workflow.
