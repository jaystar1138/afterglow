# Decisions

One line per decision, newest first. To change one, add a new line that replaces it.

## Decided

| Date | Decision | Why |
|---|---|---|
| 2026-12-19 | M1.1 completes the preview through the existing wake-up channel (`tx_seqs`) and a per-request result channel, not through `Dam::select` and the pending-task hook | Source review: the hook starves the sequence channel (file watching, remote commands) while a job runs, and needs the `has_event` fix. See [ARCHITECTURE](ARCHITECTURE.md#m11-design) |
| 2026-12-19 | The `Dam::has_event` fix and its regression test are a separate commit, not on the M1.1 critical path | Reproduced on Linux; real but not needed by the chosen design |
| 2026-12-19 | Fake thumbnails exist only in tests and in builds with the `dev-media-sim` feature. Normal builds route no file to the media preview until M1.2 | Owner: no fake thumbnails as production behavior |
| 2026-12-19 | Public documents describe FVM behavior only. File-level mapping stays local and uncommitted | Owner |
| 2026-12-19 | [SPEC.md](../../SPEC.md) is the master product specification. [FVM-PARITY](FVM-PARITY.md) tracks evidence | Owner |
| 2026-12-19 | Core first: M1 to M5 (media core, caching, panel, playback, stabilization) before any visual redesign in M6 | Owner |
| 2026-12-19 | Agents may open draft pull requests inside this fork, against `main`, at the owner's instruction. Never on `Canop/broot` | Owner. Broot's own AI rules still govern upstream ([UPSTREAM](UPSTREAM.md#upstreams-rules-on-ai)) |
| 2026-12-19 | Strategy 3: media built into Broot's preview panel from `src/media/` | Owner approved the architecture proposal |
| 2026-12-19 | Linux is the primary platform. Windows build and test compatibility is kept | Owner |
| 2026-12-19 | No private FVM source is imported in M1.1. FVM is not modified | Owner |
| 2026-12-19 | Afterglow gets its own configuration, cache and state folders, when settings are introduced | Owner. Paths in [SPEC](../../SPEC.md#preview-lifecycle-and-storage) |
| 2026-12-19 | The executable becomes `aglow` at the end of M1, not before | Owner |
| 2026-12-19 | Afterglow numbers its own versions, from `v0.1.0`, with an Afterglow tag prefix | Owner |
| 2026-12-19 | Sixel stays opt-in until tested | Owner |
| 2026-12-19 | Inherited GitHub workflows are reviewed before being enabled. Review: [UPSTREAM](UPSTREAM.md#inherited-github-workflows) | Owner |
| 2026-12-18 | Afterglow is a public GitHub fork of Broot that keeps its history, license and credits | Owner |
| 2026-12-18 | FVM stays independent and is not modified | Owner |
| 2026-12-18 | Broot owns the terminal; there is never a second interface | Owner |
| 2026-12-18 | Previews never block navigation | Owner |

## Owner approvals

Approved December 18, 2026. These resolutions replace the six outstanding questions. Approval of a policy does not mean its GitHub setting is active.

| Topic | Resolution |
|---|---|
| Playback | M4 launches mpv in a detached window. Continue browsing and update the played file without resetting later navigation. Foreground playback is deferred. |
| FVM | Keep FVM private and independent. Implement behavior from the specification. No source reuse or license change is approved. |
| Issues | Enable Issues with templates for bugs, features, performance, terminals and engineering. Remove inherited sponsorship configuration and retain upstream attribution. |
| Actions | Enable reviewed, read-only Linux and Windows builds and tests, Sixel, Clippy, media regression tests and the minimum Rust check. Lock Cargo dependencies. |
| Event handling | Retain the isolated `Dam::has_event` fix and regression test for independent review. This does not approve merging PR #4. |
| Specification | Accept PR #2 as incorporated through PR #1. No separate merge is needed. |

Linux with Kitty is the reference. Maintain Windows build compatibility. Stabilize the core through M5 before visual redesign. Codex leads architecture and sequencing, Claude leads implementation and both test. Require independent review, keep auto-merge disabled and reserve merge and release approval for the owner. See [repository management](REPOSITORY-MANAGEMENT.md).

## Waiting for the owner

None from the original six questions. Future milestone and merge approvals remain separate.
