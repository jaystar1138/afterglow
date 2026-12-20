# Afterglow media engine

Linux workspace library, moved out of Broot's `src/media/` at `e5169e60` and brought up to `c041bd58`. This library has no terminal, Broot or FVM dependency. It runs inside the caller's process. The application owns browsing, selection, actions, display and terminal restoration.

## Using the library

Create one `MediaEngine` per selection stream. Use `MediaEngine::for_build(true)` for the application defaults or inject a `ThumbnailSource` into `MediaEngine::new` with a selection delay. The default ffmpeg backend tries 10 seconds and then the start, accepting a usable decoded picture from a damaged file.

Register a short, thread-safe callback with `set_waker` to signal the event loop. Keep the newest ticket from `request` and poll it on redraw. Dropping the ticket cancels its work. With a known identity, `refresh` returns `Unchanged` or regenerates the picture. `wake_after(delay)` calls the same waker once, later, for a caller which decided to act at a later time and has no timer. Call `shutdown` and `join` for bounded shutdown. A timed-out join does not guarantee exit of a process blocked on storage.

## Extending the library

- A second frontend can consume the public API directly. Keep terminal and widget types in the frontend.
- For caching, test a source wrapper with a local cache keyed by file identity, path and frame settings. Keep storage calls off the event loop.
- Add per-request timestamps before timeline work. Keep metadata independent of picture delivery. Playback needs a separate lifecycle so changing selection cannot cancel an mpv window. Leave watched-state policy with the application until both clients agree on storage.

## Selected-file metadata

On Linux, call `read_metadata(path, &cancel)` from a background worker for one selected file. This blocking API invokes ffprobe separately from thumbnail extraction. The caller owns cancellation and must discard obsolete results. No metadata requests are started automatically.

The result contains optional duration in seconds, container size in bytes, first video stream dimensions, codec and average frame rate. An unavailable field stays absent. Handle a failed probe independently so a thumbnail can still be shown. The runner uses a 15-second process deadline and caps retained output. A blocked system call can delay cleanup.

Adapted from FVM under the [MIT license](LICENSE-FVM). No FVM checkout or runtime dependency is required. To check the reader with generated media, run `cargo test --locked -p afterglow-media metadata:: -- --include-ignored` with ffmpeg, libx264 and ffprobe installed.

## Verification

From the workspace root inside the development container, run `cargo test --locked` and `cargo test --locked -p afterglow-media --test headless -- --ignored`. The latter uses the [shared synthetic fixtures](../../tests/media/README.md) to verify decoded colors, short-clip fallback, invalid inputs, rapid selection, refresh and shutdown. Terminal rendering and network behavior require separate checks.
