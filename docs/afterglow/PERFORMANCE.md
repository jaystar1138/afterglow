# Performance

## Measured baseline

Two machines. These are reference points, not promises. Linux is the primary platform.

### Linux (measured 2026-12-19, reproducible)

A cloud container: 4 vCPU Intel Xeon 2.3 GHz, 16 GB, local disk, ffmpeg 6.1.1, Broot `6b2e5092` release build, no terminal attached. Seven runs each, sorted.

| What | Median | Runs (ms) |
|---|---|---|
| Broot: list a folder of 10,000 empty files, then quit | 190 ms | 179 182 189 190 191 203 204 |
| Broot: filter that folder by name, then quit | 199 ms | 170 186 187 199 204 217 218 |

One 1280×720 frame taken 20 seconds into a generated 60-second 1080p test pattern (`testsrc2`, 30 fps):

| Clip | Fast keyframe seek | Exact seek | ffprobe |
|---|---|---|---|
| MP4 (H.264) | 168 ms | 307 ms | 53 ms |
| MKV (H.264) | 162 ms | 285 ms | 48 ms |
| AVI (MPEG-4) | 75 ms | 91 ms | 35 ms |
| WebM (VP9) | 454 ms | 357 ms | 66 ms |

On this machine a frame takes 75 to 450 ms, longer than on the Windows desktop below. The generated clips have one keyframe interval and no audio, so real files will differ.
Not measured: rclone or network storage, real long videos, drawing time in a real terminal, memory use.

### Windows (reported in PR #1, not reproduced here)

2026-12-18, one Windows 11 desktop (16 threads, local SSD), Broot `6b2e5092` release build, ffmpeg 9.1. Seven runs each.

| What | Median | Slowest |
|---|---|---|
| Broot: list a folder of 10,000 empty files, then quit | 231 ms | 240 ms |
| Broot: filter that folder by name, then quit | 244 ms | 323 ms |

One 1280×720 frame taken 20 seconds into a generated 60-second 1080p clip:

| Clip | Fast keyframe seek | Exact seek | ffprobe |
|---|---|---|---|
| MP4 (H.264) | 60 ms | 81 ms | 27 ms |
| MKV (H.264) | 62 ms | 88 ms | 34 ms |
| AVI (MPEG-4) | 57 ms | 87 ms | 24 ms |
| WebM (VP9) | 191 ms | 157 ms | 30 ms |

**What this means.** Even in the best case (short clip, fast disk) a frame takes 60 to 450 ms across both machines. Doing that on the interface thread for every key press would be clearly felt, and real files on slow storage will be worse.

Commands:

```sh
broot --conf empty.toml --height 50 --cmd ":pt;:q" FOLDER
broot --conf empty.toml --height 50 --cmd "clip_0999;:pt;:q" FOLDER
ffmpeg -y -v error -skip_frame nokey -noaccurate_seek -ss 20 -i CLIP -an -sn -frames:v 1 -vf SCALE_AND_PAD OUT.png
```

The exact seek leaves out `-skip_frame nokey -noaccurate_seek`.

**Not measured on Windows:** rclone or any network storage, real long videos, drawing time in a real terminal, memory use.

### M1.1 measured on Linux

Same container as above. Release build with `--features dev-media-sim` (a simulated 2 s thumbnail, no ffmpeg). Two set-ups: tmux with `TERM=xterm-kitty`, where the program's raw output was recorded, and a **real Kitty 0.32.2** window in a virtual X display (Xvfb, software OpenGL), driven by Kitty's remote control and read back with screenshots. One run of each, so these are observations, not statistics. CPU is the sum of the process's thread run times from `/proc`.

