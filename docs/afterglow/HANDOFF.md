# Handoff

For whoever continues, human or agent. Git and GitHub hold the state of branches and pull requests; this page does not repeat it.

## Preferred development path

Continue on the [hybrid workspace](../../crates/afterglow-media/README.md). For quick preview behavior changes, run `cargo test --locked -p afterglow-core` before full integration checks. Keep `e5169e60` as the original comparison build. Test both builds with identical fixtures, build profiles, ffmpeg versions and terminal settings. Record selection-to-display latency, cancellation time, remaining children and interface responsiveness on local and slow storage. Keep FVM unchanged.

## Start here

Check [repository management](REPOSITORY-MANAGEMENT.md) for branch ownership and review responsibilities.

Read the [product specification](../../SPEC.md) (the master document) and track verification in the [media checklist](FVM-PARITY.md).

1. Read [DECISIONS](DECISIONS.md). The strategy is decided. The open questions are listed at the end; none blocks M1.1 or M1.2 design, but FVM's license (question 2) must be settled before any FVM code is copied.
2. Read [ARCHITECTURE](ARCHITECTURE.md), then [UPSTREAM](UPSTREAM.md#safety) and set up the two safety commands in your clone.
3. Run the baseline checks before changing anything ([UPSTREAM](UPSTREAM.md#baseline-build-and-tests) lists what passes today and what already fails).

## Current state

- M0 is done. The foundation documents and the specification are merged.
- **M1.1 is implemented** on `feature/m1-async-preview`: asynchronous preview infrastructure with a test-only slow source. Its pull request is a draft for the owner's review. Do not merge it without the owner. Evidence is in [PERFORMANCE](PERFORMANCE.md#m11-measured-on-linux).
- The [reference review](REFERENCE-ARCHITECTURE.md) compared the design with Yazi, nnn and others. It recommends no change to M1.1. Its section on Codex's validation branches changes one M1.2 recommendation: do not rely on a keyframe-only seek, which can return nothing with exit status 0.
- M1.2 includes real ffmpeg previews and worker-side identity checks. The hybrid build passed automated tests, including a headless short-clip and refresh check. Real terminal validation and matched performance measurements remain open.
- Next follow [M1.3](ROADMAP.md#m13-initial-stability-validation) before deciding whether to retire the original build.

## Not verified yet

- Terminals: M1.1 was checked in a real Kitty 0.32.2 window on a virtual display (Xvfb, software OpenGL) and in tmux with `TERM=xterm-kitty`. Rapid navigation, leaving a file mid-load, closing the panel and resizing were checked in Kitty. WezTerm, Ghostty and Konsole windows have not been tried, and Sixel has not been displayed. Kitty on Linux is the reference terminal, WezTerm and Ghostty come second, and Konsole is for Sixel. Windows Terminal is untested.
- Platform order: Linux only until the Linux media workflow is complete (owner, 2026-12-20). Broot's own Windows code stays untouched, and Windows media features and CI are deferred. Broot turns Kitty detection off on non-Unix systems (`src/kitty/detect_support.rs`), so no picture can appear on native Windows. M1.1 does not change that. WSL2 is a later best-effort target.
- Nothing has been built or tested on Windows by this project's agents. PR #1 reports a Windows run that was not reproduced.
- No measurement on rclone or other network storage.
- FVM was read and its main behaviors confirmed in the code. It was not run (it does not build on Windows).

## Ground rules

They live in [AGENTS.md](../../AGENTS.md), in the Afterglow section.
