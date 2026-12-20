# Decisions

One line per decision, newest first. To change one, add a new line that replaces it.

## Decided

| Date | Decision | Why |
|---|---|---|
| 2026-12-20 | FVM is MIT licensed. The owner approved selective reuse for the FFprobe metadata reader. Preserve the [license notice](../../crates/afterglow-media/LICENSE-FVM) and keep FVM independent | Owner |
| 2026-12-20 | Prefer the hybrid Rust workspace. Broot owns the UI and file operations. The unpublished `afterglow-media` crate owns thumbnail processing. This updates the 2026-12-19 module layout. | Owner. Independent testing and extension with one lockfile. Keep the original build for comparison until hands-on and performance checks are complete. A separate repository and FVM adoption remain undecided. |
| 2026-12-20 | A frame from a damaged video is shown when it decodes as a whole picture, even if ffmpeg ends with an error. A partly written picture is refused | Owner. Implemented in M1.2 |
| 2026-12-20 | The default thumbnail time is 10 s, with one retry from zero for clips without a frame there. A normal seek, not keyframe-only | Owner for 10 s and the retry. The seek follows the [comparison](PERFORMANCE.md#m12-seek-comparison-linux) |
| 2026-12-20 | The interface thread never looks at a media file, not even for its size or time. The worker reads them with a time limit, and a refresh asks the worker whether the picture is still right. After too many blocked reads the storage is called unresponsive | Review of M1.2 by Codex. A `stat` on a dead mount cannot be interrupted |
| 2026-12-20 | A failed media preview is tried again on a refresh only after 10 s. A change inside that window is remembered and applied when it ends (found in the hybrid review: it was dropped before) | Review of M1.2 by Codex: a refresh storm must not start ffmpeg again and again |
| 2026-12-20 | Linux is the only supported development and acceptance platform until the Linux media workflow is complete. Inherited Broot Windows code stays untouched. Windows media work, compatibility guarantees and required Windows CI are deferred | Owner. Replaces the 2026-12-19 line on Windows compatibility |
| 2026-12-20 | Broot keeps selection, staging, file-management safeguards, trash and disk usage. FVM's trash, undo and size view are out of scope | Owner |
| 2026-12-20 | The first playback implementation starts mpv in its own window, as FVM does. The final playback model stays open | Owner, as a starting point |
| 2026-12-19 | Linux with Kitty is the graphics reference. WezTerm and Ghostty are secondary, Konsole is for Sixel. The December 20 Linux scope replaces the earlier Windows compatibility goal. Broot turns Kitty detection off on non-Unix and M1.1 does not change that. WSL2 is a later best-effort target | Owner |
| 2026-12-19 | No async runtime (Tokio or other). Plain threads, one condition variable, standard channels. Revisit only with a concrete need and a measurement | Owner. [Reference review](REFERENCE-ARCHITECTURE.md) R20: no job kind needs it |
| 2026-12-19 | The M1.1 design was checked against Yazi, nnn, lf, fzf, btop and others. No change to M1.1. Later improvements are recorded for review, not started | [REFERENCE-ARCHITECTURE](REFERENCE-ARCHITECTURE.md) |
| 2026-12-19 | M1.1 completes the preview through the existing wake-up channel (`tx_seqs`) and a per-request result channel, not through `Dam::select` and the pending-task hook | Source review: the hook starves the sequence channel (file watching, remote commands) while a job runs, and needs the `has_event` fix. See [ARCHITECTURE](ARCHITECTURE.md#m11-design) |
| 2026-12-19 | The `Dam::has_event` fix and its regression test are a separate commit, not on the M1.1 critical path | Reproduced on Linux; real but not needed by the chosen design |
| 2026-12-19 | Fake thumbnails exist only in tests and in builds with the `dev-media-sim` feature. Normal builds show real pictures only: M1.2 turned ffmpeg on, and the simulated picture exists only with `dev-media-sim` and in tests | Owner: no fake thumbnails as production behavior |
| 2026-12-19 | Public documents describe FVM behavior only. File-level mapping stays local and uncommitted | Owner |
| 2026-12-19 | [SPEC.md](../../SPEC.md) is the master product specification. [FVM-PARITY](FVM-PARITY.md) tracks evidence | Owner |
| 2026-12-19 | Core first: M1 to M5 (media core, caching, panel, playback, stabilization) before any visual redesign in M6 | Owner |
| 2026-12-19 | Agents may open draft pull requests inside this fork, against `main`, at the owner's instruction. Never on `Canop/broot` | Owner. Broot's own AI rules still govern upstream ([UPSTREAM](UPSTREAM.md#upstreams-rules-on-ai)) |
| 2026-12-19 | Strategy 3: media built into Broot's preview panel from `src/media/` | Owner approved the architecture proposal |
| 2026-12-19 | Linux is the primary platform. Windows build and test compatibility is kept. Replaced on 2026-12-20, see above | Owner |
| 2026-12-19 | No private FVM source is imported in M1.1. FVM is not modified | Owner |
| 2026-12-19 | Afterglow gets its own configuration, cache and state folders, when settings are introduced | Owner. Paths in [SPEC](../../SPEC.md#preview-lifecycle-and-storage) |
| 2026-12-19 | The executable becomes `aglow` at the end of M1, not before | Owner |
| 2026-12-19 | Afterglow numbers its own versions, from `v0.1.0`, with an Afterglow tag prefix | Owner |
| 2026-12-19 | Sixel stays opt-in until tested | Owner |
| 2026-12-19 | Inherited GitHub workflows are reviewed before being enabled. Review: [UPSTREAM](UPSTREAM.md) | Owner |
| 2026-12-18 | Afterglow is a public GitHub fork of Broot that keeps its history, license and credits | Owner |
| 2026-12-18 | FVM stays independent and is not modified | Owner |
| 2026-12-18 | Broot owns the terminal; there is never a second interface | Owner |
| 2026-12-18 | Previews never block navigation | Owner |

## Owner approvals

These resolutions include the Linux scope update of December 20, 2026. Approval of a policy does not mean its GitHub setting is active.

| Topic | Resolution |
|---|---|
| Playback | M4 launches mpv in a detached window. Continue browsing and update the played file without resetting later navigation. Foreground playback is deferred. |
| FVM | Keep FVM private and independent. Implement behavior from the specification. Selective reuse of the MIT-licensed metadata reader is approved. Keep the copyright and permission notice. |
| Issues | Enable Issues with templates for bugs, features, performance, terminals and engineering. Remove inherited sponsorship configuration and retain upstream attribution. |
| Actions | Enable reviewed, read-only Linux builds and tests, Sixel, Clippy, media regression tests and the minimum Rust check. Lock Cargo dependencies. |
| Event handling | Retain the isolated `Dam::has_event` fix and regression test for independent review. PR #4 includes the fix. |
| Specification | Accept PR #2 as incorporated through PR #1. No separate merge is needed. |

Linux with Kitty is the reference. Windows support and CI are deferred. Stabilize the core through M5 before visual redesign. Codex leads architecture and sequencing, Claude leads implementation and both test. Require independent review, keep auto-merge disabled and reserve merge and release approval for the owner. See [repository management](REPOSITORY-MANAGEMENT.md).

## Waiting for the owner

The initial playback mode is settled. Any later foreground mode, migration of FVM to the shared library, new milestone or merge requires separate approval.
