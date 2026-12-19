# Media engine

What FVM offers, what can be reused, and the module proposed for Afterglow. The reasons are in [ARCHITECTURE](ARCHITECTURE.md).

## How much of FVM can be reused

Counted at FVM `8c83d897`: lines of Rust without blanks, comments or tests. Total about 7,300.

| Group | Parts of FVM | Lines | Share |
|---|---|---|---|
| Nearly as is | `thumb/`, `worker.rs` | 830 | 11% |
| Needs adapting | `browse/preview.rs`, `browse/strip.rs`, `image_kind/decode.rs`, `proc.rs`, `player.rs`, `resume.rs`, `browse/played.rs` | 1,240 | 17% |
| Not needed | Interface, browsing, trash, command line, viewer, settings | 5,210 | 72% |

So **about a quarter of FVM** is useful, but that quarter is most of the hard media logic.
This is an estimate from reading and counting; nothing has been ported. M1 needs only a few hundred lines of it.

"Nearly as is" still means replacing three links to the rest of FVM: its process runner, its global settings, and its rclone check.

## Platform limits (verified)

FVM does not compile on Windows: `cargo check --lib` stops with 59 errors, from Unix-only calls such as `waitid`, `killpg`, `setsid` and `process_group`.
Broot supports and tests Windows, so anything brought over must be portable or clearly marked as Unix only.

| FVM part | Unix-only piece | In Afterglow |
|---|---|---|
| `proc.rs` | Process groups, `waitid`, `fcntl` | Start with the standard library's `Child::kill` and `try_wait` |
| `player.rs` | Unix sockets | M4: mpv uses a named pipe on Windows |
| `resume.rs`, `played.rs` | Raw path bytes | M4: define the format for each platform |
| `actions::on_rclone` | `/proc/self/mounts` | M2: see [PERFORMANCE](PERFORMANCE.md#slow-storage-proposed) |
| `thumb/cache.rs` | `HOME` only | Use the `directories` crate, already in Broot |

## Dependencies and licenses (verified)

- FVM's `thumb/` and `worker.rs` use only the standard library and the `image` crate. Broot already has `image` 0.25, so **M1 needs no new crate**.
- Both projects use `crossterm` 0.29. FVM's `ratatui`, `ratatui-image`, `tachyonfx`, `rustix` and `signal-hook` are for its interface or Unix, and must not come along.
- Broot promises Rust 1.85. FVM uses `File::lock`, which needs 1.89, so ported code must avoid it or the minimum version must be raised on purpose.
- Broot is MIT. Of its 488 packages with all features, only four declare no MIT, Apache, BSD or similar option: three under BSL-1.0 and one under MPL-2.0. All are already in upstream's tree.
- **FVM has no license file.** Its owner must license any code that is brought into this MIT repository ([DECISIONS](DECISIONS.md#waiting-for-the-owner)).
- ffmpeg, ffprobe and mpv are separate programs that users install. They are not bundled.

## Proposed module

```text
src/media/
  mod.rs       MediaEngine: request, cancel, shut down
  worker.rs    one thread, newest request wins
  process.rs   run ffmpeg with cancel, timeout and kill
  frame.rs     ffmpeg arguments, and fallbacks for short clips
  cache.rs     file names, atomic writes, size limit
  view.rs      what Preview::Media draws, using Broot's ImageView
```

Files are added when a milestone needs them, not before.

Behavior worth keeping from FVM, because it was learned from real defects:

- Try a fast keyframe seek first, then an exact one.
- If the clip is shorter than the seek time, use an earlier frame.
- Check that the output file really has content. ffmpeg can succeed without writing a frame.
- Remember a failed file for a short time, but never count a cancelled job as a failure.
- Write to a temporary name, then rename.
- A crash while handling one file costs that preview, not the worker.

Things to do differently from the start:

- Put the file size, precise modification time, seek time, picture size and a format version in the cache key. FVM's key lacks most of these.
- Keep the cache in Afterglow's own folder. Never share FVM's: the two formats will drift apart.

## Images and Zimage

Broot already previews common image formats and SVG. Zimage adds AVIF and JPEG XL through ImageMagick or ffmpeg, rotation from camera data, and a limit for huge images.
Those are the only parts worth considering, after M2. Afterglow should not replace Broot's image preview.
