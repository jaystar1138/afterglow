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

**Linux** (primary), 2026-12-19, rustc 1.97.0, Ubuntu container, no source changes:

| Command | Result |
|---|---|
| `cargo check --locked` | Passed |
| `cargo test --locked` | 187 unit + 7 integration passed, 0 failed |
| `cargo test --locked --features sixel` | 210 unit + 7 integration passed, 0 failed |
| `cargo clippy --locked --all-targets` | Passed with warnings (1 in the library, 18 more in test code), all already in upstream |
| `cargo build --release --locked` | Passed |
| `cargo fmt --check` | **Fails on unmodified upstream** (489 differing hunks). Do not reformat upstream files to fix it. Format only new files |

**Windows**, reported in PR #1 on 2026-12-18 with rustc 1.100.0 (MSVC), not reproduced here: `cargo test --locked` 176 passed, with `--features sixel` 199 passed, release build passed. The counts differ from Linux because some tests only exist on Linux.
Cargo prints one warning on Windows, also on unmodified upstream: the `umask` dependency is unused.

Not run: macOS, the minimum Rust version (1.85), and any real terminal.
Upstream's own [CI run for this commit](https://github.com/Canop/broot/actions/runs/50356032270) passed on Linux, on Windows, and for the 1.85 check.

## GitHub workflows and templates

The fork carries one workflow, `.github/workflows/tests.yml`. It runs on pushes and pull requests to `main`, on Ubuntu only while Linux is the only supported platform:

- build and test every workspace crate with `--locked`, then again with `--features sixel`. ffmpeg is installed and `AFTERGLOW_REQUIRE_FFMPEG=1` makes a missing ffmpeg fail the media tests instead of skipping them;
- `cargo clippy --locked --workspace --all-targets`, and `cargo +1.85 check --locked --workspace --all-targets` for the minimum Rust version.

It uses no secrets, publishes nothing and has read-only repository permissions. Windows is not built until Linux media work is complete ([DECISIONS](DECISIONS.md)). The minimum-version job does not build the `sixel` feature, which needs Rust 1.90.

Broot's `.github/FUNDING.yml` is removed because it points at Broot's maintainer. Broot's two issue templates are replaced by five Afterglow templates (bug, feature, engineering, terminal, performance). Whether Issues are switched on is a repository setting; check it live.

## Upstream's rules on AI

Broot's [AGENTS.md](../../AGENTS.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md) say that AI agents may not open pull requests or issues there, and that code mostly written by AI is not welcome unless a human has discussed it with the maintainer first. For Afterglow this means:

- Agents never open issues, pull requests or comments on `Canop/broot`.
- Do not plan on upstream accepting Afterglow's code. Assume every change stays in this fork.
- If a fix would help Broot too, such as the one in [ARCHITECTURE](ARCHITECTURE.md#how-broot-works-today-verified), the owner may choose to raise it personally, in their own words.

## Where we touch Broot

The fewer upstream lines we change, the easier every sync is. Changed by M1.1 (all on `feature/m1-async-preview`; the last row is later):

| File | Change | Upstream commits in the last 6 months |
|---|---|---|
| `src/media/` | Preview routing, display, event-loop adapter and integration tests | 0 |
| `crates/afterglow-core/` | Frontend-independent preview sessions and commands | 0 |
| `crates/afterglow-media/` | Workspace library for thumbnail generation and scheduling | 0 |
| `Cargo.toml`, `Cargo.lock` | Local workspace dependency and forwarding of `dev-media-sim` | n/a |
| `src/lib.rs` | Declare the module | 3 |
| `tests/dam_held_event.rs` | New. Regression test for the `has_event` fix | 0 |
| `src/task_sync.rs` | `has_event` also checks the held event (separate commit, not needed by the M1.1 design) | 1 |
| `src/app/app.rs` | Give the media engine the sequence sender | n/a |
| `src/preview/preview_state.rs` | Keep a media preview on `:refresh` and ask it to check itself | n/a |
| `src/cli/mod.rs` | The panic hook leaves the terminal alone for a panic on the media worker thread, which is caught | n/a |
| `src/app/app_context.rs` | Hold the media engine, built from the `media_previews` setting | 14 |
| `src/conf/conf.rs` | One setting, `media_previews` | n/a |
| `resources/default-conf/conf.hjson` | A commented example of `media_previews` | n/a |
| `src/preview/preview.rs` | Add the `Media` kind of preview | 6 |
| `src/image/image_view.rs` | Build a view from an already decoded picture | 3 |
| `src/conf/conf.rs` | Media settings (later, not M1.1) | 7 |

Upstream made 102 commits in the six months to 2026-12-19 (counted again on 2026-12-19; PR #1 said 192), 30 of them touching the preview, image, graphics or app folders. Conflicts there are certain over time, so edits must stay small.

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