| What | Result |
|---|---|
| Picture on screen in a real Kitty | Yes. The loading line first, then the generated picture about 2.2 s later, with no key press |
| 46 rapid Down and Up presses in 0.9 s, ending on `z.mp4` | Screenshot 3 s later shows `z.mp4`'s picture, exact colour match with the same file loaded alone. Nothing was drawn 0.35 s after the last key |
| Leave a file 1.0 s into its load, move to another | The first file's picture never appeared in screenshots at 0.6, 1.6, 2.4 and 3.9 s. The second file's appeared by 2.4 s |
| Close the preview panel during a load, then 3.2 s | Nothing drawn, no stray picture. Re-opening the panel loads the current file's picture |
| Resize the window while loading (three sizes in 1 s) and while a picture is shown | The picture appears at the final layout, scaled to the new panel, with no leftover pixels |
| Key press to changed screen while a thumbnail loads (tmux) | 4 to 6 ms, an upper bound that includes tmux's capture time |
| CPU, idle, 3 s | 0.3 to 0.4 ms (0.01% of one core), before and after |
| CPU, selecting a file: 150 ms wait, 2 s simulated load, drawing | 5.2 to 5.3 ms over a 3 s window (0.17% of one core). The `media-worker` thread used 0.8 ms of that |
| CPU, 45 rapid key presses then a 3 s wait | 11.3 ms over 3.65 s (0.31% of one core), `media-worker` 1.1 ms |
| Threads | 4 (Broot's 3 plus `media-worker`). Unchanged by rapid navigation. The worker is started on the first request |
| Resident memory, after one load | 11.7 MB with the media build against 10.6 MB for the plain build, same step (tmux run) |
| Release binary size | 15,195,112 bytes with the feature, 15,191,960 bytes without |
| `:refresh` through `--listen` and `--send` while loading | The new file showed in the tree at once and the load went on undisturbed |
| Text file, folder, failing file, user transformer on `.mp4` | The matching preview replaced the picture. A failing file shows "No preview:" and the reason. The transformer's text won over the media preview |
| Time from the quit key to process exit, traced with `strace -f` | **9 ms** in the plain build and **6 ms** in the media build with a job running |

**The "slow quit" in the first version of this table was a measurement artifact.** Polling for the process to disappear saw 1.0 to 2.0 s, but the trace shows the process exits within 10 ms of the key, with or without a job running. The delay was tmux taking that long to reap the pane's process. No shutdown delay exists in Broot or in this change.

Not checked: WezTerm, Ghostty and Konsole windows, Sixel, native Windows, WSL2, network storage. The virtual display uses software rendering, so Kitty's own drawing speed says nothing about real hardware. Broot's file watcher reported nothing in this container, in the plain build too, so file watching was exercised only through `:refresh`.

### M1.2 seek comparison (Linux)

Measured 2026-12-20 in the `afterglow-dev` container (Debian trixie, ffmpeg 7.1.6, default decoder threads), on the same machine as the baseline above. Three ways to ask ffmpeg for one frame at a set time, each writing a 640 pixel wide PNG to a pipe, as the application does:

- **normal**: `-ss T -i FILE`. The nearest keyframe, then decoding up to T.
- **keyframes**: `-skip_frame nokey -ss T -i FILE`. Nothing between keyframes is decoded.
- **inexact**: `-skip_frame nokey -noaccurate_seek -ss T -i FILE`. The option pair FVM's fast path uses.

Median of 5 runs after one warm-up run with the file in the page cache. CPU is the child's user plus system time. "Valid" counts runs that exited cleanly and gave a whole PNG.

| Input, seek at 10 s unless noted | normal | keyframes | inexact |
|---|---|---|---|
| H.264 1080p, 60 s, keyframe every 8.3 s | 183 ms, 590 ms CPU, 5/5 | 121 ms, 173 ms CPU, 5/5 | 133 ms, 202 ms CPU, 5/5 |
| H.264 1080p, 60 s, one keyframe at the start | 378 ms, 2066 ms CPU, 5/5 | 364 ms, **0/5** | 351 ms, **0/5** |
| HEVC 1080p, 30 s | 200 ms, 866 ms CPU, 5/5 | 148 ms, 176 ms CPU, 5/5 | 160 ms, 183 ms CPU, 5/5 |
| VP9 1080p, 20 s | 279 ms, 749 ms CPU, 5/5 | 258 ms, 679 ms CPU, 5/5 | 258 ms, 1022 ms CPU, 5/5 |
| H.264 4K, 15 s | 440 ms, 1869 ms CPU, 5/5 | 178 ms, **0/5** | 179 ms, **0/5** |
| H.264 360p, 1 hour at 2 fps, seek at 30 min | 99 ms, 118 ms CPU, 5/5 | 86 ms, 100 ms CPU, 5/5 | 88 ms, 99 ms CPU, 5/5 |
| 0.4 s clip, seek at 10 s | **0/5** | **0/5** | **0/5** |

The 0.4 second clip has no frame at 10 s in any mode, which is why the source retries from the start of the file.

**Accuracy.** A 120 s clip with a keyframe every 8.3 s, painted so a frame shows its own time. Asked for 10, 37.3 and 61 s:

| Mode | Time of the frame given |
|---|---|
| normal | within 0.1 s of the asked time |
| keyframes and inexact | the next keyframe: 6.5, 4.4 and 5.5 s late |

At 99.9 s all three were within 0.3 s, because a keyframe happened to be close.

**What it says**
- On H.264 and HEVC files with ordinary keyframes, keyframe-only is about 60 ms faster (183 to 121 ms, 200 to 148 ms) and uses 20 to 30 percent of the CPU time (173 against 590 ms, 176 against 866 ms). On VP9 it saved little: 258 against 279 ms and 679 against 749 ms of CPU. It also gives the next keyframe, so the frame was up to a whole keyframe interval from the asked time.
- On sparse keyframes and on 4K it gave no picture at all in every run, so a retry costs the failed attempt plus the normal one: about 620 ms for the 4K file (178 plus 440), against 440 ms for normal alone.
- `-noaccurate_seek` made no useful difference to latency here. It matches the keyframes-only results, and in the VP9 case it used more CPU.
- Normal seek always produced a picture where one existed. Its worst case, 4K, is 440 ms, which with the 150 ms selection delay is about 590 ms and misses the 500 ms target on that input.

**Rerun.** The sparse-keyframe H.264 file, the ordinary-keyframe H.264 file and the 4K file again with the normal seek only: 15 runs each after a warm-up, medians with the range. Sparse: 394 ms (377 to 424), 15/15 valid. Ordinary keyframes: 179 ms (162 to 213), 15/15. 4K: 455 ms (428 to 517), 15/15. The 528 ms for the sparse file in the paragraph below is not an extraction time. It is the first run's median of 378 ms plus the 150 ms selection delay. Earlier I wrote that it was not on this page and could not be found: that was wrong. The rerun median of 394 ms gives 544 ms with the delay, and 4K gives 455 plus 150, which is 605 ms. Both are over the 500 ms target before rendering. A cold file cache or a busy machine would raise them, and neither was tested.

**Decision.** The default is a normal seek, then one retry from the start. Keyframe-only is not used. The timeline in M3 needs the time to be right, and a thumbnail that sometimes comes from a different part of the video is a worse failure than 60 ms. If CPU use at idle browsing turns out to matter, keyframe-only is the lever, with the normal seek as the retry.

**Limits of this test.** Generated test pictures, not real footage. One machine and one ffmpeg version. A warm file cache, so no disk or network reads. Default decoder threads: the earlier note that one thread trades latency for CPU still applies. The 4K and sparse failures were observed, not diagnosed, and might depend on the encoder settings of these files. HEVC and VP9 were tested at 1080p only. Nothing was run over an rclone mount. Adding the 150 ms selection delay to the first-run medians gave 528 ms for sparse H.264 (378 plus 150) and 590 ms for 4K (440 plus 150). With the rerun medians it is 544 and 605 ms. Both are over 500 ms before rendering. No end-to-end display timings were collected here.

## M1.2 and M1.3 checks on Linux

Measured 2026-12-20 in the `afterglow-dev` container, release build, ffmpeg 7.1.6, no terminal attached. These first numbers came from a harness which was not isolated and counted processes by name. The corrections after the table, and the [comparison below](#hybrid-workspace-compared-with-the-original-layout), supersede them. A local script drives the program through a pseudo-terminal that answers the terminal's queries, and reads the picture from the colours of the half-block cells. It is not in the repository. The clips are generated: 100 solid-colour videos of 2 s at 320 by 180, 25 each of MP4, MKV, AVI and WebM, one distinct colour each, so the picture says which file it came from. No personal media was used. The ffmpeg runs are counted through a logging wrapper placed first on the path.

| Check | Result |
|---|---|
| Each of the four formats | The matching picture appeared 0.36 to 0.45 s after the key press |
| A 0.2 s clip, a one-frame clip, a 5 s clip | All show their picture, 0.43 to 0.56 s after the key. Six ffmpeg runs for three files: the first attempt at 10 s finds no frame, the second starts from zero |
| A clip red for 10 s, then blue | The picture is blue: the default seek is 10 s |
| 100 down keys written at once | The last picture drawn is the selected file, v099, shown 1.10 s after the last key. 3 ffmpeg runs, 1 picture drawn |
| 100 keys, 30 ms apart (3 s) | The last picture is the selected file, 0.86 s after the last key. 4 runs, 2 pictures drawn |
| 100 keys, 120 ms apart (12 s) | The last picture is the selected file, 0.82 s after the last key. 4 runs, 2 pictures drawn |
| Quit (Ctrl-Q) at 8 moments during the work | Exit in 0.02 to 0.09 s. No ffmpeg left at exit, 0.3 s or 2.3 s later |
| `:print_path` exit at 10 moments during the work | Exit in 0.02 to 0.07 s. No ffmpeg left at exit, 0.5 s or 2.5 s later |
| An ffmpeg which hangs and has a child of its own | Quitting kills both at once. Moving to another file kills both of the first one |
| Empty, junk and truncated files | A message after 0.63 to 0.66 s, no picture. 2 ffmpeg runs for each |
| A file with 4 KB of random bytes in the middle | A picture after 0.83 s |
| ffmpeg not on the path | The panel says it is not installed. Keys still work. Quit works |
| Text file, PNG, JSON, folder, with media on and with `media_previews: false` | The same: text and PNG shown, no loading or error line, no ffmpeg run |
| `media_previews: false` on a video | No loading line, no ffmpeg run |

**Correction: the paced runs ended on v098, and the burst sometimes much earlier, because of the test terminal.** The test terminal reported no pixel size and did not answer the cell-size query. On the first picture, Broot then asks the terminal for the cell size and waits up to 200 ms, and keys typed in that wait are lost. This is Broot's own behavior for any image preview, in the original layout and the hybrid alike. It only happens on a terminal which reports no pixel size and answers no query. The hybrid and the original behaved the same. With keys sent one at a time and no pixel size, both builds ended on v098 every time, and a burst of separate writes ended anywhere from v065 to v099. With the media previews off, the same files lost no key. The picture always matched the selected file, so no stale picture was shown. Real terminals report a pixel size, but tmux, screen and some SSH setups may not: check the terminals in use, and see the section below for how the later runs avoid this.

**Correction: the one stray ffmpeg.** In two early runs one ffmpeg was listed 0.5 s after the program exited. Those runs counted ffmpeg by executable name on the whole machine, which also counts other people's ffmpeg, and another session was generating media at the time. The harness now counts only the process ids it started, read from the wrapper's log. No leaked process was found in 12 runs of the 100-key burst, in the 8 and 8 compared runs below, or in the quit tests. This does not prove that the early sighting belonged to someone else.

**Not checked.** Real terminal windows (Kitty, WezTerm, Konsole, Ghostty) were not used, so nothing here shows that a picture is drawn correctly in them. No rclone mount, no unresponsive or disconnected mount, no real footage, no CPU measurement, no run longer than a few minutes, no cold file cache. Timings come from a pseudo-terminal and include the 150 ms selection delay.

## Hybrid workspace compared with the original layout

Measured 2026-12-20 in `afterglow-dev`, release builds, ffmpeg 7.1.6. The original layout is `c041bd58`, the hybrid is the experiment branch with the review merge and the retry fix below. Generated clips only, driven through a pseudo-terminal on one machine. The harness is local, outside the repository, and ran with these settings so that a run cannot touch the user's own files or depend on the terminal:

- A private home and XDG tree, and `BR_INSTALL=no`, so Broot reads and writes no user settings and installs no shell function. An earlier run without this changed the user's Broot shell-function files. Always isolate.
- Kitty graphics switched off in the private settings, so pictures arrive as half-block cells that a script can read, whatever the terminal answers.
- Only processes the run started are counted, by process id from the wrapper's log.

| Check | Original layout | Hybrid |
|---|---|---|
| Four formats, first picture, 32 samples | median 0.32 s, range 0.29 to 0.40 | median 0.32 s, range 0.29 to 0.35 |
| 100 keys at once, last picture after the last key, 8 samples | median 0.66 s, range 0.45 to 0.97 | median 0.68 s, range 0.59 to 0.70 |
| Picture matches the selected file, 8 runs | 8 of 8 | 8 of 8 |
| Selection ends on the last clip, v099, 8 runs | 8 of 8 | 8 of 8 |
| Processes of the run alive after exit | 0 | 0 |
| 100 keys 30 ms and 120 ms apart, 1 run each | v099, picture matches | v099, picture matches |
| Short, one-frame and 5 s clips; red for 10 s then blue | pictures, blue | pictures, blue |
| Empty, junk, truncated file; corrupt middle | message, message, message; picture | the same |
| Quit and move on during a hung ffmpeg with a child | both processes gone | both processes gone |
| ffmpeg missing; text and PNG files; `media_previews: false` | as specified | as specified |

The hybrid is not slower and not different in behavior in any of these checks. Times include the 150 ms selection delay and the pseudo-terminal. Eight samples show a spread, not a percentile.

### A failed preview which is fixed a moment later

Found while comparing, in both layouts. The tree watcher was on, a junk file was selected, and then it was replaced by a valid video.

| The file is fixed | Before the fix | After the fix |
|---|---|---|
| 1 s, 3 s or 9.5 s after the failure | No picture in 40 s, until another change or a new selection | Picture at about 10.2 s, when the window ends |
| 12 s after the failure | Picture 0.3 s later | Picture 0.3 s later |
| 3 s after, then rewritten at 12 s | Picture at 12.4 s | Picture at about 10.3 s |

Cause: a refresh inside the 10 s retry window was dropped, and so was a change which arrived while the failing request was still running. Nothing remembered either, and nothing woke the event loop when the window ended. A download or copy which finishes a few seconds after a failed attempt is a realistic way to hit this. The fix keeps at most one retry per window and never loses the last change. The core remembers the change, and the engine's waker is called when the window ends, so no frontend needs its own timer. Tests: `crates/afterglow-core/tests/retry.rs` and `crates/afterglow-media/tests/wake.rs`. Four of the six retry tests fail without the fix.

## Budgets (proposed)

| Rule | Target |
|---|---|
| Work on the interface thread when a media file is selected | under 5 ms |
| Wait before starting ffmpeg, so fast scrolling starts nothing | 150 ms on a cache miss per the [specification](../../SPEC.md#performance-and-acceptance) |
| Cached frame on screen from selection, skipping the delay | under 100 ms |
| ffmpeg processes for the selected file in M1 | 1 |
| Time for a cancelled ffmpeg to be gone | under 200 ms |
| Work before any file is selected | none |

Decoding the picture also belongs on the worker thread.

## Slow storage (proposed)

On rclone and other network mounts, every seek is a download.

- Only the selected file is read. No prefetch, filmstrip, contact sheet or folder-wide probing unless asked for.
- Use the normal seek, one process at a time, with a timeout. Whether a keyframe-only seek reads less over a mount is not measured, and it was not accurate enough or reliable enough locally to be the default.
- Look up the cache using details Broot already has, rather than reading the file again.
- Show "loading", and let the user move on at once.

**Detecting it.** Broot already depends on `lfs-core`, whose `is_remote` checks treat a mount source containing `:` as remote. rclone mounts are usually named that way, but the name can be changed, so the `fuse.rclone` type should be checked as well. This is untested on a real mount.

**Known limit.** A process stuck reading a dead mount may not die when killed. The worker must give up on it rather than wait, and the interface must never wait for it.
