# Handoff

For whoever continues, human or agent. Git and GitHub hold the state of branches and pull requests; this page does not repeat it.

## Start here

Read the [product specification](../../SPEC.md) and track verification in the [media checklist](FVM-PARITY.md).

1. Read [DECISIONS](DECISIONS.md). Question 1 must be answered before any code is written, and question 2 before any FVM code is brought here. If they are open, stop and ask the owner.
2. Read [ARCHITECTURE](ARCHITECTURE.md), then [UPSTREAM](UPSTREAM.md#safety) and set up the two safety commands in your clone.
3. Run the baseline tests before changing anything.

## First implementation task (proposed, not approved)

**Make the preview panel wait for a slow result without freezing.** This is step 1 of [M1](ROADMAP.md#m1-first-light-v010).

- Fix `Dam::has_event` so it also reports the held event, with a test.
- Add `Preview::Media`, which shows "loading" and is completed by `complete_loading` through `Dam::select`.
- Feed it from a test-only fake source that sleeps two seconds and returns a solid-color picture. No ffmpeg.

Done when keys respond instantly during the sleep, moving on drops the old result, CPU stays idle while waiting, and all upstream tests pass.
If this does not work, use the fallback described in [ARCHITECTURE](ARCHITECTURE.md#proposed-design) before writing anything else.

## Not verified yet

- Nothing has been built or tested on Linux by us, and no real terminal has been checked.
- No measurement on rclone or other network storage.
- The proposed design has not been built. Only the `has_event` fix was tried, in a copy that was thrown away.
- FVM was read, not run. It does not compile on Windows, where this review was done.

## Ground rules

They live in [AGENTS.md](../../AGENTS.md), in the Afterglow section.
