# Afterglow product specification

Draft 0.1 · Rust · Linux only for now (Windows deferred) · proposed command `aglow`

[Project overview](AFTERGLOW.md) · [Roadmap](docs/afterglow/ROADMAP.md) · [Media checklist](docs/afterglow/FVM-PARITY.md) · [Open decisions](docs/afterglow/DECISIONS.md)

## The experience to prove

Browse a folder in Broot, select a video, inspect frames and seek to an interesting moment. Open it in mpv. Keep browsing while it plays, and find the same folder, selection and scroll position, with the played file's progress updated. Keep browsing immediately.

This document defines intended behavior. The roadmap sets delivery order, the checklist tracks evidence, and the decision log records unresolved choices. A requirement here does not authorize implementation, publication of private code or a release. Prove the complete workflow before redesigning the terminal interface.

## Responsibilities

Broot owns navigation, input, drawing and the event loop. Afterglow adds media processing behind the existing preview panel. FVM and Zimage guide the behavior and remain independent. Use FFmpeg for frames, FFprobe for metadata and mpv for playback. Keep optional image converters and hardware acceleration optional. Missing tools disable only the affected functions and produce an actionable panel message.

See [architecture](docs/afterglow/ARCHITECTURE.md) and [media engine](docs/afterglow/MEDIA-ENGINE.md). Keep processing independent of terminal drawing, use bounded work queues and recoverable errors, and add modules only as features need them. Preserve upstream history, licensing, tests and existing commands. Resolve permission before reusing private code.

## File management

Preserve these Broot behaviors throughout development.

| ID | Capability |
|---|---|
| FS-01–04 | Directory navigation, fuzzy and recursive search, multiple panels |
| FS-05–06 | Copy, move, rename, delete and trash with existing safeguards |
| FS-07–09 | Git, disk usage, text and source previews |
| FS-10–12 | Configurable commands, hidden files and user preview transformers |

Respect explicit transformer choices. Test directory, text, image, hex and diff previews after switching away from media. Do not introduce whole-drive indexing.

## Video and metadata

| ID | Required behavior unless marked optional |
|---|---|
| VP-01–03 | Automatically show a background thumbnail at a configurable timestamp. Fall back to a valid frame for short clips. |
| VP-04–07 | Offer a 3×3 contact sheet, five sampled frames, a timeline and interactive scrubbing. |
| VP-08–11 | Show useful results progressively, preserve aspect ratio, cache previews across restarts and support an expanded view. |
| VP-12 | Optional hardware decoding with software fallback. |
| MI-01–04 | Show filename, duration, dimensions and size. |
| MI-05–08 | Show video and audio codecs, frame rate and bitrate when available. |
| MI-09–12 | Show modification date, playback position, watched state and available audio and subtitle tracks. |

Start with MP4, MKV, AVI and WebM. Extend coverage to MOV, M4V, WMV, MPEG, TS and FLV where the installed decoder supports the streams. Load metadata independently. Missing fields must never hide a valid picture.

## Playback and images

| ID | Required behavior unless marked optional |
|---|---|
| MP-01–04 | Open the selected video in mpv. Keep the browser, directory, selection and scroll position through playback, and when launch fails. The first implementation starts mpv in its own window, so the browser stays usable while it plays. The final playback model is open ([decisions](docs/afterglow/DECISIONS.md)). |
| MP-05–07 | Resume, update progress and watched state, and offer a short preview that preserves long-form progress. |
| MP-08–10 | Play ordered selections and playlists. An explicit timeline position overrides resume. |
| MP-11–12 | Support configurable arguments and optionally other players. Pass paths as individual arguments, including names with spaces. |
| IM-01–03 | Retain native image previews. Add orientation correction, dimensions, metadata and a full-panel view where needed. |
| IM-04–05 | Bound memory for large images and offer external viewing. Defer zoom and pan. |

Cover JPEG, PNG, WebP, BMP, TIFF and GIF previews. Allow AVIF and other formats through optional tools. Future audio work may include artwork, track details, playlists, playback and waveforms.

