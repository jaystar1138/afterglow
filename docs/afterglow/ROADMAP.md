# Roadmap

Each milestone needs the owner's approval to start. Later milestones are intentions, not designs.

## M0: Research and baseline

Architecture review, dependency and license review, unmodified Broot build and tests, and first measurements.
Results: [ARCHITECTURE](ARCHITECTURE.md), [MEDIA-ENGINE](MEDIA-ENGINE.md), [UPSTREAM](UPSTREAM.md), [PERFORMANCE](PERFORMANCE.md).

Not covered by M0: a Linux build on the owner's machines, real terminals, and an rclone mount. They move into M1.

## M1: First Light (`v0.1.0`)

Select an MP4, MKV, AVI or WebM file and see one frame of it in Broot's preview panel.

Suggested order, one small pull request each:

1. **Non-blocking slot.** A media preview that shows "loading", then a picture from a fake slow source. No ffmpeg yet. Proves the riskiest part first.
2. **Frame extraction.** Run ffmpeg with cancel and timeout, and replace the fake source.
3. **Cache.** Keep finished frames on disk, written atomically.
4. **Finish.** Missing-ffmpeg message, a setting to switch media previews off, usage docs.

Done when:

- [ ] All four formats show a frame, and so does a clip shorter than the default seek time
- [ ] Holding an arrow key through 100 videos never waits for ffmpeg, and leaves no ffmpeg process behind
- [ ] Quitting during extraction leaves no ffmpeg process behind
- [ ] Without ffmpeg, or with a corrupt file, Broot still works and the panel says why there is no picture
- [ ] Text, image, hex, diff and folder previews are unchanged, and all upstream tests pass
- [ ] Checked by hand in WezTerm and Konsole, on a local disk and on an rclone mount

## M2: Shared media engine

Media details (duration, size, codec), cache size limit, gentle prefetch on local disks, and slow-storage rules.
Decide here whether a shared `fvm-media` library is justified, using the test in [ARCHITECTURE](ARCHITECTURE.md#when-to-extract-a-shared-library).

## M3: Interactive media deck

Large preview, five-frame filmstrip, timeline scrubbing, contact sheets, and a layout that adapts to small panels.

## M4: Playback

mpv integration, resume progress, watched marks, short clip previews.

## M5: Visual identity

Coastal Sunset as the proposed signature theme, plus Synthwave, Aurora, Ember and Gruvbox. Classic Broot stays available. Animations are optional.
Themes should be ordinary Broot skin files wherever possible.

## M6: Stabilization

Large folders, network storage, memory and CPU, terminal compatibility, cache integrity, and a rehearsed upstream sync.

Upstream syncing does not wait for M6: see the schedule in [UPSTREAM](UPSTREAM.md#staying-in-sync).
