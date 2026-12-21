# Terminal tests

`tests/run.py` drives a built Afterglow binary from outside, in a pseudo-terminal, against generated media.
Deterministic state and worker tests stay in Rust (`cargo test`). These check the running program.

```sh
python3 tests/run.py --binary /path/to/broot             # smoke suite
python3 tests/run.py --binary /path/to/broot --suite all # smoke, failures and retry
python3 tests/run.py --list --suite all                  # case names
```

Cargo is not run here. For the development setup build first, inside `afterglow-dev`:
`cargo build --release --locked`. The binary is also found through `AFTERGLOW_BINARY` and
`$CARGO_TARGET_DIR/release/broot`. The test media is made in a fresh directory under the temporary
folder (`TMPDIR`) and deleted afterwards. `--keep` leaves it, and `--fixtures DIR` reuses it.

Needs Python 3 (standard library only) and FFmpeg with libx264, mpeg4 and libvpx-vp9.

## What a run does

- Prints the binary, the revision of this checkout, the build profile (from the path), the graphics mode,
  and the Python and FFmpeg versions.
- Gives Afterglow a private `HOME` and XDG tree and `BR_INSTALL=no`. Nothing of the user's is read or written.
- Switches Kitty graphics off in those settings, so a picture arrives as half-block cells which the test can read.
  This also avoids the 200 ms wait for a terminal which reports no pixel size.
- Counts and kills only processes this run started, by process id. A shim `ffmpeg` writes its own pid (and its
  helper's) into a log. Nothing is ever found or killed by executable name.
- Gives every case a deadline. A hung case is a failure, and everything it started is released.

The exit code is 0 when no case failed. The report lists passed, failed, skipped and unverified cases separately.

## Suites

| Suite | Cases |
|---|---|
| `smoke` | clean start and quit with the alternate screen left; the four formats; short clips; the 10 s default seek; 100 files in a burst, at 30 ms and at 120 ms (final selection matches the final picture, no leftover processes); A, B, A; resizing |
| `failures` | quit during extraction; moving on from a hung ffmpeg (its whole process group dies); missing ffmpeg; empty, junk, truncated and corrupt files; `media_previews: false` starts no ffmpeg; text, image and json files behave as before |
| `retry` | a broken file fixed three seconds after it failed, inside the ten second window, gets its picture without a key press |
| `graphics` | what Afterglow sends to a terminal which says it is Kitty (and has a pixel size), and to one which answers the Sixel query: each new picture removes the one before, the last is removed at quit, no process is left. The Sixel case needs a binary built with `--features sixel`, and is reported as unverified without it |
| `storage` | opt-in. Set `AFTERGLOW_TEST_MOUNT` to a directory on a dedicated slow or network test mount. Keys, selection and quit stay responsive |

`--inject-fault wrong-frame` and `--inject-fault hang` check that a wrong expectation and a hung case end the run with a failure.

## Slow and disconnected storage

The `storage` suite copies generated clips into `AFTERGLOW_TEST_MOUNT` and removes them afterwards. On a plain
directory it only gives a local baseline. For slow or disconnected storage, make a mount of your own for the test,
for example `rclone mount :local:/some/generated/dir /some/empty/dir --vfs-cache-mode off --tpslimit 4`, run the
suite on it, and stop that rclone process by its process id (`kill -STOP PID`, later `kill -CONT PID`) while
Afterglow is open. Never use an existing mount, and unmount your test mount with `fusermount3 -u` when finished.

## Not covered

- Real Kitty, WezTerm and Konsole windows, and how Sixel looks. The suite reads the text fallback, and checks the Kitty and Sixel protocol output, not the rendering.
- A mount which stops answering. Stopping a mount is done by hand on a dedicated test mount, never on a user's mount.
- Timing thresholds. Add them only after baselines are recorded.

`tests/media/generate.py` makes media for manual checks. This suite makes its own, with flat colours so a picture can be matched to a file name.
