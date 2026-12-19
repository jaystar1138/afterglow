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
- Use the fast keyframe seek, one process at a time, with a timeout.
- Look up the cache using details Broot already has, rather than reading the file again.
- Show "loading", and let the user move on at once.

**Detecting it.** Broot already depends on `lfs-core`, whose `is_remote` checks treat a mount source containing `:` as remote. rclone mounts are usually named that way, but the name can be changed, so the `fuse.rclone` type should be checked as well. This is untested on a real mount.

**Known limit.** A process stuck reading a dead mount may not die when killed. The worker must give up on it rather than wait, and the interface must never wait for it.
