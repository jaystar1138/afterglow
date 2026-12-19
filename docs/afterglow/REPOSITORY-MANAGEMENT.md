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

## Codex operating rules

### Decisions and scope

Within the approved milestone, Codex can sequence tasks, investigate defects, run checks, maintain test tools and documentation on its own branches, and prepare draft PRs. Resolve routine technical choices independently. Record consequential design choices with the reason, alternatives and a way to reverse them in [DECISIONS.md](DECISIONS.md). Label proposals separately from owner decisions.

Return to the owner for a new feature or milestone, a change to supported platforms or agreed behavior, licensing or private source reuse, repository permissions, automation changes or publication. State the specific decision, the recommended option and its effect. Continue unrelated approved work while waiting. Existing approval covers the same action and scope.

### Choosing the next task

1. Check the current fork, base commit, open PRs, branch heads and available checks. Distinguish published work from local progress reported by a contributor.
2. Address data loss, private information exposure, crashes and broken navigation first. Then handle failed acceptance criteria, regressions and dependencies blocking the next approved task. Keep visual polish behind the core media workflow.
3. Give each task a lead, a narrow change, files likely to overlap, a reproducible acceptance test and a stopping point. Reuse an existing PR when it covers the same change.
4. On overlap, preserve both revisions and agree on the integration order. Continue isolated checks. Never silently replace another contributor's changes.

### Review decisions

| Recommendation | When to use it | Follow-up |
|---|---|---|
| Request changes | A reproducible defect, unsafe behavior or scope violation prevents acceptance. | Identify the affected file or workflow, impact, expected behavior and test for the fix. |
| Hold for evidence | A required check is missing, the tested revision is stale or a conflict remains. | Name the exact check or resolution needed and who can provide it. |
| Ready for owner decision | The reviewed change meets its acceptance criteria and known risks are documented. | Report the reviewed commit, remaining limitations and any optional improvements separately. |

Compare failures against the same checks on the base revision when practical. Distinguish existing failures from regressions. A missing CI run is unverified. A standalone benchmark cannot establish application behavior. For preview changes, cover rapid selection, stale frames, cancellation and exit. For performance claims, record the inputs, environment and comparable baseline.

Before recommending a merge, recheck the PR destination, current head, base changes, conflicts and outstanding reviews. If the revision changes, inspect the difference and repeat affected checks. If explicitly asked to merge, verify the authorized revision and target again immediately before acting. Afterward, confirm the result on the fork's main branch and verify affected behavior. If a regression appears, isolate it and propose a focused fix or revert. Preserve shared history.

### Progress reports

Report the milestone, branch or PR, reviewed revision, verified results, outstanding risks, next action and responsible contributor. Identify evidence as independently reproduced, contributor-reported or unverified. Use completed acceptance criteria to explain progress. Distinguish an open PR from merged work and a merge from a release.
