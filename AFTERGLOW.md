# Afterglow

**Browse everything. Preview anything. Stay in the terminal.**

Afterglow is a terminal file manager built on [Broot](https://github.com/Canop/broot), with video previews based on FVM, a terminal video browser by the same owner as this fork.
Broot does the file management. Afterglow adds one thing: a media-aware preview panel.

> **Status: M0 (foundation) done. M1.1 (asynchronous preview) and M1.2 (real ffmpeg frames, Linux only) are in review.** Once they land, MP4, MKV, AVI and WebM files show a picture in the preview panel when ffmpeg is installed. Set `media_previews: false` to turn that off. M1.3 (stability checks in real terminals) is not done.

## Documents

| Read this | To learn |
|---|---|
| [Product specification](SPEC.md) | Required behavior and core acceptance criteria |
| [Repository management](docs/afterglow/REPOSITORY-MANAGEMENT.md) | Roles, parallel work, review and merge approval |
| [FVM parity](docs/afterglow/FVM-PARITY.md) | Media feature checks and evidence |
| [VISION](docs/afterglow/VISION.md) | What Afterglow is, and what it is not |
| [ARCHITECTURE](docs/afterglow/ARCHITECTURE.md) | How Broot works, the three strategies compared, the recommendation |
| [MEDIA-ENGINE](docs/afterglow/MEDIA-ENGINE.md) | What can be reused from FVM, and the proposed media module |
| [ROADMAP](docs/afterglow/ROADMAP.md) | Milestones M0 to M7 and when each is done |
| [PERFORMANCE](docs/afterglow/PERFORMANCE.md) | Baseline measurements, budgets and slow-storage rules |
| [UPSTREAM](docs/afterglow/UPSTREAM.md) | The Broot baseline, syncing, and upstream's rules on AI |
| [DECISIONS](docs/afterglow/DECISIONS.md) | What is decided and what still needs the owner |
| [HANDOFF](docs/afterglow/HANDOFF.md) | Where to start |

Broot's own [README](README.md) is unchanged and still describes the program in this repository.

## Credits and license

Broot is written by Denys Séguret (Canop) and contributors, under the [MIT license](LICENSE), which this fork keeps.
Afterglow is an independent fork. It is not affiliated with or endorsed by the Broot project: please do not report Afterglow problems there.
