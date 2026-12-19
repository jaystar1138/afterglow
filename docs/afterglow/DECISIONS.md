# Decisions

One line per decision, newest first. To change one, add a new line that replaces it.

## Decided

| Date | Decision | Why |
|---|---|---|
| 2026-12-18 | Afterglow is a public GitHub fork of Broot that keeps its history, license and credits | Set by the owner |
| 2026-12-18 | FVM stays independent and is not modified | Set by the owner |
| 2026-12-18 | Broot owns the terminal; there is never a second interface | Set by the owner |
| 2026-12-18 | Previews never block navigation | Set by the owner |
| 2026-12-18 | Planning only until M1 is approved | Set by the owner |

## Waiting for the owner

| # | Question | Recommendation |
|---|---|---|
| 1 | Accept strategy 3, media built into Broot's preview from its own module? | Yes. See [ARCHITECTURE](ARCHITECTURE.md#the-three-strategies) |
| 2 | FVM has no license. May its code be brought here under MIT? | Yes, for the parts listed in [MEDIA-ENGINE](MEDIA-ENGINE.md#how-much-of-fvm-can-be-reused). Needed before M1 step 2 |
| 3 | FVM is private, but these public documents name its files and functions. Is that fine? | Your call. They are public as soon as the branch is pushed. No FVM code is included |
| 4 | Which platforms must M1 support? | Linux and Windows, as Broot's CI does. Playback extras can start on Linux |
| 5 | When does `broot` become `aglow`? | At the end of M1. It affects the package, completions, the `br` shell function and the settings folder |
| 6 | Share Broot's settings folder or use a separate one? | Separate, so both can be installed. Today it is shared (`app_dirs` in `src/conf/mod.rs`) |
| 7 | Turn on Sixel by default? | Decide in M1 after testing Konsole and Windows Terminal. It needs Rust 1.90, above Broot's 1.85 |
| 8 | How do Afterglow versions relate to Broot's 1.63.0? | Own numbers from `v0.1.0`, with the Broot version shown beside it. Use a tag prefix, as Broot already has `v0.x` tags |
| 9 | Turn on GitHub Actions and Issues in the fork? | Yes to both, before M1 |
