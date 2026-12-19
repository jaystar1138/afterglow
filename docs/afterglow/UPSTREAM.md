# Upstream

Afterglow is a fork of [Canop/broot](https://github.com/Canop/broot) with its full history.

## Baseline

| | |
|---|---|
| Commit | `6b2e50923107e988784a9266b2081b9bdaa8bbe9` (2026-12-18) |
| Version | 1.63.0 plus 10 commits (`v1.63.0-10-g6b2e5092`) |
| Default branch | `main`, same name as upstream |
| License | MIT, Copyright (c) 2018 Canop |

## Baseline build and tests

Run on 2026-12-18 on Windows 11, rustc 1.100.0 (MSVC), with no source changes.

| Command | Result |
|---|---|
| `cargo test --locked` | 176 passed, 0 failed |
| `cargo test --locked --features sixel` | 199 passed, 0 failed |
| `cargo build --release --locked` | Passed, `broot.exe` is 15.7 MB |

Cargo prints one warning, also on unmodified upstream: the `umask` dependency is unused (on Windows).

Not run here: Linux, macOS, the minimum Rust version (1.85), and any real terminal.
Upstream's own [CI run for this commit](https://github.com/Canop/broot/actions/runs/50356032270) passed on Linux, on Windows, and for the 1.85 check.

## Upstream's rules on AI

Broot's [AGENTS.md](../../AGENTS.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md) say that AI agents may not open pull requests or issues there, and that code mostly written by AI is not welcome unless a human has discussed it with the maintainer first. For Afterglow this means:

- Agents never open issues, pull requests or comments on `Canop/broot`.
- Do not plan on upstream accepting Afterglow's code. Assume every change stays in this fork.
- If a fix would help Broot too, such as the one in [ARCHITECTURE](ARCHITECTURE.md#how-broot-works-today-verified), the owner may choose to raise it personally, in their own words.

## Where we touch Broot

The fewer upstream lines we change, the easier every sync is. Proposed for M1 (none of these is changed yet):

| File | Change | Upstream commits in the last 6 months |
|---|---|---|
| `src/media/` | New folder, all the real logic | 0 |
| `src/lib.rs` | Declare the module | 5 |
| `src/task_sync.rs` | `has_event` also checks the held event | 0 |
| `src/app/app_context.rs` | Hold the media engine | 16 |
| `src/preview/preview.rs` | Add the `Media` kind of preview | 8 |
| `src/image/image_view.rs` | Build a view from an already decoded picture | 9 |
| `src/conf/conf.rs` | Media settings | 11 |

Upstream made 192 commits in those six months, 47 of them touching the preview, image, graphics or main app code. Conflicts there are certain over time, so edits must stay small.

## Staying in sync

- `main` holds approved Afterglow work. Upstream arrives by **merge**, not rebase, so published history never changes.
- Sync after each upstream release, and at least monthly. Small syncs are easy; late ones are not.
- Never reformat upstream files or rename things in them without need.

```sh
git fetch upstream
git switch -c sync/broot-X.Y.Z main
git merge vX.Y.Z
cargo test --locked
cargo test --locked --features sixel
```

Then open a pull request **in this fork**, and update the baseline table above.

## Safety

GitHub tools can pick the upstream repository by default in a fork. In every clone:

```sh
git remote set-url --push upstream DISABLED
gh repo set-default jaystar1138/afterglow
```

Always pass `--repo jaystar1138/afterglow` when creating a pull request.