## Panel and controls

Use Broot styling first. Show a filename and type, representative image, filmstrip, timeline, metadata, progress and context-sensitive help. Offer standard, thumbnail, contact sheet, filmstrip, inspector and focus views. On resize, hide secondary details and then the filmstrip before sacrificing the main image. Keep duration and progress readable. Provide a text fallback without image support.

Proposed bindings need a conflict check. Keep normal Broot commands outside media focus.

| Context | Proposed keys |
|---|---|
| Browser | Up/down select, Enter opens playable media, Tab focuses the panel |
| Media focus | Esc returns, Space previews a clip, left/right seek, Shift seeks farther |
| Views | C toggles sheet, F filmstrip, I details, Z expanded preview |
| Playback | W toggles watched, R resumes, ? shows help |

## Preview lifecycle and storage

1. On selection change invalidate the previous request, including requests for an earlier visit to the same file.
2. Check cache off the interface thread. Display valid hits immediately. Delay expensive work only on misses.
3. Extract and decode in the background with cancellation and a timeout. Wake the interface when ready without polling or waiting for input.
4. Display results only for the current request. Load additional frames progressively. On failure keep navigation working and explain the missing preview.
5. Cancel work on panel close or exit, reap child processes and handle disconnected workers without hanging.

Use separate Afterglow directories under the XDG configuration, cache and state roots. Linux defaults are `~/.config/afterglow/`, `~/.cache/afterglow/` and `~/.local/state/afterglow/`.

Cache frames, sheets, strips and metadata. Invalidate on file or preview-setting changes. Write atomically, recover from corruption and prune only owned cache entries. Keep preferences, playback history, watched state and optional last directory outside the cache. Never remove source media during cleanup.

On rclone or network storage, read only selected media, keep the cache local and limit extraction to one process. Disable speculative reads, automatic strips and sheets by default. Allow overrides for mount detection and automatic previews. Test disconnection and slow seeks. Preserve safe deletion behavior.

## Proposed settings

Illustrative TOML only. Validate names and syntax against Broot before shipping.

```toml
[media]
enabled = true
preview_mode = "thumbnail"
selection_delay_ms = 150
workers = 2
show_metadata = true
show_filmstrip = true
filmstrip_frames = 5
contact_sheet_rows = 3
contact_sheet_columns = 3

[playback]
player = "mpv"
resume = true
track_watched = true
peek_duration_seconds = 10
seek_seconds = 10
large_seek_seconds = 60

[cache]
enabled = true
max_size_mb = 500
cleanup_target_mb = 450

[remote]
prefetch = false
workers = 1
automatic_filmstrip = false
automatic_contact_sheet = false

[appearance]
theme = "classic"
animations = false
```

## Performance and acceptance

These are targets. Record actual hardware, terminal, file, storage, cache state and results in [performance notes](docs/afterglow/PERFORMANCE.md).

| Measurement | Target |
|---|---|
| Local startup / keyboard response | Under 300 ms / 50 ms |
| Cached frame / typical local uncached frame from selection | Under 100 ms / 500 ms including delay |
| Selection delay on miss / normal cancellation | 150 ms / under 200 ms |
| Concurrent extraction | One in M1 and on remote storage, at most two locally later |
| Idle CPU | Below 1% of one core |
| Cache limit / cleanup target | 500 MB / 450 MB |
| Large directory test | 100,000 entries |

M5 requires the end-to-end checks in [FVM parity](docs/afterglow/FVM-PARITY.md) plus regression testing of FS-01–12. Record failures and untested platforms explicitly. A passing build alone cannot prove responsiveness, playback behavior or terminal rendering.

## Release intent

Proposed versions follow M1–M6 from 0.1.0 through 0.6.0. Reserve 1.0.0 for a production-ready release. Use Afterglow-specific tags to avoid collisions. M6 may introduce Coastal Sunset, Synthwave, Aurora, Ember, Gruvbox, Midnight and optional animation while retaining Classic. M7 covers gallery and audio exploration.
