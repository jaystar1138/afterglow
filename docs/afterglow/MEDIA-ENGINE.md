# Media engine

What FVM offers, what can be reused, and the module planned for Afterglow. The reasons are in [ARCHITECTURE](ARCHITECTURE.md). Capability by capability: [FVM-PARITY](FVM-PARITY.md).

## How much of FVM can be reused

Estimated twice in December 2026 (lines of Rust without blanks, comments or tests; the two counts differ by about 10%, so read these as rough). FVM has about 6,600 to 7,300 such lines.

| Group | What it covers | Share |
|---|---|---|
| Nearly as is | Frame and information extraction, cache naming, the worker thread | about 11% |
| Needs adapting | Preview scheduling, filmstrip, image decoding, process control, mpv launching, resume, watched marks | about 15 to 17% |
| Not needed | Its interface, browsing, trash, command line, settings | about 72% |

So **about a quarter of FVM** is useful, and that quarter is most of the hard media logic. The selected-file metadata reader is the first port. M1.1 uses none of it: the worker is written new against Broot's needs.

"Nearly as is" still means replacing three links to the rest of FVM: its process runner, its global settings and its rclone check.
The metadata reader adapts the first video stream and container fields from FVM. Afterglow supplies process ownership, cancellation, time limits and input path handling. No directory scans, cache writes or extra processes on thumbnail requests are introduced.

## Platform limits (verified)

FVM does not compile on Windows: it uses Unix-only calls for process groups, child waiting and sockets.
Windows is deferred until the Linux media workflow is complete. Broot's own Windows code stays untouched. Afterglow's media code may use Unix calls, and a later Windows port is a separate decision.

| FVM behavior | Unix-only piece | In Afterglow |
|---|---|---|
| Process control | Process groups, waiting by id | M1.2: own process group, wait loop with cancel and timeout, kill the group (`libc` is already a dependency) |
| mpv window reuse | Unix sockets | M4: Unix socket. Windows deferred |
| Resume and watched files | Raw path bytes | M4: Linux only. Other platforms deferred |
| rclone detection | The Linux mount table | M2: see [PERFORMANCE](PERFORMANCE.md#slow-storage-proposed) |
| Cache location | `HOME` only | Use the `directories` crate, already in Broot |

## Dependencies and licenses (verified)

- The frame and cache logic uses only the standard library and the `image` crate. Broot already has `image` 0.25, so **M1 needs no new crate**.
- Both projects use `crossterm` 0.29. FVM's interface and Unix crates must not come along.
- Broot promises Rust 1.85. FVM uses file locking that needs 1.89, so ported code must avoid it or the minimum version must be raised on purpose.
- Broot is MIT. The PR that introduced this page counted 488 packages with all features and four without an MIT, Apache or BSD option (three BSL-1.0, one MPL-2.0), all already in upstream's tree. This count has not been repeated.
- FVM is MIT licensed. Retain the [FVM copyright and permission notice](../../crates/afterglow-media/LICENSE-FVM) with the adapted metadata reader.
- ffmpeg, ffprobe and mpv are separate programs that users install. They are not bundled.

## Workspace layout

- `src/media/` connects Broot events and renders through Broot.
- `crates/afterglow-core/` owns preview selection, refresh, retry and session state. Its [headless tests](../../crates/afterglow-core/tests/session.rs) exercise the same commands without terminal dependencies.
- `crates/afterglow-media/src/` contains the public API, worker, cancellation, storage probes, process management and ffmpeg extraction. The simulated source is available for development and tests.
- `tests/media/` generates common fixtures for the headless library test and manual terminal checks.

M2 proposes caching inside the library.

Behavior worth keeping from FVM, because it was learned from real defects:

- Afterglow's default is a normal seek, then one retry from the start of the file. A keyframe-only seek was measured and rejected as the default ([PERFORMANCE](PERFORMANCE.md#m12-seek-comparison-linux)).
- If the clip is shorter than the seek time, try again from the first frame (Afterglow's choice; FVM uses a quarter of the length).
- Check that the output file really has content. ffmpeg can succeed without writing a frame.
- Remember a failed file for a short time, but never count a cancelled job as a failure.
- Write to a temporary name, then rename.
- A crash while handling one file costs that preview, not the worker.

Things to do differently from the start:

- Put the file size, precise modification time, seek time, picture size and a format version in the cache key. FVM's key has only the path and the modification second.
- Keep the cache in Afterglow's own folder. Never share FVM's: the two formats will drift apart.

## Interaction with preview transformers

Broot lets users configure `preview_transformers`: an external command that turns a file into something previewable.
They keep priority:

- When a transformer matches a file, Broot previews the transformer's output in the transformer's mode. The media preview is not used for that file.
- Media previews only apply in Broot's automatic mode, and only to video files no transformer handled.
- Choosing a mode explicitly (`:preview_hex`, `:preview_text` and so on) replaces the media preview.
- Transformers still run on the interface thread. That is Broot's behavior and is not changed here.

## Images and Zimage

Broot already previews common image formats and SVG. FVM's image picker adds AVIF and JPEG XL through ImageMagick or ffmpeg, rotation from camera data, and a limit for huge images.
Those are the only parts worth considering, in M3. Afterglow should not replace Broot's image preview.
