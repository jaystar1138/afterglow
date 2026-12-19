# Afterglow repository management

This workflow applies to [jaystar1138/afterglow](https://github.com/jaystar1138/afterglow). The [product specification](../../SPEC.md) defines the intended behavior. The [roadmap](ROADMAP.md) sets the order of work.

## Responsibilities

| Area | Lead | Responsibility |
|---|---|---|
| Product direction | Owner (`jaystar1138`) | Set priorities, approve features and milestones, and settle scope or licensing questions. |
| Architecture and sequencing | Codex | Guide technical design, identify dependencies and recommend the next task within approved scope. |
| Rust implementation | Claude | Implement the approved change, add focused tests and document behavior and limitations. |
| Independent review | Codex | Review Claude's actual diff and test evidence, identify regressions and recommend whether to merge. |
| Performance and research | Codex | Maintain reproducible benchmarks, compare approaches and separate research findings from product results. |
| Regression testing | Claude and Codex | Claude tests the implementation. Codex checks the affected workflows independently where possible. |
| Merge approval | Owner | Decide whether to merge. Only merge, tag, release or force-push when explicitly instructed by the owner. |

For changes authored by Codex, Claude or the owner provides independent review. Authors may verify their work but cannot count self-review as independent review. Technical recommendations do not grant merge authority.

## Parallel work

1. Fetch the fork's latest main branch. Check open pull requests, remote branches and the [handoff](HANDOFF.md) before choosing files. Local unpublished changes may be invisible to the other contributor.
2. Use separate worktrees or clones. Claude normally uses `feature/<task>` for implementation and Codex uses `codex/<task>` for research, tests and documentation.
3. Keep one writer per branch. Review another contributor's revision in a detached worktree or separate clone. Never reset, clean or push to their working branch. Coordinate overlapping files before editing.
4. Keep generated media, personal data and private FVM implementation details out of commits. Follow the fork rules in [AGENTS.md](../../AGENTS.md) and the [upstream safeguards](UPSTREAM.md#safety).

## Review and handoff

- **Author** — Open a draft PR in the fork against `main` for authorized work. Include the milestone, scope, test commands, environment, results and unverified items. Link related PRs and flag overlapping files.
- **Reviewer** — Record the reviewed commit SHA. Check the diff against the specification and [media checklist](FVM-PARITY.md). Distinguish blocking defects from suggestions. For each blocker give a reproduction and the expected result. Recheck affected changes after further pushes.
- **Owner** — Decide whether to merge after seeing the findings, evidence and remaining risks. A draft, passing checks or a favorable review alone does not authorize a merge.
- **Handoff** — Keep decisions in [DECISIONS.md](DECISIONS.md), measurements in [PERFORMANCE.md](PERFORMANCE.md) and the next task in [HANDOFF.md](HANDOFF.md). Use GitHub for live branch and PR status. Separate standalone experiments from tests of the actual application.

For documentation-only changes, verify relative links and review the changed file list. For implementation changes, report the applicable [build and test checks](../../AGENTS.md#checks) and any interactive checks performed. Mark skipped checks as unverified.
