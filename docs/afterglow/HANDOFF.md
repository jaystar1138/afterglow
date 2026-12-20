# Handoff

For whoever continues, human or agent. Git and GitHub hold the state of branches and pull requests; this page does not repeat it.

## Preferred development path

Continue on the [hybrid workspace](../../crates/afterglow-media/README.md). For quick preview behavior changes, run `cargo test --locked -p afterglow-core` before full integration checks. Keep `c041bd58` (the original layout with the M1.2 review fixes) as the comparison build. Test both builds with identical fixtures, build profiles, ffmpeg versions and terminal settings. Record selection-to-display latency, cancellation time, remaining children and interface responsiveness on local and slow storage. Keep FVM unchanged.

## Start here

Check [repository management](REPOSITORY-MANAGEMENT.md) for branch ownership and review responsibilities.

Read the [product specification](../../SPEC.md) (the master document) and track verification in the [media checklist](FVM-PARITY.md).

1. Read [DECISIONS](DECISIONS.md). The strategy is decided. Selective reuse of the MIT-licensed metadata reader is approved.
2. Read [ARCHITECTURE](ARCHITECTURE.md), then [UPSTREAM](UPSTREAM.md#safety) and set up the two safety commands in your clone.
3. Run the baseline checks before changing anything ([UPSTREAM](UPSTREAM.md#baseline-build-and-tests) lists what passes today and what already fails).

## Current state

- M0 is done. The foundation documents and the specification are merged.
- M1.1 merged in #4. Real thumbnails merged in #8 and the hybrid workspace merged in #13. The comparison build remains available at `c041bd58`.
- The [Linux CI proposal](https://github.com/jaystar1138/afterglow/pull/14) carries forward the templates and checks from #5. The [metadata proposal](https://github.com/jaystar1138/afterglow/pull/18) adds a library API and cancellable metadata processing for selected files. The panel and cache remain separate work.
- Track [Python automation](https://github.com/jaystar1138/afterglow/issues/12) and [retry cancellation](https://github.com/jaystar1138/afterglow/issues/16) during M1.3.
- **M1.3 checks have been run on Linux** with generated clips in a pseudo-terminal: four formats, short clips, 100-video navigation, quit during extraction, a hung ffmpeg, damaged files, missing ffmpeg and non-media files. The original layout and the hybrid were compared on the same generated fixtures and behave the same, see [PERFORMANCE](PERFORMANCE.md#hybrid-workspace-compared-with-the-original-layout). That comparison also records a retry bug found and fixed in the hybrid (a file fixed inside the 10 s window stayed on the error). No mpv, no persistent cache, no media panel beyond one picture, no theme work, no executable rename.

## Next

**Finish M1.3 by hand, then M2.** The original build and the hybrid have been compared and match, see [PERFORMANCE](PERFORMANCE.md#hybrid-workspace-compared-with-the-original-layout), so retiring the original is the owner's decision. Two points for any test driver: run Broot with a private home and XDG tree and `BR_INSTALL=no`, because a run with the real home rewrites the user's shell-function files, and switch Kitty graphics off in those settings for a text harness (`kitty_graphics_display: none`), because a terminal which reports no pixel size makes Broot wait up to 200 ms at the first picture and lose the keys typed meanwhile. The headless four-format test is `#[ignore]`d: run it with `cargo test --locked -p afterglow-media --test headless -- --ignored`. M1.3 still needs a person at a real terminal: Kitty, WezTerm and Konsole windows, a local disk and an rclone mount, and a mount which stops answering. The [selected-file metadata reader](../../crates/afterglow-media/README.md) runs on the existing worker when a caller opts in through `PreviewSession::select_with_metadata`. Panel integration and persistent caching remain separate work.

## Not verified yet

- Terminals: M1.2 was checked only in a pseudo-terminal with scripted answers, never in a real window. M1.1 was checked in a real Kitty 0.32.2 window on a virtual display (Xvfb, software OpenGL) and in tmux with `TERM=xterm-kitty`. Rapid navigation, leaving a file mid-load, closing the panel and resizing were checked in Kitty. WezTerm, Ghostty and Konsole windows have not been tried, and Sixel has not been displayed. Kitty on Linux is the reference terminal, WezTerm and Ghostty come second, and Konsole is for Sixel. Windows Terminal is untested.
- Platform order: Linux only until the Linux media workflow is complete (owner, 2026-12-20). Broot's own Windows code stays untouched, and Windows media features and CI are deferred. Broot turns Kitty detection off on non-Unix systems (`src/kitty/detect_support.rs`), so no picture can appear on native Windows. M1.1 does not change that. WSL2 is a later best-effort target.
- Nothing has been built or tested on Windows by this project's agents. PR #1 reports a Windows run that was not reproduced.
- No measurement on rclone or other network storage, and nothing with a mount that stops answering. The code has time limits for that case, and they are tested with blocked calls, not with a real mount.
- FVM was read and its main behaviors confirmed in the code. It was not run (it does not build on Windows).

## Ground rules

They live in [AGENTS.md](../../AGENTS.md), in the Afterglow section.
