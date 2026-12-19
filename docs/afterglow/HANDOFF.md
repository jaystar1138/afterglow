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
- **M1.1 is in progress** on `feature/m1-async-preview`: asynchronous preview infrastructure with a test-only slow source. The pull request, when open, is a draft for the owner's review. Do not merge it without the owner.
- Nothing past M1.1 is started. No ffmpeg, no mpv, no persistent cache, no media panel beyond one picture, no theme work, no executable rename.

## Next task after M1.1 (proposed, not approved)

**M1.2, real frame extraction.** Replace the fake source with ffmpeg behind the same generator trait: fast keyframe seek, then exact seek, short-clip fallback, check that the file has content, kill the process on cancel or timeout, and show a clear message when ffmpeg is missing or the file is damaged.
Needs a portable process runner (no process groups). Do not copy FVM code before question 2 in [DECISIONS](DECISIONS.md#waiting-for-the-owner) is answered.

## Not verified yet

- No real terminal other than a headless pseudo-terminal has been checked. WezTerm, Konsole, Kitty and Windows Terminal are untested.
- Nothing has been built or tested on Windows by this project's agents. PR #1 reports a Windows run that was not reproduced.
- No measurement on rclone or other network storage.
- FVM was read and its main behaviors confirmed in the code. It was not run (it does not build on Windows).

## Ground rules

They live in [AGENTS.md](../../AGENTS.md), in the Afterglow section.
