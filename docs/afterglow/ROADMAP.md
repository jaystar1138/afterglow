# Roadmap

[Product requirements](../../SPEC.md) · [Acceptance checklist](FVM-PARITY.md) · [Reference review](REFERENCE-ARCHITECTURE.md)

Order of work: **prove the media core, then stabilize it, then make it beautiful.** Milestones after the one in progress are planning guidance, not designs, and each needs the owner's go-ahead to start.

| Milestone | Theme | State |
|---|---|---|
| M0 | Foundation and architecture | Done |
| M1.1 | Asynchronous preview infrastructure | Implemented, draft PR awaiting review |
| M1.2 | Real video thumbnails | Implemented in draft PRs #8 to #11 and, as a hybrid workspace, locally. Under review |
| M1.3 | Initial stability validation | Linux checks with generated clips run, see [PERFORMANCE](PERFORMANCE.md#m12-and-m13-checks-on-linux). Real terminals and rclone not done |
| M2 | Media processing and caching | Selected-file metadata API implemented. Cache pending |
| M3 | Functional media panel | Not started |
| M4 | Playback integration | Not started |
| M5 | Core stabilization | Not started |
| M6 | TUI and visual refinement | Not started |
| M7 | Future enhancements | Not started |

## M0: Foundation and architecture

Repository setup, architecture review, dependency review, build and test baseline, media feature parity assessment.
Results: [ARCHITECTURE](ARCHITECTURE.md), [MEDIA-ENGINE](MEDIA-ENGINE.md), [UPSTREAM](UPSTREAM.md), [PERFORMANCE](PERFORMANCE.md), [FVM-PARITY](FVM-PARITY.md).

## M1: First Light (`v0.1.0`)

Select an MP4, MKV, AVI or WebM file and see one frame of it in Broot's preview panel, without ever waiting for it.
One small pull request per step.

### M1.1: Asynchronous preview infrastructure

- Non-blocking preview loading with a loading indication.
- A test-only slow thumbnail source (two seconds, generated picture). No ffmpeg.
- Cancellation and stale-result protection.
- Event loop integration: a finished job wakes the interface without a key press.

Design and decisions: [ARCHITECTURE](ARCHITECTURE.md#m11-design), [DECISIONS](DECISIONS.md).

### M1.2: Real video thumbnail generation

- ffmpeg integration for MP4, MKV, AVI and WebM, with the short-clip fallback.
- Process cancellation and timeouts, Linux only for now.
- Corrupt, unsupported and missing-tool handling with a message in the panel.
- Own every ffmpeg child: process group on Unix, a deadline, kill and reap on cancel, timeout and quit. Accept a picture only if it decodes. A successful exit can leave zero bytes, so retry once from the start of the file within the same deadline ([review](REFERENCE-ARCHITECTURE.md#review-of-codexs-validation-branches)).
- Notice a changed file on a refresh without touching the file on the interface thread: the worker reads the file's size and modification time with a time limit and compares them ([design](ARCHITECTURE.md#m12-design)).
- Show a whole frame from a damaged video when it decodes. Default seek 10 s, then one retry from zero.

### M1.3: Initial stability validation

Use the [same generated fixtures](../../tests/media/README.md) for the library and terminal checks.

- Rapid navigation through 100 videos, with no leftover processes.
- Linux only. Windows is deferred until the Linux media workflow is complete.
- Local and network storage.
- A setting to switch media previews off, and usage notes.

Done when all of these are true:

- [ ] All four formats show a frame, and so does a clip shorter than the default seek time
- [ ] Holding an arrow key through 100 videos never waits for ffmpeg, and leaves no ffmpeg process behind
- [ ] Quitting during extraction leaves no ffmpeg process behind
- [ ] Without ffmpeg, or with a corrupt file, Broot still works and the panel says why there is no picture
- [ ] Text, image, hex, diff and folder previews are unchanged, and all upstream tests pass
- [ ] Checked by hand in WezTerm and Konsole, on a local disk and on an rclone mount

## M2: Media processing and caching

Persistent thumbnail cache keyed by path, size, modification time, seek position and size (the same file identity as the M1.2 refresh check), checked on the worker before the 150 ms wait, with atomic writes, metadata extraction, cache invalidation and size limit, background job management, remote storage rules, gentle prefetch on local disks.
Extend the workspace crate. Revisit adoption by a second application using the criteria in [ARCHITECTURE](ARCHITECTURE.md#when-to-extract-a-shared-library).

## M3: Functional media panel

Contact sheets, five-frame filmstrip, timeline, interactive seeking, media information, a layout that adapts to small panels, and the image capabilities of FVM's image picker (orientation, large images, external viewing). Broot's own look and controls first.

## M4: Playback integration

mpv launching, resume, watched history, short playback previews, multiple-file and ordered playback, playback from the timeline position. Selection and scroll position are kept. Starts with mpv in its own window; the final playback model is still the owner's decision.

## M5: Core stabilization

Run the [media checklist](FVM-PARITY.md) before any visual redesign: the end-to-end workflow, large directories, network and rclone storage, memory and CPU, terminal compatibility, failure recovery, and a rehearsed upstream sync. Keep the [upstream schedule](UPSTREAM.md#staying-in-sync) throughout development.

## M6: TUI and visual refinement

Custom layouts, Coastal Sunset and the other proposed themes (Synthwave, Aurora, Ember, Gruvbox), optional animation, branding. Classic Broot stays available. Prefer ordinary Broot skin files.

## M7: Future enhancements

Gallery views, zoom and pan, more media formats, audio previews, and anything real use asks for.
