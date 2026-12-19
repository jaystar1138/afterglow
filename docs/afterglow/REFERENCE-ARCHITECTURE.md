# Preview architecture review

Research branch · Linux · Afterglow [1f3abd5](https://github.com/jaystar1138/afterglow/tree/1f3abd5c12a8ce97f09efaa2e9d1f32041dafe45)

**Recommendation for M1.2:** keep the single worker and per-selection result channel. Start with normal FFmpeg seeking. A successful exit can still produce zero bytes. Validate the decoded picture, allow one fallback to the beginning and explicitly stop the child on cancellation or exit.

This reviews the [published design](ARCHITECTURE.md), not Claude's unpublished implementation. It proposes changes for review. It does not change the [decisions](DECISIONS.md), [roadmap](ROADMAP.md) or [specification](../../SPEC.md).

## Five decisions in delivery order

| Stage | Recommendation | Why and cost | Acceptance check |
|---|---|---|---|
| M1.1 | Keep one running job, one replaceable request and one result channel per selection. | Prevents a queue growing during scrolling. No new runtime. | Select A → B → A, change focus and close the panel while loading. Only the newest result draws, without another keypress. |
| M1.2 | Try normal input seeking first. On a successful but empty result at a nonzero offset, retry once at zero if still selected. | Avoids starting a second process on ordinary clips with sparse keyframes. Low complexity. | All four ordinary clips yield a decodable image. The short clip needs the fallback. Invalid inputs show an error. |
| M1.2 | Give each child an owner and one deadline shared by both attempts. | A detached worker can leave FFmpeg running after exit. Moderate lifecycle work. | Cancel during startup, output and fallback. Quit mid-job. Check that the exact child exits and is reaped. |
| M2 | Check the cache on the worker before the 150 ms delay. Invalidate changed files even at the same path. | The [performance budget](PERFORMANCE.md) allows under 100 ms for a hit. A fixed delay before lookup guarantees a miss on that target. | Replace a video at the same path, change the timestamp, corrupt an entry and exercise watcher refresh without a restart loop. |
| M3 | Make the selected frame outrank strip and sheet work. Recheck the current request between frames. | A nine-frame job can otherwise block the next selection. Start with one worker and measure before adding concurrency. | Seek during sheet generation and verify the old sheet never replaces the new frame. |

## Evidence from other projects

- **Yazi** [video previewer](https://github.com/sxyazi/yazi/blob/2e93ed7c780a6dbb134077b75c4e710161e8fbd6/yazi-plugin/preset/plugins/video.lua#L19-L86) checks the selected URL before seeking, looks for a nonempty cached image and limits output dimensions. Adopt selection checks and bounded output. Keep metadata independent so a missing duration does not prevent an initial frame. A file length check alone cannot establish that an image decodes.
- **Yazi** [preload scheduler](https://github.com/sxyazi/yazi/blob/2e93ed7c780a6dbb134077b75c4e710161e8fbd6/yazi-scheduler/src/preload/preload.rs#L59-L71) distinguishes low, normal and high priority. Defer a general scheduler until measured contention justifies it. Never queue speculative remote reads.
- **nnn** [preview plugin](https://github.com/jarun/nnn/blob/ffc8612f1837844346632cf3552c79b58ae36347/plugins/preview-tui#L483-L539) reacts to selection changes and tracks a preview process. Adopt explicit cancellation. Keep Rust child handles instead of a shell, PID files or a second preview window.
- Reviewed [Yazi MIT](https://github.com/sxyazi/yazi/blob/2e93ed7c780a6dbb134077b75c4e710161e8fbd6/LICENSE) and [nnn BSD-2-Clause](https://github.com/jarun/nnn/blob/ffc8612f1837844346632cf3552c79b58ae36347/LICENSE) source as references. No external implementation or private FVM code is included.

## Linux seek experiment

FFmpeg 7.1.6, synthetic 320×180 clips at 5 fps, local temporary storage. Generate with the [fixture script](https://github.com/jaystar1138/afterglow/blob/66c2b29ef5e2e67d607b71bfdc622bcdaf7769c5/tests/media/generate.py) from the separate fixtures branch. Run each command with CLIP set to a generated file. Use a fresh output directory. Check both exit status and byte count.

```sh
out=$(mktemp -d) || exit 1
ffmpeg -v error -ss 20 -skip_frame nokey -i "$CLIP" -frames:v 1 -f image2pipe -vcodec png - > "$out/key.png"
echo "key exit $?"
ffmpeg -v error -ss 20 -i "$CLIP" -frames:v 1 -f image2pipe -vcodec png - > "$out/normal.png"
echo "normal exit $?"
ffmpeg -v error -ss 0 -i "$CLIP" -frames:v 1 -f image2pipe -vcodec png - > "$out/start.png"
echo "start exit $?"
wc -c "$out"/*.png
```

| Input | Keyframes only at 20 s, bytes | Normal at 20 s, bytes | Normal at zero, bytes | Median ms, key / normal |
|---|---:|---:|---:|---:|
| MP4 H.264 | 0 | 20,900 | 15,925 | 92 / 103 |
| MKV H.264 | 0 | 21,724 | 16,222 | 94 / 102 |
| AVI MPEG-4 | 23,927 | 31,404 | 22,528 | 78 / 83 |
| WebM VP9 | 19,624 | 19,624 | 14,944 | 103 / 106 |
| MP4, 0.4 s | 0 | 0 | 16,811 | — |
| Damaged MKV and empty MP4, each | 0 | 0 | 0 | — |

All valid inputs returned status 0 even for empty output. Both invalid inputs returned nonzero throughout. Medians cover five alternating runs per mode, including process startup and reading stdout. The first two keyframe times measure empty results. This experiment measured bytes and latency, not UI rendering or frame accuracy. Repeat with long 1080p and 4K videos and rclone before generalizing. Do not use these figures as product benchmarks.

## Process ownership before real extraction

[Rust Child](https://doc.rust-lang.org/std/process/struct.Child.html) does not stop or reap a process when its handle is dropped. The simulated worker's fire-and-forget shutdown needs a separate cleanup path before launching FFmpeg.

- Spawn directly with path arguments, disabled stdin and bounded dimensions. Avoid waiting on a process with undrained pipes. A private temporary output file is a simple alternative if pipe handling complicates cancellation.
- Poll for completion on the worker with a bounded wait. On timeout or supersession stop the owned child and collect its status. Clean temporary output on every path. Never retry cancellation, timeout, missing tools or invalid media errors.
- On normal application exit request cancellation before worker teardown and allow a bounded cleanup acknowledgement. Test a blocked mount separately. Record any unresolved child rather than claiming cleanup succeeded.
- Keep [media acceptance results](FVM-PARITY.md) separate from this experiment. Terminal wake-up, cache behavior, Windows, real process cleanup and remote storage remain unverified.
