# Handoff

For whoever continues, human or agent. Git and GitHub hold the state of branches and pull requests; this page does not repeat it.

## Start here

Check [repository management](REPOSITORY-MANAGEMENT.md) for branch ownership and review responsibilities.

Read the [product specification](../../SPEC.md) (the master document) and track verification in the [media checklist](FVM-PARITY.md).

1. Read [DECISIONS](DECISIONS.md). The strategy is decided. The open questions are listed at the end; none blocks M1.1 or M1.2 design, but FVM's license (question 2) must be settled before any FVM code is copied.
2. Read [ARCHITECTURE](ARCHITECTURE.md), then [UPSTREAM](UPSTREAM.md#safety) and set up the two safety commands in your clone.
3. Run the baseline checks before changing anything ([UPSTREAM](UPSTREAM.md#baseline-build-and-tests) lists what passes today and what already fails).

## Current state

- M0 is done. The foundation documents and the specification are merged.
- **M1.1 is implemented** on `feature/m1-async-preview`: asynchronous preview infrastructure. Its pull request is a draft for the owner's review. Do not merge it without the owner. Evidence is in [PERFORMANCE](PERFORMANCE.md#m11-measured-on-linux).
- The [reference review](REFERENCE-ARCHITECTURE.md) compared the design with Yazi, nnn and others. It recommends no change to M1.1. Its section on Codex's validation branches changes one M1.2 recommendation: do not rely on a keyframe-only seek, which can return nothing with exit status 0.
- Before M1.2: Codex's `codex/preview-research` creates a file at the same path as `REFERENCE-ARCHITECTURE.md`. Agree a name and order for the two before either merges.
- **M1.2 is implemented** in stacked draft pull requests on top of M1.1: the process runner, ffmpeg frame extraction, the seek comparison, ffmpeg turned on with the `media_previews` setting, and a follow-up for review findings (file checks on the worker, process ownership, damaged frames). Merge order for the owner: the review fixes, the docs, M1.1, then M1.2 in order. Each pull request targets the one before it.
- **M1.3 checks have been run on Linux** with generated clips in a pseudo-terminal: four formats, short clips, 100-video navigation, quit during extraction, a hung ffmpeg, damaged files, missing ffmpeg and non-media files. Results and gaps are in [PERFORMANCE](PERFORMANCE.md#m12-and-m13-checks-on-linux). No mpv, no persistent cache, no media panel beyond one picture, no theme work, no executable rename.

## Next

**Finish M1.3 by hand, then M2.** M1.3 still needs a person at a real terminal: Kitty, WezTerm and Konsole windows, a local disk and an rclone mount, and a mount which stops answering. Nothing in M2 (the persistent cache) or later is started. The owner approves each milestone before it starts. Do not copy FVM code before question 2 in [DECISIONS](DECISIONS.md#waiting-for-the-owner) is answered.

## Not verified yet

- Terminals: M1.2 was checked only in a pseudo-terminal with scripted answers, never in a real window. M1.1 was checked in a real Kitty 0.32.2 window on a virtual display (Xvfb, software OpenGL) and in tmux with `TERM=xterm-kitty`. Rapid navigation, leaving a file mid-load, closing the panel and resizing were checked in Kitty. WezTerm, Ghostty and Konsole windows have not been tried, and Sixel has not been displayed. Kitty on Linux is the reference terminal, WezTerm and Ghostty come second, and Konsole is for Sixel. Windows Terminal is untested.
- Platform order: Linux only until the Linux media workflow is complete (owner, 2026-12-20). Broot's own Windows code stays untouched, and Windows media features and CI are deferred. Broot turns Kitty detection off on non-Unix systems (`src/kitty/detect_support.rs`), so no picture can appear on native Windows. M1.1 does not change that. WSL2 is a later best-effort target.
- Nothing has been built or tested on Windows by this project's agents. PR #1 reports a Windows run that was not reproduced.
- No measurement on rclone or other network storage, and nothing with a mount that stops answering. The code has time limits for that case, and they are tested with blocked calls, not with a real mount.
- FVM was read and its main behaviors confirmed in the code. It was not run (it does not build on Windows).

## Ground rules

They live in [AGENTS.md](../../AGENTS.md), in the Afterglow section.
