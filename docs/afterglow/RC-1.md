# v0.1.0-rc.1 readiness (M1 First Light)

State at 2026-12-20. Linux only. Generated media only. This page is a snapshot for the owner's decision: git and GitHub hold the live state of branches and pull requests.

## Recommendation

**No-go today. Go when the owner items below are done.** The code and automated checks are in good shape. What is missing is what only a person can do, and the owner's decisions.

## Scope of this candidate

In: asynchronous preview, ffmpeg frames for MP4, MKV, AVI and WebM, cancellation and process ownership, retry of a failed preview, `media_previews` setting, the hybrid workspace.
Out: metadata presentation, persistent cache, filmstrips, playback, visual redesign, Windows.

## What was done

| Item | Result |
|---|---|
| #16 deferred retry cancellation | Replaced the detached `media-wake` thread with one replaceable deadline on the worker. The session owns it through a handle. Dropping the session, making the retry or shutting down cancels it. The waker runs on the worker thread, outside the lock, and a panic in it is caught. A retry is marked pending only when a wake-up is scheduled. Tests: handle drop, replacement, 300 rapid requests start no thread, shutdown with a pending wake-up, panicking waker, session drop. |
| #12 terminal suite | `tests/run.py`: 18 cases in suites smoke, failures, retry, graphics, plus an opt-in storage case. A wrong expectation and a hung case end the run with a failure. |
| #18 and #19 | Reviewed. #19 fixes the one blocker (a failed metadata probe was repeated on every refresh) and restores the import layout. They are mergeable and tested together with #16. They are not needed for the candidate (see below). |
| Rename to `aglow` | Reviewed, see below. Not done. |

## Verification

Run on `main` at `18335ee5` (after the #16, #12 and rc.1 report merges), 2026-12-21. Each command ran in `afterglow-dev` with a private XDG tree and `BR_INSTALL=no`. The metadata pull requests (#18, #19) are not in this tree.

| Command | Result |
|---|---|
| `cargo check --locked` | pass |
| `cargo test --locked --workspace` | pass, no failures (235 tests in the root crate) |
| `cargo test --locked --features sixel` | pass, no failures (258 tests in the root crate) |
| `cargo test --locked -p afterglow-media -- --ignored` | pass |
| `cargo clippy --locked --workspace --all-targets` | pass (existing Broot warnings only) |
| `cargo build --release --locked` | pass |
| `python3 tests/run.py --binary <release> --suite all` | 17 passed, 1 unverified (Sixel needs a `--features sixel` binary) |
| `python3 tests/run.py --binary <sixel release> --suite graphics` | 2 passed |

Earlier runs on the reconciled tree with #18 and #19 (2026-12-20): the metadata test `cargo test --locked -p afterglow-core --test metadata -- --include-ignored` passed 7, `--inject-fault wrong-frame` and `hang` both ended with a failure and a nonzero exit, and the `storage` case passed on a plain local directory (baseline only).

Process tracking was by process id only. The suite found no process left behind in any run.

## Not verified

- Real Kitty, WezTerm and Konsole windows: how pictures look, and rapid navigation, resizing and cancellation in a window. The suite checks protocol output and the text fallback only.
- Sixel as displayed by Konsole.
- Slow and disconnected storage. A FUSE mount was refused in the working environment, so no test mount could be made. The time limits are tested with blocked calls only.
- The retry case does not yet show a failure on a build without the retry fix.
- Timing thresholds: no baselines are recorded.
- Windows: out of scope.

## Open items for the owner

1. Review and merge, in this order: the #16 pull request, the #12 pull request. The hybrid and M1.2 pull requests from the handoff come first if they are still open.
2. Decide whether #18 and #19 go into the candidate. Recommendation: no. They add an ffprobe run and no visible feature, and metadata presentation is out of scope. If they go in, first confirm the approval to reuse FVM's metadata reader, because the record of it was written by an agent.
3. Run the manual checks of M1.3 in real windows, using the checklist below.
4. Decide the version string. `Cargo.toml` still says Broot's `1.63.0`, so the binary would report that for a `v0.1.0-rc.1` tag.
5. Decide the rename (below), then tag. Nothing here tags or publishes.

## Renaming the executable to `aglow`

Ready to start, not ready for the candidate. Recommendation: rename after rc.1 in its own pull request.

- Smallest change: add `[[bin]] name = "aglow"` and keep the package name `broot`, so upstream syncs keep conflicting only in a few lines.
- The shell function installer writes a function named `br` that runs `broot` (bash, zsh, fish, nushell templates in `src/shell_install/`). Installing it for `aglow` would replace the user's Broot function. It needs its own function name and its own launcher files.
- The configuration directory comes from `ProjectDirs::from("org", "dystroy", "broot")`. Decide whether Afterglow shares Broot's configuration (compatible, but a run can rewrite the user's files) or has its own.
- `build.rs` generates completions and the man page for `broot` and `br`. `src/conf/default_flags.rs` and the CLI help text name `broot`.
- This suite, the dev-environment scripts and the documentation call the binary `broot`. `AFTERGLOW_BINARY` already makes the suite independent of the name.
- The isolated-HOME rule matters more after a rename: a test run must never install the function into a real home.

## Release checklist (rc.1)

Before tagging:

- [ ] Pull requests merged by the owner, in the order above, each checked on `main` afterwards
- [ ] `cargo check`, `cargo test`, `cargo test --features sixel`, `cargo clippy`, `cargo build --release`, all `--locked`, in `afterglow-dev` on the commit to be tagged
- [ ] `python3 tests/run.py --binary <that release binary> --suite all` passes; a second run with a `--features sixel` binary passes the graphics suite
- [ ] Manual, in real windows, with generated clips and a private HOME and XDG tree, `BR_INSTALL=no`:
  - [ ] Kitty: a picture appears for each of the four formats, rapid navigation through 100 files ends on the right picture, resizing redraws, quit leaves no picture behind
  - [ ] WezTerm: the same
  - [ ] Konsole with Sixel: the same, with a Sixel build
  - [ ] tmux: no pixel size, so no stall longer than 200 ms once, and keys typed meanwhile are not lost
  - [ ] a local disk, a slow mount, and a mount which stops answering (stop your own test mount's process; never an existing mount): selecting, moving and quitting stay responsive, and no ffmpeg is left
- [ ] No ffmpeg or ffprobe process left by the run, counted by the process ids the run started
- [ ] `media_previews: false` starts no worker and no ffmpeg
- [ ] Text, image, hex, diff and folder previews unchanged (suite case and a manual look)
- [ ] Version string decided and set; `CHANGELOG.md` and the README usage notes say what M1 does and does not do
- [ ] ROADMAP, HANDOFF and PERFORMANCE updated, with what was run and where
- [ ] The owner approves the tag. Nothing here tags, publishes or merges.
