This open-source non commercial project favors human interaction over LLM-assisted productivity.

AI agents are welcome to help humans diagnose, understand, navigate the documentation, find solutions, but not create.

AI agents are not allowed to open PRs on this project.
A PR description MUST be written by an human.

PRs whose code is mostly written by an AI agent are not welcome unless the motivation and design have been prealably discussed by an human with the maintainer of the project (Denys Séguret, aka Canop, aka dystroy).

AI agents are not allowed to post issues on this project.

Issues whose text has been written by an AI agent are not welcome.

Broot documentation, including contribution guidelines: https://dystroy.org/broot/

---

# Afterglow (this fork)

Everything above is Broot's own text, kept unchanged. It governs anything sent to `Canop/broot`, and it still applies there.
The rules below are for work inside `jaystar1138/afterglow`, where the owner has asked for agents' help.

## Before you start

1. Read [repository management](docs/afterglow/REPOSITORY-MANAGEMENT.md), [AFTERGLOW.md](AFTERGLOW.md), [SPEC.md](SPEC.md) (the master specification), [DECISIONS](docs/afterglow/DECISIONS.md) and [HANDOFF](docs/afterglow/HANDOFF.md).
2. Do not start a milestone or a feature without the owner's approval.
3. When the docs and the code disagree, trust the code, then fix the doc.

## Never

- Never open issues, pull requests or comments on `Canop/broot`, and never push there.
- Never change the FVM repository, or copy FVM code here before the owner has settled its license.
- Never merge, tag, release or force-push unless the owner asks.
- Never put secrets, private paths or personal media names in this public repository.
- Never commit FVM file paths, function names or source excerpts. Describe behavior. Keep any detailed mapping local and uncommitted.

## Code

- Keep the Broot adapter in `src/media/`, preview session policy in `crates/afterglow-core/`, and terminal-independent processing in `crates/afterglow-media/`. Keep edits to Broot's files few and small, and list them in [UPSTREAM](docs/afterglow/UPSTREAM.md).
- Do not reformat or tidy upstream code. Follow the style around you and `rustfmt.toml`.
- Broot owns the terminal. Media code never reads input or writes to the screen.
- Nothing slow on the interface thread: no ffmpeg, no decoding, no waiting on a network file.
- Every external process has an owner, a timeout and a way to be cancelled.
- No background reading of network storage before a file is selected.
- No new dependency or abstraction without a present need.
- Files that are not media must behave exactly as in Broot.

## Checks

```sh
cargo check --locked
cargo test --locked
cargo test --locked --features sixel
cargo clippy --locked --all-targets
cargo build --release --locked
```

`cargo fmt --check` already fails on upstream's code. Format only the files you add.

Say exactly what you ran and where. A check that did not run is "not verified", never "passed".
Update the affected documents in the same pull request. Pull requests go to this fork only: `gh pr create --repo jaystar1138/afterglow`.
