# FVM media checklist

[Specification](../../SPEC.md) · [Roadmap](ROADMAP.md) · [Design review](MEDIA-ENGINE.md)

These are Afterglow acceptance tests. FVM guides the core behavior. Additional formats, track details and resilience tests are product goals, with no assumption that FVM already provides them. All rows start unverified. Check a row only with a linked test or recorded manual result, including platform and terminal.

| Done | Stage | Capability and approach | Evidence required |
|---|---|---|---|
| [ ] | M1.1 | VP-02 · Background worker with a test-only slow image | During a two-second delay, navigate A → B → A, search, switch to text, close and quit. No stale result, extra keypress, freeze or growing queue. |
| [ ] | M1.2 | VP-01–03 · FFmpeg frame | Display each initial format and a short clip. Missing tools and damaged input leave browsing usable. |
| [ ] | M1.3 | FS-01–12 · Existing Broot behavior | Scroll through 100 videos, return to normal previews and exit during extraction. Verify no leftover child processes. |
| [ ] | M2 | VP-10 · Local persistent cache | Restart, reuse a frame, replace the file, change seek time and corrupt the cache. Verify regeneration and safe pruning. |
| [ ] | M2 | MI-01–09, MI-12 · Independent metadata using FFprobe | Check a known file and a silent video. A failed probe leaves the frame visible. |
| [ ] | M3 | VP-04–09, VP-11 · Native panel | Inspect nine frames, five-frame strip and timeline. Scrub and resize without distortion or stale frames. |
| [ ] | M3 | IM-01–05 · Extend Broot image viewing where needed | Verify rotated, large and unsupported images, text fallback and external viewing. |
| [ ] | M4 | MP-01–04 · mpv launch and return | Play a filename with spaces, then quit mpv. Preserve folder, selection and scroll position. Repeat with mpv missing. |
| [ ] | M4 | MP-05–07, MI-10–11 · Persistent playback state | Resume after restart, check watched state, peek without losing progress and clear thumbnails without clearing history. |
| [ ] | M4 | MP-08–11 · Ordered playback | Verify playlist order, player arguments and playback from a scrubbed position. |
| [ ] | M5 | Local and rclone browsing | Exercise slow and disconnected storage, verify bounded reads and compare measured results with [targets](../../SPEC.md#performance-and-acceptance). |
| [ ] | M5 | Complete workflow | Search a large directory, preview, scrub, play, return, verify progress, continue browsing and quit cleanly. |

Optional VP-12 and MP-12 do not gate M5. Record each result with the revision, environment, steps, observed outcome and remaining limitations.
