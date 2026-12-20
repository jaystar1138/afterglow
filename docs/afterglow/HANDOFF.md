# Handoff

For whoever continues, human or agent. Git and GitHub hold the state of branches and pull requests; this page does not repeat it.

## Hybrid experiment

The [workspace prototype](../../crates/afterglow-media/README.md) runs the existing Afterglow thumbnail engine behind a separate Rust API. Next compare the prototype with the original build on identical generated fixtures in a real Linux terminal, including cancellation and slow storage. Keep FVM unchanged.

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
- Before M1.2: Codex's `codex/preview-research` creates a file at the same path as `REFERENCE-ARCHITECTURE.md`. Agree a name and order for the two before either merges.
- Same-path refresh limitation (M1.1 keeps a media preview by path only) is a required M1.2 task: see [ARCHITECTURE](ARCHITECTURE.md#m11-design).
- Nothing past M1.1 is started. No ffmpeg, no mpv, no persistent cache, no media panel beyond one picture, no theme work, no executable rename.

## Next task after M1.1 (proposed, not approved)

**M1.2, real frame extraction.** Replace the fake source with ffmpeg behind the same generator trait: normal seek, then one retry from the start for short clips (decided by the [seek comparison](PERFORMANCE.md#m12-seek-comparison-linux)), check that the file has content, kill the process on cancel or timeout, and show a clear message when ffmpeg is missing or the file is damaged.
Linux only: use a process group and kill the group on cancel and timeout. Windows is deferred. Do not copy FVM code before question 2 in [DECISIONS](DECISIONS.md#waiting-for-the-owner) is answered.

## Not verified yet

- Terminals: M1.1 was checked in a real Kitty 0.32.2 window on a virtual display (Xvfb, software OpenGL) and in tmux with `TERM=xterm-kitty`. Rapid navigation, leaving a file mid-load, closing the panel and resizing were checked in Kitty. WezTerm, Ghostty and Konsole windows have not been tried, and Sixel has not been displayed. Kitty on Linux is the reference terminal, WezTerm and Ghostty come second, and Konsole is for Sixel. Windows Terminal is untested.
- Platform order: Linux only until the Linux media workflow is complete (owner, 2026-12-20). Broot's own Windows code stays untouched, and Windows media features and CI are deferred. Broot turns Kitty detection off on non-Unix systems (`src/kitty/detect_support.rs`), so no picture can appear on native Windows. M1.1 does not change that. WSL2 is a later best-effort target.
- Nothing has been built or tested on Windows by this project's agents. PR #1 reports a Windows run that was not reproduced.
- No measurement on rclone or other network storage.
- FVM was read and its main behaviors confirmed in the code. It was not run (it does not build on Windows).

## Ground rules

They live in [AGENTS.md](../../AGENTS.md), in the Afterglow section.
