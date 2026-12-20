# FVM media parity

[Specification](../../SPEC.md) · [Roadmap](ROADMAP.md) · [Design review](MEDIA-ENGINE.md)

FVM is the reference for media behavior. This page records, per capability, what FVM does today, what Afterglow should do, and how far Afterglow has got.
The IDs come from the [specification](../../SPEC.md).

**How to read it**

- **FVM today** was checked against FVM's source in December 2026. *Yes* means present and working in the code. *Partial* says what is missing. *No* means FVM does not do it, so the row is an enhancement, not parity.
- **Strategy**: *Reimplement* means write it new for Broot's preview panel, guided by the behavior. The metadata reader is adapted under the [FVM MIT license](../../crates/afterglow-media/LICENSE-FVM). *Reuse Broot* means Broot already does it.
- **Status** values: `Not started`, `Implemented` (code exists, untested), `Tested` (automated test linked), `Verified` (checked by hand in a real terminal, with the terminal named). A row is never ahead of its evidence.
- Private source paths are deliberately not listed here. The detailed mapping stays local.

## Video previews

| ID | Capability | FVM today | Afterglow behavior | Strategy | Needs | Milestone | Acceptance | Status |
|---|---|---|---|---|---|---|---|---|
| VP-01 | Thumbnail at a set time | Yes. One frame, 20 s in by default, settable by option or configuration. Fast keyframe seek, then exact seek | One frame in Broot's preview panel, 10 s in by default (owner, 2026-12-20). A normal seek, not keyframe-only (measured, see PERFORMANCE). Whole frames from damaged videos are shown if they decode | Reimplement | ffmpeg | M1.2 | MP4, MKV, AVI and WebM each show a frame | Implemented in draft PRs #8 to #11 and the follow-up. Four formats and the 10 s default checked on Linux with generated clips, see [PERFORMANCE](PERFORMANCE.md#m12-and-m13-checks-on-linux). Not set by option yet. No real terminal tried |
| VP-02 | Never block navigation | Yes. One background worker, newest request wins, 80 ms wait before starting | Same rule, 150 ms wait on misses ([SPEC](../../SPEC.md#performance-and-acceptance)) | Reimplement | none | M1.1 | See the M1.1 evidence row below | Tested (simulated source). Verified in tmux on Linux, see [PERFORMANCE](PERFORMANCE.md#m11-measured-on-linux) |
| VP-03 | Short-clip fallback | Yes. A clip shorter than the seek time uses a quarter of its length, then the first frame | Retry once from the first frame, inside the same deadline (owner, 2026-12-20). Not a quarter of the length | Reimplement | ffmpeg | M1.2 | A 3 s clip shows a frame | Implemented. A 0.2 s clip, a one-frame clip and a 5 s clip checked on Linux |
| VP-04 | 3×3 contact sheet | Yes. Nine frames tiled, the single frame shows first | Same, as a panel view | Reimplement | ffmpeg | M3 | Nine distinct frames, correct aspect | Not started |
| VP-05 | Five-frame filmstrip | Yes. Frames at the middle of each fifth. Skipped on rclone mounts | Same, off by default on remote storage | Reimplement | ffmpeg, ffprobe | M3 | Five frames, none on a remote mount unless asked | Not started |
| VP-06 | Timeline | Yes. Position bar in the preview pane | Same | Reimplement | ffprobe | M3 | Bar tracks the position | Not started |
| VP-07 | Interactive scrubbing | Yes by keyboard: percent steps, second steps, jump to 0 to 90%. Mouse seeking not verified | Keyboard first, mouse later | Reimplement | VP-06 | M3 | Frame follows the playhead, stale frames never shown | Not started |
| VP-08 | Progressive results | Yes. A worker can publish an early result before the final one | Show the single frame first, then richer views | Reimplement | VP-02 | M3 | Early frame replaced, never reversed | Not started |
| VP-09 | Aspect ratio | Yes. Scaled and padded to 16:9 | Scaled to at most 640 pixels wide with the picture's own ratio, never enlarged, no padding | Reimplement | ffmpeg | M1.2 | Portrait and 4:3 clips undistorted | Implemented for 16:9 clips. Portrait and 4:3 not verified |
| VP-10 | Cache across restarts | Yes. On disk, keyed by path and modification second. Size-limited at startup | Own folder, richer key (size, precise time, seek time, picture size, format version), atomic writes | Reimplement | none | M2 | Reuse after restart, regenerate after change or corruption | Not started |
| VP-11 | Expanded view | Yes. Large preview mode | Same | Reimplement | VP-01 | M3 | Fills the panel without distortion | Not started |
| VP-12 | Hardware decoding | **No.** Enhancement | Optional, software fallback | New | ffmpeg build | Later | Never required | Not started |

## Media information

| ID | Capability | FVM today | Afterglow behavior | Strategy | Needs | Milestone | Acceptance | Status |
|---|---|---|---|---|---|---|---|---|
| MI-01–04 | Name, duration, size, dimensions | Yes. One line: duration, size, resolution | Same, as panel text | Adapt | ffprobe | M2 | Known file matches ffprobe | Library tested on a generated silent clip. Panel pending |
| MI-05 | Video codec | Yes | Same | Adapt | ffprobe | M2 | Known file | Library tested on a generated silent clip. Panel pending |
| MI-05 | Audio codec | **No.** Only the first video stream is read | Add | New | ffprobe | M2 | Silent video shows none, no error | Not started |
| MI-07 | Frame rate | Yes | Same | Adapt | ffprobe | M2 | Known file | Library tested on a generated silent clip. Panel pending |
| MI-08 | Bitrate | **No** | Add | New | ffprobe | M2 | Known file | Not started |
| MI-09 | Modification date | Partial. Used for sorting and listing | Show in panel | Reuse Broot | none | M2 | Matches the file | Not started |
| MI-10 | Playback position | Yes. Read from mpv's resume files | Same | Reimplement | mpv | M4 | Position after quitting mpv | Not started |
| MI-11 | Watched state | Yes. Own list file, toggle key, unwatched-only filter | Same, kept outside the cache | Reimplement | none | M4 | Survives restart | Not started |
| MI-12 | Audio and subtitle tracks | **No** | Add | New | ffprobe | M4 | Known multi-track file | Not started |

Metadata loads independently of the picture: a failed probe never hides a valid frame.

## Playback

| ID | Capability | FVM today | Afterglow behavior | Strategy | Needs | Milestone | Acceptance | Status |
|---|---|---|---|---|---|---|---|---|
| MP-01–04 | Open in mpv and return | **Different model.** FVM starts mpv detached in its own window and keeps running. There is nothing to return from | Start with the detached window (FVM way). The final model, detached or hand the terminal to mpv, stays open ([DECISIONS](DECISIONS.md#waiting-for-the-owner)) | Reimplement | mpv | M4 | Names with spaces work, selection and scroll kept, missing mpv explained, browsing continues while mpv plays | Not started |
| MP-05 | Resume | Yes. Saves position on quit | Same | Reimplement | mpv | M4 | Resume after restart | Not started |
| MP-06 | Progress and watched update | Yes. Marks watched when played | Same | Reimplement | MP-05 | M4 | Played file updated, also while another file is selected | Not started |
| MP-07 | Short preview clip | Yes. Muted clip, 10 s by default, from 25% or the playhead | Same, without losing long-form progress | Reimplement | mpv | M4 | Progress unchanged after a peek | Not started |
| MP-08 | Several files at once | Yes. Marked files go to one mpv in list order | Same | Reimplement | mpv | M4 | Order kept | Not started |
| MP-09 | Playlists | **No** playlist files | Add if wanted | New | mpv | M4 | Playlist order | Not started |
| MP-10 | Play from the timeline position | Yes. Start time overrides resume. Reuses one mpv window through a control socket | Same, Linux only for now | Reimplement | mpv, VP-07 | M4 | Starts at the playhead | Not started |
| MP-11 | Player arguments | Yes. Configurable list, passed after `--` | Same | Reimplement | none | M4 | Spaces and leading dashes safe | Not started |
| MP-12 | Other players | **No** | Optional | New | none | Later | n/a | Not started |

## Images

| ID | Capability | FVM today | Afterglow behavior | Strategy | Needs | Milestone | Acceptance | Status |
|---|---|---|---|---|---|---|---|---|
| IM-01 | Common formats | Yes (separate image picker, "Zimage"). Native decoding of JPEG, PNG, GIF, WebP, TIFF, QOI, BMP. AVIF, JPEG XL, SVG and XWD through ImageMagick or ffmpeg | Broot already previews common formats and SVG. Add only what is missing | Reuse Broot | optional ImageMagick | M3 | Listed formats show | Not started |
| IM-02 | Camera orientation | Yes | Apply on preview | Reimplement | none | M3 | Rotated JPEG upright | Not started |
| IM-03 | Dimensions and metadata | Partial. Dimensions from the file header, size | Same plus EXIF fields later | Reimplement | none | M3 | Matches file | Not started |
| IM-04 | Large images | Yes. Native decoding capped at 100 megapixels, converter with limits above | Same bound | Reimplement | none | M3 | 150 MP image does not exhaust memory | Not started |
| IM-05 | External viewer | Yes. swayimg, imv or feh with the picked files | Optional | Reimplement | viewer | M3 | Opens | Not started |

## Performance, cache and storage

| ID | Capability | FVM today | Afterglow behavior | Strategy | Needs | Milestone | Acceptance | Status |
|---|---|---|---|---|---|---|---|---|
| PF-01 | Cancel obsolete work | Yes. Superseded jobs stop, child processes are killed | Same, Linux only for now. Each ffmpeg has an owner from the spawn, a deadline, its own process group and a bounded exit wait | Reimplement | none | M1.1 and M1.2 | No leftover processes | Tested with real child processes, including a leader that exits before its descendants and a process which left the group. Quit at 18 moments and a hung ffmpeg checked in a pseudo-terminal, see [PERFORMANCE](PERFORMANCE.md#m12-and-m13-checks-on-linux). One unexplained ffmpeg sighting, not reproduced. Not checked on a hung mount |
| PF-02 | Bounded concurrency | Yes. One preview worker plus separate strip worker | One in M1 | Reimplement | none | M1.1 | Queue never grows | Tested (10,000 requests keep one thread and one waiting job) |
| PF-03 | Failed files remembered | Yes. 60 s, cancelled work never counts | Same | Reimplement | none | M2 | Bad file not retried at once | Not started |
| PF-04 | Cache size limit | Yes. Oldest entries pruned to 90% of the limit | 500 MB, target 450 MB | Reimplement | none | M2 | Owned entries only | Not started |
| PF-05 | Remote storage | Partial. rclone mounts found through the Linux mount table. No filmstrip there. Trash blocked there | Detect through Broot's filesystem code, one process, nothing speculative | Reimplement | none | M2 | See M5 row | Not started |
| PF-06 | Windows | **No.** FVM does not build on Windows | Deferred until the Linux media workflow is complete. Broot's own Windows code stays untouched | New | none | Later | Not required now | Deferred |

## Milestone evidence

Kept from the specification. A box is checked only with a linked test or a recorded manual result that names the platform and terminal.

| Done | Stage | Capability and approach | Evidence required |
|---|---|---|---|
| [~] | M1.1 | VP-02 · Background worker with a test-only slow image | During a two-second delay, navigate A → B → A, search, switch to text, close and quit. No stale result, extra keypress, freeze or growing queue. **Partly done.** Checked in a real Kitty 0.32.2 window (virtual display): rapid A to B, leaving a file mid-load, closing the panel and resizing during a load all end on the newest file with no stray picture. 33 automated tests cover the same cases. Not checked in WezTerm, Ghostty or Konsole, and not on Windows. `[~]` means evidence exists but the terminal check is not complete. |
| [~] | M1.2 | VP-01–03 · FFmpeg frame | Display each initial format and a short clip. Missing tools and damaged input leave browsing usable. Headless fixture checks passed. Manual browsing pending. |
| [ ] | M1.3 | FS-01–12 · Existing Broot behavior | Scroll through 100 videos, return to normal previews and exit during extraction. Verify no leftover child processes. |
| [ ] | M2 | VP-10 · Local persistent cache | Restart, reuse a frame, replace the file, change seek time and corrupt the cache. Verify regeneration and safe pruning. The M1.1 refresh guard compares the path only, so also verify that replacing the selected file restarts its job (required in M1.2). |
| [ ] | M2 | MI-01–09, MI-12 · Independent metadata using FFprobe | Check a known file and a silent video. A failed probe leaves the frame visible. |
| [ ] | M3 | VP-04–09, VP-11 · Native panel | Inspect nine frames, five-frame strip and timeline. Scrub and resize without distortion or stale frames. |
| [ ] | M3 | IM-01–05 · Extend Broot image viewing where needed | Verify rotated, large and unsupported images, text fallback and external viewing. |
| [ ] | M4 | MP-01–04 · mpv launch and return | Play a filename with spaces, then quit mpv. Preserve folder, selection and scroll position. Repeat with mpv missing. |
| [ ] | M4 | MP-05–07, MI-10–11 · Persistent playback state | Resume after restart, check watched state, peek without losing progress and clear thumbnails without clearing history. |
| [ ] | M4 | MP-08–11 · Ordered playback | Verify playlist order, player arguments and playback from a scrubbed position. |
| [ ] | M5 | Local and rclone browsing | Exercise slow and disconnected storage, verify bounded reads and compare measured results with [targets](../../SPEC.md#performance-and-acceptance). |
| [ ] | M5 | Complete workflow | Search a large directory, preview, scrub, play, return, verify progress, continue browsing and quit cleanly. |

Optional VP-12 and MP-12 do not gate M5. Record each result with the revision, environment, steps, observed outcome and remaining limitations.
