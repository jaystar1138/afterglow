# Synthetic preview tests

Run `python3 tests/media/generate.py --stress` from the repository root.
Requires Python 3 and FFmpeg with lavfi, libx264, mpeg4 and libvpx-vp9.
Each run prints a fresh temporary directory. Keep the path quoted because it
contains spaces. Omit `--stress` to skip the 100 extra copies. Delete only
that generated directory when finished, including after a failed run.

The script checks that FFmpeg decodes a full frame at 10 seconds for each
24-second sample and at zero for the short clip. This checks the test inputs.
Use an Afterglow build with real extraction enabled for the following
[roadmap](../../docs/afterglow/ROADMAP.md) checks.

1. Select each video. Match the border to its filename. Return from blue to
   red quickly and wait without pressing a key. Red must remain visible.
2. Keep the default 10-second seek. The 0.4-second clip should still show
   a magenta border using an earlier frame.
3. Select the empty and damaged files. Check that the previous frame clears
   and navigation still works. Select ordinary.txt to verify text rendering.
4. In scroll, sort by name and hold Down. Stop at 099 and verify yellow.
   Quit during extraction and check for leftover FFmpeg children.

Record the build revision, OS, terminal and observed results. These repeated
clips exercise selection changes, not unique-content caching or network speed.

## Headless library check

From the workspace root, run
`cargo test --locked -p afterglow-media --test headless -- --ignored`.
The test runs this generator in temporary storage, checks the border pixels
for all four formats and the short clip, rejects both invalid files, and
checks the final selection after 100 requests. It also checks refresh and
shutdown. This exercises the Rust engine without a terminal. The manual
checks above still apply.
